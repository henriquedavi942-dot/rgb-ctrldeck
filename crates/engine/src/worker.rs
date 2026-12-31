//! Estado compartilhado e workers (threads simples, `dirty-only`, reconexão automática).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rgb_ctrldeck_core::{
    CanvasLayout, ColorfulSyncMode, DeviceStatus, EffectKind, EngineConfig, FiveRowsStrimerParams,
    FiveRowsStrimerState, IpcRequest, IpcResponse, LcdMode, LcdSceneConfig, LoadMetric,
    PreviewSnapshot, Profile, Rgb, apply_channel_adjustments, render_ambient_frame,
    render_audio_frame, render_frame_with_telemetry, sample_layout,
};
use rgb_ctrldeck_devices::lcd_compositor::{
    AnimatedFrame, DashboardInput, load_gif_frames, load_mjpeg_frames, render_dashboard_rgb,
    rotate_rgb24,
};
use rgb_ctrldeck_sensors::{
    AudioLoopbackWorker, GRID_H, GRID_W, MediaMonitor, ScreenCapturer, TelemetryCollector,
    WeatherCache,
};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcess;

fn local_hms() -> (u8, u8, u8) {
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    (st.wHour as u8, st.wMinute as u8, st.wSecond as u8)
}

fn self_memory_mb() -> (f32, f32) {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: GetCurrentProcess() é pseudo-handle válido; `pmc.cb` está inicializado.
    if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) }.is_ok() {
        (
            pmc.WorkingSetSize as f32 / (1024.0 * 1024.0),
            pmc.PagefileUsage as f32 / (1024.0 * 1024.0),
        )
    } else {
        (0.0, 0.0)
    }
}
use rgb_ctrldeck_devices::colorful_mb::{ColorfulMBoardDriver, RealColorfulTransport};
use rgb_ctrldeck_devices::deeprgb_e8::{
    DeepRgbE8Driver, HidTransport, KEEPALIVE_INTERVAL_MS as E8_KEEPALIVE_MS,
    MAX_LEDS_PER_CHANNEL as E8_MAX_LEDS_PER_CHANNEL, MockHidTransport, RealHidTransport,
};
use rgb_ctrldeck_devices::jungle_leopard_lcd::{
    JungleLeopardLcdDriver, MockSerialTransport, RealSerialTransport, SerialTransport,
    generate_test_pattern_rgb, load_image_rgb,
};

use crate::logger::RollingLogger;

struct SharedInner {
    config: EngineConfig,
    layout: CanvasLayout,
    effect: EffectKind,
    last_active_effect: EffectKind,
    last_telemetry: (f32, f32, f32), // (cpu_pct, gpu_pct, gpu_temp_c)
    last_cpu_temp_c: Option<f32>,
    sensor_autostart_enabled: bool,
    last_lcd_jpeg: Vec<u8>,
    last_lcd_preview_req: Instant,
    last_canvas_bg_rgb: Vec<u8>,
    last_preview_req: Instant,
    last_frame: Vec<Vec<Rgb>>,
    locked_or_suspended: bool,
    e8_connected: bool,
    e8_firmware: Option<String>,
    e8_packets_sent: u64,
    e8_frames_skipped_dirty: u64,
    colorful_connected: bool,
    colorful_packets_sent: u64,
    ram_connected: bool,
    ram_sticks: usize,
    ram_packets_sent: u64,
    pending_ram_colors: Option<Vec<[u8; 3]>>,
    ram_force_immediate: bool,
    lcd_connected: bool,
    lcd_info: Option<String>,
    lcd_frames_sent: u64,
    lcd_keepalives_sent: u64,
    effective_rgb_hz: u16,
    effective_lcd_hz: u16,
    pending_lcd_rgb: Option<Vec<u8>>,
    pending_lcd_brightness: Option<u8>,
    lcd_scene: LcdSceneConfig,
    lcd_scene_dirty: bool,
    force_reconnect: bool,
}

impl Default for SharedInner {
    fn default() -> Self {
        Self {
            config: EngineConfig::default(),
            layout: CanvasLayout::default_phase2(),
            effect: EffectKind::Solid {
                color: Rgb::new(0xFF, 0xD4, 0x00), // amarelo neo-brutalista inicial
            },
            last_active_effect: EffectKind::Solid {
                color: Rgb::new(0xFF, 0xD4, 0x00),
            },
            last_telemetry: (0.0, 0.0, 0.0),
            last_cpu_temp_c: None,
            sensor_autostart_enabled: false,
            last_lcd_jpeg: Vec::new(),
            last_lcd_preview_req: Instant::now() - Duration::from_secs(10),
            last_canvas_bg_rgb: Vec::new(),
            last_preview_req: Instant::now() - Duration::from_secs(10),
            last_frame: (0..8).map(|_| Vec::new()).collect(),
            locked_or_suspended: false,
            e8_connected: false,
            e8_firmware: None,
            e8_packets_sent: 0,
            e8_frames_skipped_dirty: 0,
            colorful_connected: false,
            colorful_packets_sent: 0,
            ram_connected: false,
            ram_sticks: 0,
            ram_packets_sent: 0,
            pending_ram_colors: None,
            ram_force_immediate: false,
            lcd_connected: false,
            lcd_info: None,
            lcd_frames_sent: 0,
            lcd_keepalives_sent: 0,
            effective_rgb_hz: 0,
            effective_lcd_hz: 0,
            pending_lcd_rgb: None,
            pending_lcd_brightness: None,
            lcd_scene: LcdSceneConfig::default(),
            lcd_scene_dirty: true,
            force_reconnect: false,
        }
    }
}

pub struct EngineState {
    pub mock_mode: bool,
    inner: Mutex<SharedInner>,
    local_api: Mutex<Option<crate::local_api::LocalApiServer>>,
    wake_rgb: Condvar,
    wake_lcd: Condvar,
    wake_ram: Condvar,
}

impl EngineState {
    pub fn new(mock_mode: bool, config: EngineConfig) -> Self {
        let initial_lcd_bright = config.lcd.brightness;
        let initial_effect = config.active_effect.clone();
        let initial_last_active = if !matches!(initial_effect, EffectKind::Off) {
            initial_effect.clone()
        } else {
            EffectKind::FiveRowsStrimer(Box::new(FiveRowsStrimerParams::preset_branco()))
        };
        let sensor_autostart = crate::sensor_task::is_sensor_task_installed();
        let layout = CanvasLayout::load_or_default(&CanvasLayout::default_path());
        let lcd_scene = LcdSceneConfig::load_or_default(&LcdSceneConfig::default_path());
        Self {
            mock_mode,
            inner: Mutex::new(SharedInner {
                config,
                layout,
                lcd_scene,
                lcd_scene_dirty: true,
                effect: initial_effect,
                last_active_effect: initial_last_active,
                sensor_autostart_enabled: sensor_autostart,
                pending_lcd_brightness: Some(initial_lcd_bright),
                ..SharedInner::default()
            }),
            local_api: Mutex::new(None),
            wake_rgb: Condvar::new(),
            wake_lcd: Condvar::new(),
            wake_ram: Condvar::new(),
        }
    }

