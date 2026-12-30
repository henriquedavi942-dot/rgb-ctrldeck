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

    pub fn from_tag(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.eq_ignore_ascii_case("test") {
            Some(Self::TestPattern)
        } else if trimmed.eq_ignore_ascii_case("dashboard") {
            Some(Self::Dashboard)
        } else if let Some(path) = trimmed.strip_prefix("image:") {
            Some(Self::StaticImage {
                path: path.to_string(),
            })
        } else if let Some(path) = trimmed.strip_prefix("gif:") {
            Some(Self::AnimatedGif {
                path: path.to_string(),
            })
        } else {
            trimmed.strip_prefix("mjpeg:").map(|path| Self::MjpegVideo {
                path: path.to_string(),
            })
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

    pub fn from_degrees(deg: u16) -> Result<Self, String> {
        match deg % 360 {
            0 => Ok(Self::Deg0),
            90 => Ok(Self::Deg90),
            180 => Ok(Self::Deg180),
            270 => Ok(Self::Deg270),
            other => Err(format!(
                "Rotação inválida: {other}°. Use 0, 90, 180 ou 270."
            )),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LcdLayer {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default = "default_weight")]
    pub weight: u8,
    #[serde(default)]
    pub row_pref: ModuleRow,
    pub kind: LcdLayerKind,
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

    pub fn build_layers(self) -> Vec<LcdLayer> {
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
    pub day_start_hour: u8,
    pub night_start_hour: u8,
    #[serde(default = "default_lcd_hz")]
    pub refresh_hz: u8,
    pub weather_city: String,
    pub weather_lat: f64,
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
    /// Caminho padrão em `%LOCALAPPDATA%\RGB95\lcd_scene.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGB95").join("lcd_scene.json")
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

    pub fn is_day_now(&self, hour_24: u8) -> bool {
        match self.theme {
            LcdThemeMode::Day => true,
            LcdThemeMode::Night => false,
            LcdThemeMode::Auto => {
                if self.day_start_hour <= self.night_start_hour {
                    hour_24 >= self.day_start_hour && hour_24 < self.night_start_hour
                } else {
                    hour_24 >= self.day_start_hour || hour_24 < self.night_start_hour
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
        let path = std::env::temp_dir().join("rgb95_legacy_lcd_test.json");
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
