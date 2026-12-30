//! Telemetria de sistema (CPU/RAM/disco/rede via `sysinfo`, GPU via `nvml-wrapper`).
//! Temperatura de CPU permanece `None` sem ajudante PawnIO elevado (regra de segurança).

use std::collections::VecDeque;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use sysinfo::{Disks, Networks, System};

pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub cpu_usage_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub gpu_usage_pct: f32,
    pub gpu_temp_c: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_pct: f32,
    pub disk_usage_pct: f32,
    pub net_down_mbps: f32,
    pub net_up_mbps: f32,
    pub cpu_history: Vec<f32>,
    pub gpu_history: Vec<f32>,
}

pub struct TelemetryCollector {
    sys: System,
    disks: Disks,
    networks: Networks,
    nvml: Option<Nvml>,
    pawnio: crate::pawnio_client::PawnIoClient,
    cpu_history: VecDeque<f32>,
    gpu_history: VecDeque<f32>,
    last_rx_bytes: u64,
    last_tx_bytes: u64,
    last_sample: Option<std::time::Instant>,
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let nvml = Nvml::init().ok();

        let (rx, tx) = sum_net_bytes(&networks);

        Self {
            sys,
            disks,
            networks,
            nvml,
            pawnio: crate::pawnio_client::PawnIoClient::new(),
            cpu_history: VecDeque::with_capacity(HISTORY_LEN),
            gpu_history: VecDeque::with_capacity(HISTORY_LEN),
            last_rx_bytes: rx,
            last_tx_bytes: tx,
            last_sample: None,
        }
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let now = std::time::Instant::now();
        let dt_s = self
            .last_sample
            .map(|prev| now.duration_since(prev).as_secs_f32().max(0.1))
            .unwrap_or(1.0);
        self.last_sample = Some(now);

        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.disks.refresh(true);
        self.networks.refresh(true);

        let cpu_usage_pct = self.sys.global_cpu_usage().clamp(0.0, 100.0);

        let ram_total_bytes = self.sys.total_memory().max(1);
        let ram_used_bytes = self.sys.used_memory();
        let ram_total_gb = ram_total_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
        let ram_used_gb = ram_used_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
        let ram_usage_pct =
            ((ram_used_bytes as f64 / ram_total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32;

        let mut disk_total = 0u64;
        let mut disk_avail = 0u64;
        for d in self.disks.list() {
            disk_total = disk_total.saturating_add(d.total_space());
            disk_avail = disk_avail.saturating_add(d.available_space());
        }
        let disk_usage_pct = if disk_total > 0 {
            let used = disk_total.saturating_sub(disk_avail);
            ((used as f64 / disk_total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };

        let (rx, tx) = sum_net_bytes(&self.networks);
        let d_rx = rx.saturating_sub(self.last_rx_bytes);
        let d_tx = tx.saturating_sub(self.last_tx_bytes);
        self.last_rx_bytes = rx;
        self.last_tx_bytes = tx;
        let net_down_mbps = (d_rx as f32 * 8.0) / (dt_s * 1_000_000.0);
        let net_up_mbps = (d_tx as f32 * 8.0) / (dt_s * 1_000_000.0);

        let (gpu_usage_pct, gpu_temp_c) = self.read_gpu();
        let cpu_temp_c = self.pawnio.poll_cpu_temp();

        push_history(&mut self.cpu_history, cpu_usage_pct);
        push_history(&mut self.gpu_history, gpu_usage_pct);

        TelemetrySnapshot {
            cpu_usage_pct,
            cpu_temp_c,
            gpu_usage_pct,
            gpu_temp_c,
            ram_used_gb,
            ram_total_gb,
            ram_usage_pct,
            disk_usage_pct,
            net_down_mbps,
            net_up_mbps,
            cpu_history: self.cpu_history.iter().copied().collect(),
            gpu_history: self.gpu_history.iter().copied().collect(),
        }
    }

    fn read_gpu(&self) -> (f32, Option<f32>) {
        let Some(nvml) = &self.nvml else {
            return (0.0, None);
        };
        let Ok(dev) = nvml.device_by_index(0) else {
            return (0.0, None);
        };
        let util = dev
            .utilization_rates()
            .map(|u| u.gpu as f32)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let temp = dev
            .temperature(TemperatureSensor::Gpu)
            .ok()
            .map(|t| t as f32);
        (util, temp)
    }
}

pub fn push_history(buf: &mut VecDeque<f32>, value: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(value.clamp(0.0, 100.0));
}

fn sum_net_bytes(networks: &Networks) -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for data in networks.list().values() {
        rx = rx.saturating_add(data.total_received());
        tx = tx.saturating_add(data.total_transmitted());
    }
    (rx, tx)
}