    pub fn set_locked_or_suspended(&self, active: bool, logger: &RollingLogger) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.locked_or_suspended != active {
            g.locked_or_suspended = active;
            if !active {
                g.force_reconnect = true;
            }
            logger.log(
                "INFO",
                if active {
                    "Sessão bloqueada ou sistema suspendendo: apagando LEDs"
                } else {
                    "Sessão desbloqueada/retomada: restaurando e reconectando"
                },
            );
            self.wake_rgb.notify_all();
            self.wake_lcd.notify_all();
        }
    }

    pub fn handle_request(&self, req: IpcRequest, logger: &RollingLogger) -> IpcResponse {
        match req {
            IpcRequest::Ping => IpcResponse::Ok {
                message: "pong".to_string(),
            },
            IpcRequest::Status => {
                let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                IpcResponse::Status(DeviceStatus {
                    mock_mode: self.mock_mode,
                    e8_connected: g.e8_connected,
                    e8_firmware: g.e8_firmware.clone(),
                    e8_packets_sent: g.e8_packets_sent,
                    e8_frames_skipped_dirty: g.e8_frames_skipped_dirty,
                    lcd_connected: g.lcd_connected,
                    lcd_info: g.lcd_info.clone(),
                    lcd_frames_sent: g.lcd_frames_sent,
                    lcd_keepalives_sent: g.lcd_keepalives_sent,
                    active_effect: format!("{:?}", g.effect),
                    layout_name: g.layout.name.clone(),
                    brightness: g.config.brightness,
                    lcd_brightness: g.config.lcd.brightness,
                    total_leds: g.config.total_leds(),
                    locked_or_suspended: g.locked_or_suspended,
                    night_mode_enabled: g.config.night_mode.enabled,
                    fps_animated: g.config.fps_animated,
                    lcd_mode_label: g.lcd_scene.mode.short_label(),
                    lights_off: matches!(g.effect, EffectKind::Off),
                    color_mode: Some(g.config.color_mode),
                    colorful_connected: g.colorful_connected,
                    colorful_packets_sent: g.colorful_packets_sent,
                    colorful_enabled: g.config.colorful_enabled,
                    colorful_led_count: g.config.colorful_led_count,
                    colorful_sync_mode: g.config.colorful_sync_mode,
                    startup_enabled: crate::startup::is_startup_enabled(),
                    local_api_enabled: g.config.local_api_enabled,
                    local_api_port: g.config.local_api_port,
                    local_api_token: g.config.local_api_token.clone(),
                    audio_active: matches!(g.effect, EffectKind::AudioVisualizer { .. }),
                    ambient_active: matches!(g.effect, EffectKind::ScreenAmbient { .. }),
                    cpu_temp_c: g.last_cpu_temp_c,
                    pawnio_active: g.last_cpu_temp_c.is_some(),
                    sensor_autostart_enabled: g.sensor_autostart_enabled,
                    ram_connected: g.ram_connected,
                    ram_sticks: g.ram_sticks,
                    ram_packets_sent: g.ram_packets_sent,
                    ram_enabled: g.config.ram_enabled,
                    ram_sync_mode: g.config.ram_sync_mode,
                    effective_rgb_hz: g.effective_rgb_hz,
                    effective_lcd_hz: g.effective_lcd_hz,
                })
            }
            IpcRequest::GetLcdPreview => {
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.last_lcd_preview_req = Instant::now();
                IpcResponse::LcdPreview {
                    jpeg_bytes: g.last_lcd_jpeg.clone(),
                    width: g.config.lcd.width,
                    height: g.config.lcd.height,
                }
            }
            IpcRequest::SetSensorAutoStart { enabled } => {
                match crate::sensor_task::set_sensor_task_enabled(enabled) {
                    Ok(msg) => {
                        let installed = crate::sensor_task::is_sensor_task_installed();
                        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.sensor_autostart_enabled = installed;
                        IpcResponse::Ok { message: msg }
                    }
                    Err(e) => IpcResponse::Error { message: e },
                }
            }
            IpcRequest::GetPreviewFrame => {
                let (ws, priv_mb) = self_memory_mb();
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.last_preview_req = Instant::now();
                let status = DeviceStatus {
                    mock_mode: self.mock_mode,
                    e8_connected: g.e8_connected,
                    e8_firmware: g.e8_firmware.clone(),
                    e8_packets_sent: g.e8_packets_sent,
                    e8_frames_skipped_dirty: g.e8_frames_skipped_dirty,
                    lcd_connected: g.lcd_connected,
                    lcd_info: g.lcd_info.clone(),
                    lcd_frames_sent: g.lcd_frames_sent,
                    lcd_keepalives_sent: g.lcd_keepalives_sent,
                    active_effect: format!("{:?}", g.effect),
                    layout_name: g.layout.name.clone(),
                    brightness: g.config.brightness,
                    lcd_brightness: g.config.lcd.brightness,
                    total_leds: g.config.total_leds(),
                    locked_or_suspended: g.locked_or_suspended,
                    night_mode_enabled: g.config.night_mode.enabled,
                    fps_animated: g.config.fps_animated,
                    lcd_mode_label: g.lcd_scene.mode.short_label(),
                    lights_off: matches!(g.effect, EffectKind::Off),
                    color_mode: Some(g.config.color_mode),
                    colorful_connected: g.colorful_connected,
                    colorful_packets_sent: g.colorful_packets_sent,
                    colorful_enabled: g.config.colorful_enabled,
                    colorful_led_count: g.config.colorful_led_count,
                    colorful_sync_mode: g.config.colorful_sync_mode,
                    startup_enabled: crate::startup::is_startup_enabled(),
                    local_api_enabled: g.config.local_api_enabled,
                    local_api_port: g.config.local_api_port,
                    local_api_token: g.config.local_api_token.clone(),
                    audio_active: matches!(g.effect, EffectKind::AudioVisualizer { .. }),
                    ambient_active: matches!(g.effect, EffectKind::ScreenAmbient { .. }),
                    cpu_temp_c: g.last_cpu_temp_c,
                    pawnio_active: g.last_cpu_temp_c.is_some(),
                    sensor_autostart_enabled: g.sensor_autostart_enabled,
                    ram_connected: g.ram_connected,
                    ram_sticks: g.ram_sticks,
                    ram_packets_sent: g.ram_packets_sent,
                    ram_enabled: g.config.ram_enabled,
                    ram_sync_mode: g.config.ram_sync_mode,
                    effective_rgb_hz: g.effective_rgb_hz,
                    effective_lcd_hz: g.effective_lcd_hz,
                };
                let active_strimer = match &g.effect {
                    EffectKind::FiveRowsStrimer(p) => Some((**p).clone()),
                    _ => match &g.last_active_effect {
                        EffectKind::FiveRowsStrimer(p) => Some((**p).clone()),
                        _ => None,
                    },
                };
                IpcResponse::Preview(Box::new(PreviewSnapshot {
                    channels: g.last_frame.clone(),
                    layout: g.layout.clone(),
                    status,
                    engine_ram_mb: ws,
                    engine_priv_mb: priv_mb,
                    channels_config: g.config.channels.clone(),
                    active_strimer,
                    color_mode: Some(g.config.color_mode),
                    canvas_bg_rgb: g.last_canvas_bg_rgb.clone(),
                }))
            }
            IpcRequest::SetStrimerParams { params } => {
                self.set_effect(EffectKind::FiveRowsStrimer(params));
                IpcResponse::Ok {
                    message: "Parâmetros do 5-FILEIRAS-STRIMER atualizados".to_string(),
                }
            }
            IpcRequest::UpdateLayout { layout } => {
                let path = CanvasLayout::default_path();
                if let Err(e) = layout.save(&path) {
                    return IpcResponse::Error { message: e };
                }
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.layout = layout;
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: "Layout salvo e aplicado".to_string(),
                }
            }
            IpcRequest::ListProfiles => {
                let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                IpcResponse::Profiles(g.config.profiles.clone())
            }
            IpcRequest::SaveProfile { name, auto_exe } => {
                let cfg = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let effect_name = match &g.effect {
                        EffectKind::Rainbow { .. } => "rainbow".to_string(),
                        EffectKind::Solid { color } => format!("solid:{}", color.to_hex()),
                        EffectKind::FiveRowsStrimer(_) => "strimer:branco".to_string(),
                        EffectKind::Off => "off".to_string(),
                        _ => "rainbow".to_string(),
                    };
                    let prof = Profile {
                        name: name.clone(),
                        brightness: g.config.brightness,
                        lcd_brightness: g.config.lcd.brightness,
                        auto_exe,
                        effect_name,
                        lcd_mode_tag: Some(g.lcd_scene.mode.to_tag()),
                    };
                    g.config.profiles.retain(|p| p.name != name);
                    g.config.profiles.push(prof);
                    g.config.clone()
                };
                let _ = cfg.save(&EngineConfig::default_path());
                IpcResponse::Ok {
                    message: format!("Perfil '{name}' salvo"),
                }
            }
            IpcRequest::LoadProfile { name } => {
                let found = {
                    let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.profiles.iter().find(|p| p.name == name).cloned()
                };
                let Some(prof) = found else {
                    return IpcResponse::Error {
                        message: format!("Perfil '{name}' não encontrado"),
                    };
                };
                let eff = if prof.effect_name == "strimer:laranja" {
                    EffectKind::FiveRowsStrimer(Box::new(FiveRowsStrimerParams::preset_laranja()))
                } else if prof.effect_name.starts_with("strimer") {
                    EffectKind::FiveRowsStrimer(Box::new(FiveRowsStrimerParams::preset_branco()))
                } else if prof.effect_name == "rainbow" {
                    EffectKind::Rainbow { speed: 1.0 }
                } else if prof.effect_name == "off" {
                    EffectKind::Off
                } else if let Some(hex) = prof.effect_name.strip_prefix("solid:") {
                    EffectKind::Solid {
                        color: Rgb::from_hex(hex).unwrap_or(Rgb::new(0x00, 0x00, 0x80)),
                    }
                } else {
                    EffectKind::Rainbow { speed: 1.0 }
                };
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.brightness = prof.brightness;
                    g.config.lcd.brightness = prof.lcd_brightness;
                    g.pending_lcd_brightness = Some(prof.lcd_brightness);
                    if !matches!(eff, EffectKind::Off) {
                        g.last_active_effect = eff.clone();
                        g.config.active_effect = eff.clone();
                    }
                    g.effect = eff;
                    if let Some(tag) = &prof.lcd_mode_tag
                        && let Some(mode) = LcdMode::from_tag(tag)
                    {
                        g.lcd_scene.mode = mode;
                        g.lcd_scene_dirty = true;
                    }
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.notify_all();
                IpcResponse::Ok {
                    message: format!("Perfil '{name}' carregado"),
                }
            }
            IpcRequest::SetNightMode {
                enabled,
                start_hour,
                end_hour,
                brightness,
            } => {
                let cfg = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.night_mode.enabled = enabled;
                    g.config.night_mode.start_hour = start_hour.min(23);
                    g.config.night_mode.end_hour = end_hour.min(23);
                    g.config.night_mode.brightness = brightness.min(100);
                    if enabled {
                        g.config.brightness = brightness.min(100);
                    }
                    g.config.clone()
                };
                let _ = cfg.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: if enabled {
                        format!("Modo noturno ativado ({brightness}%)")
                    } else {
                        "Modo noturno desativado".to_string()
                    },
                }
            }
            IpcRequest::BackupConfig { path } => {
                let cfg = self
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .config
                    .clone();
                match cfg.backup_to_path(std::path::Path::new(&path)) {
                    Ok(()) => IpcResponse::Ok {
                        message: format!("Backup salvo em {path}"),
                    },
                    Err(e) => IpcResponse::Error { message: e },
                }
            }
            IpcRequest::SetSolid { color } => {
                self.set_effect(EffectKind::Solid { color });
                IpcResponse::Ok {
                    message: format!("Cor fixa aplicada: {}", color.to_hex()),
                }
            }
            IpcRequest::SetChannelTest { channel, color } => {
                if !(1..=8).contains(&channel) {
                    return IpcResponse::Error {
                        message: format!("Canal inválido {channel}: use 1 a 8"),
                    };
                }
                self.set_effect(EffectKind::ChannelTest { channel, color });
                IpcResponse::Ok {
                    message: format!("Canal {channel} isolado em {}", color.to_hex()),
                }
            }
            IpcRequest::SetEffect { effect } => {
                let label = format!("{effect:?}");
                self.set_effect(effect);
                IpcResponse::Ok {
                    message: format!("Efeito ativo: {label}"),
                }
            }
            IpcRequest::SetBrightness { value } => {
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.config.brightness = value.min(100);
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!("Brilho RGB ajustado para {}%", g.config.brightness),
                }
            }
            IpcRequest::SetFps { fps } => {
                let clamped = fps.clamp(10, 120);
                let cfg = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.fps_animated = clamped;
                    g.config.clone()
                };
                let _ = cfg.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!("Taxa de atualização ajustada para {clamped} Hz"),
                }
            }
            IpcRequest::SetLightsOff => {
                self.set_effect(EffectKind::Off);
                IpcResponse::Ok {
                    message: "Luzes apagadas".to_string(),
                }
            }
            IpcRequest::SetLightsOn => {
                self.restore_last_effect();
                IpcResponse::Ok {
                    message: "Luzes reacendidas".to_string(),
                }
            }
            IpcRequest::UpdateChannel { mut channel } => {
                if !(1..=8).contains(&channel.index) {
                    return IpcResponse::Error {
                        message: format!("Canal inválido {}: use 1 a 8", channel.index),
                    };
                }
                channel.led_count = channel.led_count.min(E8_MAX_LEDS_PER_CHANNEL as u16);
                channel.brightness = channel.brightness.min(100);
                for c in &mut channel.color_correction {
                    *c = (*c).min(100);
                }
                let ch_idx = channel.index;
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(slot) = g.config.channels.iter_mut().find(|c| c.index == ch_idx) {
                        *slot = channel;
                    }
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!("Canal {ch_idx} atualizado e salvo"),
                }
            }
            IpcRequest::SetColorMode { mode } => {
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.color_mode = mode;
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!("Modo de transmissão ajustado para {mode:?}"),
                }
            }
            IpcRequest::SetColorfulConfig {
                enabled,
                led_count,
                sync_mode,
            } => {
                let count = led_count.clamp(1, 200);
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.colorful_enabled = enabled;
                    g.config.colorful_led_count = count;
                    g.config.colorful_sync_mode = sync_mode;
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!(
                        "Placa-mãe Colorful: {} ({count} LEDs, {})",
                        if enabled { "ativada" } else { "desativada" },
                        sync_mode.label_pt()
                    ),
                }
            }
            IpcRequest::SetRamConfig { enabled, sync_mode } => {
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.ram_enabled = enabled;
                    g.config.ram_sync_mode = sync_mode;
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.wake_rgb.notify_all();
                IpcResponse::Ok {
                    message: format!(
                        "RAM Asgard DDR5: {} ({})",
                        if enabled { "ativada" } else { "desativada" },
                        sync_mode.label_pt()
                    ),
                }
            }
            IpcRequest::SetStartup { enabled } => {
                match crate::startup::set_startup_enabled(enabled) {
                    Ok(()) => IpcResponse::Ok {
                        message: if enabled {
                            "Inicialização com o Windows ativada".to_string()
                        } else {
                            "Inicialização com o Windows desativada".to_string()
                        },
                    },
                    Err(e) => IpcResponse::Error { message: e },
                }
            }
            IpcRequest::SetLocalApi { enabled, port } => {
                let safe_port = if port < 1024 { 16095 } else { port };
                let cfg_to_save = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if enabled && g.config.local_api_token.is_empty() {
                        match crate::local_api::generate_token() {
                            Ok(tok) => g.config.local_api_token = tok,
                            Err(e) => {
                                return IpcResponse::Error {
                                    message: format!(
                                        "Falha ao gerar token seguro da API local: {e}"
                                    ),
                                };
                            }
                        }
                    }
                    g.config.local_api_enabled = enabled;
                    g.config.local_api_port = safe_port;
                    g.config.clone()
                };
                let _ = cfg_to_save.save(&EngineConfig::default_path());
                self.wake_lcd.notify_all();
                IpcResponse::Ok {
                    message: if enabled {
                        format!("API local ativada em http://127.0.0.1:{safe_port}")
                    } else {
                        "API local desativada".to_string()
                    },
                }
            }
            IpcRequest::SetLcdTestPattern => {
                let (w, h, rot) = {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.lcd_scene.mode = LcdMode::TestPattern;
                    g.lcd_scene_dirty = true;
                    (
                        g.config.lcd.width,
                        g.config.lcd.height,
                        g.lcd_scene.rotation,
                    )
                };
                let rgb = rotate_rgb24(&generate_test_pattern_rgb(w, h), w, h, rot);
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.pending_lcd_rgb = Some(rgb);
                self.wake_lcd.notify_all();
                IpcResponse::Ok {
                    message: format!("Padrão de teste {w}x{h} enfileirado para a tela LCD"),
                }
            }
            IpcRequest::SetLcdImage { path } => {
                let (w, h, rot) = {
                    let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        g.config.lcd.width,
                        g.config.lcd.height,
                        g.lcd_scene.rotation,
                    )
                };
                match load_image_rgb(&path, w, h) {
                    Ok(rgb) => {
                        let rotated = rotate_rgb24(&rgb, w, h, rot);
                        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.lcd_scene.mode = LcdMode::StaticImage { path: path.clone() };
                        g.lcd_scene_dirty = true;
                        g.pending_lcd_rgb = Some(rotated);
                        self.wake_lcd.notify_all();
                        IpcResponse::Ok {
                            message: format!("Imagem '{path}' enfileirada ({w}x{h})"),
                        }
                    }
                    Err(e) => IpcResponse::Error { message: e },
                }
            }
            IpcRequest::GetLcdScene => {
                let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                IpcResponse::LcdScene(Box::new(g.lcd_scene.clone()))
            }
            IpcRequest::SetLcdScene { scene } => {
                let scene = *scene;
                if let Err(e) = scene.save(&LcdSceneConfig::default_path()) {
                    return IpcResponse::Error { message: e };
                }
                let label = scene.mode.short_label();
                {
                    let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.lcd_scene = scene;
                    g.lcd_scene_dirty = true;
                }
                self.wake_lcd.notify_all();
                IpcResponse::Ok {
                    message: format!("Cena LCD atualizada: {label}"),
                }
            }
            IpcRequest::SetLcdBrightness { value } => {
                let clamped = value.min(100);
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.config.lcd.brightness = clamped;
                g.pending_lcd_brightness = Some(clamped);
                self.wake_lcd.notify_all();
                IpcResponse::Ok {
                    message: format!("Brilho LCD ajustado para {clamped}%"),
                }
            }
            IpcRequest::ImportSignalRgb => match rgb_ctrldeck_import::import_from_signalrgb() {
                Ok(imp) => {
                    let msg = imp.summary();
                    let cfg_to_save = {
                        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.config.channels = imp.channels;
                        g.config.brightness = imp.brightness;
                        g.layout = imp.layout;
                        let params = imp
                            .strimer_params
                            .unwrap_or_else(FiveRowsStrimerParams::preset_branco);
                        let eff = EffectKind::FiveRowsStrimer(Box::new(params));
                        g.last_active_effect = eff.clone();
                        g.config.active_effect = eff.clone();
                        g.effect = eff;
                        (g.config.clone(), g.layout.clone())
                    };
                    let _ = cfg_to_save.0.save(&EngineConfig::default_path());
                    let _ = cfg_to_save.1.save(&CanvasLayout::default_path());
                    self.wake_rgb.notify_all();
                    logger.log("INFO", &msg);
                    IpcResponse::Ok { message: msg }
                }
                Err(e) => {
                    logger.log("WARN", &format!("Falha ao importar SignalRGB: {e}"));
                    IpcResponse::Error { message: e }
                }
            },
            IpcRequest::SetStrimer { preset } => {
                let (label, params) = match preset.as_deref() {
                    Some("laranja") => ("laranja", FiveRowsStrimerParams::preset_laranja()),
                    _ => ("branco", FiveRowsStrimerParams::preset_branco()),
                };
                self.set_effect(EffectKind::FiveRowsStrimer(Box::new(params)));
                IpcResponse::Ok {
                    message: format!("Efeito nativo 5-FILEIRAS-STRIMER ativado (preset={label})"),
                }
            }
            IpcRequest::Shutdown => {
                logger.log("INFO", "Shutdown solicitado via IPC");
                IpcResponse::Ok {
                    message: "Encerrando rgb-ctrldeck-engine".to_string(),
                }
            }
        }
    }

    pub fn set_effect(&self, effect: EffectKind) {
        let cfg_to_save = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !matches!(effect, EffectKind::Off) {
                g.last_active_effect = effect.clone();
                g.config.active_effect = effect.clone();
                g.effect = effect;
                Some(g.config.clone())
            } else {
                g.effect = effect;
                None
            }
        };
        if let Some(cfg) = cfg_to_save {
            let _ = cfg.save(&EngineConfig::default_path());
        }
        self.wake_rgb.notify_all();
    }

    pub fn restore_last_effect(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let target = if !matches!(g.last_active_effect, EffectKind::Off) {
            g.last_active_effect.clone()
        } else {
            EffectKind::Solid {
                color: Rgb::new(0xFF, 0xD4, 0x00),
            }
        };
        g.effect = target;
        self.wake_rgb.notify_all();
    }

    pub fn toggle_lights(&self) {
        let is_off = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            matches!(g.effect, EffectKind::Off)
        };
        if is_off {
            self.restore_last_effect();
        } else {
            self.set_effect(EffectKind::Off);
        }
    }

    pub fn toggle_night_mode(&self) {
        let cfg = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let new_state = !g.config.night_mode.enabled;
            g.config.night_mode.enabled = new_state;
            g.config.brightness = if new_state {
                g.config.night_mode.brightness.min(100)
            } else {
                100
            };
            g.config.clone()
        };
        let _ = cfg.save(&EngineConfig::default_path());
        self.wake_rgb.notify_all();
    }

    pub fn sync_local_api(
        self: &Arc<Self>,
        enabled: bool,
        port: u16,
        token: String,
        logger: Arc<RollingLogger>,
    ) -> Result<(), String> {
        let mut guard = self
            .local_api
            .lock()
            .map_err(|_| "Falha ao travar servidor API local".to_string())?;
        *guard = None;
        if enabled {
            if port == 0 {
                return Err("porta da API local não pode ser 0".to_string());
            }
            if token.trim().is_empty() {
                return Err("token da API local não pode ser vazio".to_string());
            }
            let srv =
                crate::local_api::LocalApiServer::start(port, token, Arc::clone(self), logger)?;
            *guard = Some(srv);
        }
        Ok(())
    }

    pub fn set_brightness(&self, value: u8) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.config.brightness = value.min(100);
        self.wake_rgb.notify_all();
    }

    pub fn notify_all(&self) {
        self.wake_rgb.notify_all();
        self.wake_lcd.notify_all();
        self.wake_ram.notify_all();
    }

    pub fn tray_snapshot(&self) -> TraySnapshot {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let devices_online = u8::from(g.e8_connected)
            + u8::from(g.colorful_connected)
            + u8::from(g.ram_connected)
            + u8::from(g.lcd_connected);
        let lights_off = matches!(g.effect, EffectKind::Off);
        let profiles: Vec<String> = g
            .config
            .profiles
            .iter()
            .take(16)
            .map(|p| p.name.clone())
            .collect();
        TraySnapshot {
            brightness: g.config.brightness,
            lights_off,
            night_mode: g.config.night_mode.enabled,
            lcd_brightness: g.config.lcd.brightness,
            lcd_mode_label: g.lcd_scene.mode.short_label(),
            devices_online,
            devices_total: 4,
            profiles,
        }
    }

    pub fn load_profile_by_index(&self, idx: usize, logger: &RollingLogger) {
        let name = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.config.profiles.get(idx).map(|p| p.name.clone())
        };
        if let Some(name) = name {
            let _ = self.handle_request(IpcRequest::LoadProfile { name }, logger);
        }
    }

    pub fn set_lcd_dashboard(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.lcd_scene.mode = LcdMode::Dashboard;
        g.lcd_scene_dirty = true;
        drop(g);
        self.wake_lcd.notify_all();
    }

    pub fn set_lcd_brightness_quick(&self, pct: u8, logger: &RollingLogger) {
        let _ = self.handle_request(
            IpcRequest::SetLcdBrightness {
                value: pct.min(100),
            },
            logger,
        );
    }

    pub fn trigger_reconnect(&self, logger: &RollingLogger) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.force_reconnect = true;
        }
        logger.log("INFO", "Reconexão solicitada via bandeja");
        self.notify_all();
    }
}

