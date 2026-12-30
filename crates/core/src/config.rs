use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::Rgb;

/// Modo de sincronização da placa-mãe Colorful (`2F4C:1000`) e RAM Asgard DDR5 (ENE SMBus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColorfulSyncMode {
    /// Cor principal do efeito ativo (uniforme, sem giroflex e ~0% tráfego SMBus — mouse 100% liso).
    #[default]
    EffectAccent,
    AverageSmooth,
    MirrorChannel1,
    MirrorChannel2,
    Solid(Rgb),
}

impl ColorfulSyncMode {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::EffectAccent => "Cor do Efeito (Zero Latência Mouse)",
            Self::AverageSmooth => "Pulso Uniforme Suave (4 Hz)",
            Self::MirrorChannel1 => "Espelhar Canal 1",
            Self::MirrorChannel2 => "Espelhar Canal 2",
            Self::Solid(_) => "Cor Fixa",
        }
    }
}

/// Modo de transmissão da controladora DeepRGB E8 / E8 F.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    /// RGB888 completo (`0xBB`): 21 LEDs por pacote HID, cores suaves.
    Rgb888,
    /// Compressão 4-bit (`0xAA`): 42 LEDs por pacote HID, menor tráfego USB.
    Compressed4Bit,
}

fn default_100() -> u8 {
    100
}

