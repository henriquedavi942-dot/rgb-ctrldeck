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
    /// Teto realista de canais aceitos após sanitização. Um `config.json`
    /// corrompido ou malicioso com milhares de canais não deve provocar
    /// alocações gigantes a jusante.
    pub const MAX_CHANNELS: usize = 32;

    /// Teto defensivo de LEDs por canal (mesmo limite aplicado em `sanitize`).
    pub const MAX_LEDS_PER_CHANNEL: usize = 132;

    /// Caminho padrão em `%LOCALAPPDATA%\RGBCtrlDeck\config.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGBCtrlDeck").join("config.json")
    }

    pub fn load_or_default(path: &Path) -> Self {
        let mut cfg = match fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<Self>(&raw) {
                Ok(parsed) => parsed,
                Err(_) => {
                    // O arquivo existe, mas o JSON é inválido: preserva o
                    // conteúdo original em `config.json.corrompido` (mesmo
                    // diretório) antes de cair no default, para que o próximo
                    // `save()` não destrua silenciosamente os dados do usuário.
                    Self::preserve_corrupt(path, &raw);
                    Self::default()
                }
            },
            // Arquivo ausente: default puro, sem criar nenhum arquivo extra.
            Err(_) => Self::default(),
        };
        if cfg.profiles.is_empty() {
            cfg.profiles = Self::default().profiles;
        }
        cfg.sanitize();
        cfg
    }

    /// Copia o conteúdo inválido lido de `path` para um arquivo anexo
    /// (`config.json.corrompido`) no mesmo diretório.
    ///
    /// Nunca panics nem propaga erro: falhas de IO são ignoradas de propósito,
    /// pois o objetivo é apenas não perder dados do usuário.
    fn preserve_corrupt(path: &Path, raw: &str) {
        let mut backup = path.to_path_buf();
        backup.set_file_name(format!(
            "{}.corrompido",
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "config.json".to_owned())
        ));
        let _ = fs::write(&backup, raw);
    }

    /// Sanitização defensiva: mantém todos os campos dentro dos limites seguros.
    pub fn sanitize(&mut self) {
        self.brightness = self.brightness.min(100);
        self.fps_animated = self.fps_animated.clamp(10, 120);
        self.colorful_led_count = self.colorful_led_count.clamp(1, 200);
        self.lcd.brightness = self.lcd.brightness.min(100);
        self.lcd.max_jpeg_kb = self.lcd.max_jpeg_kb.clamp(16, 128);
        self.lcd.keepalive_ms = self.lcd.keepalive_ms.clamp(500, 30_000);
        // Garante o invariante "pelo menos um canal": um `config.json` com
        // `"channels": []` (ou com a chave ausente) não pode deixar
        // `total_leds() == 0` e provocar indexação inválida a jusante.
        if self.channels.is_empty() {
            self.channels = Self::default().channels;
        }
        // Limita a quantidade de canais antes de qualquer alocação a jusante.
        self.channels.truncate(Self::MAX_CHANNELS);
        // Permite canais vazios (`led_count == 0`, ex.: headers ARGB não usados),
        // apenas limitando o teto individual. Se todos ficarem zerados, o guard abaixo
        // restaura o layout padrão.
        for ch in &mut self.channels {
            ch.led_count = ch.led_count.min(Self::MAX_LEDS_PER_CHANNEL as u16);
            ch.brightness = ch.brightness.min(100);
        }
        // Rede de segurança: se mesmo com canais presentes não sobrou nenhum
        // LED, restaura o layout padrão para manter o invariante.
        if self.total_leds() == 0 {
            self.channels = Self::default().channels;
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

    /// Soma de LEDs de todos os canais. Após `sanitize`, o valor é limitado a
    /// `MAX_CHANNELS * MAX_LEDS_PER_CHANNEL` (32 * 132 = 4224).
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
    fn sanitize_restores_default_channels_when_empty() {
        let mut cfg = EngineConfig {
            channels: Vec::new(),
            ..Default::default()
        };

        cfg.sanitize();

        assert!(!cfg.channels.is_empty());
        assert!(cfg.total_leds() > 0);
        assert!(cfg.channels.len() <= EngineConfig::MAX_CHANNELS);
        for ch in &cfg.channels {
            assert!(ch.led_count <= EngineConfig::MAX_LEDS_PER_CHANNEL as u16);
            assert!(ch.brightness <= 100);
        }
    }

    #[test]
    fn sanitize_restores_leds_when_every_channel_has_zero_leds() {
        // Config com N canais presentes, porém todos com `led_count == 0`.
        let mut cfg = EngineConfig::default();
        let expected_channels = cfg.channels.len();
        for ch in &mut cfg.channels {
            ch.led_count = 0;
        }
        assert_eq!(cfg.total_leds(), 0);

        cfg.sanitize();

        assert!(cfg.total_leds() > 0);
        assert!(cfg.channels.len() <= EngineConfig::MAX_CHANNELS);
        assert_eq!(cfg.channels.len(), expected_channels);
        for ch in &cfg.channels {
            assert!(ch.led_count <= EngineConfig::MAX_LEDS_PER_CHANNEL as u16);
            assert!(ch.brightness <= 100);
        }
    }

    #[test]
    fn load_or_default_restores_channels_from_empty_or_missing_array() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        // Caso 1: array explicitamente vazio.
        let empty_path =
            std::env::temp_dir().join(format!("rgb-ctrldeck-config-empty-{unique}.json"));
        fs::write(&empty_path, r#"{"channels":[]}"#).expect("falha ao gravar config de teste");
        let loaded = EngineConfig::load_or_default(&empty_path);
        let _ = fs::remove_file(&empty_path);

        assert!(!loaded.channels.is_empty());
        assert!(loaded.total_leds() > 0);
        assert!(loaded.channels.len() <= EngineConfig::MAX_CHANNELS);
        for ch in &loaded.channels {
            assert!(ch.led_count <= EngineConfig::MAX_LEDS_PER_CHANNEL as u16);
            assert!(ch.brightness <= 100);
        }

        // Caso 2: chave `channels` totalmente ausente.
        let missing_path =
            std::env::temp_dir().join(format!("rgb-ctrldeck-config-missing-{unique}.json"));
        fs::write(&missing_path, r#"{"brightness": 42}"#).expect("falha ao gravar config de teste");
        let loaded2 = EngineConfig::load_or_default(&missing_path);
        let _ = fs::remove_file(&missing_path);

        assert!(!loaded2.channels.is_empty());
        assert!(loaded2.total_leds() > 0);
    }

    /// Caminho do arquivo anexo de conteúdo corrompido (espelha
    /// `EngineConfig::preserve_corrupt`).
    fn corrupt_backup_path(path: &Path) -> PathBuf {
        let mut backup = path.to_path_buf();
        backup.set_file_name(format!(
            "{}.corrompido",
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "config.json".to_owned())
        ));
        backup
    }

    #[test]
    fn load_or_default_preserves_corrupt_content_and_ignores_missing_file() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let default_brightness = EngineConfig::default().brightness;

        // Caso 1: arquivo inexistente -> default, sem criar arquivo anexo.
        let missing =
            std::env::temp_dir().join(format!("rgb-ctrldeck-config-absent-{unique}.json"));
        let missing_backup = corrupt_backup_path(&missing);
        let _ = fs::remove_file(&missing);
        let _ = fs::remove_file(&missing_backup);
        let loaded_missing = EngineConfig::load_or_default(&missing);
        assert_eq!(loaded_missing.brightness, default_brightness);
        assert!(!missing.exists());
        assert!(!missing_backup.exists());

        // Caso 2: arquivo existente com JSON inválido -> default + backup.
        let path = std::env::temp_dir().join(format!("rgb-ctrldeck-config-corrupt-{unique}.json"));
        let backup = corrupt_backup_path(&path);
        let raw = "{não json";
        fs::write(&path, raw).expect("falha ao gravar config corrompida de teste");

        let loaded = EngineConfig::load_or_default(&path);

        assert_eq!(loaded.brightness, default_brightness);
        assert!(!loaded.channels.is_empty());
        assert!(loaded.total_leds() > 0);

        let preserved =
            fs::read_to_string(&backup).expect("conteúdo corrompido deveria estar preservado");
        assert_eq!(preserved, raw);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
    }

    #[test]
    fn sanitize_caps_channel_count_and_total_leds() {
        // Constrói um config "malicioso" com 5000 canais clonando o canal padrão.
        let mut value =
            serde_json::to_value(EngineConfig::default()).expect("config padrão serializável");
        let base_channel = value
            .get_mut("channels")
            .and_then(|c| c.as_array_mut())
            .and_then(|arr| arr.first().cloned())
            .expect("config padrão possui ao menos um canal");
        let mut channels = Vec::with_capacity(5000);
        for _ in 0..5000 {
            channels.push(base_channel.clone());
        }
        value["channels"] = serde_json::Value::Array(channels);

        let mut cfg: EngineConfig =
            serde_json::from_value(value.clone()).expect("config com excesso de canais");
        assert_eq!(cfg.channels.len(), 5000);

        cfg.sanitize();

        assert!(cfg.channels.len() <= EngineConfig::MAX_CHANNELS);
        assert!(
            cfg.total_leds() <= EngineConfig::MAX_CHANNELS * EngineConfig::MAX_LEDS_PER_CHANNEL
        );

        // Mesmo caminho de disco: um config.json corrompido com milhares de canais.
        // Guard de escopo: o arquivo temporário é removido mesmo se um assert falhar.
        struct TempConfigGuard(std::path::PathBuf);
        impl Drop for TempConfigGuard {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        // Nome único por processo + contador atômico: sem colisão entre execuções paralelas.
        static TMP_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rgb-ctrldeck-config-huge-{}-{unique}-{seq}.json",
            std::process::id()
        ));
        let _guard = TempConfigGuard(path.clone());
        fs::write(&path, serde_json::to_string(&value).expect("json de teste"))
            .expect("falha ao gravar config de teste");

        let loaded = EngineConfig::load_or_default(&path);

        // Diferencia "sanitizado" de "fallback para default": o config corrompido
        // precisa ter sido truncado para o limite, e não substituído pelo padrão.
        let default_len = EngineConfig::default().channels.len();
        assert!(
            loaded.channels.len() > default_len,
            "config corrompido deve ser sanitizado (truncado), não substituído pelo padrão ({default_len} canal(is))"
        );
        assert!(loaded.channels.len() <= EngineConfig::MAX_CHANNELS);
        assert!(
            loaded.total_leds() <= EngineConfig::MAX_CHANNELS * EngineConfig::MAX_LEDS_PER_CHANNEL
        );
    }

    #[test]
    fn save_and_load_roundtrip_atomic() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("rgb-ctrldeck-config-test-{unique}.json"));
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
