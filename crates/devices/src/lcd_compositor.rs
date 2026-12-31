//! Compositor gráfico do LCD Jungle Leopard (960×480) usando `tiny-skia` e `ab_glyph`.
//! Design **Neo-Brutalismo Windows 95** espelhando 1:1 as paletas de `rgb-ctrldeck-ui`
//! (`SoftDark` à noite / `Classic95` de dia), com janelas grossas, sombra sólida de 5 px,
//! barras segmentadas Win95 e tipografia gigante legível de longe (1,5–2 m).

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, GenericImageView, ImageDecoder};
use rgb_ctrldeck_core::{
    LcdColorCalibration, LcdLayerKind, LcdMetric, LcdRotation, LcdSceneConfig, LcdStyle,
    compute_adaptive_rects,
};
use rgb_ctrldeck_sensors::{MediaSnapshot, TelemetrySnapshot, WeatherSnapshot};
use tiny_skia::{Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

const PIXELIFY_TTF: &[u8] = include_bytes!("../../ui/assets/fonts/PixelifySans-Variable.ttf");
const IBM_PLEX_TTF: &[u8] = include_bytes!("../../ui/assets/fonts/IBMPlexSans-Regular.ttf");
const MONO_TTF: &[u8] = include_bytes!("../../ui/assets/fonts/ShareTechMono-Regular.ttf");
const FAITHFUL_REGULAR_OTF: &[u8] = include_bytes!("../../ui/assets/fonts/Faithful32xRegular.otf");
const FAITHFUL_SEMIBOLD_OTF: &[u8] =
    include_bytes!("../../ui/assets/fonts/Faithful32xSemibold.otf");

const MAX_GIF_FRAMES: usize = 90;
const MAX_GIF_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_GIF_DIM: u32 = 2048;
const MAX_GIF_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MJPEG_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MJPEG_FRAMES: usize = 600;

pub struct DashboardInput<'a> {
    pub scene: &'a LcdSceneConfig,
    pub telemetry: &'a TelemetrySnapshot,
    pub weather: Option<&'a WeatherSnapshot>,
    pub media: Option<&'a MediaSnapshot>,
    pub hour_24: u8,
    pub minute: u8,
    pub second: u8,
    pub gif_tick: u64,
    pub gif_tiles: Option<&'a HashMap<String, Vec<AnimatedFrame>>>,
    pub anim_phase: f32,
}

#[derive(Clone, Copy)]
struct Palette {
    bg: [u8; 3],
    card: [u8; 3],
    navy: [u8; 3],
    title_text: [u8; 3],
    border: [u8; 3],
    shadow: [u8; 3],
    bevel: [u8; 3],
    chrome_btn: [u8; 3],
    text: [u8; 3],
    muted: [u8; 3],
    cyan: [u8; 3],
    yellow: [u8; 3],
    magenta: [u8; 3],
    emerald: [u8; 3],
    track: [u8; 3],
    has_chrome: bool,
    is_light: bool,
}

fn palette_for_style(style: LcdStyle) -> Palette {
    match style {
        LcdStyle::Win95Classic => Palette {
            bg: [0xC0, 0xC0, 0xC0],
            card: [0xFF, 0xFF, 0xFF],
            navy: [0x00, 0x00, 0x80],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0xFF, 0xFF, 0xFF],
            chrome_btn: [0xC0, 0xC0, 0xC0],
            text: [0x00, 0x00, 0x00],
            muted: [0x3A, 0x3D, 0x42],
            cyan: [0x00, 0x00, 0x80],
            yellow: [0xFF, 0xD4, 0x00],
            magenta: [0xD8, 0x1B, 0x60],
            emerald: [0x04, 0x78, 0x57],
            track: [0xD8, 0xD8, 0xD8],
            has_chrome: true,
            is_light: true,
        },
        LcdStyle::Win95SoftDark => Palette {
            bg: [0x3A, 0x3D, 0x42],
            card: [0x25, 0x28, 0x2C],
            navy: [0x1A, 0x2B, 0x6D],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0x64, 0x69, 0x70],
            chrome_btn: [0x3A, 0x3D, 0x42],
            text: [0xF2, 0xF2, 0xF2],
            muted: [0xB8, 0xBE, 0xC7],
            cyan: [0x38, 0xBD, 0xF8],
            yellow: [0xFF, 0xD4, 0x00],
            magenta: [0xFF, 0x3E, 0xA5],
            emerald: [0x4A, 0xDE, 0x80],
            track: [0x15, 0x18, 0x1C],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::Win95Beige => Palette {
            bg: [0xDD, 0xD3, 0xBA],
            card: [0xF5, 0xEF, 0xE0],
            navy: [0x23, 0x39, 0x5B],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0xFA, 0xF6, 0xEB],
            chrome_btn: [0xDD, 0xD3, 0xBA],
            text: [0x1A, 0x16, 0x12],
            muted: [0x4E, 0x46, 0x3B],
            cyan: [0x23, 0x39, 0x5B],
            yellow: [0xC9, 0x7A, 0x16],
            magenta: [0xB8, 0x32, 0x5A],
            emerald: [0x1B, 0x7A, 0x4B],
            track: [0xC8, 0xBE, 0xA4],
            has_chrome: true,
            is_light: true,
        },
        LcdStyle::CyberPhosphor => Palette {
            bg: [0x12, 0x14, 0x17],
            card: [0x1A, 0x1E, 0x22],
            navy: [0x1D, 0x3B, 0x2A],
            title_text: [0x4A, 0xDE, 0x80],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0x2D, 0x5A, 0x3F],
            chrome_btn: [0x1A, 0x1E, 0x22],
            text: [0x4A, 0xDE, 0x80],
            muted: [0x7D, 0xA8, 0x8C],
            cyan: [0x34, 0xD3, 0x99],
            yellow: [0xFF, 0xB0, 0x00],
            magenta: [0x4A, 0xDE, 0x80],
            emerald: [0x4A, 0xDE, 0x80],
            track: [0x0D, 0x10, 0x0F],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::BrutalMinimal => Palette {
            bg: [0xEC, 0xE7, 0xDC],
            card: [0xFF, 0xFF, 0xFF],
            navy: [0x00, 0x00, 0x00],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0xFF, 0xFF, 0xFF],
            chrome_btn: [0xFF, 0xFF, 0xFF],
            text: [0x00, 0x00, 0x00],
            muted: [0x44, 0x44, 0x44],
            cyan: [0x00, 0x00, 0x00],
            yellow: [0xFF, 0xD4, 0x00],
            magenta: [0xFF, 0x3E, 0xA5],
            emerald: [0x04, 0x78, 0x57],
            track: [0xE5, 0xE0, 0xD5],
            has_chrome: false,
            is_light: true,
        },
        LcdStyle::OledPure => Palette {
            bg: [0x00, 0x00, 0x00],
            card: [0x08, 0x09, 0x0C],
            navy: [0x00, 0x00, 0x00],
            title_text: [0xF8, 0xFA, 0xFC],
            border: [0x2A, 0x2F, 0x3A],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0x3A, 0x41, 0x52],
            chrome_btn: [0x14, 0x17, 0x1E],
            text: [0xF8, 0xFA, 0xFC],
            muted: [0x94, 0xA3, 0xB8],
            cyan: [0x38, 0xBD, 0xF8],
            yellow: [0xFF, 0xD4, 0x00],
            magenta: [0xFF, 0x3E, 0xA5],
            emerald: [0x4A, 0xDE, 0x80],
            track: [0x14, 0x17, 0x1E],
            has_chrome: false,
            is_light: false,
        },
        LcdStyle::Synthwave84 => Palette {
            bg: [0x0D, 0x06, 0x1A],
            card: [0x1B, 0x0D, 0x33],
            navy: [0x3B, 0x12, 0x5E],
            title_text: [0x00, 0xF0, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0x7E, 0x22, 0xCE],
            chrome_btn: [0x2B, 0x10, 0x4A],
            text: [0xF8, 0xFA, 0xFC],
            muted: [0xC4, 0xB5, 0xFD],
            cyan: [0x00, 0xF0, 0xFF],
            yellow: [0xFF, 0xB8, 0x00],
            magenta: [0xFF, 0x2A, 0x85],
            emerald: [0x2D, 0xF0, 0xA8],
            track: [0x11, 0x07, 0x22],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::NordicFrost => Palette {
            bg: [0x2E, 0x34, 0x40],
            card: [0x3B, 0x42, 0x52],
            navy: [0x43, 0x4C, 0x5E],
            title_text: [0xEC, 0xEF, 0xF4],
            border: [0x1E, 0x22, 0x2A],
            shadow: [0x18, 0x1B, 0x22],
            bevel: [0x5E, 0x81, 0xAC],
            chrome_btn: [0x4C, 0x56, 0x6A],
            text: [0xEC, 0xEF, 0xF4],
            muted: [0xD8, 0xDE, 0xE9],
            cyan: [0x88, 0xC0, 0xD0],
            yellow: [0xEB, 0xCB, 0x8B],
            magenta: [0xEF, 0x9A, 0x9A],
            emerald: [0xA3, 0xBE, 0x8C],
            track: [0x24, 0x29, 0x33],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::TacticalPip => Palette {
            bg: [0x09, 0x11, 0x0A],
            card: [0x10, 0x1E, 0x13],
            navy: [0x16, 0x30, 0x1B],
            title_text: [0x39, 0xFF, 0x14],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0x2A, 0x62, 0x34],
            chrome_btn: [0x14, 0x26, 0x18],
            text: [0x39, 0xFF, 0x14],
            muted: [0x86, 0xEF, 0xAC],
            cyan: [0x4A, 0xDE, 0x80],
            yellow: [0xFF, 0xB0, 0x00],
            magenta: [0xFF, 0x5E, 0x3A],
            emerald: [0x39, 0xFF, 0x14],
            track: [0x07, 0x0D, 0x08],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::EditorialPaper => Palette {
            bg: [0xF4, 0xF1, 0xEA],
            card: [0xFF, 0xFF, 0xFF],
            navy: [0x11, 0x11, 0x11],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x11, 0x11, 0x11],
            shadow: [0x11, 0x11, 0x11],
            bevel: [0xFF, 0xFF, 0xFF],
            chrome_btn: [0xF4, 0xF1, 0xEA],
            text: [0x11, 0x11, 0x11],
            muted: [0x4B, 0x55, 0x63],
            cyan: [0x1D, 0x4E, 0xD8],
            yellow: [0xB4, 0x53, 0x09],
            magenta: [0xC1, 0x12, 0x1F],
            emerald: [0x04, 0x78, 0x57],
            track: [0xE5, 0xE1, 0xD6],
            has_chrome: false,
            is_light: true,
        },
        LcdStyle::CockpitRacing => Palette {
            bg: [0x0E, 0x0F, 0x12],
            card: [0x18, 0x1B, 0x22],
            navy: [0xE1, 0x06, 0x00],
            title_text: [0xFF, 0xFF, 0xFF],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0xFF, 0x4D, 0x45],
            chrome_btn: [0x26, 0x2A, 0x33],
            text: [0xFF, 0xFF, 0xFF],
            muted: [0xC5, 0xCB, 0xD6],
            cyan: [0x38, 0xBD, 0xF8],
            yellow: [0xFF, 0xD0, 0x00],
            magenta: [0xE1, 0x06, 0x00],
            emerald: [0x22, 0xC5, 0x5E],
            track: [0x0B, 0x0C, 0x0F],
            has_chrome: true,
            is_light: false,
        },
        LcdStyle::NixieTube => Palette {
            bg: [0x16, 0x10, 0x0C],
            card: [0x21, 0x17, 0x11],
            navy: [0x3D, 0x26, 0x14],
            title_text: [0xFF, 0xB8, 0x6C],
            border: [0x8A, 0x5A, 0x2B],
            shadow: [0x08, 0x05, 0x03],
            bevel: [0xC4, 0x8A, 0x47],
            chrome_btn: [0x2E, 0x1F, 0x14],
            text: [0xFF, 0xD6, 0xA0],
            muted: [0xC4, 0x9B, 0x72],
            cyan: [0xFF, 0x9E, 0x3D],
            yellow: [0xFF, 0x8C, 0x24],
            magenta: [0xFF, 0x5E, 0x3A],
            emerald: [0xFF, 0xB7, 0x4D],
            track: [0x12, 0x0B, 0x08],
            has_chrome: false,
            is_light: false,
        },
        LcdStyle::MatrixRain => Palette {
            bg: [0x03, 0x0A, 0x05],
            card: [0x07, 0x15, 0x0B],
            navy: [0x0D, 0x2E, 0x16],
            title_text: [0x86, 0xEF, 0xAC],
            border: [0x22, 0xC5, 0x5E],
            shadow: [0x02, 0x08, 0x04],
            bevel: [0x4A, 0xDE, 0x80],
            chrome_btn: [0x0B, 0x24, 0x12],
            text: [0xDC, 0xFC, 0xE7],
            muted: [0x6E, 0xD6, 0x96],
            cyan: [0x34, 0xD3, 0x99],
            yellow: [0x86, 0xEF, 0xAC],
            magenta: [0x4A, 0xDE, 0x80],
            emerald: [0x22, 0xC5, 0x5E],
            track: [0x04, 0x10, 0x07],
            has_chrome: false,
            is_light: false,
        },
        LcdStyle::VaporMac => Palette {
            bg: [0xB9, 0xB9, 0xB9],
            card: [0xFF, 0xFF, 0xFF],
            navy: [0x11, 0x11, 0x11],
            title_text: [0x00, 0x00, 0x00],
            border: [0x00, 0x00, 0x00],
            shadow: [0x00, 0x00, 0x00],
            bevel: [0xFF, 0xFF, 0xFF],
            chrome_btn: [0xEE, 0xEE, 0xEE],
            text: [0x00, 0x00, 0x00],
            muted: [0x40, 0x40, 0x40],
            cyan: [0x00, 0x00, 0x00],
            yellow: [0x00, 0x00, 0x00],
            magenta: [0x33, 0x33, 0x33],
            emerald: [0x11, 0x11, 0x11],
            track: [0xE5, 0xE5, 0xE5],
            has_chrome: true,
            is_light: true,
        },
        LcdStyle::CyberDeck => Palette {
            bg: [0x08, 0x0D, 0x16],
            card: [0x0E, 0x18, 0x28],
            navy: [0x0E, 0x74, 0x90],
            title_text: [0xE0, 0xF2, 0xFE],
            border: [0x22, 0xD3, 0xEE],
            shadow: [0x03, 0x06, 0x0C],
            bevel: [0x67, 0xE8, 0xF9],
            chrome_btn: [0x12, 0x23, 0x3A],
            text: [0xF0, 0xF9, 0xFF],
            muted: [0x93, 0xC5, 0xFD],
            cyan: [0x22, 0xD3, 0xEE],
            yellow: [0xFB, 0xBF, 0x24],
            magenta: [0xF4, 0x3F, 0x5E],
            emerald: [0x34, 0xD3, 0x99],
            track: [0x08, 0x11, 0x1E],
            has_chrome: false,
            is_light: false,
        },
        LcdStyle::LoFiPixel => Palette {
            bg: [0x2D, 0x23, 0x2E],
            card: [0xF1, 0xE3, 0xD3],
            navy: [0x9B, 0x50, 0x4C],
            title_text: [0xFF, 0xF5, 0xEB],
            border: [0x3B, 0x28, 0x2E],
            shadow: [0x1B, 0x13, 0x1C],
            bevel: [0xFF, 0xF5, 0xEB],
            chrome_btn: [0xE0, 0xC6, 0xB4],
            text: [0x2B, 0x1E, 0x24],
            muted: [0x6B, 0x4C, 0x4F],
            cyan: [0x2D, 0x6A, 0x6E],
            yellow: [0xB4, 0x53, 0x09],
            magenta: [0x9D, 0x2B, 0x48],
            emerald: [0x2E, 0x6F, 0x40],
            track: [0xDF, 0xCC, 0xB8],
            has_chrome: true,
            is_light: true,
        },
    }
}

