//! Modelo de cena, camadas, rotação, temas e playlist do LCD Jungle Leopard (960×480).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub label: String,
    pub mode_tag: String,
    pub duration_secs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LcdMode {
    TestPattern,
    StaticImage { path: String },
    Dashboard,
    AnimatedGif { path: String },
    MjpegVideo { path: String },
    Playlist { entries: Vec<PlaylistEntry> },
}

impl LcdMode {
    pub fn short_label(&self) -> String {
        match self {
            Self::TestPattern => "Padrão de Teste".to_string(),
            Self::StaticImage { path } => format!("Imagem ({})", file_stem_or_raw(path)),
            Self::Dashboard => "Painel ao Vivo".to_string(),
            Self::AnimatedGif { path } => format!("GIF ({})", file_stem_or_raw(path)),
            Self::MjpegVideo { path } => format!("Vídeo MJPEG ({})", file_stem_or_raw(path)),
            Self::Playlist { entries } => format!("Playlist ({} itens)", entries.len()),
        }
    }

    pub fn to_tag(&self) -> String {
        match self {
            Self::TestPattern => "test".to_string(),
            Self::StaticImage { path } => format!("image:{path}"),
            Self::Dashboard => "dashboard".to_string(),
            Self::AnimatedGif { path } => format!("gif:{path}"),
            Self::MjpegVideo { path } => format!("mjpeg:{path}"),
            Self::Playlist { .. } => "playlist".to_string(),
        }
    }

    /// Converte um tag de volta em [`LcdMode`].
    ///
    /// Regras:
    /// - `"test"` e `"dashboard"` são case-insensitive.
    /// - `"playlist"` é um marcador explícito: o tag não carrega os itens, então
    ///   o parse devolve uma `Playlist` vazia (comportamento documentado, não um
    ///   `None` silencioso). Para listas com itens use `PlaylistEntry` diretamente.
    /// - `"image:"`, `"gif:"` e `"mjpeg:"` exigem caminho não vazio: prefixos com
    ///   caminho vazio ou apenas espaços (`"image:"`, `"gif:  "`) retornam `None`.
    /// - Qualquer outro tag retorna `None`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.eq_ignore_ascii_case("test") {
            Some(Self::TestPattern)
        } else if trimmed.eq_ignore_ascii_case("dashboard") {
            Some(Self::Dashboard)
        } else if trimmed.eq_ignore_ascii_case("playlist") {
            Some(Self::Playlist {
                entries: Vec::new(),
            })
        } else if let Some(path) = trimmed.strip_prefix("image:") {
            Some(Self::StaticImage {
                path: normalize_media_path(path)?,
            })
        } else if let Some(path) = trimmed.strip_prefix("gif:") {
            Some(Self::AnimatedGif {
                path: normalize_media_path(path)?,
            })
        } else if let Some(path) = trimmed.strip_prefix("mjpeg:") {
            Some(Self::MjpegVideo {
                path: normalize_media_path(path)?,
            })
        } else {
            None
        }
    }
}

fn file_stem_or_raw(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_string()
}

