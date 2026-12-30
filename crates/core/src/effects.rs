use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::config::ChannelConfig;
use crate::layout::{CANVAS_HEIGHT, CANVAS_WIDTH, CanvasLayout};
use crate::strimer::FiveRowsStrimerParams;

/// Métrica de telemetria para o efeito `ColorByLoad`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadMetric {
    CpuLoad,
    GpuLoad,
    GpuTemp,
}

impl LoadMetric {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::CpuLoad => "Uso de CPU (%)",
            Self::GpuLoad => "Uso de GPU (%)",
            Self::GpuTemp => "Temperatura da GPU (°C)",
        }
    }
}

/// Efeitos nativos da Fase 1, 2 e 4+.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EffectKind {
    Off,
    Solid {
        color: Rgb,
    },
    Breathing {
        color: Rgb,
        speed: f32,
    },
    Cycle {
        speed: f32,
    },
    Rainbow {
        speed: f32,
    },
    Wave {
        color_a: Rgb,
        color_b: Rgb,
        speed: f32,
    },
    Gradient {
        color_a: Rgb,
        color_b: Rgb,
        color_c: Rgb,
        speed: f32,
        reversed: bool,
    },
    ColorByLoad {
        low: Rgb,
        mid: Rgb,
        high: Rgb,
        metric: LoadMetric,
    },
    AudioVisualizer {
        color_low: Rgb,
        color_high: Rgb,
        sensitivity: f32,
    },
    ScreenAmbient {
        monitor_index: u8,
        smoothing: f32,
        saturation: f32,
    },
    Comet {
        color: Rgb,
        speed: f32,
    },
    Twinkle {
        color: Rgb,
        speed: f32,
    },
    /// Acende apenas um canal (1..=8) para teste físico isolado.
    ChannelTest {
        channel: u8,
        color: Rgb,
    },
    /// Recriação nativa em Rust do efeito `5-FILEIRAS-STRIMER` (Fase 2).
    FiveRowsStrimer(Box<FiveRowsStrimerParams>),
}

impl EffectKind {
    /// Retorna `true` se o efeito muda com o tempo e precisa de loop contínuo.
    pub fn is_animated(&self) -> bool {
        !matches!(
            self,
            EffectKind::Off | EffectKind::Solid { .. } | EffectKind::ChannelTest { .. }
        )
    }
}