/// Instantâneo compacto exibido no menu da bandeja do sistema.
#[derive(Debug, Clone)]
pub struct TraySnapshot {
    pub brightness: u8,
    pub lights_off: bool,
    pub night_mode: bool,
    pub lcd_brightness: u8,
    pub lcd_mode_label: String,
    pub devices_online: u8,
    pub devices_total: u8,
    pub profiles: Vec<String>,
}

enum AnyHid {
    Real(DeepRgbE8Driver<RealHidTransport>),
    Mock(DeepRgbE8Driver<MockHidTransport>),
}

impl AnyHid {
    fn query_firmware(&mut self) -> Result<String, String> {
        match self {
            Self::Real(d) => d.query_firmware(),
            Self::Mock(d) => d.query_firmware(),
        }
    }

    fn send_frame(
        &mut self,
        channels: &[Vec<Rgb>],
        mode: rgb_ctrldeck_core::ColorMode,
    ) -> Result<bool, String> {
        match self {
            Self::Real(d) => d.send_frame(channels, mode),
            Self::Mock(d) => d.send_frame(channels, mode),
        }
    }

    fn send_keepalive(&mut self) -> Result<(), String> {
        match self {
            Self::Real(d) => d.send_keepalive(),
            Self::Mock(d) => d.send_keepalive(),
        }
    }