/// Aplica calibração rápida em-lugar (LUT 256 entradas: corte de preto, gamma, ganho RGB e saturação Rec.709)
/// otimizada para compensar o backlight frio e contraste elevado do painel `TXW818-ST7701S`.
pub fn apply_color_calibration_rgb(rgb: &mut [u8], cal: &LcdColorCalibration) {
    if cal.is_neutral() {
        return;
    }
    let cut = f32::from(cal.black_cut);
    let denom = (255.0 - cut).max(1.0);
    let gamma = cal.gamma.clamp(0.5, 2.5);
    let build_lut = |gain: f32| -> [u8; 256] {
        let mut lut = [0u8; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let v = ((i as f32 - cut).max(0.0) / denom).clamp(0.0, 1.0);
            let corr = v.powf(gamma) * gain.clamp(0.5, 1.3) * 255.0;
            *slot = corr.round().clamp(0.0, 255.0) as u8;
        }
        lut
    };
    let lut_r = build_lut(cal.r_gain);
    let lut_g = build_lut(cal.g_gain);
    let lut_b = build_lut(cal.b_gain);
    let sat = cal.saturation.clamp(0.5, 1.8);
    let do_sat = (sat - 1.0).abs() > 0.01;

    for px in rgb.as_chunks_mut::<3>().0 {
        let mut r = f32::from(lut_r[usize::from(px[0])]);
        let mut g = f32::from(lut_g[usize::from(px[1])]);
        let mut b = f32::from(lut_b[usize::from(px[2])]);
        if do_sat {
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = (luma + (r - luma) * sat).round().clamp(0.0, 255.0);
            g = (luma + (g - luma) * sat).round().clamp(0.0, 255.0);
            b = (luma + (b - luma) * sat).round().clamp(0.0, 255.0);
        }
        px[0] = r as u8;
        px[1] = g as u8;
        px[2] = b as u8;
    }
}

fn temp_color(temp_c: Option<f32>, pal: Palette) -> [u8; 3] {
    match temp_c {
        Some(c) if c >= 78.0 => pal.magenta,
        Some(c) if c >= 60.0 => pal.yellow,
        Some(_) => pal.emerald,
        None => pal.muted,
    }
}

fn metric_color(metric: LcdMetric, t: &TelemetrySnapshot, pal: Palette) -> [u8; 3] {
    match metric {
        LcdMetric::CpuUsage => pal.yellow,
        LcdMetric::CpuTemp => temp_color(t.cpu_temp_c, pal),
        LcdMetric::GpuUsage => pal.magenta,
        LcdMetric::GpuTemp => temp_color(t.gpu_temp_c, pal),
        LcdMetric::RamUsage => pal.yellow,
        LcdMetric::DiskUsage => pal.cyan,
        LcdMetric::NetDown => pal.emerald,
        LcdMetric::NetUp => pal.magenta,
    }
}

fn window_title_for(kind: &LcdLayerKind, weather_city: &str) -> String {
    match kind {
        LcdLayerKind::Clock => "RELÓGIO.EXE".to_string(),
        LcdLayerKind::Weather => weather_city.to_uppercase(),
        LcdLayerKind::MediaNowPlaying => "MEDIA.EXE".to_string(),
        LcdLayerKind::Text { .. } => "CTRLDECK.TXT".to_string(),
        LcdLayerKind::HeroStat {
            primary: LcdMetric::CpuTemp | LcdMetric::CpuUsage,
            ..
        } => "CPU.SYS".to_string(),
        LcdLayerKind::HeroStat {
            primary: LcdMetric::GpuTemp | LcdMetric::GpuUsage,
            ..
        } => "GPU.SYS".to_string(),
        LcdLayerKind::HeroStat { primary, .. } => format!("{}.SYS", primary.label_pt()),
        LcdLayerKind::Gauge { metric } | LcdLayerKind::Bar { metric } => {
            format!("{}.SYS", metric.label_pt())
        }
        LcdLayerKind::Sparkline { metric } => match metric {
            LcdMetric::GpuUsage | LcdMetric::GpuTemp => "GPU_LOG.SYS".to_string(),
            _ => "CPU_LOG.SYS".to_string(),
        },
        LcdLayerKind::GifTile { .. } => "GIF.EXE".to_string(),
    }
}