/// Normaliza o caminho de um tag de mídia.
///
/// Rejeita caminhos vazios ou compostos apenas por espaços (ex.: `"image:"`,
/// `"gif:  "`, `"mjpeg:"`) devolvendo `None`; caso contrário devolve o caminho
/// sem espaços nas bordas.
fn normalize_media_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tag_round_trip_tests {
    use super::*;

    #[test]
    fn round_trip_test_pattern() {
        let mode = LcdMode::TestPattern;
        assert_eq!(mode.to_tag(), "test");
        assert_eq!(LcdMode::from_tag("test"), Some(mode));
    }

    #[test]
    fn round_trip_dashboard() {
        let mode = LcdMode::Dashboard;
        assert_eq!(mode.to_tag(), "dashboard");
        assert_eq!(LcdMode::from_tag("dashboard"), Some(mode));
    }

    #[test]
    fn round_trip_static_image() {
        let mode = LcdMode::StaticImage {
            path: "/tmp/rgbdeck/wall.png".to_string(),
        };
        assert_eq!(mode.to_tag(), "image:/tmp/rgbdeck/wall.png");
        assert_eq!(LcdMode::from_tag(&mode.to_tag()), Some(mode));
    }

    #[test]
    fn round_trip_animated_gif() {
        let mode = LcdMode::AnimatedGif {
            path: "assets/loop.gif".to_string(),
        };
        assert_eq!(mode.to_tag(), "gif:assets/loop.gif");
        assert_eq!(LcdMode::from_tag(&mode.to_tag()), Some(mode));
    }

    #[test]
    fn round_trip_mjpeg_video() {
        let mode = LcdMode::MjpegVideo {
            path: "stream/cam.mjpeg".to_string(),
        };
        assert_eq!(mode.to_tag(), "mjpeg:stream/cam.mjpeg");
        assert_eq!(LcdMode::from_tag(&mode.to_tag()), Some(mode));
    }

    #[test]
    fn empty_playlist_round_trips() {
        let mode = LcdMode::Playlist {
            entries: Vec::new(),
        };
        assert_eq!(mode.to_tag(), "playlist");
        assert_eq!(LcdMode::from_tag("playlist"), Some(mode));
    }

    #[test]
    fn playlist_tag_is_explicit_and_lossy() {
        let mode = LcdMode::Playlist {
            entries: vec![PlaylistEntry {
                label: "Abertura".to_string(),
                mode_tag: "test".to_string(),
                duration_secs: 12,
            }],
        };
        assert_eq!(mode.to_tag(), "playlist");
        // O tag não carrega itens: o parse é explícito e devolve playlist vazia.
        assert_eq!(
            LcdMode::from_tag("playlist"),
            Some(LcdMode::Playlist {
                entries: Vec::new()
            })
        );
        // Round-trip estável no nível de tag.
        assert_eq!(
            LcdMode::from_tag("playlist").map(|m| m.to_tag()).as_deref(),
            Some("playlist")
        );
    }

    #[test]
    fn rejects_empty_media_paths() {
        assert_eq!(LcdMode::from_tag("image:"), None);
        assert_eq!(LcdMode::from_tag("gif:  "), None);
        assert_eq!(LcdMode::from_tag("mjpeg:"), None);
        assert_eq!(LcdMode::from_tag("  image:   "), None);
        assert_eq!(LcdMode::from_tag("mjpeg:\t"), None);
    }

    #[test]
    fn trims_surrounding_whitespace_on_valid_paths() {
        assert_eq!(
            LcdMode::from_tag("gif:  assets/loop.gif  "),
            Some(LcdMode::AnimatedGif {
                path: "assets/loop.gif".to_string()
            })
        );
    }

    #[test]
    fn unknown_tags_return_none() {
        assert_eq!(LcdMode::from_tag(""), None);
        assert_eq!(LcdMode::from_tag("   "), None);
        assert_eq!(LcdMode::from_tag("bogus"), None);
    }

    #[test]
    fn keyword_tags_are_case_insensitive() {
        assert_eq!(LcdMode::from_tag("TEST"), Some(LcdMode::TestPattern));
        assert_eq!(LcdMode::from_tag("Dashboard"), Some(LcdMode::Dashboard));
        assert_eq!(
            LcdMode::from_tag(" Playlist "),
            Some(LcdMode::Playlist {
                entries: Vec::new()
            })
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LcdRotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl LcdRotation {
    pub fn degrees(self) -> u16 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 90,
            Self::Deg180 => 180,
            Self::Deg270 => 270,
        }
    }

    /// Converte graus em [`LcdRotation`].
    ///
    /// São aceitas apenas voltas exatas: `0`, `90`, `180` e `270`, além de
    /// múltiplos de 360 (`360`, `720`, …) que equivalem a [`LcdRotation::Deg0`].
    /// Qualquer outro valor devolve `Err` citando sempre o valor de entrada
    /// original (`deg`), nunca o resto da normalização, para não induzir o
    /// usuário a erro.
    pub fn from_degrees(deg: u16) -> Result<Self, String> {
        let norm = deg % 360;
        if norm == 0 {
            return Ok(Self::Deg0);
        }
        match deg {
            90 => Ok(Self::Deg90),
            180 => Ok(Self::Deg180),
            270 => Ok(Self::Deg270),
            _ => Err(format!(
                "Rotação inválida: {deg}°. Use 0, 90, 180 ou 270 (ou múltiplos de 360)."
            )),
        }
    }
}

#[cfg(test)]
mod from_degrees_input_tests {
    use super::*;

    #[test]
    fn accepts_exact_quarter_turns() {
        assert_eq!(LcdRotation::from_degrees(0), Ok(LcdRotation::Deg0));
        assert_eq!(LcdRotation::from_degrees(90), Ok(LcdRotation::Deg90));
        assert_eq!(LcdRotation::from_degrees(180), Ok(LcdRotation::Deg180));
        assert_eq!(LcdRotation::from_degrees(270), Ok(LcdRotation::Deg270));
    }

    #[test]
    fn accepts_exact_multiples_of_360_as_deg0() {
        assert_eq!(LcdRotation::from_degrees(360), Ok(LcdRotation::Deg0));
        assert_eq!(LcdRotation::from_degrees(720), Ok(LcdRotation::Deg0));
    }

    #[test]
    fn rejects_non_quarter_turn_citing_original_input() {
        let err = LcdRotation::from_degrees(450).expect_err("450 não é uma volta exata");
        assert!(
            err.contains("450"),
            "a mensagem deve citar a entrada original, recebida: {err}"
        );
        assert!(
            !err.contains("normalizada: 90"),
            "a mensagem não deve sugerir 90° como valor válido: {err}"
        );
    }

    #[test]
    fn rejects_arbitrary_angles() {
        for deg in [45u16, 135, 200, 315, 400] {
            let err = LcdRotation::from_degrees(deg).expect_err("ângulo não suportado");
            assert!(
                err.contains(&deg.to_string()),
                "mensagem sem o valor {deg}: {err}"
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LcdThemeMode {
    #[default]
    Night,
    Day,
    Auto,
}

impl LcdThemeMode {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::Night => "Noite",
            Self::Day => "Dia",
            Self::Auto => "Automático",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LcdMetric {
    CpuUsage,
    CpuTemp,
    GpuUsage,
    GpuTemp,
    RamUsage,
    DiskUsage,
    NetDown,
    NetUp,
}

impl LcdMetric {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::CpuUsage => "CPU",
            Self::CpuTemp => "CPU °C",
            Self::GpuUsage => "GPU",
            Self::GpuTemp => "GPU °C",
            Self::RamUsage => "RAM",
            Self::DiskUsage => "DISCO",
            Self::NetDown => "DOWN",
            Self::NetUp => "UP",
        }
    }
}

#[cfg(test)]
mod lcd_rotation_tests {
    use super::*;

    #[test]
    fn exact_quarter_turns_are_accepted() {
        assert_eq!(LcdRotation::from_degrees(0), Ok(LcdRotation::Deg0));
        assert_eq!(LcdRotation::from_degrees(90), Ok(LcdRotation::Deg90));
        assert_eq!(LcdRotation::from_degrees(180), Ok(LcdRotation::Deg180));
        assert_eq!(LcdRotation::from_degrees(270), Ok(LcdRotation::Deg270));
    }

    #[test]
    fn exact_multiples_of_360_wrap_to_deg0() {
        assert_eq!(LcdRotation::from_degrees(360), Ok(LcdRotation::Deg0));
        assert_eq!(LcdRotation::from_degrees(720), Ok(LcdRotation::Deg0));
        assert_eq!(LcdRotation::from_degrees(1080), Ok(LcdRotation::Deg0));
    }

    #[test]
    fn error_message_cites_original_input_not_remainder() {
        let err = LcdRotation::from_degrees(450).expect_err("450 não é um quarto de volta");
        assert!(
            err.contains("450"),
            "a mensagem deve citar a entrada original: {err}"
        );
        // O resto (90) não pode aparecer como se fosse o valor informado.
        assert!(
            !err.starts_with("Rotação inválida: 90"),
            "mensagem não deve culpar o resto: {err}"
        );
    }

    #[test]
    fn invalid_angles_are_rejected() {
        for deg in [45u16, 100, 271, 359, 400] {
            assert!(
                LcdRotation::from_degrees(deg).is_err(),
                "{deg}° deveria ser inválido"
            );
        }
    }

    #[test]
    fn degrees_round_trip_for_valid_values() {
        for deg in [0u16, 90, 180, 270] {
            let rot = LcdRotation::from_degrees(deg).expect("valor válido");
            assert_eq!(rot.degrees(), deg);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LcdColorCalibration {
    pub gamma: f32,
    pub black_cut: u8,
    pub saturation: f32,
    pub r_gain: f32,
    pub g_gain: f32,
    pub b_gain: f32,
}

impl Default for LcdColorCalibration {
    fn default() -> Self {
        Self::st7701s_calibrated()
    }
}

impl LcdColorCalibration {
    /// Calibração padrão para o painel IPS `TXW818-ST7701S` (preto mais fundo e D65 quente).
    pub fn st7701s_calibrated() -> Self {
        Self {
            gamma: 1.35,
            black_cut: 12,
            saturation: 1.18,
            r_gain: 1.00,
            g_gain: 0.95,
            b_gain: 0.86,
        }
    }

    pub fn warm_cinema() -> Self {
        Self {
            gamma: 1.45,
            black_cut: 16,
            saturation: 1.25,
            r_gain: 1.00,
            g_gain: 0.92,
            b_gain: 0.80,
        }
    }

    pub fn neutral_srgb() -> Self {
        Self {
            gamma: 1.00,
            black_cut: 0,
            saturation: 1.00,
            r_gain: 1.00,
            g_gain: 1.00,
            b_gain: 1.00,
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.black_cut == 0
            && (self.gamma - 1.0).abs() < 0.01
            && (self.saturation - 1.0).abs() < 0.01
            && (self.r_gain - 1.0).abs() < 0.01
            && (self.g_gain - 1.0).abs() < 0.01
            && (self.b_gain - 1.0).abs() < 0.01
    }

    /// Limite inferior do gamma permitido.
    pub const GAMMA_MIN: f32 = 0.1;
    /// Limite superior do gamma permitido.
    pub const GAMMA_MAX: f32 = 4.0;
    /// Limite inferior da saturação permitida.
    pub const SATURATION_MIN: f32 = 0.0;
    /// Limite superior da saturação permitida.
    pub const SATURATION_MAX: f32 = 3.0;
    /// Limite inferior dos ganhos de canal.
    pub const GAIN_MIN: f32 = 0.0;
    /// Limite superior dos ganhos de canal.
    pub const GAIN_MAX: f32 = 2.0;

    /// Retorna `value` se for finito; caso contrário (NaN/Inf) retorna `fallback`.
    fn finite_or(value: f32, fallback: f32) -> f32 {
        if value.is_finite() { value } else { fallback }
    }

    /// Sanitiza a calibração: substitui NaN/Inf pelos defaults e clampa todos os
    /// campos em seus intervalos válidos. Nunca retorna NaN/Inf.
    pub fn sanitize(mut self) -> Self {
        let base = Self::default();
        self.gamma =
            Self::finite_or(self.gamma, base.gamma).clamp(Self::GAMMA_MIN, Self::GAMMA_MAX);
        self.saturation = Self::finite_or(self.saturation, base.saturation)
            .clamp(Self::SATURATION_MIN, Self::SATURATION_MAX);
        self.r_gain =
            Self::finite_or(self.r_gain, base.r_gain).clamp(Self::GAIN_MIN, Self::GAIN_MAX);
        self.g_gain =
            Self::finite_or(self.g_gain, base.g_gain).clamp(Self::GAIN_MIN, Self::GAIN_MAX);
        self.b_gain =
            Self::finite_or(self.b_gain, base.b_gain).clamp(Self::GAIN_MIN, Self::GAIN_MAX);
        self
    }
}

/// `Deserialize` custom: qualquer calibração carregada de config passa por
/// `sanitize()`, garantindo que NaN/Inf e valores fora do range nunca entrem
/// no pipeline de render.
impl<'de> serde::Deserialize<'de> for LcdColorCalibration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        struct Raw {
            #[serde(default)]
            gamma: Option<f32>,
            #[serde(default)]
            black_cut: Option<u8>,
            #[serde(default)]
            saturation: Option<f32>,
            #[serde(default)]
            r_gain: Option<f32>,
            #[serde(default)]
            g_gain: Option<f32>,
            #[serde(default)]
            b_gain: Option<f32>,
        }

        let raw = Raw::deserialize(deserializer)?;
        let base = Self::default();
        let cal = Self {
            gamma: raw.gamma.unwrap_or(base.gamma),
            black_cut: raw.black_cut.unwrap_or(base.black_cut),
            saturation: raw.saturation.unwrap_or(base.saturation),
            r_gain: raw.r_gain.unwrap_or(base.r_gain),
            g_gain: raw.g_gain.unwrap_or(base.g_gain),
            b_gain: raw.b_gain.unwrap_or(base.b_gain),
        };
        Ok(cal.sanitize())
    }
}

#[cfg(test)]
mod lcd_color_calibration_sanitize_tests {
    use super::LcdColorCalibration;

    #[test]
    fn sanitize_substitui_nan_e_inf_por_defaults() {
        let cal = LcdColorCalibration {
            gamma: f32::NAN,
            black_cut: 0,
            saturation: f32::INFINITY,
            r_gain: f32::NEG_INFINITY,
            g_gain: f32::NAN,
            b_gain: f32::NAN,
        }
        .sanitize();
        let base = LcdColorCalibration::default();
        assert!(cal.gamma.is_finite());
        assert!(cal.saturation.is_finite());
        assert!(cal.r_gain.is_finite());
        assert!(cal.g_gain.is_finite());
        assert!(cal.b_gain.is_finite());
        assert_eq!(cal.gamma, base.gamma);
        assert_eq!(cal.saturation, base.saturation);
        assert_eq!(cal.r_gain, base.r_gain);
        assert_eq!(cal.g_gain, base.g_gain);
        assert_eq!(cal.b_gain, base.b_gain);
    }

    #[test]
    fn sanitize_clampa_negativos_e_acima_do_teto() {
        let cal = LcdColorCalibration {
            gamma: -5.0,
            black_cut: 200,
            saturation: 99.0,
            r_gain: -1.0,
            g_gain: 12.0,
            b_gain: 2.0,
        }
        .sanitize();
        assert_eq!(cal.gamma, LcdColorCalibration::GAMMA_MIN);
        assert_eq!(cal.saturation, LcdColorCalibration::SATURATION_MAX);
        assert_eq!(cal.r_gain, LcdColorCalibration::GAIN_MIN);
        assert_eq!(cal.g_gain, LcdColorCalibration::GAIN_MAX);
        assert_eq!(cal.b_gain, LcdColorCalibration::GAIN_MAX);
    }

    #[test]
    fn sanitize_preserva_valores_validos() {
        let cal = LcdColorCalibration::st7701s_calibrated();
        assert_eq!(cal.clone().sanitize(), cal);
        let warm = LcdColorCalibration::warm_cinema();
        assert_eq!(warm.clone().sanitize(), warm);
    }

    #[test]
    fn deserialize_sanitiza_valores_fora_do_range() {
        let json = r#"{"gamma": 99.0, "black_cut": 3, "saturation": -2.0, "r_gain": 1.5, "g_gain": 0.9, "b_gain": 0.8}"#;
        let cal: LcdColorCalibration = serde_json::from_str(json).expect("json válido");
        assert_eq!(cal.gamma, LcdColorCalibration::GAMMA_MAX);
        assert_eq!(cal.saturation, LcdColorCalibration::SATURATION_MIN);
        assert_eq!(cal.black_cut, 3);
        assert_eq!(cal.r_gain, 1.5);
    }

    #[test]
    fn deserialize_aplica_defaults_para_campos_ausentes() {
        let cal: LcdColorCalibration = serde_json::from_str("{}").expect("json válido");
        assert_eq!(cal, LcdColorCalibration::default());
    }

    #[test]
    fn sanitize_layer_normaliza_weight_zero_e_geometria_invalida() {
        use super::{LcdLayer, LcdLayerKind, ModuleRow};
        let mut layer = LcdLayer {
            id: "cpu".to_string(),
            label: "CPU".to_string(),
            enabled: true,
            x: f32::NAN,
            y: f32::INFINITY,
            w: -12.0,
            h: f32::NEG_INFINITY,
            weight: 0,
            row_pref: ModuleRow::Auto,
            kind: LcdLayerKind::Clock,
        };
        layer.sanitize();
        assert!(layer.weight >= 1);
        assert_eq!(layer.weight, 1);
        assert_eq!(layer.x, 0.0);
        assert_eq!(layer.y, 0.0);
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);
    }

    #[test]
    fn sanitize_layer_preserva_geometria_valida() {
        use super::{LcdLayer, LcdLayerKind, ModuleRow};
        let mut layer = LcdLayer {
            id: "gpu".to_string(),
            label: "GPU".to_string(),
            enabled: true,
            x: 12.0,
            y: -4.0,
            w: 304.0,
            h: 252.0,
            weight: 3,
            row_pref: ModuleRow::Top,
            kind: LcdLayerKind::Weather,
        };
        let antes = layer.clone();
        layer.sanitize();
        assert_eq!(layer, antes);
    }

    #[test]
    fn deserialize_layer_corrige_weight_zero_e_dimensoes_negativas() {
        use super::LcdLayer;
        let json = r#"{"id":"a","label":"A","enabled":true,"x":-4.0,"y":8.0,"w":-10.0,"h":0.0,"weight":0,"kind":"Clock"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("json válido");
        assert_eq!(layer.weight, 1);
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);
        assert_eq!(layer.x, -4.0);
        assert_eq!(layer.y, 8.0);
    }

    #[test]
    fn deserialize_layer_aplica_default_de_weight_quando_ausente() {
        use super::{LcdLayer, ModuleRow};
        let json = r#"{"id":"a","label":"A","enabled":true,"x":1.0,"y":2.0,"w":3.0,"h":4.0,"kind":"Weather"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("json válido");
        assert_eq!(layer.weight, 1);
        assert_eq!(layer.row_pref, ModuleRow::Auto);
    }

    #[test]
    fn build_layers_do_preset_retorna_camadas_ja_saneadas() {
        use super::LcdLayoutPreset;
        for preset in [
            LcdLayoutPreset::FullDashboard,
            LcdLayoutPreset::MinimalLarge,
            LcdLayoutPreset::MediaWeather,
        ] {
            let layers = preset.build_layers();
            assert!(
                !layers.is_empty(),
                "preset {} sem camadas",
                preset.label_pt()
            );
            for layer in &layers {
                assert!(layer.weight >= 1, "peso 0 em {}", layer.id);
                assert!(
                    layer.x.is_finite() && layer.y.is_finite(),
                    "x/y inválidos em {}",
                    layer.id
                );
                assert!(
                    layer.w.is_finite() && layer.h.is_finite(),
                    "w/h inválidos em {}",
                    layer.id
                );
                assert!(
                    layer.w >= 0.0 && layer.h >= 0.0,
                    "w/h negativos em {}",
                    layer.id
                );
            }
        }
    }

    #[test]
    fn sanitize_layers_normaliza_cena_montada_em_codigo() {
        use super::{LcdLayer, LcdLayerKind, LcdLayoutPreset, ModuleRow, sanitize_layers};
        let mut layers = LcdLayoutPreset::FullDashboard.build_layers();
        layers.push(LcdLayer {
            id: "bad".to_string(),
            label: "BAD".to_string(),
            enabled: true,
            x: f32::NAN,
            y: f32::NEG_INFINITY,
            w: -5.0,
            h: f32::INFINITY,
            weight: 0,
            row_pref: ModuleRow::Auto,
            kind: LcdLayerKind::Weather,
        });
        sanitize_layers(&mut layers);
        for layer in &layers {
            assert!(layer.weight >= 1);
            assert!(layer.x.is_finite() && layer.y.is_finite());
            assert!(layer.w >= 0.0 && layer.h >= 0.0);
        }
        let ultima = layers.last().expect("há ao menos uma camada");
        assert_eq!(ultima.weight, 1);
        assert_eq!(ultima.x, 0.0);
        assert_eq!(ultima.y, 0.0);
        assert_eq!(ultima.w, 0.0);
        assert_eq!(ultima.h, 0.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LcdStyle {
    #[default]
    Win95SoftDark,
    Win95Classic,
    Win95Beige,
    CyberPhosphor,
    BrutalMinimal,
    OledPure,
    Synthwave84,
    NordicFrost,
    TacticalPip,
    EditorialPaper,
    CockpitRacing,
    NixieTube,
    MatrixRain,
    VaporMac,
    CyberDeck,
    LoFiPixel,
}

impl LcdStyle {
    pub const ALL: [Self; 16] = [
        Self::Win95SoftDark,
        Self::Win95Classic,
        Self::Win95Beige,
        Self::CyberPhosphor,
        Self::BrutalMinimal,
        Self::OledPure,
        Self::Synthwave84,
        Self::NordicFrost,
        Self::TacticalPip,
        Self::EditorialPaper,
        Self::CockpitRacing,
        Self::NixieTube,
        Self::MatrixRain,
        Self::VaporMac,
        Self::CyberDeck,
        Self::LoFiPixel,
    ];

    pub fn label_pt(self) -> &'static str {
        match self {
            Self::Win95SoftDark => "Win95 Escuro",
            Self::Win95Classic => "Win95 Clássico",
            Self::Win95Beige => "Retro Bege",
            Self::CyberPhosphor => "Fósforo CRT",
            Self::BrutalMinimal => "Brutal Minimal",
            Self::OledPure => "OLED Puro",
            Self::Synthwave84 => "Synthwave 84",
            Self::NordicFrost => "Nordic Frost",
            Self::TacticalPip => "Tático Militar",
            Self::EditorialPaper => "Papel Editorial",
            Self::CockpitRacing => "Cockpit F1",
            Self::NixieTube => "Válvulas Nixie",
            Self::MatrixRain => "Matrix Digital",
            Self::VaporMac => "Classic Mac 84",
            Self::CyberDeck => "HUD CyberDeck",
            Self::LoFiPixel => "Café Lo-Fi",
        }
    }

    pub fn subtitle_pt(self) -> &'static str {
        match self {
            Self::Win95SoftDark => "Janelas Win95 + contraste suave",
            Self::Win95Classic => "Visual clássico azul-marinho",
            Self::Win95Beige => "Papel creme retrô + bordas 3px",
            Self::CyberPhosphor => "Terminal CRT com cursor",
            Self::BrutalMinimal => "Blocos grossos sem barra",
            Self::OledPure => "Preto puro + anéis radiais",
            Self::Synthwave84 => "Sol neon + grade em movimento",
            Self::NordicFrost => "Cartões Bento arredondados",
            Self::TacticalPip => "Mira HUD + varredura radar",
            Self::EditorialPaper => "Revista suíça minimalista",
            Self::CockpitRacing => "Shift-light RPM + tacômetro",
            Self::NixieTube => "Cápsulas de vidro âmbar",
            Self::MatrixRain => "Chuva de código em tempo real",
            Self::VaporMac => "Barra com listras Mac OS 84",
            Self::CyberDeck => "Moldura sci-fi chanfrada 45°",
            Self::LoFiPixel => "Janela pixel art + estrelas",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModuleRow {
    #[default]
    Auto,
    Top,
    Bottom,
}

fn default_weight() -> u8 {
    1
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LcdLayerKind {
    Clock,
    Text {
        value: String,
    },
    HeroStat {
        primary: LcdMetric,
        secondary: Option<LcdMetric>,
        show_bar: bool,
    },
    Gauge {
        metric: LcdMetric,
    },
    Bar {
        metric: LcdMetric,
    },
    Sparkline {
        metric: LcdMetric,
    },
    Weather,
    MediaNowPlaying,
    GifTile {
        path: String,
    },
}

/// Saneia um `f32` vindo de config: valores não-finitos (NaN/Inf) viram `0.0`.
fn sanitize_xy_f32<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = f32::deserialize(deserializer)?;
    Ok(if raw.is_finite() { raw } else { 0.0 })
}

/// Saneia largura/altura: não-finito ou negativo vira `0.0`.
fn sanitize_wh_f32<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = f32::deserialize(deserializer)?;
    Ok(if raw.is_finite() && raw > 0.0 {
        raw
    } else {
        0.0
    })
}

/// Saneia o peso da linha: nunca aceita `0` (evita divisão por zero no empacotamento).
fn sanitize_weight_u8<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = u8::deserialize(deserializer)?;
    Ok(raw.max(1))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LcdLayer {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    #[serde(deserialize_with = "sanitize_xy_f32")]
    pub x: f32,
    #[serde(deserialize_with = "sanitize_xy_f32")]
    pub y: f32,
    #[serde(deserialize_with = "sanitize_wh_f32")]
    pub w: f32,
    #[serde(deserialize_with = "sanitize_wh_f32")]
    pub h: f32,
    #[serde(default = "default_weight", deserialize_with = "sanitize_weight_u8")]
    pub weight: u8,
    #[serde(default)]
    pub row_pref: ModuleRow,
    pub kind: LcdLayerKind,
}

impl LcdLayer {
    /// Normaliza campos vindos de JSON/config antes do uso no layout.
    ///
    /// - `weight` nunca é `0` (mínimo `1`), evitando divisão por zero no empacotamento de linhas.
    /// - `x`/`y` não-finitos (NaN/Inf) viram `0.0`.
    /// - `w`/`h` não-finitos ou negativos viram `0.0`.
    pub fn sanitize(&mut self) {
        self.weight = self.weight.max(1);
        if !self.x.is_finite() {
            self.x = 0.0;
        }
        if !self.y.is_finite() {
            self.y = 0.0;
        }
        if !self.w.is_finite() || self.w < 0.0 {
            self.w = 0.0;
        }
        if !self.h.is_finite() || self.h < 0.0 {
            self.h = 0.0;
        }
    }
}

/// Aplica `LcdLayer::sanitize()` em todas as camadas de uma cena carregada.
///
/// Use logo após desserializar um `.json` de cena ou montar camadas programaticamente,
/// antes de qualquer empacotamento de linhas (evita divisão por zero e geometria inválida).
pub fn sanitize_layers(layers: &mut [LcdLayer]) {
    layers.iter_mut().for_each(LcdLayer::sanitize);
}

#[cfg(test)]
mod sanitize_tests {
    use super::*;

    /// Camada válida de referência, usada como base nos testes de saneamento.
    fn base_layer() -> LcdLayer {
        LcdLayer {
            id: "camada-base".to_string(),
            label: "Camada Base".to_string(),
            enabled: true,
            x: 12.0,
            y: 24.0,
            w: 100.0,
            h: 50.0,
            weight: 3,
            row_pref: ModuleRow::Auto,
            kind: LcdLayerKind::Clock,
        }
    }

    #[test]
    fn sanitize_zero_weight_becomes_one() {
        let mut layer = base_layer();
        layer.weight = 0;
        layer.sanitize();
        assert_eq!(layer.weight, 1);
    }

    #[test]
    fn sanitize_keeps_positive_weight() {
        let mut layer = base_layer();
        layer.weight = 7;
        layer.sanitize();
        assert_eq!(layer.weight, 7);
    }

    #[test]
    fn sanitize_non_finite_xy_becomes_zero() {
        let mut layer = base_layer();
        layer.x = f32::NAN;
        layer.y = f32::INFINITY;
        layer.sanitize();
        assert_eq!(layer.x, 0.0);
        assert_eq!(layer.y, 0.0);

        let mut layer = base_layer();
        layer.x = f32::NEG_INFINITY;
        layer.y = f32::NEG_INFINITY;
        layer.sanitize();
        assert_eq!(layer.x, 0.0);
        assert_eq!(layer.y, 0.0);
    }

    #[test]
    fn sanitize_negative_wh_becomes_zero() {
        let mut layer = base_layer();
        layer.w = -1.0;
        layer.h = -250.5;
        layer.sanitize();
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);
    }

    #[test]
    fn sanitize_non_finite_wh_becomes_zero() {
        let mut layer = base_layer();
        layer.w = f32::NAN;
        layer.h = f32::INFINITY;
        layer.sanitize();
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);

        let mut layer = base_layer();
        layer.w = f32::NEG_INFINITY;
        layer.h = f32::NEG_INFINITY;
        layer.sanitize();
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);
    }

    #[test]
    fn sanitize_preserves_valid_geometry() {
        let mut layer = base_layer();
        layer.sanitize();
        assert_eq!(layer.x, 12.0);
        assert_eq!(layer.y, 24.0);
        assert_eq!(layer.w, 100.0);
        assert_eq!(layer.h, 50.0);
        assert_eq!(layer.weight, 3);
    }

    #[test]
    fn sanitize_layers_applies_to_every_layer() {
        let mut layers = vec![base_layer(), base_layer(), base_layer()];
        layers[0].weight = 0;
        layers[0].x = f32::NAN;
        layers[1].w = -5.0;
        layers[1].h = f32::INFINITY;
        layers[2].y = f32::NEG_INFINITY;
        layers[2].weight = 0;

        sanitize_layers(&mut layers);

        for layer in &layers {
            assert!(layer.weight >= 1, "weight nunca pode ser 0");
            assert!(layer.x.is_finite());
            assert!(layer.y.is_finite());
            assert!(layer.w.is_finite() && layer.w >= 0.0);
            assert!(layer.h.is_finite() && layer.h >= 0.0);
        }
        assert_eq!(layers[0].x, 0.0);
        assert_eq!(layers[0].weight, 1);
        assert_eq!(layers[1].w, 0.0);
        assert_eq!(layers[1].h, 0.0);
        assert_eq!(layers[2].y, 0.0);
        assert_eq!(layers[2].weight, 1);
    }

    #[test]
    fn default_weight_is_never_zero() {
        assert!(default_weight() >= 1);
    }

    #[test]
    fn deserialize_without_weight_uses_default() {
        let json = r#"{"id":"a","label":"A","enabled":true,"x":1.0,"y":2.0,"w":10.0,"h":20.0,"kind":"Clock"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("JSON de camada válido");
        assert!(layer.weight >= 1, "default do serde não pode ser 0");
        assert_eq!(layer.weight, default_weight());
        assert_eq!(layer.x, 1.0);
        assert_eq!(layer.y, 2.0);
        assert_eq!(layer.w, 10.0);
        assert_eq!(layer.h, 20.0);
    }

    #[test]
    fn deserialize_zero_weight_is_clamped_to_one() {
        let json = r#"{"id":"a","label":"A","enabled":true,"x":1.0,"y":2.0,"w":10.0,"h":20.0,"weight":0,"kind":"Clock"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("JSON de camada válido");
        assert_eq!(layer.weight, 1);
    }

    #[test]
    fn deserialize_negative_wh_is_clamped_to_zero() {
        let json = r#"{"id":"a","label":"A","enabled":true,"x":1.0,"y":2.0,"w":-4.0,"h":-9.0,"kind":"Clock"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("JSON de camada válido");
        assert_eq!(layer.w, 0.0);
        assert_eq!(layer.h, 0.0);
    }

    #[test]
    fn deserialize_valid_weight_is_preserved() {
        let json = r#"{"id":"a","label":"A","enabled":true,"x":1.0,"y":2.0,"w":10.0,"h":20.0,"weight":5,"kind":"Clock"}"#;
        let layer: LcdLayer = serde_json::from_str(json).expect("JSON de camada válido");
        assert_eq!(layer.weight, 5);
    }

    #[test]
    fn preset_layers_have_no_zero_weight() {
        for preset in [
            LcdLayoutPreset::FullDashboard,
            LcdLayoutPreset::MinimalLarge,
            LcdLayoutPreset::MediaWeather,
        ] {
            let layers = preset.build_layers();
            assert!(!layers.is_empty());
            for layer in &layers {
                assert!(layer.weight >= 1, "preset {:?} gerou weight 0", preset);
                assert!(layer.x.is_finite() && layer.y.is_finite());
                assert!(layer.w.is_finite() && layer.h.is_finite());
            }
        }
    }
}

impl LcdSceneConfig {
    /// Normaliza as camadas do cenário logo após o carregamento de config.
    ///
    /// - `weight` nunca é `0` (mínimo `1`).
    /// - `x`/`y` não-finitos viram `0.0`.
    /// - `w`/`h` não-finitos ou negativos viram `0.0`.
    pub fn sanitize_layers(&mut self) {
        sanitize_layers(&mut self.layers);
    }
}

#[cfg(test)]
mod sanitize_layers_tests {
    use super::*;

    /// Camada mínima determinística para testes de sanitização.
    fn mk_layer(x: f32, y: f32, w: f32, h: f32, weight: u8) -> LcdLayer {
        LcdLayer {
            id: "camada-teste".to_string(),
            label: "Camada de Teste".to_string(),
            enabled: true,
            x,
            y,
            w,
            h,
            weight,
            row_pref: ModuleRow::Auto,
            kind: LcdLayerKind::Clock,
        }
    }

    #[test]
    fn sanitize_zero_weight_becomes_one() {
        let mut layers = vec![mk_layer(10.0, 20.0, 30.0, 40.0, 0)];
        sanitize_layers(&mut layers);
        assert_eq!(layers[0].weight, 1);
        // Geometria válida não deve ser tocada.
        assert_eq!(layers[0].x, 10.0);
        assert_eq!(layers[0].y, 20.0);
        assert_eq!(layers[0].w, 30.0);
        assert_eq!(layers[0].h, 40.0);
    }

    #[test]
    fn sanitize_non_finite_xy_becomes_zero() {
        let mut layers = vec![
            mk_layer(f32::NAN, f32::NAN, 12.0, 12.0, 1),
            mk_layer(f32::INFINITY, f32::NEG_INFINITY, 12.0, 12.0, 1),
        ];
        sanitize_layers(&mut layers);
        assert_eq!(layers[0].x, 0.0);
        assert_eq!(layers[0].y, 0.0);
        assert_eq!(layers[1].x, 0.0);
        assert_eq!(layers[1].y, 0.0);
        for l in &layers {
            assert!(l.x.is_finite(), "x não-finito após sanitização");
            assert!(l.y.is_finite(), "y não-finito após sanitização");
        }
    }

    #[test]
    fn sanitize_non_finite_or_negative_wh_becomes_zero() {
        let mut layers = vec![
            mk_layer(4.0, 4.0, f32::NAN, f32::NAN, 1),
            mk_layer(4.0, 4.0, f32::INFINITY, f32::NEG_INFINITY, 1),
            mk_layer(4.0, 4.0, -8.0, -16.0, 1),
        ];
        sanitize_layers(&mut layers);
        for l in &layers {
            assert_eq!(l.w, 0.0);
            assert_eq!(l.h, 0.0);
            assert!(l.w.is_finite() && l.h.is_finite());
        }
    }

    #[test]
    fn sanitize_keeps_finite_positive_values_intact() {
        let mut layers = vec![mk_layer(12.5, 240.25, 304.0, 186.75, 3)];
        let before = layers[0].clone();
        sanitize_layers(&mut layers);
        assert_eq!(layers[0].x, before.x);
        assert_eq!(layers[0].y, before.y);
        assert_eq!(layers[0].w, before.w);
        assert_eq!(layers[0].h, before.h);
        assert_eq!(layers[0].weight, 3);
        assert_eq!(layers[0].x, 12.5);
        assert_eq!(layers[0].y, 240.25);
        assert_eq!(layers[0].w, 304.0);
        assert_eq!(layers[0].h, 186.75);
    }

    #[test]
    fn build_layers_presets_have_no_zero_weight_or_non_finite_geometry() {
        for preset in [
            LcdLayoutPreset::FullDashboard,
            LcdLayoutPreset::MinimalLarge,
            LcdLayoutPreset::MediaWeather,
        ] {
            let layers = preset.build_layers();
            assert!(!layers.is_empty(), "preset {:?} sem camadas", preset);
            for l in &layers {
                assert!(
                    l.weight >= 1,
                    "preset {:?} camada {} com peso 0",
                    preset,
                    l.id
                );
                assert!(
                    l.x.is_finite() && l.y.is_finite(),
                    "preset {:?} camada {} com x/y não-finito",
                    preset,
                    l.id
                );
                assert!(
                    l.w.is_finite() && l.h.is_finite(),
                    "preset {:?} camada {} com w/h não-finito",
                    preset,
                    l.id
                );
                assert!(
                    l.x >= 0.0 && l.y >= 0.0 && l.w >= 0.0 && l.h >= 0.0,
                    "preset {:?} camada {} com geometria negativa",
                    preset,
                    l.id
                );
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LcdLayoutPreset {
    #[default]
    FullDashboard,
    MinimalLarge,
    MediaWeather,
}

impl LcdLayoutPreset {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::FullDashboard => "Painel Completo",
            Self::MinimalLarge => "Minimalista Grande",
            Self::MediaWeather => "Mídia & Clima",
        }
    }

    /// Constrói as camadas do preset já saneadas (peso mínimo `1` e geometria finita),
    /// garantindo que nenhum caminho de construção em código produza `weight == 0`.
    pub fn build_layers(self) -> Vec<LcdLayer> {
        let mut layers = self.build_layers_raw();
        sanitize_layers(&mut layers);
        layers
    }

    fn build_layers_raw(self) -> Vec<LcdLayer> {
        let mk = |id: &str,
                  label: &str,
                  enabled: bool,
                  x: f32,
                  y: f32,
                  w: f32,
                  h: f32,
                  weight: u8,
                  kind: LcdLayerKind| LcdLayer {
            id: id.to_string(),
            label: label.to_string(),
            enabled,
            x,
            y,
            w,
            h,
            weight,
            row_pref: ModuleRow::Auto,
            kind,
        };
        match self {
            Self::FullDashboard => vec![
                mk(
                    "clock",
                    "Relógio (RELÓGIO.EXE)",
                    true,
                    12.0,
                    12.0,
                    304.0,
                    252.0,
                    1,
                    LcdLayerKind::Clock,
                ),
                mk(
                    "hero_cpu",
                    "CPU (CPU.SYS)",
                    true,
                    328.0,
                    12.0,
                    304.0,
                    252.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::CpuTemp,
                        secondary: Some(LcdMetric::CpuUsage),
                        show_bar: true,
                    },
                ),
                mk(
                    "hero_gpu",
                    "GPU (GPU.SYS)",
                    true,
                    644.0,
                    12.0,
                    304.0,
                    252.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::GpuTemp,
                        secondary: Some(LcdMetric::GpuUsage),
                        show_bar: true,
                    },
                ),
                mk(
                    "media",
                    "Mídia (MEDIA.EXE)",
                    true,
                    12.0,
                    278.0,
                    468.0,
                    186.0,
                    2,
                    LcdLayerKind::MediaNowPlaying,
                ),
                mk(
                    "weather",
                    "Clima (CLIMA.EXE)",
                    true,
                    492.0,
                    278.0,
                    222.0,
                    186.0,
                    1,
                    LcdLayerKind::Weather,
                ),
                mk(
                    "bar_ram",
                    "Memória (RAM.SYS)",
                    true,
                    726.0,
                    278.0,
                    222.0,
                    186.0,
                    1,
                    LcdLayerKind::Bar {
                        metric: LcdMetric::RamUsage,
                    },
                ),
                mk(
                    "gif_tile",
                    "GIF / Animação (GIF.EXE)",
                    false,
                    12.0,
                    278.0,
                    222.0,
                    186.0,
                    1,
                    LcdLayerKind::GifTile {
                        path: String::new(),
                    },
                ),
            ],
            Self::MinimalLarge => vec![
                mk(
                    "hero_cpu",
                    "CPU (CPU.SYS)",
                    true,
                    14.0,
                    14.0,
                    458.0,
                    274.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::CpuTemp,
                        secondary: Some(LcdMetric::CpuUsage),
                        show_bar: true,
                    },
                ),
                mk(
                    "hero_gpu",
                    "GPU (GPU.SYS)",
                    true,
                    488.0,
                    14.0,
                    458.0,
                    274.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::GpuTemp,
                        secondary: Some(LcdMetric::GpuUsage),
                        show_bar: true,
                    },
                ),
                mk(
                    "clock",
                    "Relógio (RELÓGIO.EXE)",
                    true,
                    14.0,
                    304.0,
                    458.0,
                    160.0,
                    1,
                    LcdLayerKind::Clock,
                ),
                mk(
                    "bar_ram",
                    "Memória (RAM.SYS)",
                    true,
                    488.0,
                    304.0,
                    458.0,
                    160.0,
                    1,
                    LcdLayerKind::Bar {
                        metric: LcdMetric::RamUsage,
                    },
                ),
                mk(
                    "gif_tile",
                    "GIF / Animação (GIF.EXE)",
                    false,
                    14.0,
                    14.0,
                    222.0,
                    186.0,
                    1,
                    LcdLayerKind::GifTile {
                        path: String::new(),
                    },
                ),
            ],
            Self::MediaWeather => vec![
                mk(
                    "media",
                    "Mídia (MEDIA.EXE)",
                    true,
                    14.0,
                    14.0,
                    492.0,
                    450.0,
                    2,
                    LcdLayerKind::MediaNowPlaying,
                ),
                mk(
                    "clock",
                    "Relógio (RELÓGIO.EXE)",
                    true,
                    522.0,
                    14.0,
                    424.0,
                    164.0,
                    1,
                    LcdLayerKind::Clock,
                ),
                mk(
                    "weather",
                    "Clima (CLIMA.EXE)",
                    true,
                    522.0,
                    194.0,
                    424.0,
                    124.0,
                    1,
                    LcdLayerKind::Weather,
                ),
                mk(
                    "hero_cpu",
                    "CPU (CPU.SYS)",
                    true,
                    522.0,
                    334.0,
                    204.0,
                    130.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::CpuTemp,
                        secondary: Some(LcdMetric::CpuUsage),
                        show_bar: false,
                    },
                ),
                mk(
                    "hero_gpu",
                    "GPU (GPU.SYS)",
                    true,
                    742.0,
                    334.0,
                    204.0,
                    130.0,
                    1,
                    LcdLayerKind::HeroStat {
                        primary: LcdMetric::GpuTemp,
                        secondary: Some(LcdMetric::GpuUsage),
                        show_bar: false,
                    },
                ),
                mk(
                    "gif_tile",
                    "GIF / Animação (GIF.EXE)",
                    false,
                    14.0,
                    14.0,
                    222.0,
                    186.0,
                    1,
                    LcdLayerKind::GifTile {
                        path: String::new(),
                    },
                ),
            ],
        }
    }
}

/// Algoritmo determinístico Zero-Hole de auto-reflow para canvas 2:1 (960×480).
/// Retorna `(índice_original_em_layers, x, y, w, h)` para cada camada habilitada,
/// garantindo margem de 12 px, gap de 12 px e folga de 5 px para sombra dura.
pub fn compute_adaptive_rects(
    layers: &[LcdLayer],
    canvas_w: f32,
    canvas_h: f32,
) -> Vec<(usize, f32, f32, f32, f32)> {
    let active: Vec<(usize, &LcdLayer)> = layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.enabled)
        .collect();
    let n = active.len();
    if n == 0 {
        return Vec::new();
    }

    let margin = 12.0_f32;
    let gap = 12.0_f32;
    let shadow = 5.0_f32;
    let usable_w = (canvas_w - margin * 2.0 - shadow).max(40.0);
    let usable_h = (canvas_h - margin * 2.0 - shadow).max(40.0);
    let mut out = Vec::with_capacity(n);

    if n == 1 {
        out.push((active[0].0, margin, margin, usable_w, usable_h));
        return out;
    }

    let w_of = |l: &LcdLayer| f32::from(l.weight.clamp(1, 3));

    if n == 2 {
        let sum = w_of(active[0].1) + w_of(active[1].1);
        let w0 = ((usable_w - gap) * (w_of(active[0].1) / sum)).round();
        let w1 = (usable_w - gap - w0).max(20.0);
        out.push((active[0].0, margin, margin, w0, usable_h));
        out.push((active[1].0, margin + w0 + gap, margin, w1, usable_h));
        return out;
    }

    if n == 3
        && let Some(hero_pos) = active
            .iter()
            .position(|(_, l)| l.weight >= 2 && l.row_pref == ModuleRow::Auto)
    {
        let hero = active[hero_pos];
        let others: Vec<(usize, &LcdLayer)> = active
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != hero_pos)
            .map(|(_, pair)| *pair)
            .collect();
        let left_w = ((usable_w - gap) * 0.52).round();
        let right_w = (usable_w - gap - left_w).max(20.0);
        let rh = ((usable_h - gap) * 0.5).round();
        out.push((hero.0, margin, margin, left_w, usable_h));
        out.push((others[0].0, margin + left_w + gap, margin, right_w, rh));
        out.push((
            others[1].0,
            margin + left_w + gap,
            margin + rh + gap,
            right_w,
            (usable_h - gap - rh).max(20.0),
        ));
        return out;
    }

    if n == 3 {
        let sum: f32 = active.iter().map(|(_, l)| w_of(l)).sum();
        let avail_w = usable_w - gap * 2.0;
        let mut x = margin;
        for (idx, (orig_i, l)) in active.iter().enumerate() {
            let w = if idx + 1 == 3 {
                (margin + usable_w - x).max(20.0)
            } else {
                (avail_w * (w_of(l) / sum)).round()
            };
            out.push((*orig_i, x, margin, w, usable_h));
            x += w + gap;
        }
        return out;
    }

    // N >= 4: duas linhas respeitando `row_pref` ou divisão equilibrada ceil(N/2) / floor(N/2).
    let has_pref = active.iter().any(|(_, l)| l.row_pref != ModuleRow::Auto);
    let mut top: Vec<(usize, &LcdLayer)> = Vec::new();
    let mut bot: Vec<(usize, &LcdLayer)> = Vec::new();
    if has_pref {
        for pair in active {
            match pair.1.row_pref {
                ModuleRow::Top => top.push(pair),
                ModuleRow::Bottom => bot.push(pair),
                ModuleRow::Auto => {
                    if top.len() <= bot.len() {
                        top.push(pair);
                    } else {
                        bot.push(pair);
                    }
                }
            }
        }
    } else {
        let top_count = n.div_ceil(2);
        top.extend_from_slice(&active[..top_count]);
        bot.extend_from_slice(&active[top_count..]);
    }

    let (top_h, bot_h) = if top.is_empty() || bot.is_empty() {
        (usable_h, usable_h)
    } else {
        let th = ((usable_h - gap) * 0.56).round();
        (th, (usable_h - gap - th).max(20.0))
    };

    let mut pack_row = |row: &[(usize, &LcdLayer)], y: f32, h: f32| {
        if row.is_empty() {
            return;
        }
        let sum: f32 = row.iter().map(|(_, l)| w_of(l)).sum();
        let avail_w = usable_w - gap * (row.len().saturating_sub(1) as f32);
        let mut x = margin;
        for (idx, (orig_i, l)) in row.iter().enumerate() {
            let w = if idx + 1 == row.len() {
                (margin + usable_w - x).max(20.0)
            } else {
                (avail_w * (w_of(l) / sum)).round()
            };
            out.push((*orig_i, x, y, w, h));
            x += w + gap;
        }
    };

    if top.is_empty() {
        pack_row(&bot, margin, bot_h);
    } else if bot.is_empty() {
        pack_row(&top, margin, top_h);
    } else {
        pack_row(&top, margin, top_h);
        pack_row(&bot, margin + top_h + gap, bot_h);
    }

    out
}