    fn stats(&self) -> (u64, u64) {
        match self {
            Self::Real(d) => (d.packets_sent, d.frames_skipped_dirty),
            Self::Mock(d) => (d.packets_sent, d.frames_skipped_dirty),
        }
    }
}

fn open_e8(mock: bool) -> Result<AnyHid, String> {
    if mock {
        Ok(AnyHid::Mock(DeepRgbE8Driver::new(MockHidTransport::new([
            0, 9, 212, 42,
        ]))))
    } else {
        let (t, _pid) = RealHidTransport::open_first()?;
        Ok(AnyHid::Real(DeepRgbE8Driver::new(t)))
    }
}

enum AnyColorful {
    Real(ColorfulMBoardDriver<RealColorfulTransport>),
    Mock(ColorfulMBoardDriver<MockHidTransport>),
}

impl AnyColorful {
    fn send_frame(&mut self, leds: &[Rgb]) -> Result<bool, String> {
        match self {
            Self::Real(d) => d.send_frame(leds),
            Self::Mock(d) => d.send_frame(leds),
        }
    }

    fn packets_sent(&self) -> u64 {
        match self {
            Self::Real(d) => d.packets_sent,
            Self::Mock(d) => d.packets_sent,
        }
    }
}

fn open_colorful(mock: bool) -> Result<AnyColorful, String> {
    if mock {
        Ok(AnyColorful::Mock(ColorfulMBoardDriver::new(
            MockHidTransport::new([0, 0, 0, 0]),
        )))
    } else {
        let (t, _pid) = RealColorfulTransport::open_first()?;
        Ok(AnyColorful::Real(ColorfulMBoardDriver::new(t)))
    }
}

fn effect_primary_color(effect: &EffectKind, brightness: u8, frame_buf: &[Vec<Rgb>]) -> Rgb {
    if brightness == 0 || matches!(effect, EffectKind::Off) {
        return Rgb::BLACK;
    }
    match effect {
        EffectKind::Off => Rgb::BLACK,
        EffectKind::Solid { color }
        | EffectKind::Breathing { color, .. }
        | EffectKind::Comet { color, .. }
        | EffectKind::Twinkle { color, .. } => color.scale_brightness(brightness),
        EffectKind::FiveRowsStrimer(p) => p.effect_a.scale_brightness(brightness),
        EffectKind::Wave { color_a, .. } | EffectKind::Gradient { color_a, .. } => {
            color_a.scale_brightness(brightness)
        }
        EffectKind::ChannelTest { color, .. } => color.scale_brightness(brightness),
        _ => {
            let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
            for ch in frame_buf {
                for px in ch {
                    r += u64::from(px.r);
                    g += u64::from(px.g);
                    b += u64::from(px.b);
                    n += 1;
                }
            }
            r.checked_div(n).map_or(Rgb::BLACK, |rv| {
                Rgb::new(rv as u8, (g / n) as u8, (b / n) as u8)
            })
        }
    }
}

fn sample_for_colorful_mode(
    mode: ColorfulSyncMode,
    effect: &EffectKind,
    brightness: u8,
    frame_buf: &[Vec<Rgb>],
    count: usize,
    off: bool,
    smooth_avg: &mut [f32; 3],
) -> Vec<Rgb> {
    if off || count == 0 {
        *smooth_avg = [0.0; 3];
        return vec![Rgb::BLACK; count];
    }
    match mode {
        ColorfulSyncMode::EffectAccent => {
            let c = effect_primary_color(effect, brightness, frame_buf);
            let snapped = if c.r <= 10 && c.g <= 10 && c.b <= 10 {
                Rgb::BLACK
            } else {
                c
            };
            vec![snapped; count]
        }
        ColorfulSyncMode::Solid(c) => vec![c; count],
        ColorfulSyncMode::MirrorChannel1 | ColorfulSyncMode::MirrorChannel2 => {
            let ch_idx = if matches!(mode, ColorfulSyncMode::MirrorChannel1) {
                0
            } else {
                1
            };
            let src = frame_buf.get(ch_idx).map(Vec::as_slice).unwrap_or(&[]);
            if src.is_empty() {
                return vec![Rgb::BLACK; count];
            }
            (0..count)
                .map(|i| {
                    let c = src[(i * src.len()) / count];
                    if c.r <= 14 && c.g <= 14 && c.b <= 14 {
                        Rgb::BLACK
                    } else {
                        c
                    }
                })
                .collect()
        }
        ColorfulSyncMode::AverageSmooth => {
            // Amostra prioritariamente o Canal 2 ativo (bomba/topo ao lado da RAM e VRM Colorful)
            // com fallback para o primeiro canal não-vazio. Usa média dos top-35% LEDs mais brilhantes
            // para evitar diluição em fitas parcialmente apagadas, mantendo apagamento total quando
            // o canal inteiro bate em preto.
            let target_ch = frame_buf
                .get(1)
                .filter(|c| !c.is_empty())
                .or_else(|| frame_buf.iter().find(|c| !c.is_empty()));
            if let Some(ch) = target_ch {
                let mut sorted: Vec<(u8, Rgb)> = ch
                    .iter()
                    .copied()
                    .map(|px| (px.r.max(px.g).max(px.b), px))
                    .collect();
                sorted.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
                let k = (sorted.len() * 35 / 100).max(1);
                let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
                for &(_, px) in sorted.iter().take(k) {
                    r += u64::from(px.r);
                    g += u64::from(px.g);
                    b += u64::from(px.b);
                }
                let tr = r as f32 / k as f32;
                let tg = g as f32 / k as f32;
                let tb = b as f32 / k as f32;
                let alpha = |cur: f32, target: f32| if target < cur { 0.70_f32 } else { 0.55_f32 };
                smooth_avg[0] = smooth_avg[0] * (1.0 - alpha(smooth_avg[0], tr))
                    + tr * alpha(smooth_avg[0], tr);
                smooth_avg[1] = smooth_avg[1] * (1.0 - alpha(smooth_avg[1], tg))
                    + tg * alpha(smooth_avg[1], tg);
                smooth_avg[2] = smooth_avg[2] * (1.0 - alpha(smooth_avg[2], tb))
                    + tb * alpha(smooth_avg[2], tb);
            }
            let r_u8 = smooth_avg[0].round().clamp(0.0, 255.0) as u8;
            let g_u8 = smooth_avg[1].round().clamp(0.0, 255.0) as u8;
            let b_u8 = smooth_avg[2].round().clamp(0.0, 255.0) as u8;
            let c = if r_u8 <= 8 && g_u8 <= 8 && b_u8 <= 8 {
                Rgb::BLACK
            } else {
                Rgb::new(r_u8, g_u8, b_u8)
            };
            vec![c; count]
        }
    }
}