/// Renderiza o painel ao vivo do LCD em RGB24 (`width * height * 3`).
pub fn render_dashboard_rgb(width: u16, height: u16, input: &DashboardInput<'_>) -> Vec<u8> {
    let w = u32::from(width);
    let h = u32::from(height);
    let mut pix = match Pixmap::new(w, h) {
        Some(p) => p,
        None => return vec![0; (w * h * 3) as usize],
    };

    let is_day_theme = input.scene.is_day_now(input.hour_24);
    let active_style = input.scene.style.unwrap_or(if is_day_theme {
        LcdStyle::Win95Classic
    } else {
        LcdStyle::Win95SoftDark
    });
    let pal = palette_for_style(active_style);
    let is_day = pal.is_light;
    pix.fill(Color::from_rgba8(pal.bg[0], pal.bg[1], pal.bg[2], 255));

    let pixel_font = FontRef::try_from_slice(PIXELIFY_TTF).ok();
    let ibm_font = FontRef::try_from_slice(IBM_PLEX_TTF).ok();
    let mono_font = FontRef::try_from_slice(MONO_TTF).ok();
    let faithful_regular = FontRef::try_from_slice(FAITHFUL_REGULAR_OTF).ok();
    let faithful_semibold = FontRef::try_from_slice(FAITHFUL_SEMIBOLD_OTF).ok();
    let clock_font = match active_style {
        LcdStyle::Win95Beige
        | LcdStyle::Win95Classic
        | LcdStyle::Win95SoftDark
        | LcdStyle::VaporMac
        | LcdStyle::LoFiPixel
        | LcdStyle::Synthwave84
        | LcdStyle::BrutalMinimal => faithful_semibold.as_ref().or(pixel_font.as_ref()),
        LcdStyle::CockpitRacing
        | LcdStyle::TacticalPip
        | LcdStyle::CyberPhosphor
        | LcdStyle::NixieTube
        | LcdStyle::MatrixRain
        | LcdStyle::CyberDeck => mono_font.as_ref().or(pixel_font.as_ref()),
        LcdStyle::EditorialPaper | LcdStyle::OledPure | LcdStyle::NordicFrost => {
            ibm_font.as_ref().or(pixel_font.as_ref())
        }
    };
    let body_font = match active_style {
        LcdStyle::Win95Beige
        | LcdStyle::Win95Classic
        | LcdStyle::Win95SoftDark
        | LcdStyle::VaporMac
        | LcdStyle::LoFiPixel
        | LcdStyle::Synthwave84
        | LcdStyle::BrutalMinimal => faithful_regular.as_ref().or(ibm_font.as_ref()),
        LcdStyle::CockpitRacing
        | LcdStyle::TacticalPip
        | LcdStyle::CyberPhosphor
        | LcdStyle::NixieTube
        | LcdStyle::MatrixRain
        | LcdStyle::CyberDeck => mono_font.as_ref().or(ibm_font.as_ref()),
        _ => ibm_font.as_ref(),
    };

    // Fundo arquitetural e animações contínuas por tema
    draw_theme_background(
        &mut pix,
        w as f32,
        h as f32,
        active_style,
        pal,
        input.telemetry,
        input.anim_phase,
    );

    let top_inset = if matches!(active_style, LcdStyle::CockpitRacing) {
        28.0
    } else {
        0.0
    };
    let eff_h = (h as f32 - top_inset).max(120.0);

    let resolved: Vec<(usize, f32, f32, f32, f32)> = if input.scene.auto_reflow {
        compute_adaptive_rects(&input.scene.layers, w as f32, eff_h)
            .into_iter()
            .map(|(i, lx, ly, lw, lh)| (i, lx, ly + top_inset, lw, lh))
            .collect()
    } else {
        input
            .scene
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.enabled)
            .map(|(i, l)| (i, l.x, l.y + top_inset, l.w, l.h))
            .collect()
    };

    for (idx, lx, ly, lw, lh) in resolved {
        let layer = &input.scene.layers[idx];
        let win_title = window_title_for(&layer.kind, &input.scene.weather_city);
        let (bx, by, bw, bh) = draw_themed_card(
            &mut pix,
            lx,
            ly,
            lw,
            lh,
            &win_title,
            clock_font,
            pal,
            active_style,
            input.anim_phase,
        );

        match &layer.kind {
            LcdLayerKind::Clock => {
                let hm = format!("{:02}:{:02}", input.hour_24, input.minute);
                let sec = format!(":{:02}", input.second);
                let time_col = if is_day { pal.navy } else { pal.yellow };
                let mut hm_sz = (bh * 0.44).min(bw * 0.25).clamp(52.0, 90.0);
                let mut sec_sz = (hm_sz * 0.40).clamp(24.0, 38.0);
                let mut tracking = (hm_sz * 0.05).max(3.0);
                let mut hm_w = measure_text_width_spaced(clock_font, &hm, hm_sz, tracking);
                let mut sec_w = measure_text_width_spaced(clock_font, &sec, sec_sz, 2.0);
                let max_clock_w = (bw - 24.0).max(80.0);
                if hm_w + sec_w + 6.0 > max_clock_w {
                    let fit = max_clock_w / (hm_w + sec_w + 6.0);
                    hm_sz *= fit;
                    sec_sz *= fit;
                    tracking *= fit;
                    hm_w = measure_text_width_spaced(clock_font, &hm, hm_sz, tracking);
                    sec_w = measure_text_width_spaced(clock_font, &sec, sec_sz, 2.0 * fit);
                }
                let total_w = hm_w + sec_w + 6.0;
                let tx = bx + ((bw - total_w) * 0.5).max(8.0);
                let show_pill = bh >= 160.0;
                let ty = if show_pill {
                    by + ((bh - 34.0 - hm_sz) * 0.46).max(8.0)
                } else {
                    by + ((bh - hm_sz) * 0.5).max(4.0)
                };
                if matches!(active_style, LcdStyle::NixieTube) {
                    let full_time = format!("{hm}{sec}");
                    let cap_h = (bh * 0.58).clamp(58.0, 96.0);
                    let cap_y = by + (bh - cap_h) * 0.48;
                    draw_nixie_capsules(
                        &mut pix,
                        clock_font,
                        &full_time,
                        bx + 12.0,
                        cap_y,
                        (bw - 24.0).max(60.0),
                        cap_h,
                        pal,
                    );
                } else {
                    draw_text_spaced(&mut pix, clock_font, &hm, tx, ty, hm_sz, tracking, time_col);
                    draw_text_spaced(
                        &mut pix,
                        clock_font,
                        &sec,
                        tx + hm_w + 6.0,
                        ty + hm_sz - sec_sz - 6.0,
                        sec_sz,
                        2.0,
                        pal.muted,
                    );
                }
                if show_pill {
                    let lbl = "CTRLDECK • AO VIVO";
                    let max_lbl_w = (bw - 44.0).max(80.0);
                    let mut lsz = 14.0_f32;
                    let mut lw = measure_text_width(body_font, lbl, lsz);
                    if lw > max_lbl_w {
                        lsz *= max_lbl_w / lw;
                        lw = measure_text_width(body_font, lbl, lsz);
                    }
                    let pill_w = (lw + 24.0).clamp(140.0, (bw - 20.0).max(140.0));
                    let pill_h = 26.0;
                    let px = bx + (bw - pill_w) * 0.5;
                    let py = by + bh - pill_h - 12.0;
                    fill_rect(&mut pix, px + 3.0, py + 3.0, pill_w, pill_h, pal.shadow);
                    fill_rect(&mut pix, px, py, pill_w, pill_h, pal.yellow);
                    stroke_rect(&mut pix, px, py, pill_w, pill_h, 2.0, pal.border);
                    let pill_luma = (0.2126 * f32::from(pal.yellow[0])
                        + 0.7152 * f32::from(pal.yellow[1])
                        + 0.0722 * f32::from(pal.yellow[2]))
                        / 255.0;
                    let pill_fg = if pill_luma < 0.45 {
                        [0xFF, 0xFF, 0xFF]
                    } else {
                        [0x00, 0x00, 0x00]
                    };
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        lbl,
                        px + (pill_w - lw) * 0.5,
                        py + (pill_h - lsz) * 0.42,
                        lsz,
                        pill_fg,
                    );
                }
            }
            LcdLayerKind::HeroStat {
                primary,
                secondary,
                show_bar,
            } => {
                // Se CpuTemp não estiver disponível (PawnIO desligado), promove CpuUsage para destaque gigante.
                let (eff_primary, eff_secondary_override) =
                    if *primary == LcdMetric::CpuTemp && input.telemetry.cpu_temp_c.is_none() {
                        (LcdMetric::CpuUsage, Some("TEMP: --°C".to_string()))
                    } else {
                        (*primary, None)
                    };

                let (pct, _, val_str, col) =
                    metric_display(eff_primary, input.telemetry, pal, is_day);
                let val_col = if is_day && col == pal.yellow {
                    pal.navy
                } else {
                    col
                };
                let bar_h = if *show_bar && bh >= 140.0 { 24.0 } else { 0.0 };
                let bar_space = if bar_h > 0.0 { bar_h + 22.0 } else { 8.0 };
                let sec_line = eff_secondary_override.or_else(|| {
                    secondary.map(|m| {
                        let (_, lbl, vs, _) = metric_display(m, input.telemetry, pal, is_day);
                        format!("{lbl} {vs}")
                    })
                });
                let max_text_w = (bw - 24.0).max(40.0);
                let avail_h = (bh - bar_space - 8.0).max(44.0);
                let mut val_sz = (avail_h * 0.62).min(bw * 0.36).clamp(36.0, 84.0);
                let mut vw = measure_text_width(body_font, &val_str, val_sz);
                if vw > max_text_w {
                    val_sz *= max_text_w / vw;
                    vw = measure_text_width(body_font, &val_str, val_sz);
                }
                let mut ssz = (if bh >= 140.0 { 22.0_f32 } else { 18.0_f32 })
                    .min(avail_h * 0.24)
                    .max(14.0);
                let mut sw = 0.0_f32;
                if let Some(ref line) = sec_line {
                    sw = measure_text_width(body_font, line, ssz);
                    if sw > max_text_w {
                        ssz *= max_text_w / sw;
                        sw = measure_text_width(body_font, line, ssz);
                    }
                }
                let gap = if sec_line.is_some() { 10.0 } else { 0.0 };
                let group_h = val_sz + if sec_line.is_some() { gap + ssz } else { 0.0 };
                let group_y = by + 6.0 + ((avail_h - group_h) * 0.48).max(0.0);

                let use_arc_hero =
                    matches!(active_style, LcdStyle::OledPure | LcdStyle::CockpitRacing)
                        && bw >= 220.0
                        && bh >= 150.0;
                if use_arc_hero {
                    let cx = bx + bw * 0.5;
                    let cy = by + (avail_h * 0.48).max(32.0);
                    let radius = (bw.min(avail_h) * 0.44).clamp(40.0, 76.0);
                    let arc_sw = (radius * 0.16).clamp(8.0, 14.0);
                    draw_arc_gauge(&mut pix, cx, cy, radius, arc_sw, pct, pal.track, val_col);
                    let mut a_sz = (radius * 0.52).clamp(24.0, 44.0);
                    let mut aw = measure_text_width(body_font, &val_str, a_sz);
                    if aw > radius * 1.45 {
                        a_sz *= (radius * 1.45) / aw;
                        aw = measure_text_width(body_font, &val_str, a_sz);
                    }
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &val_str,
                        cx - aw * 0.5,
                        cy - a_sz * 0.50,
                        a_sz,
                        val_col,
                    );
                } else {
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &val_str,
                        bx + (bw - vw) * 0.5,
                        group_y,
                        val_sz,
                        val_col,
                    );
                }

                let mut bar_pct = pct;
                if let Some(m) = *secondary
                    && matches!(eff_primary, LcdMetric::CpuTemp | LcdMetric::GpuTemp)
                {
                    let (sp, _, _, _) = metric_display(m, input.telemetry, pal, is_day);
                    bar_pct = sp;
                }
                if let Some(line) = sec_line {
                    let sy = if use_arc_hero {
                        by + avail_h - ssz - 2.0
                    } else {
                        group_y + val_sz + gap
                    };
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &line,
                        bx + (bw - sw) * 0.5,
                        sy,
                        ssz,
                        pal.text,
                    );
                }
                if *show_bar && bar_h > 0.0 {
                    let bar_fill = if is_day {
                        pal.navy
                    } else if matches!(eff_primary, LcdMetric::GpuTemp | LcdMetric::GpuUsage) {
                        pal.magenta
                    } else {
                        pal.yellow
                    };
                    draw_themed_bar(
                        &mut pix,
                        bx + 14.0,
                        by + bh - bar_h - 12.0,
                        (bw - 28.0).max(20.0),
                        bar_h,
                        bar_pct,
                        bar_fill,
                        pal,
                        active_style,
                    );
                }
            }
            LcdLayerKind::Text { value } => {
                let sz = (bh * 0.34).clamp(16.0, 24.0);
                let max_chars = ((bw - 24.0) / (sz * 0.54)).max(8.0) as usize;
                let text = truncate_chars(value, max_chars);
                draw_text_bold(
                    &mut pix,
                    body_font,
                    &text,
                    bx + 12.0,
                    by + (bh - sz) * 0.5,
                    sz,
                    pal.text,
                );
            }
            LcdLayerKind::Weather => {
                let (temp_line, desc_line) = match input.weather {
                    Some(w) => (format!("{:.0}°C", w.temp_c), w.description.clone()),
                    None => ("--°C".to_string(), "Aguardando…".to_string()),
                };
                let max_text_w = (bw - 28.0).max(40.0);
                let mut t_sz = (bh * 0.42).min(bw * 0.30).clamp(32.0, 62.0);
                let mut tw = measure_text_width(body_font, &temp_line, t_sz);
                if tw > max_text_w {
                    t_sz *= max_text_w / tw;
                    tw = measure_text_width(body_font, &temp_line, t_sz);
                }
                let mut d_sz = (if bw >= 320.0 { 22.0_f32 } else { 18.0_f32 })
                    .min(bh * 0.22)
                    .max(14.0);
                let desc = truncate_chars(&desc_line, 24);
                let mut dw = measure_text_width(body_font, &desc, d_sz);
                if dw > max_text_w {
                    d_sz *= max_text_w / dw;
                    dw = measure_text_width(body_font, &desc, d_sz);
                }
                let temp_col = if is_day { pal.navy } else { pal.cyan };
                if bw >= 320.0 && bh < 100.0 {
                    let total_w = tw + 20.0 + dw;
                    let x0 = bx + ((bw - total_w) * 0.5).max(8.0);
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &temp_line,
                        x0,
                        by + (bh - t_sz) * 0.5,
                        t_sz,
                        temp_col,
                    );
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &desc,
                        x0 + tw + 20.0,
                        by + (bh - d_sz) * 0.5,
                        d_sz,
                        pal.text,
                    );
                } else {
                    let gap = 12.0;
                    let group_h = t_sz + gap + d_sz;
                    let group_y = by + ((bh - group_h) * 0.48).max(4.0);
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &temp_line,
                        bx + (bw - tw) * 0.5,
                        group_y,
                        t_sz,
                        temp_col,
                    );
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &desc,
                        bx + (bw - dw) * 0.5,
                        group_y + t_sz + gap,
                        d_sz,
                        pal.text,
                    );
                }
            }
            LcdLayerKind::MediaNowPlaying => {
                let large = bh >= 280.0;
                let pad = 14.0;
                let cover_sz = if large {
                    (bh * 0.54).min(bw * 0.56).clamp(120.0, 224.0)
                } else {
                    (bh - pad * 2.0 - 4.0).min(bw * 0.30).clamp(80.0, 118.0)
                };

                if let Some(media) = input.media {
                    let has_cover = input.scene.media_show_cover && media.cover_bytes.is_some();
                    if large && has_cover {
                        let cx = bx + (bw - cover_sz) * 0.5;
                        let cy = by + 22.0;
                        fill_rect(&mut pix, cx + 4.0, cy + 4.0, cover_sz, cover_sz, pal.shadow);
                        draw_cover_with_border(
                            &mut pix,
                            media.cover_bytes.as_deref().unwrap_or(&[]),
                            cx,
                            cy,
                            cover_sz,
                            pal.border,
                        );
                        let t_sz = 30.0;
                        let a_sz = 23.0;
                        let title = truncate_chars(&media.title, 24);
                        let artist = truncate_chars(&media.artist, 28);
                        let tw = measure_text_width(body_font, &title, t_sz);
                        let aw = measure_text_width(body_font, &artist, a_sz);
                        draw_text_bold(
                            &mut pix,
                            body_font,
                            &title,
                            bx + ((bw - tw) * 0.5).max(12.0),
                            cy + cover_sz + 24.0,
                            t_sz,
                            pal.text,
                        );
                        draw_text_bold(
                            &mut pix,
                            body_font,
                            &artist,
                            bx + ((bw - aw) * 0.5).max(12.0),
                            cy + cover_sz + 62.0,
                            a_sz,
                            pal.yellow,
                        );
                    } else {
                        let mut text_x = bx + pad;
                        if has_cover {
                            let cy = by + (bh - cover_sz) * 0.5 - 2.0;
                            fill_rect(
                                &mut pix,
                                text_x + 4.0,
                                cy + 4.0,
                                cover_sz,
                                cover_sz,
                                pal.shadow,
                            );
                            draw_cover_with_border(
                                &mut pix,
                                media.cover_bytes.as_deref().unwrap_or(&[]),
                                text_x,
                                cy,
                                cover_sz,
                                pal.border,
                            );
                            text_x += cover_sz + 18.0;
                        }
                        let t_sz = if large { 28.0 } else { 25.0 };
                        let a_sz = if large { 22.0 } else { 20.0 };
                        let max_w = (bx + bw - text_x - pad).max(60.0);
                        let title_chars = (max_w / (t_sz * 0.52)).max(6.0) as usize;
                        let artist_chars = (max_w / (a_sz * 0.54)).max(6.0) as usize;
                        let title = truncate_chars(&media.title, title_chars);
                        let artist = truncate_chars(&media.artist, artist_chars);
                        let mid_y = by + (bh - (t_sz + a_sz + 12.0)) * 0.45;
                        draw_text_bold(&mut pix, body_font, &title, text_x, mid_y, t_sz, pal.text);
                        let artist_col = if is_day { pal.navy } else { pal.magenta };
                        draw_text_bold(
                            &mut pix,
                            body_font,
                            &artist,
                            text_x,
                            mid_y + t_sz + 12.0,
                            a_sz,
                            artist_col,
                        );
                    }
                } else {
                    let msg = "SEM MÍDIA";
                    let sz = if large { 34.0 } else { 28.0 };
                    let mw = measure_text_width(body_font, msg, sz);
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        msg,
                        bx + (bw - mw) * 0.5,
                        by + (bh - sz) * 0.5,
                        sz,
                        pal.muted,
                    );
                }
            }
            LcdLayerKind::Gauge { metric } => {
                let (pct, _, val_str, color) =
                    metric_display(*metric, input.telemetry, pal, is_day);
                let cx = bx + bw * 0.5;
                let cy = by + bh * 0.52;
                let radius = (bw.min(bh) * 0.36).max(26.0);
                let stroke_w = (radius * 0.24).clamp(11.0, 20.0);
                draw_arc_gauge(&mut pix, cx, cy, radius, stroke_w, pct, pal.track, color);
                let val_sz = (radius * 0.62).clamp(24.0, 44.0);
                let vw = measure_text_width(body_font, &val_str, val_sz);
                draw_text_bold(
                    &mut pix,
                    body_font,
                    &val_str,
                    cx - vw * 0.5,
                    cy - val_sz * 0.52,
                    val_sz,
                    pal.text,
                );
            }
            LcdLayerKind::Bar { metric } => {
                let (pct, _, detail_str, color) =
                    metric_display(*metric, input.telemetry, pal, is_day);
                let pct_str = format!("{:.0}%", pct);
                let val_col = if is_day && color == pal.yellow {
                    pal.navy
                } else {
                    color
                };
                let pad_x = 14.0;
                let max_text_w = (bw - pad_x * 2.0).max(40.0);
                let bar_h = if bh >= 100.0 { 24.0 } else { 16.0 };
                let avail_h = (bh - bar_h - 22.0).max(36.0);
                let mut p_sz = (avail_h * 0.58).min(bw * 0.28).clamp(28.0, 54.0);
                let mut pw = measure_text_width(body_font, &pct_str, p_sz);
                if pw > max_text_w {
                    p_sz *= max_text_w / pw;
                    pw = measure_text_width(body_font, &pct_str, p_sz);
                }
                let mut d_sz = (if bw >= 300.0 { 20.0_f32 } else { 16.0_f32 })
                    .min(avail_h * 0.30)
                    .max(13.0);
                let mut dw = measure_text_width(body_font, &detail_str, d_sz);
                if dw > max_text_w {
                    d_sz *= max_text_w / dw;
                    dw = measure_text_width(body_font, &detail_str, d_sz);
                }
                if bw >= 320.0 && bh < 130.0 {
                    let y_row = by + 6.0 + (avail_h - p_sz) * 0.5;
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &pct_str,
                        bx + pad_x,
                        y_row,
                        p_sz,
                        val_col,
                    );
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &detail_str,
                        bx + bw - pad_x - dw,
                        y_row + (p_sz - d_sz) * 0.52,
                        d_sz,
                        pal.text,
                    );
                } else {
                    let show_detail = bh >= 115.0;
                    let gap = if show_detail { 8.0 } else { 0.0 };
                    let group_h = p_sz + if show_detail { gap + d_sz } else { 0.0 };
                    let group_y = by + 6.0 + ((avail_h - group_h) * 0.48).max(0.0);
                    draw_text_bold(
                        &mut pix,
                        body_font,
                        &pct_str,
                        bx + (bw - pw) * 0.5,
                        group_y,
                        p_sz,
                        val_col,
                    );
                    if show_detail {
                        draw_text_bold(
                            &mut pix,
                            body_font,
                            &detail_str,
                            bx + (bw - dw) * 0.5,
                            group_y + p_sz + gap,
                            d_sz,
                            pal.text,
                        );
                    }
                }
                let bar_col = if is_day && color == pal.yellow {
                    pal.navy
                } else {
                    color
                };
                draw_themed_bar(
                    &mut pix,
                    bx + pad_x,
                    by + bh - bar_h - 12.0,
                    (bw - pad_x * 2.0).max(20.0),
                    bar_h,
                    pct,
                    bar_col,
                    pal,
                    active_style,
                );
            }
            LcdLayerKind::Sparkline { metric } => {
                let (history, val_str, color) = match metric {
                    LcdMetric::GpuUsage | LcdMetric::GpuTemp => (
                        &input.telemetry.gpu_history,
                        format!("{:.0}%", input.telemetry.gpu_usage_pct),
                        pal.magenta,
                    ),
                    _ => (
                        &input.telemetry.cpu_history,
                        format!("{:.0}%", input.telemetry.cpu_usage_pct),
                        pal.yellow,
                    ),
                };
                let vw = measure_text_width(body_font, &val_str, 18.0);
                draw_text_bold(
                    &mut pix,
                    body_font,
                    &val_str,
                    bx + bw - 14.0 - vw,
                    by + 6.0,
                    18.0,
                    color,
                );
                draw_sparkline(
                    &mut pix,
                    bx + 12.0,
                    by + 28.0,
                    bw - 24.0,
                    bh - 38.0,
                    history,
                    color,
                    pal.track,
                    pal.border,
                );
            }
            LcdLayerKind::GifTile { path } => {
                let pad = 8.0;
                let tx = bx + pad;
                let ty = by + pad;
                let tw = (bw - pad * 2.0).max(20.0);
                let th = (bh - pad * 2.0).max(20.0);
                let frame_opt = input
                    .gif_tiles
                    .and_then(|m| m.get(path))
                    .filter(|v| !v.is_empty())
                    .map(|v| &v[(input.gif_tick as usize) % v.len()]);
                if let Some(frame) = frame_opt {
                    blit_rgb24_fit(
                        &mut pix,
                        &frame.rgb24,
                        frame.width,
                        frame.height,
                        tx,
                        ty,
                        tw,
                        th,
                    );
                    stroke_rect(&mut pix, tx, ty, tw, th, 2.0, pal.border);
                } else {
                    draw_procedural_retro_gif(&mut pix, tx, ty, tw, th, input.gif_tick, pal);
                }
            }
        }
    }

    pixmap_to_rgb24(&pix)
}

