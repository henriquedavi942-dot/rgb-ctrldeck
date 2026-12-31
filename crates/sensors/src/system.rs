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
            last_sample: Some(std::time::Instant::now()),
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
        let net_down_mbps = net_rate_mbps(d_rx, dt_s);
        let net_up_mbps = net_rate_mbps(d_tx, dt_s);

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
    let pairs: Vec<(String, u64, u64)> = networks
        .list()
        .iter()
        .map(|(name, data)| {
            (
                name.clone(),
                data.total_received(),
                data.total_transmitted(),
            )
        })
        .collect();
    sum_net_bytes_filtered(&pairs)
}

/// Indica se o nome da interface representa um loopback (tráfego local, não real).
fn is_loopback_iface(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower == "lo" || lower.starts_with("loopback")
}

/// Soma rx/tx de pares `(nome, rx, tx)` ignorando interfaces de loopback.
fn sum_net_bytes_filtered(pairs: &[(String, u64, u64)]) -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for (name, r, t) in pairs {
        if is_loopback_iface(name) {
            continue;
        }
        rx = rx.saturating_add(*r);
        tx = tx.saturating_add(*t);
    }
    (rx, tx)
}

/// Converte um delta de bytes em taxa em Mbps (bits por segundo / 1_000_000).
///
/// `dt_s` é o intervalo real entre amostras em segundos; valores inválidos
/// (NaN/Inf/zero) caem em `1.0` e valores muito pequenos são limitados a `0.1`
/// para evitar inflar artificialmente a taxa.
pub fn net_rate_mbps(delta_bytes: u64, dt_s: f32) -> f32 {
    let dt = if dt_s.is_finite() && dt_s > 0.0 {
        dt_s.max(0.1)
    } else {
        1.0
    };
    let rate = (delta_bytes as f64 * 8.0) / (f64::from(dt) * 1_000_000.0);
    if rate.is_finite() { rate as f32 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::{is_loopback_iface, net_rate_mbps, sum_net_bytes_filtered};

    fn iface(name: &str, rx: u64, tx: u64) -> (String, u64, u64) {
        (name.to_string(), rx, tx)
    }

    #[test]
    fn loopback_is_ignored() {
        let pairs = vec![iface("lo", 1_000, 2_000), iface("Ethernet", 500, 300)];
        assert_eq!(sum_net_bytes_filtered(&pairs), (500, 300));
    }

    #[test]
    fn loopback_names_are_detected() {
        assert!(is_loopback_iface("lo"));
        assert!(is_loopback_iface("LO"));
        assert!(is_loopback_iface("Loopback Pseudo-Interface 2"));
        assert!(!is_loopback_iface("WLAN"));
        assert!(!is_loopback_iface(""));
    }

    #[test]
    fn multiple_interfaces_are_summed() {
        let pairs = vec![
            iface("lo", 999, 999),
            iface("Ethernet", 100, 20),
            iface("WLAN", 50, 10),
            iface("Loopback Pseudo-Interface 1", 7, 3),
        ];
        assert_eq!(sum_net_bytes_filtered(&pairs), (150, 30));
    }

    #[test]
    fn net_rate_scales_with_real_dt() {
        // 125 MB em 1 s = 1000 Mbps; o mesmo delta em 10 s deve render 100 Mbps.
        let delta = 125_000_000u64;
        let one_sec = net_rate_mbps(delta, 1.0);
        let ten_sec = net_rate_mbps(delta, 10.0);
        assert!((one_sec - 1000.0).abs() < 1e-3);
        assert!((ten_sec - one_sec / 10.0).abs() < 1e-3);
        assert!(ten_sec < one_sec);
    }

    #[test]
    fn net_rate_zero_delta_is_zero() {
        assert_eq!(net_rate_mbps(0, 1.0), 0.0);
        assert_eq!(net_rate_mbps(0, 7.5), 0.0);
        assert_eq!(net_rate_mbps(0, 0.0), 0.0);
    }

    #[test]
    fn net_rate_invalid_dt_falls_back_to_one_second() {
        let base = net_rate_mbps(10_000_000, 1.0);
        assert_eq!(net_rate_mbps(10_000_000, 0.0), base);
        assert_eq!(net_rate_mbps(10_000_000, -5.0), base);
        assert_eq!(net_rate_mbps(10_000_000, f32::NAN), base);
        assert_eq!(net_rate_mbps(10_000_000, f32::INFINITY), base);
    }

    #[test]
    fn net_rate_tiny_dt_is_clamped() {
        // dt abaixo do piso (0.1 s) não deve inflar a taxa além do limite.
        let clamped = net_rate_mbps(1_000_000, 0.001);
        assert_eq!(clamped, net_rate_mbps(1_000_000, 0.1));
    }

    #[test]
    fn saturates_on_overflow() {
        let pairs = vec![
            iface("Ethernet", u64::MAX, 1),
            iface("WLAN", u64::MAX, u64::MAX),
        ];
        assert_eq!(sum_net_bytes_filtered(&pairs), (u64::MAX, u64::MAX));
    }

    #[test]
    fn empty_list_is_zero() {
        let pairs: Vec<(String, u64, u64)> = Vec::new();
        assert_eq!(sum_net_bytes_filtered(&pairs), (0, 0));
    }

    #[test]
    fn rate_scales_with_real_dt() {
        let delta = 125_000_000u64; // 1 Gbit
        let one_sec = net_rate_mbps(delta, 1.0);
        let ten_sec = net_rate_mbps(delta, 10.0);
        assert!((one_sec - 1000.0).abs() < 1e-3, "dt=1.0 -> {one_sec}");
        assert!((ten_sec - 100.0).abs() < 1e-3, "dt=10.0 -> {ten_sec}");
        assert!((ten_sec - one_sec / 10.0).abs() < 1e-3);
    }

    #[test]
    fn zero_delta_is_zero_rate() {
        assert_eq!(net_rate_mbps(0, 1.0), 0.0);
        assert_eq!(net_rate_mbps(0, 30.0), 0.0);
    }

    #[test]
    fn invalid_dt_falls_back_to_one_second() {
        let delta = 125_000_000u64;
        assert!((net_rate_mbps(delta, 0.0) - 1000.0).abs() < 1e-3);
        assert!((net_rate_mbps(delta, f32::NAN) - 1000.0).abs() < 1e-3);
        assert!((net_rate_mbps(delta, -5.0) - 1000.0).abs() < 1e-3);
        // dt minimo de 0.1s: nunca acima de 80 Gbps
        assert!(net_rate_mbps(u64::MAX, 0.0001).is_finite());
    }
}