/// Thread de iluminação: E8 F 30–60 Hz, Colorful 25 Hz suave, Áudio WASAPI e Tela GDI sob demanda.
pub fn run_rgb_worker(
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut driver: Option<AnyHid> = None;
    let mut colorful: Option<AnyColorful> = None;
    let mut colorful_next_try = Instant::now();
    let mut colorful_last_send = Instant::now() - Duration::from_secs(1);
    let mut colorful_smooth_avg = [0.0_f32; 3];
    let mut ram_smooth_avg = [0.0_f32; 3];
    let mut ram_was_enabled = false;
    let mut rgb_hz_count = 0u32;
    let mut rgb_hz_window = Instant::now();
    let mut last_canvas_bg_at = Instant::now() - Duration::from_secs(1);
    let mut audio_worker: Option<AudioLoopbackWorker> = None;
    let mut screen_capturer: Option<ScreenCapturer> = None;
    let mut frame_buf: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
    let mut strimer_state = FiveRowsStrimerState::new();
    let start = Instant::now();
    let mut last_tick = Instant::now();
    let mut backoff_secs = 1u64;

    while !stop_flag.load(Ordering::Relaxed) {
        let now = Instant::now();
        let dt_secs = (now - last_tick).as_secs_f32();
        last_tick = now;

        let (config, layout, effect, telemetry_vals, locked, reconnect) = {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            let r = g.force_reconnect;
            g.force_reconnect = false;
            (
                g.config.clone(),
                g.layout.clone(),
                g.effect.clone(),
                g.last_telemetry,
                g.locked_or_suspended,
                r,
            )
        };

        if reconnect {
            driver = None;
        }

        if driver.is_none() {
            match open_e8(state.mock_mode) {
                Ok(mut d) => {
                    let fw = d.query_firmware().ok();
                    logger.log(
                        "INFO",
                        &format!(
                            "DeepRGB E8 F conectada (mock={}, fw={fw:?})",
                            state.mock_mode
                        ),
                    );
                    let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.e8_connected = true;
                    g.e8_firmware = fw;
                    driver = Some(d);
                    backoff_secs = 1;
                }
                Err(e) => {
                    {
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.e8_connected = false;
                    }
                    logger.log("WARN", &format!("E8 F indisponível: {e}"));
                    let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = state
                        .wake_rgb
                        .wait_timeout(guard, Duration::from_secs(backoff_secs));
                    backoff_secs = (backoff_secs * 2).min(10);
                    continue;
                }
            }
        }

        let effective = if locked && config.turn_off_on_lock {
            EffectKind::Off
        } else {
            effect.clone()
        };

        match effective {
            EffectKind::FiveRowsStrimer(ref params) => {
                audio_worker = None;
                screen_capturer = None;
                strimer_state.step(dt_secs, params);
                sample_layout(
                    &layout,
                    config.brightness,
                    |x, y| strimer_state.eval_pixel(x, y, params),
                    &mut frame_buf,
                );
                apply_channel_adjustments(&config.channels, &mut frame_buf);
            }
            EffectKind::AudioVisualizer {
                color_low,
                color_high,
                sensitivity,
            } => {
                screen_capturer = None;
                if audio_worker.is_none() {
                    audio_worker = Some(AudioLoopbackWorker::start());
                }
                let bands = audio_worker
                    .as_ref()
                    .map(AudioLoopbackWorker::latest_bands)
                    .unwrap_or([0.0; 16]);
                render_audio_frame(
                    &bands,
                    color_low,
                    color_high,
                    sensitivity,
                    &config.channels,
                    config.brightness,
                    &mut frame_buf,
                );
            }
            EffectKind::ScreenAmbient {
                monitor_index,
                smoothing,
                saturation,
            } => {
                audio_worker = None;
                if screen_capturer.is_none() {
                    screen_capturer = ScreenCapturer::new();
                }
                if let Some(cap) = screen_capturer.as_mut() {
                    let grid = cap.capture_grid(monitor_index, smoothing);
                    render_ambient_frame(
                        &grid,
                        GRID_W,
                        GRID_H,
                        &layout,
                        &config.channels,
                        config.brightness,
                        saturation,
                        &mut frame_buf,
                    );
                }
            }
            _ => {
                audio_worker = None;
                screen_capturer = None;
                let load_pct = match &effective {
                    EffectKind::ColorByLoad { metric, .. } => match metric {
                        LoadMetric::CpuLoad => telemetry_vals.0,
                        LoadMetric::GpuLoad => telemetry_vals.1,
                        LoadMetric::GpuTemp => telemetry_vals.2,
                    },
                    _ => 0.0,
                };
                render_frame_with_telemetry(
                    &effective,
                    start.elapsed().as_secs_f32(),
                    &config.channels,
                    config.brightness,
                    load_pct,
                    &mut frame_buf,
                );
            }
        }

        if let Some(d) = driver.as_mut() {
            let sent_res = d.send_frame(&frame_buf, config.color_mode);
            let res = match sent_res {
                // Em modo estático, envia keepalive 0x65 a cada <= 500 ms para não voltar ao efeito salvo na memória.
                Ok(false) if !effective.is_animated() => d.send_keepalive().map(|()| false),
                other => other,
            };
            match res {
                Ok(_) => {
                    let (sent, skipped) = d.stats();
                    let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.e8_packets_sent = sent;
                    g.e8_frames_skipped_dirty = skipped;
                    g.last_frame = frame_buf.clone();
                }
                Err(e) => {
                    logger.log(
                        "WARN",
                        &format!("Falha ao enviar quadro/keepalive E8 F: {e}"),
                    );
                    driver = None;
                    let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.e8_connected = false;
                }
            }
        }

        // Placa-mãe Colorful ARGB (`2F4C:1000`/`1018`, interface 2, usage page `0xFF01`)
        if reconnect {
            colorful = None;
        }
        if config.colorful_enabled {
            if colorful.is_none() && Instant::now() >= colorful_next_try {
                match open_colorful(state.mock_mode) {
                    Ok(c) => {
                        logger.log(
                            "INFO",
                            &format!("Colorful ARGB conectada (mock={})", state.mock_mode),
                        );
                        colorful = Some(c);
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.colorful_connected = true;
                    }
                    Err(e) => {
                        logger.log("WARN", &format!("Colorful ARGB indisponível: {e}"));
                        colorful_next_try = Instant::now() + Duration::from_secs(10);
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.colorful_connected = false;
                    }
                }
            }
            if let Some(c) = colorful.as_mut()
                && colorful_last_send.elapsed() >= Duration::from_millis(16)
            {
                let target_count = usize::from(config.colorful_led_count.clamp(1, 200));
                let colorful_buf = sample_for_colorful_mode(
                    config.colorful_sync_mode,
                    &effective,
                    config.brightness,
                    &frame_buf,
                    target_count,
                    matches!(effective, EffectKind::Off),
                    &mut colorful_smooth_avg,
                );
                colorful_last_send = Instant::now();
                match c.send_frame(&colorful_buf) {
                    Ok(_) => {
                        let sent = c.packets_sent();
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.colorful_packets_sent = sent;
                    }
                    Err(e) => {
                        logger.log("WARN", &format!("Falha ao enviar quadro Colorful: {e}"));
                        colorful = None;
                        colorful_next_try = Instant::now() + Duration::from_secs(10);
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.colorful_connected = false;
                    }
                }
            }
        } else if colorful.is_some() {
            colorful = None;
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.colorful_connected = false;
        }

        // ── Publicação não-bloqueante para a thread dedicada da RAM (nunca trava E8 F / Colorful!) ──
        let is_off = matches!(effective, EffectKind::Off);
        if !state.mock_mode && config.ram_enabled {
            ram_was_enabled = true;
            let ram_buf = sample_for_colorful_mode(
                config.ram_sync_mode,
                &effective,
                config.brightness,
                &frame_buf,
                8,
                is_off,
                &mut ram_smooth_avg,
            );
            let colors: Vec<[u8; 3]> = ram_buf.iter().map(|c| [c.r, c.g, c.b]).collect();
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.pending_ram_colors = Some(colors);
            if is_off {
                g.ram_force_immediate = true;
            }
            drop(g);
            state.wake_ram.notify_one();
        } else {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !state.mock_mode && ram_was_enabled {
                g.pending_ram_colors = Some(vec![[0u8; 3]; 8]);
                g.ram_force_immediate = true;
                ram_smooth_avg = [0.0; 3];
                ram_was_enabled = false;
                drop(g);
                state.wake_ram.notify_one();
            } else if g.ram_connected {
                g.ram_connected = false;
            }
        }

        // ── Textura 80×50 RGB24 do efeito ao vivo para o fundo estilo SignalRGB (só com UI aberta!) ──
        let want_bg = {
            let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.last_preview_req.elapsed() < Duration::from_secs(2)
        };
        if want_bg && last_canvas_bg_at.elapsed() >= Duration::from_millis(66) {
            last_canvas_bg_at = Instant::now();
            const BG_W: usize = 80;
            const BG_H: usize = 50;
            let mut bg = Vec::with_capacity(BG_W * BG_H * 3);
            let t_now = start.elapsed().as_secs_f32();
            let load_pct = match &effective {
                EffectKind::ColorByLoad { metric, .. } => match metric {
                    LoadMetric::CpuLoad => telemetry_vals.0,
                    LoadMetric::GpuLoad => telemetry_vals.1,
                    LoadMetric::GpuTemp => telemetry_vals.2,
                },
                _ => 0.0,
            };
            let audio_bands = audio_worker.as_ref().map(AudioLoopbackWorker::latest_bands);
            for py in 0..BG_H {
                let cy = (py as f32 + 0.5) * (rgb_ctrldeck_core::CANVAS_HEIGHT / BG_H as f32);
                for px in 0..BG_W {
                    let cx = (px as f32 + 0.5) * (rgb_ctrldeck_core::CANVAS_WIDTH / BG_W as f32);
                    let rgb = match &effective {
                        EffectKind::FiveRowsStrimer(params) => strimer_state
                            .eval_pixel(cx, cy, params)
                            .scale_brightness(config.brightness),
                        EffectKind::AudioVisualizer {
                            color_low,
                            color_high,
                            sensitivity,
                        } => {
                            let bands = audio_bands.unwrap_or([0.0; 16]);
                            let b_idx = ((px * 16) / BG_W).min(15);
                            let level = (bands[b_idx] * sensitivity).clamp(0.0, 1.0);
                            let ny = 1.0 - (py as f32 / BG_H as f32);
                            if ny <= level {
                                color_low
                                    .lerp(*color_high, ny)
                                    .scale_brightness(config.brightness)
                            } else {
                                Rgb::BLACK
                            }
                        }
                        other => rgb_ctrldeck_core::sample_effect_canvas(
                            other,
                            t_now,
                            cx,
                            cy,
                            rgb_ctrldeck_core::CANVAS_WIDTH,
                            rgb_ctrldeck_core::CANVAS_HEIGHT,
                            load_pct,
                        )
                        .scale_brightness(config.brightness),
                    };
                    bg.push(rgb.r);
                    bg.push(rgb.g);
                    bg.push(rgb.b);
                }
            }
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.last_canvas_bg_rgb = bg;
        }

        rgb_hz_count += 1;
        if rgb_hz_window.elapsed() >= Duration::from_secs(1) {
            let secs = rgb_hz_window.elapsed().as_secs_f32().max(0.001);
            let hz = (rgb_hz_count as f32 / secs).round().clamp(0.0, 999.0) as u16;
            rgb_hz_count = 0;
            rgb_hz_window = Instant::now();
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.effective_rgb_hz = hz;
        }

        let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }
        if effective.is_animated() {
            let fps = config.fps_animated.clamp(1, 120);
            let target_interval = Duration::from_micros(1_000_000 / u64::from(fps));
            let remaining = target_interval.saturating_sub(now.elapsed());
            if remaining.is_zero() {
                drop(guard);
                std::thread::yield_now();
            } else {
                let _ = state.wake_rgb.wait_timeout(guard, remaining);
            }
        } else {
            // Estático: dorme no Condvar até mudar estado ou até o keepalive 0x65 (450 ms).
            let _ = state
                .wake_rgb
                .wait_timeout(guard, Duration::from_millis(E8_KEEPALIVE_MS));
        }
    }
}