fn default_day_start_hour() -> u8 {
    7
}

fn default_night_start_hour() -> u8 {
    19
}

/// Clamp de hora (0..=23) aplicado no ponto único de desserialização.
fn de_sanitize_hour<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <u16 as serde::Deserialize>::deserialize(deserializer)?;
    Ok(raw.min(23) as u8)
}

/// Clamp de `refresh_hz` (1..=60): evita divisão por zero no intervalo de refresh.
fn de_sanitize_hz<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <u16 as serde::Deserialize>::deserialize(deserializer)?;
    Ok(raw.clamp(1, 60) as u8)
}

/// Latitude saneada: NaN/Inf/fora de [-90, 90] caem no default.
pub fn sanitize_weather_lat(v: f64) -> f64 {
    if v.is_finite() && (-90.0..=90.0).contains(&v) {
        v
    } else {
        LcdSceneConfig::default().weather_lat
    }
}

/// Longitude saneada: NaN/Inf/fora de [-180, 180] caem no default.
pub fn sanitize_weather_lon(v: f64) -> f64 {
    if v.is_finite() && (-180.0..=180.0).contains(&v) {
        v
    } else {
        LcdSceneConfig::default().weather_lon
    }
}

fn de_sanitize_lat<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <f64 as serde::Deserialize>::deserialize(deserializer)?;
    Ok(sanitize_weather_lat(raw))
}