fn default_rgb_corr() -> [u8; 3] {
    [100, 100, 100]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelConfig {
    /// Índice de 1 a 8.
    pub index: u8,
    pub name: String,
    pub led_count: u16,
    pub reversed: bool,
    #[serde(default = "default_100")]
    pub brightness: u8,
    #[serde(default = "default_rgb_corr")]
    pub color_correction: [u8; 3],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LcdConfig {
    pub width: u16,
    pub height: u16,
    pub brightness: u8,
    pub max_jpeg_kb: usize,
    pub keepalive_ms: u64,
}

impl Default for LcdConfig {
    fn default() -> Self {
        Self {
            width: 960,
            height: 480,
            brightness: 80,
            max_jpeg_kb: 80,
            keepalive_ms: 1500,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NightModeConfig {
    pub enabled: bool,
    pub start_hour: u8,
    pub end_hour: u8,
    pub brightness: u8,
}

impl Default for NightModeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            start_hour: 22,
            end_hour: 7,
            brightness: 25,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub brightness: u8,
    pub lcd_brightness: u8,
    pub auto_exe: Option<String>,
    pub effect_name: String,
    #[serde(default)]
    pub lcd_mode_tag: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_colorful_leds() -> u16 {
    40
}

fn default_api_port() -> u16 {
    16095
}

fn default_active_effect() -> crate::effects::EffectKind {
    crate::effects::EffectKind::FiveRowsStrimer(Box::default())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineConfig {
    pub brightness: u8,
    pub color_mode: ColorMode,
    pub fps_animated: u32,
    pub turn_off_on_lock: bool,
    pub channels: Vec<ChannelConfig>,
    pub lcd: LcdConfig,
    #[serde(default)]
    pub night_mode: NightModeConfig,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default = "default_true")]
    pub colorful_enabled: bool,
    #[serde(default = "default_colorful_leds")]
    pub colorful_led_count: u16,
    #[serde(default)]
    pub colorful_sync_mode: ColorfulSyncMode,
    #[serde(default = "default_true")]
    pub ram_enabled: bool,
    #[serde(default)]
    pub ram_sync_mode: ColorfulSyncMode,
    #[serde(default)]
    pub local_api_enabled: bool,
    #[serde(default = "default_api_port")]
    pub local_api_port: u16,
    #[serde(default)]
    pub local_api_token: String,
    #[serde(default = "default_active_effect")]
    pub active_effect: crate::effects::EffectKind,
}

impl Default for EngineConfig {
    /// Valores iniciais baseados na descoberta somente leitura da Fase 0.
    fn default() -> Self {
        Self {
            brightness: 100,
            color_mode: ColorMode::Rgb888,
            fps_animated: 60,
            turn_off_on_lock: true,
            channels: vec![
                ChannelConfig {
                    index: 1,
                    name: "Canal 1 — Genérico (4×22)".to_string(),
                    led_count: 88,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 2,
                    name: "Canal 2 — DeepCool LS Pump".to_string(),
                    led_count: 12,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 3,
                    name: "Canal 3 — Montech AX140".to_string(),
                    led_count: 24,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 4,
                    name: "Canal 4 — Vazio".to_string(),
                    led_count: 0,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 5,
                    name: "Canal 5 — Montech AX140".to_string(),
                    led_count: 24,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 6,
                    name: "Canal 6 — Montech AX140".to_string(),
                    led_count: 24,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 7,
                    name: "Canal 7 — Vazio".to_string(),
                    led_count: 0,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
                ChannelConfig {
                    index: 8,
                    name: "Canal 8 — Vazio".to_string(),
                    led_count: 0,
                    reversed: false,
                    brightness: 100,
                    color_correction: [100, 100, 100],
                },
            ],
            lcd: LcdConfig::default(),
            night_mode: NightModeConfig::default(),
            colorful_enabled: true,
            colorful_led_count: 40,
            colorful_sync_mode: ColorfulSyncMode::AverageSmooth,
            ram_enabled: true,
            ram_sync_mode: ColorfulSyncMode::EffectAccent,
            local_api_enabled: false,
            local_api_port: 16095,
            local_api_token: String::new(),
            profiles: vec![
                Profile {
                    name: "STRIMER Branco".to_string(),
                    brightness: 100,
                    lcd_brightness: 80,
                    auto_exe: None,
                    effect_name: "strimer:branco".to_string(),
                    lcd_mode_tag: Some("dashboard".to_string()),
                },
                Profile {
                    name: "STRIMER Laranja".to_string(),
                    brightness: 100,
                    lcd_brightness: 80,
                    auto_exe: None,
                    effect_name: "strimer:laranja".to_string(),
                    lcd_mode_tag: Some("dashboard".to_string()),
                },
                Profile {
                    name: "Arco-íris".to_string(),
                    brightness: 100,
                    lcd_brightness: 80,
                    auto_exe: None,
                    effect_name: "rainbow".to_string(),
                    lcd_mode_tag: Some("dashboard".to_string()),
                },
                Profile {
                    name: "Modo Noturno".to_string(),
                    brightness: 25,
                    lcd_brightness: 20,
                    auto_exe: None,
                    effect_name: "solid:#000080".to_string(),
                    lcd_mode_tag: Some("dashboard".to_string()),
                },
            ],
            active_effect: default_active_effect(),
        }
    }
}

impl EngineConfig {
    /// Caminho padrão em `%LOCALAPPDATA%\RGB95\config.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGB95").join("config.json")
    }

    pub fn load_or_default(path: &Path) -> Self {
        let mut cfg = match fs::read_to_string(path) {
            Ok(raw) => {
                let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
                if cfg.profiles.is_empty() {
                    cfg.profiles = Self::default().profiles;
                }
                cfg
            }
            Err(_) => Self::default(),
        };
        cfg.sanitize();
        cfg
    }

    /// Sanitização defensiva: mantém todos os campos dentro dos limites seguros.
    pub fn sanitize(&mut self) {
        self.brightness = self.brightness.min(100);
        self.fps_animated = self.fps_animated.clamp(10, 120);
        self.colorful_led_count = self.colorful_led_count.clamp(1, 200);
        self.lcd.brightness = self.lcd.brightness.min(100);
        self.lcd.max_jpeg_kb = self.lcd.max_jpeg_kb.clamp(16, 128);
        self.lcd.keepalive_ms = self.lcd.keepalive_ms.clamp(500, 30_000);
        for ch in &mut self.channels {
            ch.led_count = ch.led_count.min(132);
            ch.brightness = ch.brightness.min(100);
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao criar pasta de configuração: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Falha ao serializar configuração: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &json)
            .map_err(|e| format!("Falha ao gravar arquivo temporário de configuração: {e}"))?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Falha ao salvar configuração: {e}"));
        }
        Ok(())
    }

    pub fn total_leds(&self) -> usize {
        self.channels.iter().map(|c| usize::from(c.led_count)).sum()
    }

    pub fn backup_to_path(&self, dst: &Path) -> Result<(), String> {
        self.save(dst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_phase0_leds() {
        let cfg = EngineConfig::default();
        assert_eq!(cfg.channels.len(), 8);
        assert_eq!(cfg.total_leds(), 172);
        assert_eq!(cfg.color_mode, ColorMode::Rgb888);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut cfg = EngineConfig {
            brightness: 250,
            fps_animated: 2,
            colorful_led_count: 999,
            ..Default::default()
        };
        cfg.lcd.brightness = 150;
        cfg.lcd.max_jpeg_kb = 4;
        cfg.lcd.keepalive_ms = 50;
        cfg.channels[0].led_count = 200;
        cfg.channels[0].brightness = 180;

        cfg.sanitize();

        assert_eq!(cfg.brightness, 100);
        assert_eq!(cfg.fps_animated, 10);
        assert_eq!(cfg.colorful_led_count, 200);
        assert_eq!(cfg.lcd.brightness, 100);
        assert_eq!(cfg.lcd.max_jpeg_kb, 16);
        assert_eq!(cfg.lcd.keepalive_ms, 500);
        assert_eq!(cfg.channels[0].led_count, 132);
        assert_eq!(cfg.channels[0].brightness, 100);
    }

    #[test]
    fn save_and_load_roundtrip_atomic() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("rgb95-config-test-{unique}.json"));
        let tmp = path.with_extension("json.tmp");

        let cfg = EngineConfig {
            brightness: 77,
            ..Default::default()
        };
        cfg.save(&path)
            .expect("falha ao salvar configuração de teste");

        let loaded = EngineConfig::load_or_default(&path);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&tmp);

        assert_eq!(loaded.brightness, 77);
        assert_eq!(loaded.channels.len(), cfg.channels.len());
        assert_eq!(loaded.color_mode, cfg.color_mode);
    }
}