enum AnyLcd {
    Real(JungleLeopardLcdDriver<RealSerialTransport>),
    Mock(JungleLeopardLcdDriver<MockSerialTransport>),
}

impl AnyLcd {
    fn initialize_session(
        &mut self,
        brightness: u8,
    ) -> Result<(Option<String>, Option<String>), String> {
        match self {
            Self::Real(d) => d.initialize_session(brightness),
            Self::Mock(d) => d.initialize_session(brightness),
        }
    }

    fn change_brightness_live(&mut self, v: u8) -> Result<(), String> {
        match self {
            Self::Real(d) => d.change_brightness_live(v),
            Self::Mock(d) => d.change_brightness_live(v),
        }
    }

    fn send_rgb_frame_with_quality(
        &mut self,
        rgb: &[u8],
        w: u16,
        h: u16,
        initial_quality: u8,
        max_kb: usize,
    ) -> Result<bool, String> {
        match self {
            Self::Real(d) => d.send_rgb_frame_with_quality(rgb, w, h, initial_quality, max_kb),
            Self::Mock(d) => d.send_rgb_frame_with_quality(rgb, w, h, initial_quality, max_kb),
        }
    }

    fn send_keepalive(&mut self) -> Result<(), String> {
        match self {
            Self::Real(d) => d.send_keepalive(),
            Self::Mock(d) => d.send_keepalive(),
        }
    }

    fn stats(&self) -> (u64, u64) {
        match self {
            Self::Real(d) => (d.frames_sent, d.keepalives_sent),
            Self::Mock(d) => (d.frames_sent, d.keepalives_sent),
        }
    }
}

fn open_lcd(mock: bool) -> Result<AnyLcd, String> {
    if mock {
        Ok(AnyLcd::Mock(JungleLeopardLcdDriver::new(
            MockSerialTransport::with_mock_device_info(),
        )))
    } else {
        let (t, _port, _pid) = RealSerialTransport::open_first()?;
        Ok(AnyLcd::Real(JungleLeopardLcdDriver::new(t)))
    }
}