fn de_sanitize_lon<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = <f64 as serde::Deserialize>::deserialize(deserializer)?;
    Ok(sanitize_weather_lon(raw))
}

impl LcdSceneConfig {
    /// Saneamento idempotente: garante limites válidos em qualquer caminho de carga.
    pub fn sanitize(&mut self) {
        self.refresh_hz = self.refresh_hz.clamp(1, 60);
        self.day_start_hour = self.day_start_hour.min(23);
        self.night_start_hour = self.night_start_hour.min(23);
        self.weather_lat = sanitize_weather_lat(self.weather_lat);
        self.weather_lon = sanitize_weather_lon(self.weather_lon);
    }

    /// Ponto único de carga: desserializa JSON e aplica o saneamento obrigatório.
    pub fn from_json_str(input: &str) -> Result<Self, serde_json::Error> {
        let mut cfg: Self = serde_json::from_str(input)?;
        cfg.sanitize();
        Ok(cfg)
    }
}

#[cfg(test)]
mod lcd_scene_sanitize_tests {
    use super::*;

    #[test]
    fn json_sane_refresh_hz_horas_e_latitude() {
        let mut base = serde_json::to_value(LcdSceneConfig::default()).expect("serializar default");
        base["refresh_hz"] = serde_json::json!(0);
        base["day_start_hour"] = serde_json::json!(200);
        base["night_start_hour"] = serde_json::json!(200);
        base["weather_lat"] = serde_json::json!(999.0_f64);
        let cfg = LcdSceneConfig::from_json_str(&base.to_string()).expect("json válido");
        assert_eq!(cfg.refresh_hz, 1);
        assert_eq!(cfg.day_start_hour, 23);
        assert_eq!(cfg.night_start_hour, 23);
        assert_eq!(cfg.weather_lat, LcdSceneConfig::default().weather_lat);
    }