fn metric_display(
    metric: LcdMetric,
    t: &TelemetrySnapshot,
    pal: Palette,
    _is_day: bool,
) -> (f32, &'static str, String, [u8; 3]) {
    let col = metric_color(metric, t, pal);
    match metric {
        LcdMetric::CpuUsage => (
            t.cpu_usage_pct,
            "USO",
            format!("{:.0}%", t.cpu_usage_pct),
            col,
        ),
        LcdMetric::CpuTemp => match t.cpu_temp_c {
            Some(c) => (c.clamp(0.0, 100.0), "CPU TEMP", format!("{:.0}°C", c), col),
            None => (0.0, "CPU TEMP", "--°C".to_string(), pal.muted),
        },
        LcdMetric::GpuUsage => (
            t.gpu_usage_pct,
            "USO",
            format!("{:.0}%", t.gpu_usage_pct),
            col,
        ),
        LcdMetric::GpuTemp => match t.gpu_temp_c {
            Some(c) => (c.clamp(0.0, 100.0), "GPU TEMP", format!("{:.0}°C", c), col),
            None => (0.0, "GPU TEMP", "--°C".to_string(), pal.muted),
        },
        LcdMetric::RamUsage => (
            t.ram_usage_pct,
            "RAM",
            format!("{:.1}/{:.0} GB", t.ram_used_gb, t.ram_total_gb),
            col,
        ),
        LcdMetric::DiskUsage => (
            t.disk_usage_pct,
            "DISCO",
            format!("{:.0}%", t.disk_usage_pct),
            col,
        ),
        LcdMetric::NetDown => (
            t.net_down_mbps.clamp(0.0, 100.0),
            "DOWN",
            format!("{:.1} Mb/s", t.net_down_mbps),
            col,
        ),
        LcdMetric::NetUp => (
            t.net_up_mbps.clamp(0.0, 100.0),
            "UP",
            format!("{:.1} Mb/s", t.net_up_mbps),
            col,
        ),
    }
}