/// Thread do LCD: renderiza painel ao vivo (1 Hz), GIF, MJPEG, playlist, keepalive `0x11` e dirty-only.
pub fn run_lcd_worker(
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut driver: Option<AnyLcd> = None;
    let mut last_keepalive = Instant::now();
    let mut backoff_secs = 1u64;
    let mut was_locked = false;
    let mut last_lcd_rgb: Option<Vec<u8>> = None;

    let mut telemetry = TelemetryCollector::new();
    let mut cached_snap = telemetry.sample();
    let mut last_telemetry_poll = Instant::now();
    let mut weather_cache = WeatherCache::new();
    let mut media_mon = MediaMonitor::new();
    let mut last_dashboard_tick = Instant::now() - Duration::from_secs(5);
    let mut last_preview_encode = Instant::now() - Duration::from_secs(1);
    let anim_start = Instant::now();
    let mut lcd_hz_count = 0u32;
    let mut lcd_hz_window = Instant::now();

    let mut cached_gif_path = String::new();
    let mut cached_gif_frames: Vec<AnimatedFrame> = Vec::new();
    let mut gif_idx = 0usize;
    let mut last_gif_tick = Instant::now();
    let mut gif_tile_tick = 0u64;
    let mut gif_tile_cache: std::collections::HashMap<String, Vec<AnimatedFrame>> =
        std::collections::HashMap::new();

    let mut cached_mjpeg_path = String::new();
    let mut cached_mjpeg_frames: Vec<Vec<u8>> = Vec::new();
    let mut mjpeg_idx = 0usize;
    let mut last_mjpeg_tick = Instant::now();

    let mut playlist_idx = 0usize;
    let mut last_playlist_switch = Instant::now();
    let mut last_active_mode_tag: Option<String> = None;
    let mut last_api_state: Option<(bool, u16)> = {
        let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        Some((g.config.local_api_enabled, g.config.local_api_port))
    };

    while !stop_flag.load(Ordering::Relaxed) {
        let lcd_frame_start = Instant::now();
        let (lcd_cfg, scene, scene_dirty, locked, reconnect) = {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            let r = g.force_reconnect;
            if r {
                g.force_reconnect = false;
            }
            let dirty = g.lcd_scene_dirty;
            g.lcd_scene_dirty = false;
            let api_key = (g.config.local_api_enabled, g.config.local_api_port);
            if last_api_state != Some(api_key) {
                let tok = g.config.local_api_token.clone();
                last_api_state = Some(api_key);
                drop(g);
                if let Err(e) = state.sync_local_api(api_key.0, api_key.1, tok, Arc::clone(&logger))
                {
                    logger.log("WARN", &format!("Falha ao sincronizar API local: {e}"));
                }
                let g2 = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                (
                    g2.config.lcd.clone(),
                    g2.lcd_scene.clone(),
                    dirty,
                    g2.locked_or_suspended,
                    r,
                )
            } else {
                (
                    g.config.lcd.clone(),
                    g.lcd_scene.clone(),
                    dirty,
                    g.locked_or_suspended,
                    r,
                )
            }
        };

        if reconnect {
            driver = None;
        }

        if driver.is_none() {
            match open_lcd(state.mock_mode) {
                Ok(mut d) => {
                    let init_bright = if locked { 0 } else { lcd_cfg.brightness };
                    match d.initialize_session(init_bright) {
                        Ok((info, info_err)) => {
                            if let Some(err) = info_err {
                                logger.log(
                                    "WARN",
                                    &format!(
                                        "getDeviceInfo falhou (seguindo para modo live): {err}"
                                    ),
                                );
                            }
                            logger.log(
                                "INFO",
                                &format!(
                                    "Jungle Leopard LCD conectada e em modo live (mock={}, info={info:?})",
                                    state.mock_mode
                                ),
                            );
                            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                            g.lcd_connected = true;
                            g.lcd_info = info;
                            driver = Some(d);
                            backoff_secs = 1;
                            last_keepalive = Instant::now();
                            // Reenvia o último quadro após reconexão se não houver novo pendente.
                            if g.pending_lcd_rgb.is_none()
                                && let Some(prev) = last_lcd_rgb.clone()
                            {
                                g.pending_lcd_rgb = Some(prev);
                            }
                        }
                        Err(e) => {
                            logger.log("WARN", &format!("Falha no handshake LCD: {e}"));
                            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                            g.lcd_connected = false;
                            let _ = state
                                .wake_lcd
                                .wait_timeout(g, Duration::from_secs(backoff_secs));
                            backoff_secs = (backoff_secs * 2).min(10);
                            continue;
                        }
                    }
                }
                Err(e) => {
                    {
                        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.lcd_connected = false;
                    }
                    logger.log("WARN", &format!("LCD indisponível: {e}"));
                    let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = state
                        .wake_lcd
                        .wait_timeout(guard, Duration::from_secs(backoff_secs));
                    backoff_secs = (backoff_secs * 2).min(10);
                    continue;
                }
            }
        }

        // Consome pendentes apenas com o driver conectado para não perder comandos em reconexão.
        let (pending_rgb, pending_bright) = {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            (g.pending_lcd_rgb.take(), g.pending_lcd_brightness.take())
        };

        let active_mode = match &scene.mode {
            LcdMode::Playlist { entries } if !entries.is_empty() => {
                if scene_dirty {
                    playlist_idx = 0;
                    last_playlist_switch = Instant::now();
                } else {
                    let idx = playlist_idx % entries.len();
                    let dur = Duration::from_secs(u64::from(entries[idx].duration_secs.max(1)));
                    if last_playlist_switch.elapsed() >= dur {
                        playlist_idx = (playlist_idx + 1) % entries.len();
                        last_playlist_switch = Instant::now();
                    }
                }
                let entry = &entries[playlist_idx % entries.len()];
                LcdMode::from_tag(&entry.mode_tag).unwrap_or(LcdMode::Dashboard)
            }
            other => other.clone(),
        };

        let active_tag = active_mode.to_tag();
        let mode_changed = last_active_mode_tag.as_deref() != Some(active_tag.as_str());
        last_active_mode_tag = Some(active_tag);
        let render_needed = scene_dirty || mode_changed;

        let mut next_wait_ms = lcd_cfg.keepalive_ms.clamp(200, 1500);
        let mut produced_rgb: Option<Vec<u8>> = pending_rgb;

        if produced_rgb.is_none() && !locked {
            match &active_mode {
                LcdMode::Dashboard => {
                    let hz = u64::from(scene.refresh_hz.clamp(1, 60));
                    let interval_ms = 1000 / hz;
                    if scene_dirty
                        || last_dashboard_tick.elapsed() >= Duration::from_millis(interval_ms)
                    {
                        if last_telemetry_poll.elapsed() >= Duration::from_millis(500)
                            || scene_dirty
                        {
                            cached_snap = telemetry.sample();
                            last_telemetry_poll = Instant::now();
                            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                            g.last_telemetry = (
                                cached_snap.cpu_usage_pct,
                                cached_snap.gpu_usage_pct,
                                cached_snap.gpu_temp_c.unwrap_or(0.0),
                            );
                            g.last_cpu_temp_c = cached_snap.cpu_temp_c;
                        }
                        let snap = &cached_snap;
                        let weather = if scene.layers.iter().any(|l| {
                            l.enabled && matches!(l.kind, rgb_ctrldeck_core::LcdLayerKind::Weather)
                        }) {
                            weather_cache.get_or_fetch(scene.weather_lat, scene.weather_lon)
                        } else {
                            None
                        };
                        let media = if scene.layers.iter().any(|l| {
                            l.enabled
                                && matches!(
                                    l.kind,
                                    rgb_ctrldeck_core::LcdLayerKind::MediaNowPlaying
                                )
                        }) {
                            media_mon.current_track(scene.media_show_cover)
                        } else {
                            None
                        };
                        let (h24, min, sec) = local_hms();
                        let has_gif_tile = scene.layers.iter().any(|l| {
                            l.enabled
                                && matches!(l.kind, rgb_ctrldeck_core::LcdLayerKind::GifTile { .. })
                        });
                        if has_gif_tile {
                            gif_tile_tick = gif_tile_tick.wrapping_add(1);
                            for l in &scene.layers {
                                if l.enabled
                                    && let rgb_ctrldeck_core::LcdLayerKind::GifTile { path } =
                                        &l.kind
                                    && !path.trim().is_empty()
                                    && !gif_tile_cache.contains_key(path)
                                {
                                    let p = std::path::Path::new(path);
                                    let frames = if p
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
                                    {
                                        load_gif_frames(p, 320, 200).unwrap_or_default()
                                    } else {
                                        load_image_rgb(path, 320, 200)
                                            .map(|rgb| {
                                                vec![rgb_ctrldeck_devices::lcd_compositor::AnimatedFrame {
                                                    width: 320,
                                                    height: 200,
                                                    rgb24: rgb,
                                                    delay: Duration::from_secs(1),
                                                }]
                                            })
                                            .unwrap_or_default()
                                    };
                                    gif_tile_cache.insert(path.clone(), frames);
                                }
                            }
                        }
                        let input = DashboardInput {
                            scene: &scene,
                            telemetry: snap,
                            weather: weather.as_ref(),
                            media: media.as_ref(),
                            hour_24: h24,
                            minute: min,
                            second: sec,
                            gif_tick: gif_tile_tick,
                            gif_tiles: if has_gif_tile {
                                Some(&gif_tile_cache)
                            } else {
                                None
                            },
                            anim_phase: anim_start.elapsed().as_secs_f32(),
                        };
                        let raw = render_dashboard_rgb(lcd_cfg.width, lcd_cfg.height, &input);
                        produced_rgb = Some(rotate_rgb24(
                            &raw,
                            lcd_cfg.width,
                            lcd_cfg.height,
                            scene.rotation,
                        ));
                        last_dashboard_tick = Instant::now();
                    }
                    let has_gif_tile = scene.layers.iter().any(|l| {
                        l.enabled
                            && matches!(l.kind, rgb_ctrldeck_core::LcdLayerKind::GifTile { .. })
                    });
                    next_wait_ms = if has_gif_tile {
                        interval_ms.min(180)
                    } else {
                        interval_ms
                    };
                }
                LcdMode::AnimatedGif { path } => {
                    if path != &cached_gif_path {
                        match load_gif_frames(
                            std::path::Path::new(path),
                            lcd_cfg.width,
                            lcd_cfg.height,
                        ) {
                            Ok(frames) => {
                                cached_gif_frames = frames;
                                cached_gif_path = path.clone();
                                gif_idx = 0;
                                last_gif_tick = Instant::now() - Duration::from_secs(1);
                            }
                            Err(e) => {
                                logger.log("WARN", &format!("Falha ao carregar GIF: {e}"));
                                cached_gif_frames.clear();
                                cached_gif_path = path.clone();
                            }
                        }
                    }
                    if !cached_gif_frames.is_empty() {
                        let f = &cached_gif_frames[gif_idx % cached_gif_frames.len()];
                        if scene_dirty || last_gif_tick.elapsed() >= f.delay {
                            produced_rgb = Some(rotate_rgb24(
                                &f.rgb24,
                                lcd_cfg.width,
                                lcd_cfg.height,
                                scene.rotation,
                            ));
                            gif_idx = (gif_idx + 1) % cached_gif_frames.len();
                            last_gif_tick = Instant::now();
                        }
                        next_wait_ms = f.delay.as_millis().clamp(33, 500) as u64;
                    }
                }
                LcdMode::MjpegVideo { path } => {
                    if path != &cached_mjpeg_path {
                        match load_mjpeg_frames(std::path::Path::new(path)) {
                            Ok(frames) => {
                                cached_mjpeg_frames = frames;
                                cached_mjpeg_path = path.clone();
                                mjpeg_idx = 0;
                                last_mjpeg_tick = Instant::now() - Duration::from_secs(1);
                            }
                            Err(e) => {
                                logger.log("WARN", &format!("Falha ao carregar MJPEG: {e}"));
                                cached_mjpeg_frames.clear();
                                cached_mjpeg_path = path.clone();
                            }
                        }
                    }
                    if !cached_mjpeg_frames.is_empty() {
                        let target_ms = (1000 / u64::from(scene.refresh_hz.clamp(15, 60))).max(16);
                        let interval = Duration::from_millis(target_ms);
                        if scene_dirty || last_mjpeg_tick.elapsed() >= interval {
                            let jpeg = &cached_mjpeg_frames[mjpeg_idx % cached_mjpeg_frames.len()];
                            if let Ok(img) = image::load_from_memory(jpeg) {
                                let resized = img.resize_exact(
                                    u32::from(lcd_cfg.width),
                                    u32::from(lcd_cfg.height),
                                    image::imageops::FilterType::Triangle,
                                );
                                let raw = resized.to_rgb8().into_raw();
                                produced_rgb = Some(rotate_rgb24(
                                    &raw,
                                    lcd_cfg.width,
                                    lcd_cfg.height,
                                    scene.rotation,
                                ));
                            }
                            mjpeg_idx = (mjpeg_idx + 1) % cached_mjpeg_frames.len();
                            last_mjpeg_tick = Instant::now();
                        }
                        next_wait_ms = target_ms;
                    }
                }
                LcdMode::TestPattern if render_needed => {
                    let raw = generate_test_pattern_rgb(lcd_cfg.width, lcd_cfg.height);
                    produced_rgb = Some(rotate_rgb24(
                        &raw,
                        lcd_cfg.width,
                        lcd_cfg.height,
                        scene.rotation,
                    ));
                }
                LcdMode::StaticImage { path } if render_needed => {
                    if let Ok(raw) = load_image_rgb(path, lcd_cfg.width, lcd_cfg.height) {
                        produced_rgb = Some(rotate_rgb24(
                            &raw,
                            lcd_cfg.width,
                            lcd_cfg.height,
                            scene.rotation,
                        ));
                    }
                }
                _ => {}
            }
        }

        if let Some(d) = driver.as_mut() {
            let mut failed = false;
            let mut force_resend_rgb = false;
            if locked != was_locked {
                let target = if locked { 0 } else { lcd_cfg.brightness };
                if let Err(e) = d.change_brightness_live(target) {
                    logger.log("WARN", &format!("Falha ao ajustar brilho LCD no lock: {e}"));
                    failed = true;
                } else {
                    was_locked = locked;
                    force_resend_rgb = true;
                }
            }
            if !failed
                && let Some(b) = pending_bright
                && !locked
            {
                if let Err(e) = d.change_brightness_live(b) {
                    logger.log("WARN", &format!("Falha ao ajustar brilho LCD: {e}"));
                    failed = true;
                } else {
                    force_resend_rgb = true;
                }
            }
            let frame_to_send = produced_rgb.or_else(|| {
                if force_resend_rgb {
                    last_lcd_rgb.clone()
                } else {
                    None
                }
            });
            if !failed && let Some(rgb) = frame_to_send {
                // Só gera cache JPEG sRGB para o espelho quando a UI estiver pedindo (máx 10 Hz).
                let need_preview = {
                    let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.last_lcd_preview_req.elapsed() < Duration::from_secs(2)
                        && last_preview_encode.elapsed() >= Duration::from_millis(100)
                };
                if need_preview
                    && let Ok((jpeg, _q)) =
                        rgb_ctrldeck_devices::jungle_leopard_lcd::encode_rgb_to_jpeg(
                            &rgb,
                            lcd_cfg.width,
                            lcd_cfg.height,
                            82,
                            lcd_cfg.max_jpeg_kb,
                        )
                {
                    last_preview_encode = Instant::now();
                    let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.last_lcd_jpeg = jpeg;
                }
                // Aplica calibração ST7701S somente no quadro enviado à tela física.
                let mut physical_rgb = rgb.clone();
                rgb_ctrldeck_devices::lcd_compositor::apply_color_calibration_rgb(
                    &mut physical_rgb,
                    &scene.color_cal,
                );
                let init_q = if scene.refresh_hz >= 20
                    || matches!(
                        active_mode,
                        LcdMode::AnimatedGif { .. } | LcdMode::MjpegVideo { .. }
                    ) {
                    78
                } else {
                    88
                };
                match d.send_rgb_frame_with_quality(
                    &physical_rgb,
                    lcd_cfg.width,
                    lcd_cfg.height,
                    init_q,
                    lcd_cfg.max_jpeg_kb,
                ) {
                    Ok(sent) => {
                        if sent {
                            lcd_hz_count += 1;
                        }
                        last_lcd_rgb = Some(rgb);
                    }
                    Err(e) => {
                        logger.log("WARN", &format!("Falha ao enviar frame LCD: {e}"));
                        failed = true;
                    }
                }
            }
            if lcd_hz_window.elapsed() >= Duration::from_secs(1) {
                let secs = lcd_hz_window.elapsed().as_secs_f32().max(0.001);
                let hz = (lcd_hz_count as f32 / secs).round().clamp(0.0, 999.0) as u16;
                lcd_hz_count = 0;
                lcd_hz_window = Instant::now();
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.effective_lcd_hz = hz;
            }
            if !failed && last_keepalive.elapsed() >= Duration::from_millis(lcd_cfg.keepalive_ms) {
                if let Err(e) = d.send_keepalive() {
                    logger.log("WARN", &format!("Falha no keepalive LCD: {e}"));
                    failed = true;
                } else {
                    last_keepalive = Instant::now();
                }
            }

            if failed {
                driver = None;
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.lcd_connected = false;
            } else {
                let (frames, kas) = d.stats();
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.lcd_frames_sent = frames;
                g.lcd_keepalives_sent = kas;
            }
        }

        let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }
        let target_wait = Duration::from_millis(next_wait_ms);
        let remaining = target_wait.saturating_sub(lcd_frame_start.elapsed());
        if remaining.is_zero() {
            drop(guard);
            std::thread::yield_now();
        } else {
            let _ = state.wake_lcd.wait_timeout(guard, remaining);
        }
    }
}