    #[test]
    fn nan_e_inf_caem_no_default_sem_propagar() {
        let cfg = LcdSceneConfig::default();
        let mut cfg = LcdSceneConfig {
            refresh_hz: 0,
            ..cfg
        };
        cfg.day_start_hour = 200;
        cfg.weather_lat = f64::INFINITY;
        cfg.weather_lon = f64::NAN;
        cfg.sanitize();
        assert_eq!(cfg.refresh_hz, 1);
        assert_eq!(cfg.day_start_hour, 23);
        assert!(cfg.weather_lat.is_finite());
        assert!(cfg.weather_lon.is_finite());
        assert_eq!(cfg.weather_lat, LcdSceneConfig::default().weather_lat);
        assert_eq!(cfg.weather_lon, LcdSceneConfig::default().weather_lon);
    }
}

/// Versão atual da grade do LCD; versões antigas são atualizadas automaticamente ao carregar.
pub const LCD_LAYOUT_VERSION: u8 = 3;

fn default_lcd_hz() -> u8 {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LcdSceneConfig {
    pub mode: LcdMode,
    #[serde(default)]
    pub layout_version: u8,
    #[serde(default)]
    pub preset: LcdLayoutPreset,
    #[serde(default = "default_true")]
    pub auto_reflow: bool,
    #[serde(default)]
    pub style: Option<LcdStyle>,
    #[serde(default)]
    pub color_cal: LcdColorCalibration,
    pub rotation: LcdRotation,
    pub theme: LcdThemeMode,
    #[serde(
        default = "default_day_start_hour",
        deserialize_with = "de_sanitize_hour"
    )]
    pub day_start_hour: u8,
    #[serde(
        default = "default_night_start_hour",
        deserialize_with = "de_sanitize_hour"
    )]
    pub night_start_hour: u8,
    #[serde(default = "default_lcd_hz", deserialize_with = "de_sanitize_hz")]
    pub refresh_hz: u8,
    pub weather_city: String,
    #[serde(deserialize_with = "de_sanitize_lat")]
    pub weather_lat: f64,
    #[serde(deserialize_with = "de_sanitize_lon")]
    pub weather_lon: f64,
    pub media_show_cover: bool,
    pub playlist: Vec<PlaylistEntry>,
    pub layers: Vec<LcdLayer>,
}