/// Desenha uma janela estilo **Windows 95 Neo-Brutalista** com sombra dura de 5 px,
/// borda preta de 3 px, barra de título azul marinho e mini botões `_ □ ×`.
/// Retorna o retângulo interno útil `(bx, by, bw, bh)` abaixo da barra de título.
#[allow(clippy::too_many_arguments)]
fn draw_win95_window(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    title_font: Option<&FontRef<'_>>,
    pal: Palette,
) -> (f32, f32, f32, f32) {
    let title_h = 30.0_f32;
    // Sombra sólida deslocada 5 px (neo-brutalismo)
    fill_rect(pix, x + 5.0, y + 5.0, w, h, pal.shadow);
    // Corpo da janela
    fill_rect(pix, x, y, w, h, pal.card);
    // Borda externa preta 3 px
    stroke_rect(pix, x + 1.5, y + 1.5, w - 3.0, h - 3.0, 3.0, pal.border);

    if !pal.has_chrome {
        return (x + 3.0, y + 3.0, w - 6.0, h - 6.0);
    }

    // Barra de título Win95
    fill_rect(pix, x, y, w, title_h, pal.navy);
    // Separador preto 3 px entre barra de título e corpo
    fill_rect(pix, x, y + title_h, w, 3.0, pal.border);
    stroke_rect(pix, x + 1.5, y + 1.5, w - 3.0, h - 3.0, 3.0, pal.border);

    let show_btns = w >= 170.0;
    let btn_sz = 18.0_f32;
    let btns_reserved = if show_btns { btn_sz * 3.0 + 18.0 } else { 10.0 };
    let max_title_chars = ((w - 14.0 - btns_reserved) / 9.5).max(5.0) as usize;
    let truncated = truncate_chars(title, max_title_chars);
    draw_text(
        pix,
        title_font,
        &truncated,
        x + 10.0,
        y + 6.0,
        17.0,
        pal.title_text,
    );

    if show_btns {
        let by = y + (title_h - btn_sz) * 0.5;
        let mut bx = x + w - 8.0 - btn_sz;
        for glyph in ['x', 's', '_'] {
            fill_rect(pix, bx, by, btn_sz, btn_sz, pal.chrome_btn);
            // Bisel claro em cima e à esquerda
            fill_rect(pix, bx + 1.0, by + 1.0, btn_sz - 2.0, 2.0, pal.bevel);
            fill_rect(pix, bx + 1.0, by + 1.0, 2.0, btn_sz - 2.0, pal.bevel);
            stroke_rect(pix, bx, by, btn_sz, btn_sz, 2.0, pal.border);
            let ic = pal.text;
            match glyph {
                '_' => fill_rect(pix, bx + 4.0, by + 12.0, 10.0, 2.5, ic),
                's' => {
                    stroke_rect(pix, bx + 4.0, by + 4.0, 10.0, 10.0, 2.0, ic);
                    fill_rect(pix, bx + 4.0, by + 4.0, 10.0, 3.0, ic);
                }
                _ => {
                    for d in 0..8 {
                        let df = d as f32;
                        fill_rect(pix, bx + 5.0 + df, by + 5.0 + df, 2.2, 2.2, ic);
                        fill_rect(pix, bx + 12.0 - df, by + 5.0 + df, 2.2, 2.2, ic);
                    }
                }
            }
            bx -= btn_sz + 3.0;
        }
    }

    (x + 3.0, y + title_h + 3.0, w - 6.0, h - title_h - 6.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_theme_background(
    pix: &mut Pixmap,
    w: f32,
    h: f32,
    style: LcdStyle,
    pal: Palette,
    telemetry: &TelemetrySnapshot,
    anim_phase: f32,
) {
    match style {
        LcdStyle::CockpitRacing => {
            // Faixa superior F1 RPM Shift-Light (16 LEDs)
            fill_rect(pix, 0.0, 0.0, w, 26.0, [0x09, 0x0A, 0x0D]);
            fill_rect(pix, 0.0, 26.0, w, 2.0, pal.magenta);
            let load = telemetry
                .cpu_usage_pct
                .max(telemetry.gpu_usage_pct)
                .clamp(0.0, 100.0);
            let n = 16usize;
            let gap = 8.0_f32;
            let lw = (w - 40.0 - gap * (n as f32 - 1.0)) / n as f32;
            let active = ((load / 100.0) * n as f32).ceil() as usize;
            let blink = ((anim_phase * 8.0) as u32).is_multiple_of(2);
            for i in 0..n {
                let lx = 20.0 + i as f32 * (lw + gap);
                let on = i < active || (load > 85.0 && blink);
                let col = if !on {
                    [0x1E, 0x22, 0x2B]
                } else if i < 6 {
                    [0x22, 0xC5, 0x5E]
                } else if i < 11 {
                    [0xFF, 0xD0, 0x00]
                } else {
                    [0xE1, 0x06, 0x00]
                };
                fill_rounded_rect(pix, lx, 6.0, lw, 14.0, 5.0, col);
            }
        }
        LcdStyle::Synthwave84 => {
            // Sol retrô listrado + grade perspectiva ciano se movendo
            let sun_cx = w * 0.5;
            let sun_cy = h * 0.54;
            let sun_r = 128.0;
            for band in 0..10 {
                let by = sun_cy - sun_r + band as f32 * 20.0;
                let dy = by - sun_cy;
                if dy.abs() < sun_r {
                    let half = (sun_r * sun_r - dy * dy).sqrt();
                    let col = if band < 5 {
                        [0xFF, 0xA0, 0x3A]
                    } else {
                        [0xF4, 0x3F, 0x9C]
                    };
                    let bh = (15.0 - band as f32 * 0.7).max(4.0);
                    fill_rect(pix, sun_cx - half, by, half * 2.0, bh, col);
                }
            }
            let horiz_y = h * 0.58;
            fill_rect(pix, 0.0, horiz_y, w, 2.0, [0x22, 0xD3, 0xEE]);
            let offset = (anim_phase * 28.0) % 28.0;
            for r in 0..8 {
                let y = horiz_y + offset + (r as f32 * r as f32) * 3.8;
                if y < h {
                    fill_rect(pix, 0.0, y, w, 1.5, [0x3B, 0x1F, 0x6E]);
                }
            }
            for c in -8..=8 {
                let top_x = sun_cx + c as f32 * 48.0;
                let bot_x = sun_cx + c as f32 * 140.0;
                stroke_line(pix, top_x, horiz_y, bot_x, h, 1.2, [0x2B, 0x1D, 0x5E]);
            }
        }
        LcdStyle::TacticalPip => {
            // Scanline radar + mira sutil no fundo
            let scan_y = (anim_phase * 95.0) % h;
            fill_rect(pix, 0.0, scan_y, w, 3.0, [0x14, 0x3E, 0x22]);
            let mut gx = 0.0;
            while gx < w {
                fill_rect(pix, gx, 0.0, 1.0, h, [0x0D, 0x24, 0x14]);
                gx += 64.0;
            }
        }
        LcdStyle::MatrixRain => {
            // Colunas verticais caindo em velocidade variada
            let cols = 30usize;
            let cw = w / cols as f32;
            for i in 0..cols {
                let speed = 55.0 + ((i * 37) % 90) as f32;
                let head_y = ((anim_phase * speed) + (i * 73) as f32) % (h + 140.0) - 70.0;
                let x = i as f32 * cw + cw * 0.4;
                for seg in 0..6 {
                    let sy = head_y - seg as f32 * 18.0;
                    if (0.0..h).contains(&sy) {
                        let col = if seg == 0 {
                            [0x86, 0xEF, 0xAC]
                        } else {
                            let g = (140u8).saturating_sub(seg as u8 * 20);
                            [0x0A, g, 0x22]
                        };
                        fill_rect(pix, x, sy, 6.0, 10.0, col);
                    }
                }
            }
        }
        LcdStyle::VaporMac => {
            // Padrão pontilhado clássico Mac OS 1984
            let mut y = 0.0;
            while y < h {
                let shift = if ((y / 8.0) as u32).is_multiple_of(2) {
                    0.0
                } else {
                    4.0
                };
                let mut x = shift;
                while x < w {
                    fill_rect(pix, x, y, 2.0, 2.0, [0x99, 0x99, 0x99]);
                    x += 8.0;
                }
                y += 8.0;
            }
        }
        LcdStyle::CyberPhosphor => {
            let mut y = 0.0;
            while y < h {
                fill_rect(pix, 0.0, y, w, 1.0, [0x0A, 0x1E, 0x10]);
                y += 6.0;
            }
        }
        LcdStyle::LoFiPixel => {
            // Estrelinhas pixeladas flutuando devagar
            let stars = [
                (80.0, 22.0),
                (210.0, 38.0),
                (420.0, 18.0),
                (640.0, 34.0),
                (850.0, 20.0),
                (920.0, 42.0),
            ];
            for (i, (sx, sy)) in stars.iter().enumerate() {
                let drift = ((anim_phase * 2.0 + i as f32).sin() * 4.0).round();
                let col = if ((anim_phase * 1.5 + i as f32) as u32).is_multiple_of(2) {
                    [0xFF, 0xE5, 0xB4]
                } else {
                    [0xD8, 0xA4, 0xA0]
                };
                fill_rect(pix, *sx, *sy + drift, 6.0, 6.0, col);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_themed_card(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    title_font: Option<&FontRef<'_>>,
    pal: Palette,
    style: LcdStyle,
    anim_phase: f32,
) -> (f32, f32, f32, f32) {
    match style {
        LcdStyle::EditorialPaper => {
            // Revista suíça: sem caixa fechada, barra preta grossa 6 px no topo + divisória fina
            fill_rect(pix, x, y, w, h, pal.bg);
            fill_rect(pix, x, y, w, 6.0, pal.border);
            fill_rect(pix, x, y + h - 1.5, w, 1.5, pal.muted);
            let lbl = truncate_chars(title, 26).to_uppercase();
            draw_text_bold(pix, title_font, &lbl, x + 4.0, y + 12.0, 15.0, pal.muted);
            (x + 2.0, y + 32.0, w - 4.0, (h - 36.0).max(20.0))
        }
        LcdStyle::OledPure | LcdStyle::NordicFrost => {
            let radius = if matches!(style, LcdStyle::NordicFrost) {
                18.0
            } else {
                16.0
            };
            fill_rounded_rect(pix, x, y, w, h, radius, pal.card);
            stroke_rounded_rect(
                pix,
                x + 1.0,
                y + 1.0,
                w - 2.0,
                h - 2.0,
                radius,
                2.0,
                pal.border,
            );
            let lbl = truncate_chars(title, 24);
            draw_text_bold(pix, title_font, &lbl, x + 16.0, y + 10.0, 15.0, pal.muted);
            (x + 6.0, y + 30.0, w - 12.0, (h - 36.0).max(20.0))
        }
        LcdStyle::TacticalPip => {
            fill_rect(pix, x, y, w, h, pal.card);
            draw_corner_brackets(
                pix,
                x + 2.0,
                y + 2.0,
                w - 4.0,
                h - 4.0,
                18.0,
                3.0,
                pal.emerald,
            );
            let tag = format!("[{}]", truncate_chars(title, 18));
            draw_text_bold(pix, title_font, &tag, x + 14.0, y + 8.0, 15.0, pal.yellow);
            (x + 6.0, y + 28.0, w - 12.0, (h - 34.0).max(20.0))
        }
        LcdStyle::CockpitRacing | LcdStyle::CyberDeck => {
            let ch = 14.0;
            fill_chamfered_rect(pix, x, y, w, h, ch, pal.card);
            stroke_chamfered_rect(pix, x + 1.5, y + 1.5, w - 3.0, h - 3.0, ch, 2.5, pal.border);
            fill_rect(pix, x + ch, y, (w - ch * 2.0).max(10.0), 4.0, pal.navy);
            let lbl = truncate_chars(title, 22).to_uppercase();
            draw_text_bold(pix, title_font, &lbl, x + 16.0, y + 9.0, 15.0, pal.cyan);
            if matches!(style, LcdStyle::CyberDeck) {
                let pulse_w = 24.0 + (anim_phase * 3.0).sin().abs() * 32.0;
                fill_rect(
                    pix,
                    x + w - ch - pulse_w - 6.0,
                    y + 12.0,
                    pulse_w,
                    4.0,
                    pal.yellow,
                );
            }
            (x + 6.0, y + 28.0, w - 12.0, (h - 34.0).max(20.0))
        }
        LcdStyle::VaporMac => {
            fill_rect(pix, x + 4.0, y + 4.0, w, h, pal.shadow);
            fill_rect(pix, x, y, w, h, pal.card);
            stroke_rect(pix, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 2.0, pal.border);
            let th = 26.0;
            fill_rect(pix, x + 2.0, y + 2.0, w - 4.0, th, [0xE6, 0xE6, 0xE6]);
            for li in 0..5 {
                let ly = y + 5.0 + li as f32 * 4.5;
                fill_rect(pix, x + 8.0, ly, w - 16.0, 1.5, pal.border);
            }
            // Close box à esquerda
            fill_rect(pix, x + 10.0, y + 7.0, 14.0, 14.0, pal.card);
            stroke_rect(pix, x + 10.0, y + 7.0, 14.0, 14.0, 2.0, pal.border);
            let lbl = truncate_chars(title, 20);
            let tw = measure_text_width(title_font, &lbl, 15.0);
            let tx = x + (w - tw) * 0.5;
            fill_rect(pix, tx - 6.0, y + 4.0, tw + 12.0, 20.0, pal.card);
            draw_text_bold(pix, title_font, &lbl, tx, y + 6.0, 15.0, pal.text);
            fill_rect(pix, x, y + th + 2.0, w, 2.0, pal.border);
            (x + 4.0, y + th + 4.0, w - 8.0, (h - th - 8.0).max(20.0))
        }
        LcdStyle::NixieTube => {
            fill_rounded_rect(pix, x + 4.0, y + 4.0, w, h, 10.0, pal.shadow);
            fill_rounded_rect(pix, x, y, w, h, 10.0, pal.card);
            stroke_rounded_rect(
                pix,
                x + 1.5,
                y + 1.5,
                w - 3.0,
                h - 3.0,
                10.0,
                2.5,
                pal.border,
            );
            // Rebites de latão nos 4 cantos
            for (rx, ry) in [
                (x + 8.0, y + 8.0),
                (x + w - 14.0, y + 8.0),
                (x + 8.0, y + h - 14.0),
                (x + w - 14.0, y + h - 14.0),
            ] {
                fill_rounded_rect(pix, rx, ry, 6.0, 6.0, 3.0, pal.bevel);
            }
            let lbl = truncate_chars(title, 20);
            draw_text_bold(pix, title_font, &lbl, x + 22.0, y + 6.0, 14.0, pal.muted);
            (x + 6.0, y + 26.0, w - 12.0, (h - 32.0).max(20.0))
        }
        LcdStyle::MatrixRain => {
            fill_rect(pix, x, y, w, h, pal.card);
            stroke_rect(pix, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 2.0, pal.border);
            let lbl = format!("> {}", truncate_chars(title, 18));
            draw_text_bold(pix, title_font, &lbl, x + 10.0, y + 7.0, 15.0, pal.yellow);
            (x + 4.0, y + 26.0, w - 8.0, (h - 30.0).max(20.0))
        }
        LcdStyle::CyberPhosphor => {
            fill_rect(pix, x, y, w, h, pal.card);
            stroke_rect(pix, x + 1.5, y + 1.5, w - 3.0, h - 3.0, 2.5, pal.border);
            let cursor = if ((anim_phase * 2.0) as u32).is_multiple_of(2) {
                "█"
            } else {
                ""
            };
            let lbl = format!("> {}{}", truncate_chars(title, 18), cursor);
            draw_text_bold(pix, title_font, &lbl, x + 10.0, y + 7.0, 15.0, pal.cyan);
            (x + 4.0, y + 26.0, w - 8.0, (h - 30.0).max(20.0))
        }
        LcdStyle::Synthwave84 => {
            fill_rect(pix, x, y, w, h, pal.card);
            stroke_rect(pix, x + 1.5, y + 1.5, w - 3.0, h - 3.0, 2.5, pal.magenta);
            stroke_rect(pix, x + 5.0, y + 5.0, w - 10.0, h - 10.0, 1.5, pal.cyan);
            let lbl = truncate_chars(title, 20);
            draw_text_bold(pix, title_font, &lbl, x + 12.0, y + 9.0, 15.0, pal.cyan);
            (x + 6.0, y + 28.0, w - 12.0, (h - 34.0).max(20.0))
        }
        LcdStyle::BrutalMinimal => {
            fill_rect(pix, x + 6.0, y + 6.0, w, h, pal.shadow);
            fill_rect(pix, x, y, w, h, pal.card);
            stroke_rect(pix, x + 2.0, y + 2.0, w - 4.0, h - 4.0, 4.0, pal.border);
            let lbl = truncate_chars(title, 22).to_uppercase();
            draw_text_bold(pix, title_font, &lbl, x + 14.0, y + 9.0, 15.0, pal.muted);
            (x + 6.0, y + 28.0, w - 12.0, (h - 34.0).max(20.0))
        }
        _ => draw_win95_window(pix, x, y, w, h, title, title_font, pal),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_nixie_capsules(
    pix: &mut Pixmap,
    font: Option<&FontRef<'_>>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pal: Palette,
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let gap = 6.0_f32;
    let cw = ((w - gap * (chars.len() as f32 - 1.0)) / chars.len() as f32).clamp(16.0, 62.0);
    let total_w = cw * chars.len() as f32 + gap * (chars.len() as f32 - 1.0);
    let mut cx = x + (w - total_w) * 0.5;
    for ch in chars {
        let is_colon = ch == ':';
        let box_w = if is_colon { (cw * 0.45).max(12.0) } else { cw };
        if !is_colon {
            fill_rounded_rect(pix, cx, y, box_w, h, 10.0, [0x14, 0x0B, 0x06]);
            stroke_rounded_rect(
                pix,
                cx + 1.0,
                y + 1.0,
                box_w - 2.0,
                h - 2.0,
                10.0,
                2.0,
                pal.border,
            );
            // Brilho interno sutil âmbar
            fill_rounded_rect(
                pix,
                cx + 4.0,
                y + 4.0,
                box_w - 8.0,
                h - 8.0,
                7.0,
                [0x2D, 0x16, 0x0A],
            );
        }
        let s = ch.to_string();
        let fsz = (h * 0.68).min(box_w * 1.15).clamp(24.0, 56.0);
        let tw = measure_text_width(font, &s, fsz);
        draw_text_bold(
            pix,
            font,
            &s,
            cx + (box_w - tw) * 0.5,
            y + (h - fsz) * 0.48,
            fsz,
            [0xFF, 0x9F, 0x38],
        );
        cx += box_w + gap;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_themed_bar(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pct: f32,
    fill_color: [u8; 3],
    pal: Palette,
    style: LcdStyle,
) {
    match style {
        LcdStyle::OledPure | LcdStyle::NordicFrost => {
            let r = h * 0.5;
            fill_rounded_rect(pix, x, y, w, h, r, pal.track);
            let fw = (w * pct.clamp(0.0, 100.0) / 100.0).max(0.0);
            if fw > 4.0 {
                fill_rounded_rect(pix, x, y, fw, h, r, fill_color);
            }
        }
        LcdStyle::EditorialPaper => {
            let step = 14.0;
            let count = (w / step).floor().max(1.0) as usize;
            let active = ((pct.clamp(0.0, 100.0) / 100.0) * count as f32).round() as usize;
            let d = (h * 0.55).clamp(8.0, 14.0);
            let dy = y + (h - d) * 0.5;
            for i in 0..count {
                let col = if i < active { pal.border } else { pal.track };
                fill_rounded_rect(pix, x + i as f32 * step, dy, d, d, d * 0.5, col);
            }
        }
        LcdStyle::CockpitRacing | LcdStyle::CyberDeck => {
            fill_chamfered_rect(pix, x, y, w, h, 5.0, pal.track);
            stroke_chamfered_rect(pix, x, y, w, h, 5.0, 1.5, pal.border);
            let fw = ((w - 6.0) * pct.clamp(0.0, 100.0) / 100.0).max(0.0);
            if fw > 2.0 {
                fill_chamfered_rect(
                    pix,
                    x + 3.0,
                    y + 3.0,
                    fw,
                    (h - 6.0).max(4.0),
                    3.0,
                    fill_color,
                );
            }
        }
        _ => draw_win95_segmented_bar(pix, x, y, w, h, pct, fill_color, pal),
    }
}

fn fill_rounded_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, rgb: [u8; 3]) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    pix.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    width: f32,
    rgb: [u8; 3],
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rr = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = rr * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rr, y);
    pb.line_to(x + w - rr, y);
    pb.cubic_to(x + w - rr + k, y, x + w, y + rr - k, x + w, y + rr);
    pb.line_to(x + w, y + h - rr);
    pb.cubic_to(
        x + w,
        y + h - rr + k,
        x + w - rr + k,
        y + h,
        x + w - rr,
        y + h,
    );
    pb.line_to(x + rr, y + h);
    pb.cubic_to(x + rr - k, y + h, x, y + h - rr + k, x, y + h - rr);
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - k, x + rr - k, y, x + rr, y);
    pb.close();
    pb.finish()
}

fn fill_chamfered_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, ch: f32, rgb: [u8; 3]) {
    let Some(path) = chamfered_rect_path(x, y, w, h, ch) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    pix.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn stroke_chamfered_rect(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ch: f32,
    width: f32,
    rgb: [u8; 3],
) {
    let Some(path) = chamfered_rect_path(x, y, w, h, ch) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn chamfered_rect_path(x: f32, y: f32, w: f32, h: f32, ch: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let c = ch.min(w * 0.4).min(h * 0.4).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + c, y);
    pb.line_to(x + w - c, y);
    pb.line_to(x + w, y + c);
    pb.line_to(x + w, y + h - c);
    pb.line_to(x + w - c, y + h);
    pb.line_to(x + c, y + h);
    pb.line_to(x, y + h - c);
    pb.line_to(x, y + c);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
fn draw_corner_brackets(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    arm: f32,
    thick: f32,
    rgb: [u8; 3],
) {
    // Top-left
    fill_rect(pix, x, y, arm, thick, rgb);
    fill_rect(pix, x, y, thick, arm, rgb);
    // Top-right
    fill_rect(pix, x + w - arm, y, arm, thick, rgb);
    fill_rect(pix, x + w - thick, y, thick, arm, rgb);
    // Bottom-left
    fill_rect(pix, x, y + h - thick, arm, thick, rgb);
    fill_rect(pix, x, y + h - arm, thick, arm, rgb);
    // Bottom-right
    fill_rect(pix, x + w - arm, y + h - thick, arm, thick, rgb);
    fill_rect(pix, x + w - thick, y + h - arm, thick, arm, rgb);
}

fn stroke_line(pix: &mut Pixmap, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, rgb: [u8; 3]) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

/// Barra de progresso segmentada clássica do Windows 95 com blocos discretos grossos.
#[allow(clippy::too_many_arguments)]
fn draw_win95_segmented_bar(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pct: f32,
    fill_color: [u8; 3],
    pal: Palette,
) {
    fill_rect(pix, x, y, w, h, pal.track);
    stroke_rect(pix, x, y, w, h, 2.5, pal.border);
    let inner_x = x + 4.0;
    let inner_y = y + 4.0;
    let inner_w = (w - 8.0).max(0.0);
    let inner_h = (h - 8.0).max(0.0);
    let seg_w = if inner_w >= 260.0 { 16.0 } else { 12.0 };
    let gap = 3.0;
    let step = seg_w + gap;
    let count = ((inner_w + gap) / step).floor().max(1.0) as usize;
    let active = (((pct.clamp(0.0, 100.0) / 100.0) * count as f32).round() as usize).min(count);
    for i in 0..active {
        let sx = inner_x + i as f32 * step;
        let sw = seg_w.min(inner_x + inner_w - sx);
        if sw > 1.0 {
            fill_rect(pix, sx, inner_y, sw, inner_h, fill_color);
        }
    }
}

fn fill_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, rgb: [u8; 3]) {
    let Some(rect) = Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    pix.fill_rect(rect, &paint, Transform::identity(), None);
}

fn stroke_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, width: f32, rgb: [u8; 3]) {
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn draw_arc_gauge(
    pix: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke_w: f32,
    pct: f32,
    track: [u8; 3],
    fill: [u8; 3],
) {
    let steps = 56usize;
    let start_deg = 135.0_f32;
    let sweep_deg = 270.0_f32;

    draw_arc_segments(
        pix, cx, cy, radius, start_deg, sweep_deg, steps, stroke_w, track,
    );
    let active_sweep = sweep_deg * (pct / 100.0).clamp(0.0, 1.0);
    if active_sweep > 1.0 {
        draw_arc_segments(
            pix,
            cx,
            cy,
            radius,
            start_deg,
            active_sweep,
            steps,
            stroke_w,
            fill,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arc_segments(
    pix: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    start_deg: f32,
    sweep_deg: f32,
    steps: usize,
    stroke_w: f32,
    rgb: [u8; 3],
) {
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let frac = i as f32 / steps as f32;
        let rad = (start_deg + sweep_deg * frac).to_radians();
        let px = cx + rad.cos() * radius;
        let py = cy + rad.sin() * radius;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn draw_sparkline(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    samples: &[f32],
    color: [u8; 3],
    well: [u8; 3],
    grid: [u8; 3],
) {
    fill_rect(pix, x, y, w, h, well);
    // Linha horizontal de 50% para leitura imediata
    fill_rect(pix, x, y + h * 0.5, w, 1.0, grid);
    if samples.len() < 2 {
        return;
    }
    let max_idx = (samples.len() - 1) as f32;

    // Preenchimento translúcido de área abaixo da curva
    let mut area = PathBuilder::new();
    area.move_to(x, y + h);
    for (i, val) in samples.iter().enumerate() {
        let px = x + (i as f32 / max_idx) * w;
        let py = y + h - (val.clamp(0.0, 100.0) / 100.0) * h;
        area.line_to(px, py);
    }
    area.line_to(x + w, y + h);
    area.close();
    if let Some(area_path) = area.finish() {
        let mut ap = Paint::default();
        ap.set_color_rgba8(color[0], color[1], color[2], 55);
        pix.fill_path(
            &area_path,
            &ap,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let mut pb = PathBuilder::new();
    for (i, val) in samples.iter().enumerate() {
        let px = x + (i as f32 / max_idx) * w;
        let py = y + h - (val.clamp(0.0, 100.0) / 100.0) * h;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 3.0,
        ..Stroke::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn measure_text_width(font: Option<&FontRef<'_>>, text: &str, size: f32) -> f32 {
    measure_text_width_spaced(font, text, size, 0.0)
}

fn measure_text_width_spaced(
    font: Option<&FontRef<'_>>,
    text: &str,
    size: f32,
    spacing: f32,
) -> f32 {
    let Some(font) = font else {
        return text.chars().count() as f32 * (size * 0.55 + spacing);
    };
    let scaled = font.as_scaled(PxScale::from(size));
    let mut chars = text.chars().peekable();
    let mut total = 0.0;
    while let Some(ch) = chars.next() {
        total += scaled.h_advance(scaled.glyph_id(ch));
        if chars.peek().is_some() {
            total += spacing;
        }
    }
    total
}

/// Texto com leve engrossamento (+1 px horizontal) para ótima leitura a distância após YUV 4:2:0.
fn draw_text_bold(
    pix: &mut Pixmap,
    font: Option<&FontRef<'_>>,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    rgb: [u8; 3],
) {
    draw_text_spaced(pix, font, text, x, y, size, 0.0, rgb);
    if size >= 24.0 {
        draw_text_spaced(pix, font, text, x + 1.0, y, size, 0.0, rgb);
    }
}

fn draw_text(
    pix: &mut Pixmap,
    font: Option<&FontRef<'_>>,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    rgb: [u8; 3],
) {
    draw_text_spaced(pix, font, text, x, y, size, 0.0, rgb);
}

#[allow(clippy::too_many_arguments)]
fn draw_text_spaced(
    pix: &mut Pixmap,
    font: Option<&FontRef<'_>>,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    spacing: f32,
    rgb: [u8; 3],
) {
    let Some(font) = font else {
        return;
    };
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x;
    let baseline = y + scaled.ascent();

    let pw = pix.width() as i32;
    let ph = pix.height() as i32;
    let data = pix.data_mut();

    for ch in text.chars() {
        let glyph_id = scaled.glyph_id(ch);
        let glyph = glyph_id.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline));
        cursor_x += scaled.h_advance(glyph_id) + spacing;
        let Some(outlined) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outlined.px_bounds();
        outlined.draw(|gx, gy, cov| {
            let px = bounds.min.x as i32 + gx as i32;
            let py = bounds.min.y as i32 + gy as i32;
            if px < 0 || py < 0 || px >= pw || py >= ph || cov <= 0.01 {
                return;
            }
            let idx = ((py * pw + px) * 4) as usize;
            let a = cov.clamp(0.0, 1.0);
            let inv = 1.0 - a;
            data[idx] = (rgb[0] as f32 * a + data[idx] as f32 * inv).round() as u8;
            data[idx + 1] = (rgb[1] as f32 * a + data[idx + 1] as f32 * inv).round() as u8;
            data[idx + 2] = (rgb[2] as f32 * a + data[idx + 2] as f32 * inv).round() as u8;
            data[idx + 3] = 255;
        });
    }
}

fn draw_cover_with_border(
    pix: &mut Pixmap,
    bytes: &[u8],
    dst_x: f32,
    dst_y: f32,
    size: f32,
    border: [u8; 3],
) {
    blit_cover_art(pix, bytes, dst_x, dst_y, size);
    stroke_rect(pix, dst_x, dst_y, size, size, 2.0, border);
}

fn blit_cover_art(pix: &mut Pixmap, bytes: &[u8], dst_x: f32, dst_y: f32, size: f32) {
    let Ok(img) = image::load_from_memory(bytes) else {
        return;
    };
    let s = size.round().max(1.0) as u32;
    let resized = img.resize_to_fill(s, s, image::imageops::FilterType::Triangle);
    let ox = dst_x.round() as i32;
    let oy = dst_y.round() as i32;
    let pw = pix.width() as i32;
    let ph = pix.height() as i32;
    let data = pix.data_mut();
    for (lx, ly, px_rgba) in resized.pixels() {
        let tx = ox + lx as i32;
        let ty = oy + ly as i32;
        if tx < 0 || ty < 0 || tx >= pw || ty >= ph {
            continue;
        }
        let idx = ((ty * pw + tx) * 4) as usize;
        data[idx] = px_rgba[0];
        data[idx + 1] = px_rgba[1];
        data[idx + 2] = px_rgba[2];
        data[idx + 3] = 255;
    }
}

fn pixmap_to_rgb24(pix: &Pixmap) -> Vec<u8> {
    let src = pix.data();
    let mut out = Vec::with_capacity((pix.width() * pix.height() * 3) as usize);
    for px in src.as_chunks::<4>().0 {
        out.push(px[0]);
        out.push(px[1]);
        out.push(px[2]);
    }
    out
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Aplica rotação em RGB24 sem alocar quando `Deg0`.
pub fn rotate_rgb24(rgb: &[u8], width: u16, height: u16, rotation: LcdRotation) -> Vec<u8> {
    let w = usize::from(width);
    let h = usize::from(height);
    if rgb.len() < w * h * 3 || rotation == LcdRotation::Deg0 {
        return rgb.to_vec();
    }

    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = match rotation {
                LcdRotation::Deg0 => (x, y),
                LcdRotation::Deg180 => (w - 1 - x, h - 1 - y),
                LcdRotation::Deg90 => {
                    let nx = y * w / h;
                    let ny = (w - 1 - x) * h / w;
                    (nx.min(w - 1), ny.min(h - 1))
                }
                LcdRotation::Deg270 => {
                    let nx = (h - 1 - y) * w / h;
                    let ny = x * h / w;
                    (nx.min(w - 1), ny.min(h - 1))
                }
            };
            let si = (y * w + x) * 3;
            let di = (dy * w + dx) * 3;
            out[di] = rgb[si];
            out[di + 1] = rgb[si + 1];
            out[di + 2] = rgb[si + 2];
        }
    }
    out
}

/// Quadro decodificado de um GIF animado.
pub struct AnimatedFrame {
    pub width: u16,
    pub height: u16,
    pub rgb24: Vec<u8>,
    pub delay: Duration,
}

#[allow(clippy::too_many_arguments)]
fn blit_rgb24_fit(
    pix: &mut Pixmap,
    rgb: &[u8],
    src_w: u16,
    src_h: u16,
    dst_x: f32,
    dst_y: f32,
    dst_w: f32,
    dst_h: f32,
) {
    let sw = usize::from(src_w).max(1);
    let sh = usize::from(src_h).max(1);
    if rgb.len() < sw * sh * 3 {
        return;
    }
    let ox = dst_x.round() as i32;
    let oy = dst_y.round() as i32;
    let dw = dst_w.round().max(1.0) as usize;
    let dh = dst_h.round().max(1.0) as usize;
    let pw = pix.width() as i32;
    let ph = pix.height() as i32;
    let data = pix.data_mut();
    for ly in 0..dh {
        let ty = oy + ly as i32;
        if ty < 0 || ty >= ph {
            continue;
        }
        let sy = (ly * sh / dh).min(sh - 1);
        for lx in 0..dw {
            let tx = ox + lx as i32;
            if tx < 0 || tx >= pw {
                continue;
            }
            let sx = (lx * sw / dw).min(sw - 1);
            let si = (sy * sw + sx) * 3;
            let di = ((ty * pw + tx) * 4) as usize;
            data[di] = rgb[si];
            data[di + 1] = rgb[si + 1];
            data[di + 2] = rgb[si + 2];
            data[di + 3] = 255;
        }
    }
}

/// Animação retro nativa quando o módulo `GIF.EXE` ainda não tem arquivo configurado.
fn draw_procedural_retro_gif(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tick: u64,
    pal: Palette,
) {
    fill_rect(pix, x, y, w, h, [0x11, 0x13, 0x18]);
    // Grade synthwave no fundo
    let horizon = y + h * 0.56;
    let step = 22.0_f32;
    let mut gx = x + 6.0;
    while gx < x + w - 4.0 {
        fill_rect(pix, gx, horizon, 1.5, y + h - horizon - 2.0, pal.magenta);
        gx += step;
    }
    let drift = ((tick % 10) as f32 / 10.0) * 14.0;
    let mut gy = horizon + drift;
    while gy < y + h - 4.0 {
        fill_rect(pix, x + 2.0, gy, w - 4.0, 1.5, pal.cyan);
        gy += 14.0;
    }
    // Cubo RGB CtrlDeck flutuante com sombra dura
    let sq = w.min(h).mul_add(0.30, 0.0).clamp(28.0, 62.0);
    let phase = (tick as f32) * 0.35;
    let oy = phase.sin() * (h * 0.08);
    let ox = (phase * 0.7).cos() * (w * 0.08);
    let cx = x + (w - sq) * 0.5 + ox;
    let cy = y + (h - sq) * 0.42 + oy;
    fill_rect(pix, cx + 4.0, cy + 4.0, sq, sq, [0x00, 0x00, 0x00]);
    fill_rect(pix, cx, cy, sq, sq, pal.yellow);
    stroke_rect(pix, cx, cy, sq, sq, 3.0, [0x00, 0x00, 0x00]);
    stroke_rect(pix, x, y, w, h, 2.0, pal.border);
}

/// Decodifica um GIF animado em quadros RGB24 redimensionados para `width × height`.
pub fn load_gif_frames(path: &Path, width: u16, height: u16) -> Result<Vec<AnimatedFrame>, String> {
    let file = File::open(path).map_err(|e| format!("Falha ao abrir GIF: {e}"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Falha ao ler metadados do GIF: {e}"))?;
    if meta.len() > MAX_GIF_FILE_BYTES {
        return Err(format!(
            "GIF excede o limite de {} MB.",
            MAX_GIF_FILE_BYTES / (1024 * 1024)
        ));
    }
    let mut decoder =
        GifDecoder::new(BufReader::new(file)).map_err(|e| format!("GIF inválido: {e}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_GIF_DIM);
    limits.max_image_height = Some(MAX_GIF_DIM);
    limits.max_alloc = Some(MAX_GIF_ALLOC_BYTES);
    decoder
        .set_limits(limits)
        .map_err(|e| format!("Limites do GIF excedidos: {e}"))?;
    let (gw, gh) = decoder.dimensions();
    if gw == 0 || gh == 0 {
        return Err("Dimensões do GIF inválidas.".to_string());
    }
    if gw > MAX_GIF_DIM || gh > MAX_GIF_DIM {
        return Err(format!(
            "Dimensões do GIF excedem o limite de {MAX_GIF_DIM} px."
        ));
    }

    let frames = decoder.into_frames();
    let mut out = Vec::new();
    for frame_res in frames.take(MAX_GIF_FRAMES) {
        let frame = frame_res.map_err(|e| format!("Erro ao decodificar quadro do GIF: {e}"))?;
        let delay: Duration = frame.delay().into();
        let dyn_img = image::DynamicImage::ImageRgba8(frame.into_buffer());
        let resized = dyn_img.resize_exact(
            u32::from(width),
            u32::from(height),
            image::imageops::FilterType::Triangle,
        );
        out.push(AnimatedFrame {
            width,
            height,
            rgb24: resized.to_rgb8().into_raw(),
            delay: delay.max(Duration::from_millis(33)),
        });
    }
    if out.is_empty() {
        return Err("GIF não contém quadros.".to_string());
    }
    Ok(out)
}

/// Separa um arquivo MJPEG bruto em quadros JPEG individuais pelos marcadores `FF D8`..`FF D9`.
pub fn split_mjpeg_frames(data: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let mut i = 0usize;
    while i + 1 < data.len() && frames.len() < MAX_MJPEG_FRAMES {
        if data[i] == 0xFF && data[i + 1] == 0xD8 {
            let start = i;
            let mut j = i + 2;
            let mut found = None;
            while j + 1 < data.len() {
                if data[j] == 0xFF && data[j + 1] == 0xD9 {
                    found = Some(j + 2);
                    break;
                }
                j += 1;
            }
            if let Some(end) = found {
                frames.push(data[start..end].to_vec());
                i = end;
                continue;
            }
            break;
        }
        i += 1;
    }
    frames
}

/// Carrega um arquivo MJPEG pré-processado (sem chamar `ffmpeg`) com teto de segurança.
pub fn load_mjpeg_frames(path: &Path) -> Result<Vec<Vec<u8>>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Falha ao ler MJPEG: {e}"))?;
    if meta.len() > MAX_MJPEG_FILE_BYTES {
        return Err("Arquivo MJPEG excede o limite de 64 MB.".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Falha ao abrir MJPEG: {e}"))?;
    let frames = split_mjpeg_frames(&bytes);
    if frames.is_empty() {
        return Err("Nenhum quadro JPEG válido (FF D8..FF D9) encontrado no arquivo.".to_string());
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rgb_ctrldeck_core::LcdLayoutPreset;

    fn sample_telemetry() -> TelemetrySnapshot {
        TelemetrySnapshot {
            cpu_usage_pct: 42.0,
            gpu_usage_pct: 68.0,
            gpu_temp_c: Some(59.0),
            ram_used_gb: 12.4,
            ram_total_gb: 32.0,
            ram_usage_pct: 38.7,
            disk_usage_pct: 55.0,
            net_down_mbps: 18.2,
            net_up_mbps: 4.5,
            cpu_history: vec![10.0, 25.0, 42.0, 38.0],
            gpu_history: vec![30.0, 50.0, 68.0, 62.0],
            cpu_temp_c: None,
        }
    }

    #[test]
    fn all_presets_render_within_960x480_and_fit_jpeg_budget() {
        let mut telemetry = sample_telemetry();
        telemetry.cpu_temp_c = Some(54.0);
        let weather = WeatherSnapshot {
            temp_c: 28.0,
            weather_code: 0,
            description: "Céu limpo".to_string(),
            is_day: true,
        };
        for preset in [
            LcdLayoutPreset::FullDashboard,
            LcdLayoutPreset::MinimalLarge,
            LcdLayoutPreset::MediaWeather,
        ] {
            for theme in [
                rgb_ctrldeck_core::LcdThemeMode::Night,
                rgb_ctrldeck_core::LcdThemeMode::Day,
            ] {
                let layers = preset.build_layers();
                for l in &layers {
                    assert!(l.x >= 0.0 && l.y >= 0.0, "{preset:?}: neg pos");
                    assert!(
                        l.x + l.w <= 960.0 && l.y + l.h <= 480.0,
                        "{preset:?} layer {} out of bounds",
                        l.id
                    );
                }
                let scene = LcdSceneConfig {
                    preset,
                    theme,
                    layers,
                    ..Default::default()
                };
                let input = DashboardInput {
                    scene: &scene,
                    telemetry: &telemetry,
                    weather: Some(&weather),
                    media: None,
                    hour_24: 20,
                    minute: 45,
                    second: 12,
                    gif_tick: 0,
                    gif_tiles: None,
                    anim_phase: 0.4,
                };
                let rgb = render_dashboard_rgb(960, 480, &input);
                assert_eq!(rgb.len(), 960 * 480 * 3);
                let (jpg, q) = crate::jungle_leopard_lcd::encode_rgb_to_jpeg(
                    &rgb,
                    960,
                    480,
                    88,
                    crate::jungle_leopard_lcd::DEFAULT_MAX_JPEG_KB,
                )
                .expect("JPEG YUV 4:2:0 deve codificar abaixo de 80 KB");
                assert!(
                    jpg.len() <= crate::jungle_leopard_lcd::DEFAULT_MAX_JPEG_KB * 1024,
                    "{preset:?} {theme:?}: JPEG excedeu 80 KB ({}, q={q})",
                    jpg.len()
                );
                if let Ok(dir) = std::env::var("RGB_CTRLDECK_SAVE_PREVIEWS") {
                    let p = std::path::Path::new(&dir)
                        .join(format!("lcd_preview_{preset:?}_{theme:?}.png").to_lowercase());
                    let img = image::RgbImage::from_raw(960, 480, rgb).unwrap();
                    img.save(&p).unwrap();
                    eprintln!("SAVED {} (jpg={} bytes, q={q})", p.display(), jpg.len());
                }
            }
        }
    }

    #[test]
    fn cpu_hero_fallback_when_pawnio_absent() {
        let telemetry = sample_telemetry();
        let scene = LcdSceneConfig::default();
        let input = DashboardInput {
            scene: &scene,
            telemetry: &telemetry,
            weather: None,
            media: None,
            hour_24: 21,
            minute: 10,
            second: 0,
            gif_tick: 0,
            gif_tiles: None,
            anim_phase: 0.0,
        };
        let rgb = render_dashboard_rgb(960, 480, &input);
        assert_eq!(rgb.len(), 960 * 480 * 3);
    }

    #[test]
    fn all_five_styles_and_reflow_no_media_with_gif_fit_budget() {
        let mut telemetry = sample_telemetry();
        telemetry.cpu_temp_c = Some(46.0);
        let weather = WeatherSnapshot {
            temp_c: 24.0,
            weather_code: 0,
            description: "Céu limpo".to_string(),
            is_day: true,
        };
        for style in LcdStyle::ALL {
            let mut scene = LcdSceneConfig {
                auto_reflow: true,
                style: Some(style),
                ..Default::default()
            };
            if let Some(m) = scene.layers.iter_mut().find(|l| l.id == "media") {
                m.enabled = false;
            }
            if matches!(style, LcdStyle::CyberPhosphor)
                && let Some(g) = scene.layers.iter_mut().find(|l| l.id == "gif_tile")
            {
                g.enabled = true;
            }
            let input = DashboardInput {
                scene: &scene,
                telemetry: &telemetry,
                weather: Some(&weather),
                media: None,
                hour_24: 6,
                minute: 18,
                second: 42,
                gif_tick: 4,
                gif_tiles: None,
                anim_phase: 0.85,
            };
            let rgb = render_dashboard_rgb(960, 480, &input);
            let (jpg, q) = crate::jungle_leopard_lcd::encode_rgb_to_jpeg(
                &rgb,
                960,
                480,
                88,
                crate::jungle_leopard_lcd::DEFAULT_MAX_JPEG_KB,
            )
            .expect("JPEG deve caber em 80 KB");
            assert!(jpg.len() <= crate::jungle_leopard_lcd::DEFAULT_MAX_JPEG_KB * 1024);
            if let Ok(dir) = std::env::var("RGB_CTRLDECK_SAVE_PREVIEWS") {
                let p = std::path::Path::new(&dir)
                    .join(format!("lcd_style_{style:?}.png").to_lowercase());
                let img = image::RgbImage::from_raw(960, 480, rgb).unwrap();
                img.save(&p).unwrap();
                eprintln!("SAVED {} (jpg={} bytes, q={q})", p.display(), jpg.len());
            }
        }
    }

    #[test]
    fn rotate_180_inverts_endpoints() {
        let rgb = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let rot = rotate_rgb24(&rgb, 2, 2, LcdRotation::Deg180);
        assert_eq!(&rot[0..3], &[10, 11, 12]);
        assert_eq!(&rot[9..12], &[1, 2, 3]);
    }

    #[test]
    fn faithful32x_otf_fonts_load_with_required_glyphs() {
        use ab_glyph::Font;
        let regular =
            FontRef::try_from_slice(FAITHFUL_REGULAR_OTF).expect("Faithful32xRegular.otf válido");
        let semibold =
            FontRef::try_from_slice(FAITHFUL_SEMIBOLD_OTF).expect("Faithful32xSemibold.otf válido");
        for ch in ['0', '9', 'A', 'é', 'ç', '°', '%'] {
            assert_ne!(
                regular.glyph_id(ch).0,
                0,
                "Regular sem glifo válido para '{ch}'"
            );
            assert_ne!(
                semibold.glyph_id(ch).0,
                0,
                "Semibold sem glifo válido para '{ch}'"
            );
        }
    }

    #[test]
    fn mjpeg_splitter_extracts_two_frames() {
        let data = [
            0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9, 0x00, 0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9,
        ];
        let frames = split_mjpeg_frames(&data);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], vec![0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9]);
        assert_eq!(frames[1], vec![0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9]);
    }

    #[test]
    fn load_gif_frames_rejects_oversized_file() {
        let path = std::env::temp_dir().join("rgb_ctrldeck_lcd_gif_oversized_file.gif");
        let file = File::create(&path).expect("cria arquivo temporário");
        file.set_len(MAX_GIF_FILE_BYTES + 1)
            .expect("define tamanho esparso do GIF");
        drop(file);

        let err = match load_gif_frames(&path, 8, 8) {
            Ok(_) => panic!("GIF acima do limite deveria ser rejeitado"),
            Err(e) => e,
        };
        let _ = std::fs::remove_file(&path);
        assert!(err.contains("excede o limite de"), "erro inesperado: {err}");
    }

    #[test]
    fn load_gif_frames_rejects_oversized_dimensions() {
        for (w, h) in [(2049u32, 1u32), (1u32, 2049u32)] {
            let path = std::env::temp_dir().join(format!("rgb_ctrldeck_lcd_gif_dims_{w}x{h}.gif"));
            {
                let file = File::create(&path).expect("cria arquivo temporário");
                let mut encoder = image::codecs::gif::GifEncoder::new(file);
                encoder
                    .encode_frame(image::Frame::new(image::RgbaImage::new(w, h)))
                    .expect("grava GIF válido");
            }

            let err = match load_gif_frames(&path, 8, 8) {
                Ok(_) => panic!("GIF {w}x{h} deveria ser rejeitado"),
                Err(e) => e,
            };
            let _ = std::fs::remove_file(&path);
            assert!(
                err.contains("Dimensões do GIF excedem")
                    || err.contains("Limites do GIF excedidos"),
                "GIF {w}x{h} gerou erro inesperado: {err}"
            );
        }
    }
}
