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

/// Fator multiplicador (0.0..=1.0) de um canal de correção de cor.
///
/// `color_correction` vem de config desserializada e pode ter menos de 3
/// elementos: índices ausentes caem no neutro `100` em vez de panicar.
/// Valores acima de 100 são limitados ao máximo.
fn correction_factor(correction: &[u8], channel: usize, brightness: f32) -> f32 {
    let pct = correction.get(channel).copied().unwrap_or(100).min(100);
    pct as f32 / 100.0 * brightness
}

/// Aplica brilho individual e correção R/G/B por canal (0..=100%).
pub fn apply_channel_adjustments(channels_cfg: &[ChannelConfig], frame: &mut [Vec<Rgb>]) {
    for (i, cfg) in channels_cfg.iter().enumerate() {
        let Some(buf) = frame.get_mut(i) else {
            break;
        };
        let b = cfg.brightness.min(100) as f32 / 100.0;
        // Leitura segura: canais ausentes caem no neutro 100 em vez de panicar.
        let cr = correction_factor(&cfg.color_correction, 0, b);
        let cg = correction_factor(&cfg.color_correction, 1, b);
        let cb = correction_factor(&cfg.color_correction, 2, b);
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

#[cfg(test)]
mod channel_adjustment_tests {
    use super::*;

    /// Constrói um `ChannelConfig` a partir de JSON puro (sem IO nem sockets).
    fn cfg(json: &str) -> ChannelConfig {
        serde_json::from_str(json).expect("JSON de ChannelConfig válido")
    }

    fn frame() -> Vec<Vec<Rgb>> {
        vec![vec![Rgb {
            r: 200,
            g: 100,
            b: 50,
        }]]
    }

    #[test]
    fn correcao_vazia_cai_no_neutro_sem_panicar() {
        let vazio: [u8; 0] = [];
        let v: &[u8] = &vazio;
        assert_eq!(correction_factor(v, 0, 1.0), 1.0);
        assert_eq!(correction_factor(v, 1, 1.0), 1.0);
        assert_eq!(correction_factor(v, 2, 1.0), 1.0);
        assert_eq!(correction_factor(v, 0, 0.5), 0.5);
    }

    #[test]
    fn correcao_de_um_elemento_usa_neutro_para_os_demais() {
        let um: [u8; 1] = [50];
        let v: &[u8] = &um;
        assert_eq!(correction_factor(v, 0, 1.0), 0.5);
        assert_eq!(correction_factor(v, 1, 1.0), 1.0);
        assert_eq!(correction_factor(v, 2, 1.0), 1.0);
    }

    #[test]
    fn correcao_de_dois_elementos_limita_e_completa_com_neutro() {
        let dois: [u8; 2] = [50, 200];
        let v: &[u8] = &dois;
        assert_eq!(correction_factor(v, 0, 1.0), 0.5);
        assert_eq!(correction_factor(v, 1, 1.0), 1.0);
        assert_eq!(correction_factor(v, 2, 1.0), 1.0);
    }

    #[test]
    fn correcao_de_tres_elementos_preserva_o_comportamento_atual() {
        let tres: [u8; 3] = [50, 100, 100];
        let v: &[u8] = &tres;
        assert_eq!(correction_factor(v, 0, 1.0), 0.5);
        assert_eq!(correction_factor(v, 1, 1.0), 1.0);
        assert_eq!(correction_factor(v, 2, 1.0), 1.0);
    }

    #[test]
    fn ajuste_aplicado_a_um_frame_real_nao_panica() {
        let c = cfg(
            r#"{"index":1,"name":"c","led_count":1,"reversed":false,"brightness":100,"color_correction":[50,100,100]}"#,
        );
        let mut f = frame();
        apply_channel_adjustments(&[c], &mut f);
        assert_eq!(f[0][0].r, 100);
        assert_eq!(f[0][0].g, 100);
        assert_eq!(f[0][0].b, 50);
    }

    #[test]
    fn tres_elementos_preservam_o_comportamento_atual() {
        let c = cfg(
            r#"{"index":1,"name":"c","led_count":1,"reversed":false,"brightness":50,"color_correction":[100,100,100]}"#,
        );
        let mut f = frame();
        apply_channel_adjustments(&[c], &mut f);
        assert_eq!(f[0][0].r, 100);
        assert_eq!(f[0][0].g, 50);
        assert_eq!(f[0][0].b, 25);
    }

    /// Canais ausentes (lista com 0, 1 ou 2 elementos) caem no neutro `100`
    /// em vez de panicar, e valores acima de 100 são limitados ao máximo.
    #[test]
    fn canais_ausentes_caem_no_neutro_100() {
        let vazio: [u8; 0] = [];
        let um: [u8; 1] = [50];
        let dois: [u8; 2] = [50, 200];
        let casos: [(&[u8], [f32; 3]); 3] = [
            (&vazio[..], [1.0, 1.0, 1.0]),
            (&um[..], [0.5, 1.0, 1.0]),
            (&dois[..], [0.5, 1.0, 1.0]),
        ];
        for (v, esperado) in casos {
            assert_eq!(correction_factor(v, 0, 1.0), esperado[0]);
            assert_eq!(correction_factor(v, 1, 1.0), esperado[1]);
            assert_eq!(correction_factor(v, 2, 1.0), esperado[2]);
        }
    }

    /// `color_correction` é um array fixo `[u8; 3]`: uma config desserializada
    /// com lista vazia/1/2 elementos é rejeitada de forma segura (erro tipado,
    /// sem panic) e o ajuste continua tolerante a slices curtos.
    #[test]
    fn config_com_lista_curta_e_rejeitada_sem_panicar() {
        let curtos = [
            r#"{"index":1,"name":"c","led_count":1,"reversed":false,"brightness":100,"color_correction":[]}"#,
            r#"{"index":1,"name":"c","led_count":1,"reversed":false,"brightness":100,"color_correction":[50]}"#,
            r#"{"index":1,"name":"c","led_count":1,"reversed":false,"brightness":100,"color_correction":[50,100]}"#,
        ];
        for json in curtos {
            assert!(serde_json::from_str::<ChannelConfig>(json).is_err());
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
    // Carga não finita (NaN/±Inf vindo de telemetria ou de config) cai no valor
    // neutro 0.0, evitando que o NaN atravesse o `clamp`/`lerp` e zere a fita
    // inteira no cast `as u8`.
    let load_pct = if load_pct.is_finite() { load_pct } else { 0.0 };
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
    // Mesma saneamento de `render_frame_with_telemetry`: NaN/±Inf vira 0.0.
    let load_pct = if load_pct.is_finite() { load_pct } else { 0.0 };
    let nx = (x / canvas_w.max(1.0)).clamp(0.0, 1.0);
    let ny = (y / canvas_h.max(1.0)).clamp(0.0, 1.0);
    let global_idx = (nx * 100.0 + ny * 20.0) as usize;
    let local_idx = (ny * 20.0) as usize;
    sample_effect(effect, t_secs, 1, local_idx, global_idx, 120, load_pct)
}

/// Multiplica `t * speed * k` sem deixar NaN/±Inf vazar para `rem_euclid`,
/// `sin` ou casts: se o produto não for finito, devolve `0.0`.
fn safe_phase(t: f32, speed: f32, k: f32) -> f32 {
    let v = t * speed * k;
    if v.is_finite() { v } else { 0.0 }
}

/// Velocidade efetiva de um efeito: `NaN`/±Inf caem no fallback `1.0` e
/// valores finitos são limitados a `0.0..=50.0`.
fn effective_speed(effect: &EffectKind) -> f32 {
    let raw = match *effect {
        EffectKind::Breathing { speed, .. }
        | EffectKind::Cycle { speed }
        | EffectKind::Rainbow { speed }
        | EffectKind::Wave { speed, .. }
        | EffectKind::Gradient { speed, .. }
        | EffectKind::Comet { speed, .. }
        | EffectKind::Twinkle { speed, .. } => speed,
        _ => 1.0,
    };
    if raw.is_finite() {
        raw.clamp(0.0, 50.0)
    } else {
        1.0
    }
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
    // Saneamento único de `speed` no topo: nenhum ramo recebe NaN/±Inf.
    let speed = effective_speed(effect);
    // Saneamento único de `load_pct`: NaN/±Inf viram 0.0 (evita `clamp` NaN e
    // canais contaminados que viram 0 no cast final).
    let load_pct = if load_pct.is_finite() { load_pct } else { 0.0 };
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
        EffectKind::Breathing { color, .. } => {
            let s = speed.max(0.05);
            let phase = (safe_phase(t, s, 1.5).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            color.scale_f32(phase)
        }
        EffectKind::Cycle { .. } => {
            let hue = safe_phase(t, speed, 36.0).rem_euclid(360.0);
            Rgb::from_hsv(hue, 1.0, 1.0)
        }
        EffectKind::Rainbow { .. } => {
            let denom = total_leds.max(1) as f32;
            let hue = ((global_idx as f32 / denom) * 360.0 + safe_phase(t, speed, 60.0))
                .rem_euclid(360.0);
            Rgb::from_hsv(hue, 1.0, 1.0)
        }
        EffectKind::Wave {
            color_a, color_b, ..
        } => {
            let w = ((global_idx as f32 * 0.25) - safe_phase(t, speed, 3.0)).sin() * 0.5 + 0.5;
            color_a.lerp(color_b, w)
        }
        EffectKind::Gradient {
            color_a,
            color_b,
            color_c,
            reversed,
            ..
        } => {
            let denom = total_leds.max(1) as f32;
            let base = global_idx as f32 / denom;
            let pos = if reversed { 1.0 - base } else { base };
            let phase = (pos + safe_phase(t, speed, 0.2)).rem_euclid(1.0);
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
        EffectKind::Comet { color, .. } => {
            let denom = total_leds.max(1) as f32;
            let head = safe_phase(t, speed, 25.0).rem_euclid(denom);
            let dist = (head - global_idx as f32).rem_euclid(denom);
            let tail = 14.0_f32;
            if dist < tail {
                let intensity = (1.0 - dist / tail).powi(2);
                color.scale_f32(intensity)
            } else {
                Rgb::BLACK
            }
        }
        EffectKind::Twinkle { color, .. } => {
            // Hash determinístico barato (sem RNG global) para cintilação suave.
            let bucket = safe_phase(t, speed, 2.0) as u32;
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

#[cfg(test)]
mod speed_sanitize_tests {
    use super::{EffectKind, Rgb, sample_effect};

    const T: f32 = 3.25;
    const TOTAL: usize = 120;

    fn red() -> Rgb {
        Rgb::from_hsv(0.0, 1.0, 1.0)
    }

    fn rgb_of(c: Rgb) -> (u8, u8, u8) {
        (c.r, c.g, c.b)
    }

    /// Os 7 efeitos animados que dependem de `speed`.
    fn effects(speed: f32) -> Vec<EffectKind> {
        vec![
            EffectKind::Breathing {
                color: red(),
                speed,
            },
            EffectKind::Cycle { speed },
            EffectKind::Rainbow { speed },
            EffectKind::Wave {
                color_a: red(),
                color_b: Rgb::from_hsv(120.0, 1.0, 1.0),
                speed,
            },
            EffectKind::Gradient {
                color_a: red(),
                color_b: Rgb::from_hsv(120.0, 1.0, 1.0),
                color_c: Rgb::from_hsv(240.0, 1.0, 1.0),
                speed,
                reversed: false,
            },
            EffectKind::Comet {
                color: red(),
                speed,
            },
            EffectKind::Twinkle {
                color: red(),
                speed,
            },
        ]
    }

    fn sample(effect: &EffectKind, global_idx: usize) -> (u8, u8, u8) {
        rgb_of(sample_effect(
            effect, T, 1, global_idx, global_idx, TOTAL, 0.0,
        ))
    }

    fn expected_speed(speed: f32) -> f32 {
        if speed.is_finite() {
            speed.clamp(0.0, 50.0)
        } else {
            1.0
        }
    }

    #[test]
    fn non_finite_speed_matches_fallback_or_clamped() {
        for &speed in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30_f32] {
            let want = expected_speed(speed);
            let bad = effects(speed);
            let good = effects(want);
            for (i, (b, g)) in bad.iter().zip(good.iter()).enumerate() {
                for &idx in &[0usize, 7, 59, 119] {
                    assert_eq!(sample(b, idx), sample(g, idx), "efeito {i} idx {idx}");
                }
            }
        }
    }

    #[test]
    fn non_finite_speed_still_produces_non_black() {
        for &speed in &[f32::NAN, f32::INFINITY, 1e30_f32] {
            let want = expected_speed(speed);
            let denom = TOTAL as f32;
            let head = (T * want * 25.0).rem_euclid(denom);
            let comet_idx = (head as usize).min(TOTAL - 1);
            let bad = effects(speed);
            // Cycle (1), Rainbow (2), Gradient (4), Comet (5), Twinkle (6).
            assert_ne!(sample(&bad[1], 0), (0, 0, 0), "cycle speed {speed}");
            assert_ne!(sample(&bad[2], 0), (0, 0, 0), "rainbow speed {speed}");
            assert_ne!(sample(&bad[4], 0), (0, 0, 0), "gradient speed {speed}");
            assert_ne!(sample(&bad[5], comet_idx), (0, 0, 0), "comet speed {speed}");
            assert_ne!(sample(&bad[6], 0), (0, 0, 0), "twinkle speed {speed}");
        }
    }

    #[test]
    fn finite_speeds_in_normal_range_are_unchanged() {
        for &speed in &[0.05_f32, 0.5, 1.0, 2.5, 5.0] {
            assert_eq!(expected_speed(speed), speed);
        }
        // speed 1.0 e t = 3.25: Cycle -> hue 117.0, Rainbow -> hue 195.0.
        let cycle = sample_effect(&EffectKind::Cycle { speed: 1.0 }, T, 1, 0, 0, TOTAL, 0.0);
        assert_eq!(rgb_of(cycle), rgb_of(Rgb::from_hsv(117.0, 1.0, 1.0)));
        let rainbow = sample_effect(&EffectKind::Rainbow { speed: 1.0 }, T, 1, 0, 0, TOTAL, 0.0);
        assert_eq!(rgb_of(rainbow), rgb_of(Rgb::from_hsv(195.0, 1.0, 1.0)));
    }
}

#[cfg(test)]
mod load_pct_sample_effect_tests {
    use super::{EffectKind, LoadMetric, Rgb, sample_effect};

    fn low() -> Rgb {
        Rgb::from_hsv(0.0, 1.0, 0.5)
    }
    fn mid() -> Rgb {
        Rgb::from_hsv(120.0, 1.0, 0.5)
    }
    fn high() -> Rgb {
        Rgb::from_hsv(240.0, 1.0, 0.5)
    }

    fn effect() -> EffectKind {
        EffectKind::ColorByLoad {
            low: low(),
            mid: mid(),
            high: high(),
            metric: LoadMetric::CpuLoad,
        }
    }

    fn sample(load: f32) -> Rgb {
        sample_effect(&effect(), 0.0, 1, 0, 0, 120, load)
    }

    /// NaN, +Inf e -Inf devem devolver exatamente `low`, sem canal NaN.
    #[test]
    fn non_finite_load_returns_low() {
        let want = low();
        for load in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let px = sample(load);
            assert_eq!(
                (px.r, px.g, px.b),
                (want.r, want.g, want.b),
                "load não finito {load}"
            );
        }
    }

    /// Valores finitos fora de 0..=100 continuam clampados como antes.
    #[test]
    fn finite_load_out_of_range_is_clamped() {
        assert_eq!(sample(-50.0), low());
        assert_eq!(sample(0.0), low());
        assert_eq!(sample(100.0), high());
        assert_eq!(sample(150.0), high());
    }
}

#[cfg(test)]
mod load_pct_sanitize_tests {
    use super::{EffectKind, LoadMetric};
    use crate::color::Rgb;
    use crate::effects::sample_effect_canvas;

    fn low() -> Rgb {
        Rgb::from_hsv(0.0, 1.0, 0.5)
    }
    fn mid() -> Rgb {
        Rgb::from_hsv(120.0, 1.0, 0.5)
    }
    fn high() -> Rgb {
        Rgb::from_hsv(240.0, 1.0, 0.5)
    }

    fn effect() -> EffectKind {
        EffectKind::ColorByLoad {
            low: low(),
            mid: mid(),
            high: high(),
            metric: LoadMetric::CpuLoad,
        }
    }

    /// NaN, +Inf e -Inf devem renderizar exatamente `low` (sem canal contaminado).
    #[test]
    fn non_finite_load_renders_low() {
        let eff = effect();
        for load in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let px = sample_effect_canvas(&eff, 0.0, 10.0, 10.0, 320.0, 200.0, load);
            assert_eq!(px, low(), "load não finito {load:?} deve renderizar `low`");
        }
    }

    /// Valores finitos mantêm a interpolação low → mid → high.
    #[test]
    fn finite_load_keeps_current_interpolation() {
        let eff = effect();
        assert_eq!(
            sample_effect_canvas(&eff, 0.0, 0.0, 0.0, 320.0, 200.0, 0.0),
            low()
        );
        assert_eq!(
            sample_effect_canvas(&eff, 0.0, 0.0, 0.0, 320.0, 200.0, 50.0),
            mid()
        );
        assert_eq!(
            sample_effect_canvas(&eff, 0.0, 0.0, 0.0, 320.0, 200.0, 100.0),
            high()
        );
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
    // Sensibilidade não finita (NaN/Inf vindo de config ou do pipeline de áudio)
    // cai no valor neutro documentado 1.0, evitando que o NaN propague pelo
    // `clamp`/`scale_f32` e zere o frame inteiro no cast `as u8`.
    let sens = if sensitivity.is_finite() {
        sensitivity.clamp(0.2, 5.0)
    } else {
        1.0
    };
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
            // Amostras não finitas são tratadas como 0.0 (silêncio nessa banda),
            // sem afetar os demais pixels.
            let raw = bands[band_idx];
            let raw = if raw.is_finite() { raw } else { 0.0 };
            let mag = (raw * sens).clamp(0.0, 1.0);
            let base = color_low.lerp(color_high, pos);
            *pixel = base.scale_f32(mag).scale_brightness(brightness_pct);
        }
        global_idx += len;
    }
    apply_channel_adjustments(channels, out_channels);
}

/// Testes puros do sanitization documentado em `render_audio_frame`.
#[cfg(test)]
mod audio_sanitize_tests {
    use super::render_audio_frame;
    use crate::color::Rgb;
    use crate::config::EngineConfig;

    /// Faixa de 16 bandas finitas e distintas entre si (nenhuma vale 0.0),
    /// para que qualquer pixel preto venha exclusivamente de uma banda zerada.
    fn bands() -> [f32; 16] {
        [
            0.05, 0.10, 0.20, 0.35, 0.50, 0.65, 0.80, 0.90, 0.75, 0.60, 0.45, 0.30, 0.20, 0.15,
            0.10, 0.05,
        ]
    }

    /// Dois canais do `EngineConfig::default()` (mesma fonte para todos os casos).
    fn two_channels() -> (Vec<usize>, Vec<bool>) {
        let cfg = EngineConfig::default();
        let chans = &cfg.channels[..2];
        (
            chans.iter().map(|c| usize::from(c.led_count)).collect(),
            chans.iter().map(|c| c.reversed).collect(),
        )
    }

    fn render(bands: &[f32; 16], sensitivity: f32) -> Vec<Vec<Rgb>> {
        let cfg = EngineConfig::default();
        let chans = &cfg.channels[..2];
        let mut out: Vec<Vec<Rgb>> = chans
            .iter()
            .map(|c| vec![Rgb::BLACK; usize::from(c.led_count)])
            .collect();
        render_audio_frame(
            bands,
            Rgb::new(255, 0, 0),
            Rgb::new(0, 0, 255),
            sensitivity,
            chans,
            100,
            &mut out,
        );
        out
    }

    /// Índices `(canal, pixel)` cujo `band_idx` aponta para a banda `k`, replicando
    /// exatamente a geometria usada por `render_audio_frame`.
    fn band_positions(k: usize) -> Vec<(usize, usize)> {
        let (lens, reversed) = two_channels();
        let total: usize = lens.iter().sum();
        let mut global = 0usize;
        let mut hits = Vec::new();
        for (ch, &len) in lens.iter().enumerate() {
            for i in 0..len {
                let sample_idx = if reversed[ch] && len > 0 {
                    len - 1 - i
                } else {
                    i
                };
                let pos = if total > 1 {
                    (global + sample_idx) as f32 / (total - 1) as f32
                } else {
                    0.0
                };
                let band = ((pos * 15.0).round() as usize).min(15);
                if band == k {
                    hits.push((ch, i));
                }
            }
            global += len;
        }
        hits
    }

    /// (a) `sensitivity` NaN/±Inf deve produzir buffers byte a byte idênticos
    /// ao caso neutro `sensitivity = 1.0`.
    #[test]
    fn non_finite_sensitivity_matches_neutral_one() {
        let base = render(&bands(), 1.0);
        let (lens, _) = two_channels();
        assert_eq!(base.len(), 2);
        for sens in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = render(&bands(), sens);
            assert_eq!(got.len(), 2, "sensitivity {sens:?}");
            for (ch, buf) in got.iter().enumerate() {
                assert_eq!(buf.len(), lens[ch], "canal {ch} com {sens:?}");
                assert_eq!(
                    buf, &base[ch],
                    "sensitivity {sens:?} divergiu no canal {ch}"
                );
            }
        }
    }

    /// (b) Banda NaN/±Inf renderiza como 0.0 apenas nos pixels daquela banda,
    /// sem contaminar os demais.
    #[test]
    fn non_finite_band_only_zeroes_its_own_pixels() {
        let (lens, _) = two_channels();
        for k in [0usize, 7, 15] {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut nan_bands = bands();
                nan_bands[k] = bad;
                let mut zero_bands = bands();
                zero_bands[k] = 0.0;

                let got = render(&nan_bands, 1.0);
                let want = render(&zero_bands, 1.0);

                assert_eq!(got.len(), 2, "banda {k} com {bad:?}");
                for (ch, buf) in got.iter().enumerate() {
                    assert_eq!(buf.len(), lens[ch], "banda {k} canal {ch}");
                }
                assert_eq!(got, want, "banda {k} com {bad:?} contaminou outros pixels");

                // Somente os pixels da banda `k` ficam em escala 0 (preto).
                let expected_zero = band_positions(k).len();
                let black = got
                    .iter()
                    .flat_map(|b| b.iter())
                    .filter(|&&p| p == Rgb::BLACK)
                    .count();
                assert_eq!(black, expected_zero, "banda {k} com {bad:?}");
            }
        }
    }
}

fn boost_saturation(c: Rgb, factor: f32) -> Rgb {
    let r = c.r as f32;
    let g = c.g as f32;
    let b = c.b as f32;
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    // Fator de saturação não finito cai no valor neutro documentado 1.0
    // (saturação original, sem alteração).
    let f = if factor.is_finite() {
        factor.clamp(0.0, 2.5)
    } else {
        1.0
    };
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
    // Saturação não finita (NaN/Inf) cai no valor neutro documentado 1.0.
    let saturation = if saturation.is_finite() {
        saturation
    } else {
        1.0
    };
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

    // Produto das dimensões com overflow (config corrompida) aborta sem escrever.
    let Some(grid_cells) = grid_w.checked_mul(grid_h) else {
        return;
    };
    if grid_w == 0 || grid_h == 0 || grid.len() < grid_cells {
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
            // Mapping corrompido/legado: índice fora da janela do componente é
            // tratado como ausente (fallback `local_i`), nunca usado em `dst_idx`.
            let mapped = comp
                .led_mapping
                .get(local_i)
                .copied()
                .filter(|&m| m < count)
                .unwrap_or(local_i);
            let Some(dst_idx) = start.checked_add(mapped) else {
                continue;
            };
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

    /// Mapping fora da janela do componente não vaza para LEDs de outro
    /// componente: o resultado é idêntico ao caso com `led_mapping` removido e
    /// nenhum buffer excede o `led_count` do canal.
    #[test]
    fn ambient_frame_invalid_led_mapping_is_ignored() {
        let channels = EngineConfig::default().channels;
        let grid = vec![Rgb::new(0, 128, 255); 32 * 18];

        let mut broken = CanvasLayout::default_phase2();
        let mut clean = CanvasLayout::default_phase2();
        for comp in &mut broken.components {
            let n = comp.led_coordinates.len();
            for m in comp.led_mapping.iter_mut() {
                *m = m.saturating_add(u32::MAX as _);
            }
            assert!(comp.led_mapping.iter().all(|&m| m >= n));
        }
        for comp in &mut clean.components {
            comp.led_mapping.clear();
        }

        let mut broken_out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let mut clean_out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        render_ambient_frame(&grid, 32, 18, &broken, &channels, 100, 1.2, &mut broken_out);
        render_ambient_frame(&grid, 32, 18, &clean, &channels, 100, 1.2, &mut clean_out);

        assert_eq!(
            broken_out, clean_out,
            "mapping inválido deve equivaler a ausente"
        );
        for (i, ch) in channels.iter().enumerate() {
            assert_eq!(broken_out[i].len(), usize::from(ch.led_count));
        }
    }

    /// `grid_w * grid_h` com overflow retorna sem escrever pixels nem panicar.
    #[test]
    fn ambient_frame_grid_overflow_returns_safely() {
        let channels = EngineConfig::default().channels;
        let grid = vec![Rgb::BLACK; 4];
        let layout = CanvasLayout::default_phase2();
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        render_ambient_frame(&grid, usize::MAX, 3, &layout, &channels, 100, 1.0, &mut out);
        for buf in &out {
            assert!(buf.iter().all(|&c| c == Rgb::BLACK));
        }
    }

    /// Bandas não finitas (NaN/±Inf) viram 0.0 localmente: os pixels das demais
    /// bandas permanecem idênticos ao caso finito equivalente e nada é zerado
    /// por contaminação.
    #[test]
    fn audio_frame_non_finite_bands_do_not_contaminate() {
        let channels = EngineConfig::default().channels;
        let low = Rgb::new(0, 255, 0);
        let high = Rgb::new(255, 0, 0);

        let mut bad = [0.0_f32; 16];
        bad[0] = f32::NAN;
        bad[1] = f32::INFINITY;
        bad[3] = f32::NEG_INFINITY;
        bad[8] = 0.8;
        bad[15] = 0.4;

        let mut good = bad;
        good[0] = 0.0;
        good[1] = 0.0;
        good[3] = 0.0;

        let mut bad_out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let mut good_out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        render_audio_frame(&bad, low, high, 1.0, &channels, 100, &mut bad_out);
        render_audio_frame(&good, low, high, 1.0, &channels, 100, &mut good_out);

        assert_eq!(
            bad_out, good_out,
            "bandas não finitas devem equivaler a 0.0"
        );
        let lit = bad_out
            .iter()
            .flatten()
            .filter(|&&c| c != Rgb::BLACK)
            .count();
        assert!(lit > 0, "nenhum pixel deve ser zerado por contaminação");
    }

    /// `sensitivity` não finita cai no neutro documentado 1.0.
    #[test]
    fn audio_frame_non_finite_sensitivity_matches_neutral() {
        let channels = EngineConfig::default().channels;
        let low = Rgb::new(0, 255, 0);
        let high = Rgb::new(255, 0, 0);
        let mut bands = [0.0_f32; 16];
        bands[2] = 0.5;
        bands[9] = 0.9;

        let mut reference: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        render_audio_frame(&bands, low, high, 1.0, &channels, 100, &mut reference);

        for sens in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
            render_audio_frame(&bands, low, high, sens, &channels, 100, &mut out);
            assert_eq!(
                out, reference,
                "sensitivity não finita {sens:?} deve usar 1.0"
            );
        }
    }

    /// `saturation` não finita em `render_ambient_frame` cai no neutro 1.0 sem
    /// panic e sem alterar a saída.
    #[test]
    fn ambient_frame_non_finite_saturation_matches_neutral() {
        let channels = EngineConfig::default().channels;
        let grid = vec![Rgb::new(0, 128, 255); 32 * 18];
        let layout = CanvasLayout::default_phase2();

        let mut reference: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        render_ambient_frame(&grid, 32, 18, &layout, &channels, 100, 1.0, &mut reference);

        for sat in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
            render_ambient_frame(&grid, 32, 18, &layout, &channels, 100, sat, &mut out);
            assert_eq!(
                out, reference,
                "saturation não finita {sat:?} deve usar 1.0"
            );
        }
    }

    #[test]
    fn audio_frame_sanitizes_non_finite_inputs() {
        let cfg = EngineConfig::default();
        let mut buf_bad: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let mut buf_neutral: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();

        let mut bands = [0.5_f32; 16];
        bands[3] = f32::NAN;
        bands[7] = f32::INFINITY;
        bands[9] = f32::NEG_INFINITY;
        let mut neutral = [0.5_f32; 16];
        neutral[3] = 0.0;
        neutral[7] = 0.0;
        neutral[9] = 0.0;

        render_audio_frame(
            &bands,
            Rgb::new(0, 255, 0),
            Rgb::new(255, 0, 0),
            f32::NAN,
            &cfg.channels,
            100,
            &mut buf_bad,
        );
        render_audio_frame(
            &neutral,
            Rgb::new(0, 255, 0),
            Rgb::new(255, 0, 0),
            1.0,
            &cfg.channels,
            100,
            &mut buf_neutral,
        );

        // NaN/Inf em `sensitivity` e `bands` equivalem ao caso neutro.
        assert_eq!(buf_bad, buf_neutral);
        // E o frame não é preto inesperadamente.
        assert!(buf_bad[0].iter().any(|&c| c != Rgb::BLACK));

        // Sensibilidade infinita também cai no neutro, sem panic.
        render_audio_frame(
            &bands,
            Rgb::new(0, 255, 0),
            Rgb::new(255, 0, 0),
            f32::INFINITY,
            &cfg.channels,
            100,
            &mut buf_bad,
        );
        assert_eq!(buf_bad, buf_neutral);
    }

    #[test]
    fn ambient_frame_sanitizes_non_finite_saturation() {
        let cfg = EngineConfig::default();
        let mut buf_bad: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let mut buf_neutral: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        let grid = vec![Rgb::new(0, 128, 255); 32 * 18];
        let layout = CanvasLayout::default_phase2();

        render_ambient_frame(
            &grid,
            32,
            18,
            &layout,
            &cfg.channels,
            100,
            f32::NAN,
            &mut buf_bad,
        );
        render_ambient_frame(
            &grid,
            32,
            18,
            &layout,
            &cfg.channels,
            100,
            1.0,
            &mut buf_neutral,
        );
        assert_eq!(buf_bad, buf_neutral);

        render_ambient_frame(
            &grid,
            32,
            18,
            &layout,
            &cfg.channels,
            100,
            f32::INFINITY,
            &mut buf_bad,
        );
        assert_eq!(buf_bad, buf_neutral);
        assert!(buf_bad[0].iter().any(|&c| c != Rgb::BLACK));
    }
}