impl Default for LcdSceneConfig {
    fn default() -> Self {
        Self {
            mode: LcdMode::Dashboard,
            layout_version: LCD_LAYOUT_VERSION,
            preset: LcdLayoutPreset::FullDashboard,
            auto_reflow: true,
            style: None,
            color_cal: LcdColorCalibration::default(),
            rotation: LcdRotation::Deg0,
            theme: LcdThemeMode::Night,
            day_start_hour: 7,
            night_start_hour: 19,
            refresh_hz: 15,
            weather_city: "São Paulo".to_string(),
            weather_lat: -23.5505,
            weather_lon: -46.6333,
            media_show_cover: true,
            playlist: vec![
                PlaylistEntry {
                    label: "Painel ao Vivo".to_string(),
                    mode_tag: "dashboard".to_string(),
                    duration_secs: 20,
                },
                PlaylistEntry {
                    label: "Padrão de Teste".to_string(),
                    mode_tag: "test".to_string(),
                    duration_secs: 5,
                },
            ],
            layers: LcdLayoutPreset::FullDashboard.build_layers(),
        }
    }
}

impl LcdSceneConfig {
    /// Caminho padrão em `%LOCALAPPDATA%\RGBCtrlDeck\lcd_scene.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGBCtrlDeck").join("lcd_scene.json")
    }

    pub fn load_or_default(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => {
                let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
                if cfg.layout_version < LCD_LAYOUT_VERSION {
                    // Preserva quais módulos o usuário tinha ligado/desligado (ex.: Mídia off).
                    let old_states: Vec<(String, bool)> = cfg
                        .layers
                        .iter()
                        .map(|l| (l.id.clone(), l.enabled))
                        .collect();
                    let mut upgraded = cfg.preset.build_layers();
                    if cfg.layout_version == 2 && !old_states.is_empty() {
                        for layer in &mut upgraded {
                            if let Some((_, en)) = old_states.iter().find(|(id, _)| id == &layer.id)
                            {
                                layer.enabled = *en;
                            }
                        }
                    }
                    cfg.layers = upgraded;
                    cfg.auto_reflow = true;
                    cfg.layout_version = LCD_LAYOUT_VERSION;
                }
                cfg
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao criar pasta da cena LCD: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Falha ao serializar cena LCD: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Falha ao salvar cena LCD: {e}"))
    }

    /// Normaliza uma hora vinda de JSON para o intervalo valido `0..=23`.
    ///
    /// JSON corrompido pode trazer valores como `200` ou `255`; em vez de panicar
    /// ou produzir uma janela incoerente, o valor e limitado a `23`.
    fn normalize_hour(hour: u8) -> u8 {
        hour.min(23)
    }

    /// Indica se o momento atual deve usar o tema de dia.
    ///
    /// - `Day`/`Night` explicitos mantem o comportamento original (sempre dia/noite).
    /// - `Auto` com `day_start_hour < night_start_hour`: janela dentro do mesmo dia.
    /// - `Auto` com `day_start_hour > night_start_hour`: janela que vira a meia-noite.
    /// - `Auto` com `day_start_hour == night_start_hour`: configuracao degenerada
    ///   (impossivel definir uma janela de dia). Para nao deixar o usuario preso
    ///   permanentemente no modo noite, o caso e tratado como **sempre dia**.
    /// - Horas fora de `0..=23` sao normalizadas por [`Self::normalize_hour`].
    pub fn is_day_now(&self, hour_24: u8) -> bool {
        match self.theme {
            LcdThemeMode::Day => true,
            LcdThemeMode::Night => false,
            LcdThemeMode::Auto => {
                let hour = Self::normalize_hour(hour_24);
                let day_start = Self::normalize_hour(self.day_start_hour);
                let night_start = Self::normalize_hour(self.night_start_hour);
                if day_start == night_start {
                    // Janela degenerada: sem definicao de dia -> nunca "sempre noite".
                    true
                } else if day_start < night_start {
                    hour >= day_start && hour < night_start
                } else {
                    hour >= day_start || hour < night_start
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_scene_fits_960x480_and_no_overlap() {
        let scene = LcdSceneConfig::default();
        assert_eq!(scene.layout_version, LCD_LAYOUT_VERSION);
        assert_eq!(LcdMetric::CpuTemp.label_pt(), "CPU °C");

        for preset in [
            LcdLayoutPreset::FullDashboard,
            LcdLayoutPreset::MinimalLarge,
            LcdLayoutPreset::MediaWeather,
        ] {
            let layers: Vec<_> = preset
                .build_layers()
                .into_iter()
                .filter(|l| l.enabled)
                .collect();
            assert!(!layers.is_empty());
            for (i, a) in layers.iter().enumerate() {
                assert!(a.x >= 0.0 && a.y >= 0.0);
                // Garante espaço para sombra sólida de 5 px dentro de 960×480
                assert!(
                    a.x + a.w + 5.0 <= 960.0 && a.y + a.h + 5.0 <= 480.0,
                    "{preset:?} layer {} excede 960x480 com sombra",
                    a.id
                );
                for b in layers.iter().skip(i + 1) {
                    let overlap_x = a.x < b.x + b.w && a.x + a.w > b.x;
                    let overlap_y = a.y < b.y + b.h && a.y + a.h > b.y;
                    assert!(
                        !(overlap_x && overlap_y),
                        "{preset:?} layers {} e {} se sobrepõem",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    #[test]
    fn legacy_scene_upgrades_to_v3() {
        let legacy = LcdSceneConfig {
            layout_version: 0,
            layers: Vec::new(),
            ..Default::default()
        };
        let path = std::env::temp_dir().join("rgb_ctrldeck_legacy_lcd_test.json");
        legacy.save(&path).unwrap();
        let loaded = LcdSceneConfig::load_or_default(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(loaded.layout_version, LCD_LAYOUT_VERSION);
        assert!(loaded.auto_reflow);
        assert!(loaded.layers.len() >= 6);
        assert!(matches!(
            loaded.layers[1].kind,
            LcdLayerKind::HeroStat {
                primary: LcdMetric::CpuTemp,
                ..
            }
        ));
    }

    #[test]
    fn adaptive_reflow_fills_space_without_overlap() {
        let mut layers = LcdLayoutPreset::FullDashboard.build_layers();
        // Desativa MEDIA.EXE -> linha inferior deve expandir CLIMA e RAM para largura total.
        if let Some(m) = layers.iter_mut().find(|l| l.id == "media") {
            m.enabled = false;
        }
        let rects = compute_adaptive_rects(&layers, 960.0, 480.0);
        assert_eq!(rects.len(), 5);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.1 >= 0.0 && a.2 >= 0.0);
            assert!(a.1 + a.3 + 5.0 <= 960.0 && a.2 + a.4 + 5.0 <= 480.0);
            for b in rects.iter().skip(i + 1) {
                let ox = a.1 < b.1 + b.3 && a.1 + a.3 > b.1;
                let oy = a.2 < b.2 + b.4 && a.2 + a.4 > b.2;
                assert!(!(ox && oy), "Sobreposição entre {a:?} e {b:?}");
            }
        }
        // Na linha inferior (y > 200), os 2 módulos devem somar > 900 px com gap.
        let bottom: Vec<_> = rects.iter().filter(|r| r.2 > 200.0).collect();
        assert_eq!(bottom.len(), 2);
        assert!(bottom[0].3 > 430.0 && bottom[1].3 > 430.0);
    }

    #[test]
    fn rotation_and_auto_theme() {
        assert_eq!(LcdRotation::from_degrees(90).unwrap(), LcdRotation::Deg90);
        assert!(LcdRotation::from_degrees(45).is_err());

        let scene = LcdSceneConfig {
            theme: LcdThemeMode::Auto,
            day_start_hour: 7,
            night_start_hour: 19,
            ..Default::default()
        };
        assert!(scene.is_day_now(12));
        assert!(!scene.is_day_now(22));
    }

    #[test]
    fn auto_theme_wrap_equal_and_corrupt_hours() {
        // Ramo sem virada: dia 7h -> noite 19h.
        let plain = LcdSceneConfig {
            theme: LcdThemeMode::Auto,
            day_start_hour: 7,
            night_start_hour: 19,
            ..Default::default()
        };
        assert!(plain.is_day_now(7));
        assert!(plain.is_day_now(18));
        assert!(!plain.is_day_now(19));
        assert!(!plain.is_day_now(6));

        // Ramo de virada (meia-noite): dia 20h -> noite 6h.
        let wrap = LcdSceneConfig {
            theme: LcdThemeMode::Auto,
            day_start_hour: 20,
            night_start_hour: 6,
            ..Default::default()
        };
        assert!(wrap.is_day_now(20));
        assert!(wrap.is_day_now(23));
        assert!(wrap.is_day_now(0));
        assert!(wrap.is_day_now(5));
        assert!(!wrap.is_day_now(6));
        assert!(!wrap.is_day_now(19));

        // Horas iguais: configuracao degenerada nunca pode virar "sempre noite".
        let equal = LcdSceneConfig {
            theme: LcdThemeMode::Auto,
            day_start_hour: 9,
            night_start_hour: 9,
            ..Default::default()
        };
        for h in 0..=23u8 {
            assert!(equal.is_day_now(h), "hora {h} deveria cair em dia");
        }

        // Horas corrompidas vindas do JSON nao podem panicar.
        let corrupt = LcdSceneConfig {
            theme: LcdThemeMode::Auto,
            day_start_hour: 200,
            night_start_hour: 255,
            ..Default::default()
        };
        assert!(corrupt.is_day_now(255));
        assert!(corrupt.is_day_now(12));
        assert!(wrap.is_day_now(255));

        // Modos explicitos permanecem inalterados.
        let day = LcdSceneConfig {
            theme: LcdThemeMode::Day,
            day_start_hour: 20,
            night_start_hour: 6,
            ..Default::default()
        };
        assert!(day.is_day_now(3));
        let night = LcdSceneConfig {
            theme: LcdThemeMode::Night,
            day_start_hour: 20,
            night_start_hour: 6,
            ..Default::default()
        };
        assert!(!night.is_day_now(3));
    }

    #[test]
    fn mode_tag_roundtrip() {
        assert_eq!(LcdMode::from_tag("dashboard"), Some(LcdMode::Dashboard));
        assert_eq!(LcdMode::from_tag("test"), Some(LcdMode::TestPattern));
        assert_eq!(
            LcdMode::from_tag("gif:a.gif"),
            Some(LcdMode::AnimatedGif {
                path: "a.gif".to_string()
            })
        );
    }
}