/// Aplica brilho individual e correção R/G/B por canal (0..=100%).
pub fn apply_channel_adjustments(channels_cfg: &[ChannelConfig], frame: &mut [Vec<Rgb>]) {
    for (i, cfg) in channels_cfg.iter().enumerate() {
        let Some(buf) = frame.get_mut(i) else {
            break;
        };
        let b = cfg.brightness.min(100) as f32 / 100.0;
        let cr = cfg.color_correction[0].min(100) as f32 / 100.0 * b;
        let cg = cfg.color_correction[1].min(100) as f32 / 100.0 * b;
        let cb = cfg.color_correction[2].min(100) as f32 / 100.0 * b;
        if (cr - 1.0).abs() < 0.001 && (cg - 1.0).abs() < 0.001 && (cb - 1.0).abs() < 0.001 {
            continue;
        }
        for px in buf.iter_mut() {
            px.r = (px.r as f32 * cr).round().clamp(0.0, 255.0) as u8;
            px.g = (px.g as f32 * cg).round().clamp(0.0, 255.0) as u8;
            px.b = (px.b as f32 * cb).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Preenche `out_channels` (8 vetores de `Rgb`) sem realocar se já dimensionado.
pub fn render_frame(
    effect: &EffectKind,
    t_secs: f32,
    channels: &[ChannelConfig],
    brightness_pct: u8,
    out_channels: &mut [Vec<Rgb>],
) {
    render_frame_with_telemetry(effect, t_secs, channels, brightness_pct, 0.0, out_channels);
}

/// Preenche `out_channels` levando em conta carga/temperatura (0..=100) para `ColorByLoad`.
pub fn render_frame_with_telemetry(
    effect: &EffectKind,
    t_secs: f32,
    channels: &[ChannelConfig],
    brightness_pct: u8,
    load_pct: f32,
    out_channels: &mut [Vec<Rgb>],
) {
    let total_leds: usize = channels.iter().map(|c| usize::from(c.led_count)).sum();
    let mut global_idx: usize = 0;

    for (ch_pos, cfg) in channels.iter().enumerate() {
        if ch_pos >= out_channels.len() {
            break;
        }
        let len = usize::from(cfg.led_count);
        let buf = &mut out_channels[ch_pos];
        buf.resize(len, Rgb::BLACK);

        for (i, pixel) in buf.iter_mut().enumerate() {
            let sample_idx = if cfg.reversed && len > 0 {
                len - 1 - i
            } else {
                i
            };
            let raw = sample_effect(
                effect,
                t_secs,
                cfg.index,
                sample_idx,
                global_idx + sample_idx,
                total_leds,
                load_pct,
            );
            *pixel = raw.scale_brightness(brightness_pct);
        }
        global_idx += len;
    }
    apply_channel_adjustments(channels, out_channels);
}

/// Amostra um efeito genérico em coordenadas 2D do canvas (`320×200`) para a prévia estilo SignalRGB.
pub fn sample_effect_canvas(
    effect: &EffectKind,
    t_secs: f32,
    x: f32,
    y: f32,
    canvas_w: f32,
    canvas_h: f32,
    load_pct: f32,
) -> Rgb {
    let nx = (x / canvas_w.max(1.0)).clamp(0.0, 1.0);
    let ny = (y / canvas_h.max(1.0)).clamp(0.0, 1.0);
    let global_idx = (nx * 100.0 + ny * 20.0) as usize;
    let local_idx = (ny * 20.0) as usize;
    sample_effect(effect, t_secs, 1, local_idx, global_idx, 120, load_pct)
}

fn sample_effect(
    effect: &EffectKind,
    t: f32,
    channel_index: u8,
    local_idx: usize,
    global_idx: usize,
    total_leds: usize,
    load_pct: f32,
) -> Rgb {
    match *effect {
        EffectKind::Off => Rgb::BLACK,
        EffectKind::Solid { color } => color,
        EffectKind::ChannelTest { channel, color } => {
            if channel_index == channel {
                color
            } else {
                Rgb::BLACK
            }
        }
        EffectKind::FiveRowsStrimer(_) => Rgb::BLACK,
        EffectKind::Breathing { color, speed } => {
            let s = speed.max(0.05);
            let phase = ((t * s * 1.5).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            color.scale_f32(phase)
        }
        EffectKind::Cycle { speed } => {
            let hue = (t * speed * 36.0).rem_euclid(360.0);
            Rgb::from_hsv(hue, 1.0, 1.0)
        }
        EffectKind::Rainbow { speed } => {
            let denom = total_leds.max(1) as f32;
            let hue = ((global_idx as f32 / denom) * 360.0 + t * speed * 60.0).rem_euclid(360.0);
            Rgb::from_hsv(hue, 1.0, 1.0)
        }
        EffectKind::Wave {
            color_a,
            color_b,
            speed,
        } => {
            let w = ((global_idx as f32 * 0.25) - t * speed * 3.0).sin() * 0.5 + 0.5;
            color_a.lerp(color_b, w)
        }
        EffectKind::Gradient {
            color_a,
            color_b,
            color_c,
            speed,
            reversed,
        } => {
            let denom = total_leds.max(1) as f32;
            let base = global_idx as f32 / denom;
            let pos = if reversed { 1.0 - base } else { base };
            let phase = (pos + t * speed * 0.2).rem_euclid(1.0);
            if phase < 0.5 {
                color_a.lerp(color_b, phase * 2.0)
            } else {
                color_b.lerp(color_c, (phase - 0.5) * 2.0)
            }
        }
        EffectKind::ColorByLoad { low, mid, high, .. } => {
            let frac = (load_pct / 100.0).clamp(0.0, 1.0);
            if frac < 0.5 {
                low.lerp(mid, frac * 2.0)
            } else {
                mid.lerp(high, (frac - 0.5) * 2.0)
            }
        }
        EffectKind::AudioVisualizer { color_low, .. } => color_low,
        EffectKind::ScreenAmbient { .. } => Rgb::BLACK,
        EffectKind::Comet { color, speed } => {
            let denom = total_leds.max(1) as f32;
            let head = (t * speed * 25.0).rem_euclid(denom);
            let dist = (head - global_idx as f32).rem_euclid(denom);
            let tail = 14.0_f32;
            if dist < tail {
                let intensity = (1.0 - dist / tail).powi(2);
                color.scale_f32(intensity)
            } else {
                Rgb::BLACK
            }
        }
        EffectKind::Twinkle { color, speed } => {
            // Hash determinístico barato (sem RNG global) para cintilação suave.
            let bucket = (t * speed * 2.0) as u32;
            let seed = (global_idx as u32)
                .wrapping_mul(2_654_435_761)
                .wrapping_add((local_idx as u32).wrapping_mul(1_013_904_223))
                .wrapping_add(bucket.wrapping_mul(1_664_525));
            let val = ((seed ^ (seed >> 13)) & 0xFF) as f32 / 255.0;
            if val > 0.72 {
                color.scale_f32((val - 0.72) / 0.28)
            } else {
                color.scale_f32(0.08)
            }
        }
    }
}

/// Renderiza o visualizador de áudio a partir de 16 bandas logarítmicas (`0.0..=1.0`).
pub fn render_audio_frame(
    bands: &[f32; 16],
    color_low: Rgb,
    color_high: Rgb,
    sensitivity: f32,
    channels: &[ChannelConfig],
    brightness_pct: u8,
    out_channels: &mut [Vec<Rgb>],
) {
    let sens = sensitivity.clamp(0.2, 5.0);
    let total_leds: usize = channels.iter().map(|c| usize::from(c.led_count)).sum();
    let mut global_idx = 0usize;

    for (ch_pos, cfg) in channels.iter().enumerate() {
        let Some(buf) = out_channels.get_mut(ch_pos) else {
            break;
        };
        let len = usize::from(cfg.led_count);
        buf.resize(len, Rgb::BLACK);

        for (i, pixel) in buf.iter_mut().enumerate() {
            let sample_idx = if cfg.reversed && len > 0 {
                len - 1 - i
            } else {
                i
            };
            let pos = if total_leds > 1 {
                (global_idx + sample_idx) as f32 / (total_leds - 1) as f32
            } else {
                0.0
            };
            let band_idx = ((pos * 15.0).round() as usize).min(15);
            let mag = (bands[band_idx] * sens).clamp(0.0, 1.0);
            let base = color_low.lerp(color_high, pos);
            *pixel = base.scale_f32(mag).scale_brightness(brightness_pct);
        }
        global_idx += len;
    }
    apply_channel_adjustments(channels, out_channels);
}

fn boost_saturation(c: Rgb, factor: f32) -> Rgb {
    let r = c.r as f32;
    let g = c.g as f32;
    let b = c.b as f32;
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let f = factor.clamp(0.0, 2.5);
    Rgb::new(
        (luma + (r - luma) * f).round().clamp(0.0, 255.0) as u8,
        (luma + (g - luma) * f).round().clamp(0.0, 255.0) as u8,
        (luma + (b - luma) * f).round().clamp(0.0, 255.0) as u8,
    )
}

/// Mapeia a grade de captura de tela (`grid_w × grid_h`) sobre as coordenadas do `CanvasLayout`.
#[allow(clippy::too_many_arguments)]
pub fn render_ambient_frame(
    grid: &[Rgb],
    grid_w: usize,
    grid_h: usize,
    layout: &CanvasLayout,
    channels: &[ChannelConfig],
    brightness_pct: u8,
    saturation: f32,
    out_channels: &mut [Vec<Rgb>],
) {
    for (ch_pos, cfg) in channels.iter().enumerate() {
        let Some(buf) = out_channels.get_mut(ch_pos) else {
            break;
        };
        let len = usize::from(cfg.led_count);
        buf.resize(len, Rgb::BLACK);
        for px in buf.iter_mut() {
            *px = Rgb::BLACK;
        }
    }

    if grid_w == 0 || grid_h == 0 || grid.len() < grid_w * grid_h {
        return;
    }

    let mut cursors = [0usize; 8];
    for comp in &layout.components {
        let ch_i = usize::from(comp.channel.saturating_sub(1));
        if comp.channel == 0 || ch_i >= 8 || ch_i >= out_channels.len() {
            continue;
        }
        let start = cursors[ch_i];
        let count = comp.led_coordinates.len();
        cursors[ch_i] += count;

        for (local_i, &[lx, ly]) in comp.led_coordinates.iter().enumerate() {
            let mapped = comp.led_mapping.get(local_i).copied().unwrap_or(local_i);
            let dst_idx = start + mapped;
            let Some(px) = out_channels[ch_i].get_mut(dst_idx) else {
                continue;
            };
            let cx = (comp.x + lx * comp.scale_x).clamp(0.0, CANVAS_WIDTH - 1.0);
            let cy = (comp.y + ly * comp.scale_y).clamp(0.0, CANVAS_HEIGHT - 1.0);
            let gx = ((cx / CANVAS_WIDTH) * grid_w as f32) as usize;
            let gy = ((cy / CANVAS_HEIGHT) * grid_h as f32) as usize;
            let sample = grid[gy.min(grid_h - 1) * grid_w + gx.min(grid_w - 1)];
            *px = boost_saturation(sample, saturation).scale_brightness(brightness_pct);
        }
    }
    apply_channel_adjustments(channels, out_channels);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EngineConfig;

    #[test]
    fn channel_test_lights_only_target_channel() {
        let cfg = EngineConfig::default();
        let mut buf: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let red = Rgb::new(255, 0, 0);
        render_frame(
            &EffectKind::ChannelTest {
                channel: 3,
                color: red,
            },
            0.0,
            &cfg.channels,
            100,
            &mut buf,
        );
        assert!(buf[0].iter().all(|&c| c == Rgb::BLACK));
        assert!(buf[2].iter().all(|&c| c == red));
        assert_eq!(buf[2].len(), 24);
        assert!(buf[4].iter().all(|&c| c == Rgb::BLACK));
    }

    #[test]
    fn all_effects_render_expected_lengths() {
        let cfg = EngineConfig::default();
        let mut buf: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let effects = [
            EffectKind::Off,
            EffectKind::Solid {
                color: Rgb::new(10, 20, 30),
            },
            EffectKind::Breathing {
                color: Rgb::new(255, 0, 128),
                speed: 1.0,
            },
            EffectKind::Cycle { speed: 1.0 },
            EffectKind::Rainbow { speed: 1.0 },
            EffectKind::Wave {
                color_a: Rgb::new(0, 0, 255),
                color_b: Rgb::new(255, 212, 0),
                speed: 1.0,
            },
            EffectKind::Comet {
                color: Rgb::WHITE,
                speed: 1.0,
            },
            EffectKind::Twinkle {
                color: Rgb::new(255, 62, 165),
                speed: 1.0,
            },
        ];
        for e in &effects {
            render_frame(e, 1.25, &cfg.channels, 80, &mut buf);
            for (i, ch) in cfg.channels.iter().enumerate() {
                assert_eq!(buf[i].len(), usize::from(ch.led_count));
            }
        }
    }

    #[test]
    fn static_vs_animated_classification() {
        assert!(!EffectKind::Off.is_animated());
        assert!(!EffectKind::Solid { color: Rgb::WHITE }.is_animated());
        assert!(
            !EffectKind::ChannelTest {
                channel: 1,
                color: Rgb::WHITE
            }
            .is_animated()
        );
        assert!(EffectKind::Rainbow { speed: 1.0 }.is_animated());
        assert!(EffectKind::Cycle { speed: 1.0 }.is_animated());
    }

    #[test]
    fn audio_and_ambient_render_cleanly() {
        let cfg = EngineConfig::default();
        let mut buf: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let mut bands = [0.0_f32; 16];
        bands[0] = 1.0;
        render_audio_frame(
            &bands,
            Rgb::new(0, 255, 0),
            Rgb::new(255, 0, 0),
            1.0,
            &cfg.channels,
            100,
            &mut buf,
        );
        assert_eq!(buf[0][0], Rgb::new(0, 255, 0));

        let grid = vec![Rgb::new(0, 128, 255); 32 * 18];
        let layout = CanvasLayout::default_phase2();
        render_ambient_frame(&grid, 32, 18, &layout, &cfg.channels, 100, 1.2, &mut buf);
        assert_eq!(buf[0].len(), 88);
        assert!(buf[0][0].b >= buf[0][0].g);
    }
}
