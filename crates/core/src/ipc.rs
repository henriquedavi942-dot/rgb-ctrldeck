use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::config::{ChannelConfig, ColorMode, ColorfulSyncMode, Profile};
use crate::effects::EffectKind;
use crate::layout::CanvasLayout;
use crate::lcd_scene::LcdSceneConfig;
use crate::strimer::FiveRowsStrimerParams;

/// Nome do named pipe IPC restrito ao SID do usuário atual.
pub const PIPE_NAME: &str = r"\\.\pipe\rgb-ctrldeck-ipc";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcRequest {
    Ping,
    Status,
    GetPreviewFrame,
    SetSolid {
        color: Rgb,
    },
    SetChannelTest {
        channel: u8,
        color: Rgb,
    },
    SetEffect {
        effect: EffectKind,
    },
    SetStrimerParams {
        params: Box<FiveRowsStrimerParams>,
    },
    UpdateLayout {
        layout: CanvasLayout,
    },
    SetBrightness {
        value: u8,
    },
    SetFps {
        fps: u32,
    },
    SetLightsOff,
    SetLightsOn,
    UpdateChannel {
        channel: ChannelConfig,
    },
    SetColorMode {
        mode: ColorMode,
    },
    SetColorfulConfig {
        enabled: bool,
        led_count: u16,
        #[serde(default)]
        sync_mode: ColorfulSyncMode,
    },
    SetRamConfig {
        enabled: bool,
        #[serde(default)]
        sync_mode: ColorfulSyncMode,
    },
    SetStartup {
        enabled: bool,
    },
    SetLocalApi {
        enabled: bool,
        port: u16,
    },
    SetSensorAutoStart {
        enabled: bool,
    },
    GetLcdPreview,
    SetLcdTestPattern,
    SetLcdImage {
        path: String,
    },
    SetLcdBrightness {
        value: u8,
    },
    GetLcdScene,
    SetLcdScene {
        scene: Box<LcdSceneConfig>,
    },
    ImportSignalRgb,
    SetStrimer {
        preset: Option<String>,
    },
    ListProfiles,
    SaveProfile {
        name: String,
        auto_exe: Option<String>,
    },
    LoadProfile {
        name: String,
    },
    SetNightMode {
        enabled: bool,
        start_hour: u8,
        end_hour: u8,
        brightness: u8,
    },
    BackupConfig {
        path: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewSnapshot {
    pub channels: Vec<Vec<Rgb>>,
    pub layout: CanvasLayout,
    pub status: DeviceStatus,
    pub engine_ram_mb: f32,
    pub engine_priv_mb: f32,
    #[serde(default)]
    pub channels_config: Vec<ChannelConfig>,
    #[serde(default)]
    pub active_strimer: Option<FiveRowsStrimerParams>,
    #[serde(default)]
    pub color_mode: Option<ColorMode>,
    /// Textura `80×50` RGB24 (`12 KB`) do efeito ao vivo para o fundo da prévia estilo SignalRGB.
    #[serde(default)]
    pub canvas_bg_rgb: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub mock_mode: bool,
    pub e8_connected: bool,
    pub e8_firmware: Option<String>,
    pub e8_packets_sent: u64,
    pub e8_frames_skipped_dirty: u64,
    pub lcd_connected: bool,
    pub lcd_info: Option<String>,
    pub lcd_frames_sent: u64,
    pub lcd_keepalives_sent: u64,
    pub active_effect: String,
    pub layout_name: String,
    pub brightness: u8,
    pub lcd_brightness: u8,
    pub total_leds: usize,
    pub locked_or_suspended: bool,
    #[serde(default)]
    pub night_mode_enabled: bool,
    #[serde(default = "default_fps")]
    pub fps_animated: u32,
    #[serde(default)]
    pub lcd_mode_label: String,
    #[serde(default)]
    pub lights_off: bool,
    #[serde(default)]
    pub color_mode: Option<ColorMode>,
    #[serde(default)]
    pub colorful_connected: bool,
    #[serde(default)]
    pub colorful_packets_sent: u64,
    #[serde(default = "default_true")]
    pub colorful_enabled: bool,
    #[serde(default = "default_colorful_leds")]
    pub colorful_led_count: u16,
    #[serde(default)]
    pub colorful_sync_mode: ColorfulSyncMode,
    #[serde(default)]
    pub startup_enabled: bool,
    #[serde(default)]
    pub local_api_enabled: bool,
    #[serde(default)]
    pub local_api_port: u16,
    #[serde(default)]
    pub local_api_token: String,
    #[serde(default)]
    pub audio_active: bool,
    #[serde(default)]
    pub ambient_active: bool,
    #[serde(default)]
    pub cpu_temp_c: Option<f32>,
    #[serde(default)]
    pub pawnio_active: bool,
    #[serde(default)]
    pub sensor_autostart_enabled: bool,
    #[serde(default)]
    pub ram_connected: bool,
    #[serde(default)]
    pub ram_sticks: usize,
    #[serde(default)]
    pub ram_packets_sent: u64,
    #[serde(default = "default_true")]
    pub ram_enabled: bool,
    #[serde(default)]
    pub ram_sync_mode: ColorfulSyncMode,
    #[serde(default)]
    pub effective_rgb_hz: u16,
    #[serde(default)]
    pub effective_lcd_hz: u16,
}

fn default_true() -> bool {
    true
}

fn default_colorful_leds() -> u16 {
    40
}

fn default_fps() -> u32 {
    30
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcResponse {
    Ok {
        message: String,
    },
    Status(DeviceStatus),
    Preview(Box<PreviewSnapshot>),
    Profiles(Vec<Profile>),
    LcdScene(Box<LcdSceneConfig>),
    LcdPreview {
        jpeg_bytes: Vec<u8>,
        width: u16,
        height: u16,
    },
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_roundtrip_json() {
        let req = IpcRequest::SetChannelTest {
            channel: 2,
            color: Rgb::new(0, 255, 128),
        };
        let raw = serde_json::to_string(&req).unwrap();
        let decoded: IpcRequest = serde_json::from_str(&raw).unwrap();
        match decoded {
            IpcRequest::SetChannelTest { channel, color } => {
                assert_eq!(channel, 2);
                assert_eq!(color, Rgb::new(0, 255, 128));
            }
            _ => panic!("Variant inesperado"),
        }
    }
}