/// Thread dedicada da RAM Asgard DDR5 (ENE SMBus via `rgb-ctrldeck-ram-helper.exe`).
/// Com `SleepMode_AlwaysSleep` + blocos de 15 bytes (2 blocos/pente), entrega ~15 Hz fluidos
/// (65 ms, delta >= 2) sem busy-spin no kernel AMD PIIX4.
pub fn run_ram_worker(
    state: Arc<EngineState>,
    _logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
) {
    const MIN_SEND_INTERVAL: Duration = Duration::from_millis(65);
    const COLOR_DELTA_THRESHOLD: u8 = 2;

    let mut last_sent: Vec<[u8; 3]> = Vec::new();
    let mut last_send_at = Instant::now() - Duration::from_secs(1);
    let mut next_try_at = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        let (pending, force) = {
            let guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let mut guard = if guard.pending_ram_colors.is_none() {
                let (g, _) = state
                    .wake_ram
                    .wait_timeout(guard, Duration::from_millis(250))
                    .unwrap_or_else(|e| e.into_inner());
                g
            } else {
                guard
            };
            let colors = guard.pending_ram_colors.take();
            let imm = guard.ram_force_immediate;
            guard.ram_force_immediate = false;
            (colors, imm)
        };

        let Some(colors) = pending else {
            continue;
        };
        if state.mock_mode {
            continue;
        }
        let is_all_black = colors.iter().all(|c| c[0] == 0 && c[1] == 0 && c[2] == 0);
        let was_all_black = last_sent.is_empty()
            || last_sent
                .iter()
                .all(|c| c[0] == 0 && c[1] == 0 && c[2] == 0);
        let immediate = force || is_all_black || (was_all_black && !is_all_black);

        if colors == last_sent {
            continue;
        }
        if !immediate && last_send_at.elapsed() < MIN_SEND_INTERVAL {
            // Devolve o frame mais recente para não perder o estado se não chegar outro.
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.pending_ram_colors.is_none() {
                g.pending_ram_colors = Some(colors);
            }
            drop(g);
            let wait = MIN_SEND_INTERVAL.saturating_sub(last_send_at.elapsed());
            std::thread::sleep(wait.min(Duration::from_millis(40)));
            continue;
        }
        if !immediate && last_sent.len() == colors.len() {
            let max_diff = colors
                .iter()
                .zip(last_sent.iter())
                .map(|(a, b)| {
                    a[0].abs_diff(b[0])
                        .max(a[1].abs_diff(b[1]))
                        .max(a[2].abs_diff(b[2]))
                })
                .max()
                .unwrap_or(0);
            if max_diff < COLOR_DELTA_THRESHOLD {
                continue;
            }
        }
        if Instant::now() < next_try_at {
            continue;
        }

        match send_ram_pipe_frame(&colors) {
            Some((sticks, sent)) => {
                last_sent = colors;
                last_send_at = Instant::now();
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.ram_connected = sticks > 0;
                g.ram_sticks = sticks;
                g.ram_packets_sent = sent;
            }
            None => {
                next_try_at = Instant::now() + Duration::from_secs(5);
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.ram_connected = false;
            }
        }
    }
}

/// Compara `auto_exe` do perfil com o executável da janela em foco (case-insensitive, com ou sem `.exe`).
pub fn matches_auto_exe(configured: &str, active_exe: &str) -> bool {
    let norm = |s: &str| {
        let t = s.trim().to_ascii_lowercase();
        t.strip_suffix(".exe").unwrap_or(&t).to_string()
    };
    let c = norm(configured);
    let a = norm(active_exe);
    !c.is_empty() && c == a
}

fn foreground_process_exe_name() -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    use windows::core::PWSTR;

    // SAFETY: chamadas padrão Win32 somente leitura; fecha handle imediatamente após consulta.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(proc_h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        std::path::Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

/// Monitora a janela em foco a cada 2 s para trocar de perfil automaticamente quando `auto_exe` estiver configurado.
/// Quando nenhum perfil tem `auto_exe`, não chama nenhuma API Win32 (custo 0,000% CPU).
pub fn run_profile_auto_watcher(
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut active_auto_profile: Option<String> = None;
    let mut saved_effect_and_bright: Option<(EffectKind, u8)> = None;

    while !stop_flag.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_secs(2));
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }
        let candidates: Vec<(String, String)> = {
            let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.config
                .profiles
                .iter()
                .filter_map(|p| {
                    p.auto_exe
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .map(|exe| (p.name.clone(), exe.to_string()))
                })
                .collect()
        };
        if candidates.is_empty() {
            continue;
        }
        let Some(exe) = foreground_process_exe_name() else {
            continue;
        };
        let matched = candidates
            .iter()
            .find(|(_, cfg_exe)| matches_auto_exe(cfg_exe, &exe))
            .map(|(name, _)| name.clone());

        match (matched, active_auto_profile.as_deref()) {
            (Some(name), cur) if cur != Some(name.as_str()) => {
                if saved_effect_and_bright.is_none() {
                    let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    saved_effect_and_bright = Some((g.effect.clone(), g.config.brightness));
                }
                let _ =
                    state.handle_request(IpcRequest::LoadProfile { name: name.clone() }, &logger);
                logger.log(
                    "INFO",
                    &format!("Perfil automático carregado: {name} ({exe})"),
                );
                active_auto_profile = Some(name);
            }
            (None, Some(prev_name)) => {
                if let Some((eff, br)) = saved_effect_and_bright.take() {
                    state.set_effect(eff);
                    let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.config.brightness = br;
                    drop(g);
                    state.notify_all();
                }
                logger.log(
                    "INFO",
                    &format!("Perfil automático restaurado ao sair de {prev_name}"),
                );
                active_auto_profile = None;
            }
            _ => {}
        }
    }
}

/// Envia um quadro RGB volátil ao pipe `\\.\pipe\rgb-ctrldeck-ram` do `rgb-ctrldeck-ram-helper.exe`.
fn send_ram_pipe_frame(colors: &[[u8; 3]]) -> Option<(usize, u64)> {
    use std::io::{Read, Write};
    let mut pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(r"\\.\pipe\rgb-ctrldeck-ram")
        .ok()?;
    let payload = serde_json::json!({ "colors": colors }).to_string();
    pipe.write_all(payload.as_bytes()).ok()?;
    let _ = pipe.flush();
    let mut buf = [0u8; 1024];
    let n = pipe.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&buf[..n]).ok()?;
    let sticks = val.get("sticks")?.as_array()?.len();
    let sent = val.get("packets_sent")?.as_u64().unwrap_or(0);
    Some((sticks, sent))
}

// Mantém as traits visíveis para checagem de tipo sem avisos.
#[allow(dead_code)]
fn _assert_traits<H: HidTransport, S: SerialTransport>() {}

#[cfg(test)]
mod ram_sampling_tests {
    use super::*;

    #[test]
    fn average_smooth_top35_keeps_sparse_channel_bright() {
        let mut ch1 = vec![Rgb::BLACK; 20];
        // 85% preto + 15% dourado (3 de 20 LEDs).
        for px in ch1.iter_mut().take(3) {
            *px = Rgb::new(250, 225, 140);
        }
        let frame_buf = vec![ch1];
        let mut smooth = [0.0_f32; 3];
        let out = sample_for_colorful_mode(
            ColorfulSyncMode::AverageSmooth,
            &EffectKind::Off,
            100,
            &frame_buf,
            8,
            false,
            &mut smooth,
        );
        assert_eq!(out.len(), 8);
        assert!(
            out[0].r > 50,
            "esperava cor viva sem diluição, veio {:?}",
            out[0]
        );
        // Após estabilizar, deve ficar claramente acima de 100.
        let mut stable = out;
        for _ in 0..8 {
            stable = sample_for_colorful_mode(
                ColorfulSyncMode::AverageSmooth,
                &EffectKind::Off,
                100,
                &frame_buf,
                8,
                false,
                &mut smooth,
            );
        }
        assert!(
            stable[0].r > 100 && stable[0].g > 90,
            "esperava dourado vivo (>100), veio {:?}",
            stable[0]
        );
    }

    #[test]
    fn average_smooth_prefers_channel_2_and_decays_to_black() {
        let ch1 = vec![Rgb::new(255, 0, 0); 12];
        let ch2 = vec![Rgb::new(0, 200, 255); 12];
        let frame_buf = vec![ch1, ch2];
        let mut smooth = [0.0_f32; 3];
        let out = sample_for_colorful_mode(
            ColorfulSyncMode::AverageSmooth,
            &EffectKind::Off,
            100,
            &frame_buf,
            8,
            false,
            &mut smooth,
        );
        assert!(
            out[0].b > out[0].r,
            "esperava priorizar Canal 2 (ciano), veio {:?}",
            out[0]
        );

        // Canal 2 totalmente preto deve decair até Rgb::BLACK.
        let black_buf = vec![vec![Rgb::new(255, 0, 0); 12], vec![Rgb::BLACK; 12]];
        let mut cur = out;
        for _ in 0..12 {
            cur = sample_for_colorful_mode(
                ColorfulSyncMode::AverageSmooth,
                &EffectKind::Off,
                100,
                &black_buf,
                8,
                false,
                &mut smooth,
            );
        }
        assert_eq!(cur[0], Rgb::BLACK, "deve apagar totalmente no preto");
    }
}
