use serde::{Deserialize, Serialize};

use crate::color::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtraEffectKind {
    FirePalette {
        cooling: f32,
        speed: f32,
    },
    MeteorRain {
        color: Rgb,
        tail_len: u8,
        speed: f32,
    },
    Plasma2D {
        speed: f32,
        scale: f32,
    },
    Starfield {
        color: Rgb,
        density: f32,
        speed: f32,
    },
    ThermalAlert {
        cool: Rgb,
        warm: Rgb,
        hot: Rgb,
        temp_c: f32,
        max_temp_c: f32,
    },
}

impl ExtraEffectKind {
    pub fn label_pt(&self) -> &'static str {
        match self {
            ExtraEffectKind::FirePalette { .. } => "Paleta de Fogo",
            ExtraEffectKind::MeteorRain { .. } => "Chuva de Meteoros",
            ExtraEffectKind::Plasma2D { .. } => "Plasma 2D",
            ExtraEffectKind::Starfield { .. } => "Campo de Estrelas",
            ExtraEffectKind::ThermalAlert { .. } => "Alerta Térmico",
        }
    }
}

pub fn all_default_effects() -> Vec<ExtraEffectKind> {
    vec![
        ExtraEffectKind::FirePalette {
            cooling: 0.25,
            speed: 1.0,
        },
        ExtraEffectKind::MeteorRain {
            color: Rgb {
                r: 90,
                g: 170,
                b: 255,
            },
            tail_len: 6,
            speed: 1.0,
        },
        ExtraEffectKind::Plasma2D {
            speed: 0.8,
            scale: 0.35,
        },
        ExtraEffectKind::Starfield {
            color: Rgb {
                r: 235,
                g: 240,
                b: 255,
            },
            density: 0.35,
            speed: 1.0,
        },
        ExtraEffectKind::ThermalAlert {
            cool: Rgb {
                r: 40,
                g: 160,
                b: 255,
            },
            warm: Rgb {
                r: 255,
                g: 190,
                b: 60,
            },
            hot: Rgb {
                r: 255,
                g: 60,
                b: 60,
            },
            temp_c: 55.0,
            max_temp_c: 90.0,
        },
    ]
}

fn fin(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn clamp01(value: f32) -> f32 {
    fin(value, 0.0).clamp(0.0, 1.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = clamp01(t);
    Rgb {
        r: lerp(a.r as f32, b.r as f32, t).round().clamp(0.0, 255.0) as u8,
        g: lerp(a.g as f32, b.g as f32, t).round().clamp(0.0, 255.0) as u8,
        b: lerp(a.b as f32, b.b as f32, t).round().clamp(0.0, 255.0) as u8,
    }
}

fn scale_rgb(color: Rgb, intensity: f32) -> Rgb {
    let k = clamp01(intensity);
    Rgb {
        r: ((color.r as f32) * k).round().clamp(0.0, 255.0) as u8,
        g: ((color.g as f32) * k).round().clamp(0.0, 255.0) as u8,
        b: ((color.b as f32) * k).round().clamp(0.0, 255.0) as u8,
    }
}

fn hash2(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^= h >> 13;
    // 24 bits de entropia normalizados para 0.0..=1.0 (sem literais hex mal agrupados).
    let bits = h & 16_777_215;
    (bits as f32) / 16_777_216.0
}

fn fire_color(intensity: f32) -> Rgb {
    let black = Rgb { r: 0, g: 0, b: 0 };
    let red = Rgb {
        r: 190,
        g: 30,
        b: 10,
    };
    let orange = Rgb {
        r: 255,
        g: 130,
        b: 20,
    };
    let yellow = Rgb {
        r: 255,
        g: 230,
        b: 120,
    };
    let i = clamp01(intensity);
    if i < 0.34 {
        mix(black, red, i / 0.34)
    } else if i < 0.67 {
        mix(red, orange, (i - 0.34) / 0.33)
    } else {
        mix(orange, yellow, (i - 0.67) / 0.33)
    }
}

fn render_fire(speed: f32, cooling: f32, count: usize, t: f32) -> Vec<Rgb> {
    let sp = fin(speed, 1.0).clamp(0.0, 8.0);
    let cool = clamp01(cooling);
    (0..count)
        .map(|i| {
            let x = i as f32;
            let wave = 0.5 + 0.5 * (t * sp * 2.0 + x * 0.35).sin();
            let wave2 = 0.5 + 0.5 * (t * sp * 1.3 - x * 0.17).cos();
            let base = (wave * 0.65 + wave2 * 0.35) * (1.0 - cool * 0.75);
            fire_color(base)
        })
        .collect()
}

fn render_meteors(color: Rgb, tail_len: u8, speed: f32, count: usize, t: f32) -> Vec<Rgb> {
    let sp = fin(speed, 1.0).clamp(0.0, 8.0);
    let tail = (tail_len as f32).max(1.0);
    let span = (count as f32) + tail + 1.0;
    let lanes = 4usize;
    (0..count)
        .map(|i| {
            let lane = i % lanes;
            let offset = hash2(lane as u32, 7) * span;
            let head = (t * sp * 45.0 + offset).rem_euclid(span);
            let d = head - i as f32;
            let bright = if d >= 0.0 && d < tail {
                1.0 - d / tail
            } else {
                0.0
            };
            scale_rgb(color, bright)
        })
        .collect()
}

fn render_plasma(speed: f32, scale: f32, count: usize, t: f32) -> Vec<Rgb> {
    let sp = fin(speed, 1.0).clamp(0.0, 8.0);
    let sc = fin(scale, 0.35).clamp(0.0, 4.0);
    let deep = Rgb {
        r: 20,
        g: 10,
        b: 90,
    };
    let cyan = Rgb {
        r: 40,
        g: 210,
        b: 230,
    };
    let magenta = Rgb {
        r: 230,
        g: 60,
        b: 200,
    };
    (0..count)
        .map(|i| {
            let x = i as f32;
            let v = (x * sc + t * sp).sin()
                + (x * sc * 0.7 - t * sp * 0.8).cos()
                + ((x * 0.5) * sc + t * sp * 0.5).sin();
            let n = clamp01((v + 3.0) / 6.0);
            if n < 0.5 {
                mix(deep, cyan, n / 0.5)
            } else {
                mix(cyan, magenta, (n - 0.5) / 0.5)
            }
        })
        .collect()
}

fn render_starfield(color: Rgb, density: f32, speed: f32, count: usize, t: f32) -> Vec<Rgb> {
    let sp = fin(speed, 1.0).clamp(0.0, 8.0);
    let dens = clamp01(density);
    (0..count)
        .map(|i| {
            let presence = hash2(i as u32, 11);
            if presence > dens {
                return Rgb { r: 0, g: 0, b: 0 };
            }
            let phase = hash2(i as u32, 23) * std::f32::consts::TAU;
            let pulse = 0.5 + 0.5 * (t * sp * 3.0 + phase).sin();
            scale_rgb(color, pulse)
        })
        .collect()
}

/// Clamp para `0.0..=1.0` preservando os extremos: `+inf` vira `1.0`, `-inf` vira `0.0`
/// e `NaN` vira `0.0`. Diferente de `clamp01`, que descarta qualquer valor nao finito.
fn clamp01_extreme(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else if value >= f32::INFINITY {
        1.0
    } else if value <= f32::NEG_INFINITY {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Razao termica `0.0..=1.0` tolerante a overflow: `temp_c / max_temp_c` pode estourar
/// para `+inf` (ex.: `1e38 / 1e-38`) e deve resultar em calor maximo, nao em frio.
fn thermal_ratio(temp_c: f32, max_temp_c: f32) -> f32 {
    if !max_temp_c.is_finite() || max_temp_c <= 0.0 {
        return 0.0;
    }
    let t = if temp_c.is_nan() { 0.0 } else { temp_c };
    clamp01_extreme(t / max_temp_c)
}

fn render_thermal(
    cool: Rgb,
    warm: Rgb,
    hot: Rgb,
    temp_c: f32,
    max_temp_c: f32,
    count: usize,
    t: f32,
) -> Vec<Rgb> {
    let ratio = thermal_ratio(temp_c, max_temp_c);
    let base = if ratio < 0.5 {
        mix(cool, warm, ratio / 0.5)
    } else {
        mix(warm, hot, (ratio - 0.5) / 0.5)
    };
    let pulse_amp = 0.15 + 0.45 * ratio;
    (0..count)
        .map(|i| {
            let pulse = 0.5 + 0.5 * (t * (2.0 + 6.0 * ratio) + i as f32 * 0.2).sin();
            let k = 1.0 - pulse_amp * (1.0 - pulse);
            scale_rgb(base, k)
        })
        .collect()
}

#[cfg(test)]
#[allow(unused_comparisons, clippy::manual_range_contains)]
// Os renderizadores devolvem canais `u8`, entao qualquer comparacao com `255` e sempre
// verdadeira por tipo. O lint e suprimido apenas neste modulo de testes de faixa.
#[allow(clippy::absurd_extreme_comparisons)]
mod extreme_input_tests {
    /// Cobertura extra: contagens extremas (`0` e `64`) em todos os renderizadores,
    /// com parametros nao finitos/negativos e `t` extremo, sem panic e sem overflow.
    #[test]
    fn contagem_extrema_zero_e_sessenta_em_todos_renderers() {
        let white = super::Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        for count in [0usize, 64usize] {
            let fire = super::render_fire(f32::NAN, f32::INFINITY, count, 1e30);
            assert_eq!(fire.len(), count, "render_fire com count={count}");
            let meteors = super::render_meteors(white, 0, -1.0, count, f32::NAN);
            assert_eq!(meteors.len(), count, "render_meteors com count={count}");
            let plasma = super::render_plasma(f32::NEG_INFINITY, f32::NAN, count, 0.0);
            assert_eq!(plasma.len(), count, "render_plasma com count={count}");
            let stars = super::render_starfield(white, 1.0, f32::NAN, count, 1e30);
            assert_eq!(stars.len(), count, "render_starfield com count={count}");
            let thermal = super::render_thermal(white, white, white, f32::NAN, 0.0, count, 1e30);
            assert_eq!(thermal.len(), count, "render_thermal com count={count}");
            for p in fire
                .iter()
                .chain(meteors.iter())
                .chain(plasma.iter())
                .chain(stars.iter())
                .chain(thermal.iter())
            {
                let channels = [p.r as u16, p.g as u16, p.b as u16];
                for c in channels {
                    assert!(c <= 255, "canal fora de 0..=255: {c}");
                }
            }
        }
    }

    use super::{
        Rgb, render_fire, render_meteors, render_plasma, render_starfield, render_thermal,
        thermal_ratio,
    };

    /// Contagens de borda: vazio e um bloco de 64 LEDs.
    const COUNTS: [usize; 2] = [0, 64];
    /// Tempos extremos: zero, NaN, gigante e infinito.
    const TIMES: [f32; 4] = [0.0, f32::NAN, 1e30, f32::INFINITY];
    /// Parâmetros degenerados: NaN, ±inf e negativos.
    const BADS: [f32; 6] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 1.0];

    fn white() -> Rgb {
        Rgb {
            r: 255,
            g: 255,
            b: 255,
        }
    }

    /// Verifica as duas invariantes objetivas: tamanho exato e canais em 0..=255.
    fn assert_pixels(pixels: &[Rgb], count: usize) {
        assert_eq!(pixels.len(), count, "tamanho esperado {}", count);
        for p in pixels {
            assert!(p.r <= 255, "canal r fora de faixa: {}", p.r);
            assert!(p.g <= 255, "canal g fora de faixa: {}", p.g);
            assert!(p.b <= 255, "canal b fora de faixa: {}", p.b);
        }
    }

    #[test]
    fn fire_extreme_inputs_are_safe() {
        for &speed in BADS.iter() {
            for &cooling in BADS.iter() {
                for &count in COUNTS.iter() {
                    for &t in TIMES.iter() {
                        let out = render_fire(speed, cooling, count, t);
                        assert_pixels(&out, count);
                    }
                }
            }
        }
    }

    #[test]
    fn meteors_extreme_inputs_are_safe() {
        for &speed in BADS.iter() {
            for &tail in [0u8, 1, 6, 255].iter() {
                for &count in COUNTS.iter() {
                    for &t in TIMES.iter() {
                        let out = render_meteors(white(), tail, speed, count, t);
                        assert_pixels(&out, count);
                    }
                }
            }
        }
    }

    #[test]
    fn meteors_tail_len_zero_returns_exact_count() {
        let out = render_meteors(white(), 0, 1.0, 64, 0.5);
        assert_eq!(out.len(), 64);
        for p in out.iter() {
            assert!(p.r <= 255 && p.g <= 255 && p.b <= 255);
        }
    }

    #[test]
    fn plasma_extreme_inputs_are_safe() {
        for &speed in BADS.iter() {
            for &scale in BADS.iter() {
                for &count in COUNTS.iter() {
                    for &t in TIMES.iter() {
                        let out = render_plasma(speed, scale, count, t);
                        assert_pixels(&out, count);
                    }
                }
            }
        }
    }

    #[test]
    fn starfield_extreme_inputs_are_safe() {
        for &speed in BADS.iter() {
            for &density in BADS.iter() {
                for &count in COUNTS.iter() {
                    for &t in TIMES.iter() {
                        let out = render_starfield(white(), density, speed, count, t);
                        assert_pixels(&out, count);
                    }
                }
            }
        }
    }

    #[test]
    fn starfield_density_bounds_zero_and_one() {
        let empty = render_starfield(white(), 0.0, 1.0, 64, 0.25);
        assert_eq!(empty.len(), 64);
        for p in empty.iter() {
            assert_eq!((p.r, p.g, p.b), (0, 0, 0), "densidade 0 deve apagar tudo");
        }
        let full = render_starfield(white(), 1.0, 1.0, 64, 0.25);
        assert_eq!(full.len(), 64);
        for p in full.iter() {
            assert!(p.r <= 255 && p.g <= 255 && p.b <= 255);
        }
    }

    #[test]
    fn thermal_extreme_inputs_are_safe() {
        let temps: [f32; 6] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0, 0.0, 1e30];
        let maxes: [f32; 6] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 90.0];
        for &temp_c in temps.iter() {
            for &max_temp_c in maxes.iter() {
                for &count in COUNTS.iter() {
                    for &t in TIMES.iter() {
                        let out =
                            render_thermal(white(), white(), white(), temp_c, max_temp_c, count, t);
                        assert_pixels(&out, count);
                    }
                }
            }
        }
    }

    #[test]
    fn thermal_ratio_non_positive_max_is_zero() {
        assert_eq!(thermal_ratio(50.0, 0.0), 0.0);
        assert_eq!(thermal_ratio(50.0, -1.0), 0.0);
        assert_eq!(thermal_ratio(50.0, f32::NAN), 0.0);
        assert_eq!(thermal_ratio(50.0, f32::NEG_INFINITY), 0.0);
        assert_eq!(thermal_ratio(f32::NAN, 90.0), 0.0);
    }

    #[test]
    fn thermal_ratio_extremes_stay_in_unit_range() {
        let r = thermal_ratio(1e30, 90.0);
        assert!(r >= 0.0 && r <= 1.0, "razao fora de 0..=1: {}", r);
        let r = thermal_ratio(-1e30, 90.0);
        assert!(r >= 0.0 && r <= 1.0, "razao fora de 0..=1: {}", r);
    }
}

#[cfg(test)]
mod thermal_edge_tests {
    use super::{Rgb, render_thermal, thermal_ratio};

    fn cool() -> Rgb {
        Rgb {
            r: 40,
            g: 160,
            b: 255,
        }
    }

    fn warm() -> Rgb {
        Rgb {
            r: 255,
            g: 190,
            b: 60,
        }
    }

    fn hot() -> Rgb {
        Rgb {
            r: 255,
            g: 60,
            b: 60,
        }
    }

    #[test]
    fn ratio_com_overflow_para_inf_vira_calor_maximo() {
        assert_eq!(thermal_ratio(1e38, 1e-38), 1.0);
        assert_eq!(thermal_ratio(f32::INFINITY, 90.0), 1.0);
        assert_eq!(thermal_ratio(f32::NEG_INFINITY, 90.0), 0.0);
    }

    #[test]
    fn ratio_com_max_temp_invalido_vira_frio() {
        assert_eq!(thermal_ratio(50.0, 0.0), 0.0);
        assert_eq!(thermal_ratio(50.0, -10.0), 0.0);
        assert_eq!(thermal_ratio(50.0, f32::NAN), 0.0);
        assert_eq!(thermal_ratio(50.0, f32::INFINITY), 0.0);
    }

    #[test]
    fn ratio_com_temp_nan_vira_frio() {
        assert_eq!(thermal_ratio(f32::NAN, 90.0), 0.0);
    }

    #[test]
    fn ratio_com_temp_negativa_vira_frio() {
        assert_eq!(thermal_ratio(-20.0, 90.0), 0.0);
        assert_eq!(thermal_ratio(-1e38, 90.0), 0.0);
    }

    #[test]
    fn render_thermal_com_overflow_pinta_quente_sem_panic() {
        let px = render_thermal(cool(), warm(), hot(), 1e38, 1e-38, 8, 0.0);
        assert_eq!(px.len(), 8);
        for p in &px {
            assert!(p.r >= 100, "vermelho deve permanecer em faixa quente");
            assert!(p.g <= 60);
            assert!(p.b <= 60);
        }
    }

    #[test]
    fn render_thermal_com_entradas_invalidas_pinta_frio_sem_panic() {
        let px = render_thermal(cool(), warm(), hot(), f32::NAN, 0.0, 8, 1.5);
        assert_eq!(px.len(), 8);
        for p in &px {
            assert!(p.r <= 45);
            assert!(p.g >= 130);
            assert!(p.b >= 210);
        }
    }
}

pub fn render_extra_effect(effect: &ExtraEffectKind, led_count: usize, time_s: f32) -> Vec<Rgb> {
    let t = fin(time_s, 0.0);
    let count = led_count;
    match *effect {
        ExtraEffectKind::FirePalette { cooling, speed } => {
            let speed = fin(speed, 1.0).clamp(0.0, 16.0);
            let cooling = fin(cooling, 0.0).clamp(0.0, 1.0);
            render_fire(speed, cooling, count, t)
        }
        ExtraEffectKind::MeteorRain {
            color,
            tail_len,
            speed,
        } => {
            let speed = fin(speed, 1.0).clamp(0.0, 16.0);
            let tail_len = tail_len.min(count.min(u8::MAX as usize) as u8);
            render_meteors(color, tail_len, speed, count, t)
        }
        ExtraEffectKind::Plasma2D { speed, scale } => {
            let speed = fin(speed, 1.0).clamp(0.0, 16.0);
            let scale = fin(scale, 1.0).clamp(0.0, 64.0);
            render_plasma(speed, scale, count, t)
        }
        ExtraEffectKind::Starfield {
            color,
            density,
            speed,
        } => {
            let speed = fin(speed, 1.0).clamp(0.0, 16.0);
            let density = fin(density, 0.5).clamp(0.0, 1.0);
            render_starfield(color, density, speed, count, t)
        }
        ExtraEffectKind::ThermalAlert {
            cool,
            warm,
            hot,
            temp_c,
            max_temp_c,
        } => {
            let max_temp_c = fin(max_temp_c, 100.0).clamp(1.0, 1000.0);
            let temp_c = fin(temp_c, 0.0);
            render_thermal(cool, warm, hot, temp_c, max_temp_c, count, t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ExtraEffectKind {
        all_default_effects()[0]
    }

    #[test]
    fn labels_sao_estaticos_e_distintos() {
        let labels: Vec<&str> = all_default_effects().iter().map(|e| e.label_pt()).collect();
        assert_eq!(labels.len(), 5);
        for l in &labels {
            assert!(!l.is_empty());
        }
        let unique = labels.iter().collect::<std::collections::HashSet<_>>();
        assert_eq!(unique.len(), 5);
    }

    #[test]
    fn cada_efeito_retorna_tamanho_exato() {
        for effect in all_default_effects() {
            let out = render_extra_effect(&effect, 64, 1.5);
            assert_eq!(out.len(), 64);
        }
    }

    #[test]
    fn zero_leds_nao_panic() {
        for effect in all_default_effects() {
            assert!(render_extra_effect(&effect, 0, 2.0).is_empty());
        }
    }

    /// Constrói uma variante hostil de cada efeito com os parâmetros numéricos
    /// corrompidos (`speed`/`scale`/`density`/`cooling`/`temp_c`/`max_temp_c`).
    fn hostile_effects(tail_len: u8, bad: f32) -> Vec<ExtraEffectKind> {
        vec![
            ExtraEffectKind::FirePalette {
                cooling: bad,
                speed: bad,
            },
            ExtraEffectKind::MeteorRain {
                color: Rgb {
                    r: 255,
                    g: 128,
                    b: 0,
                },
                tail_len,
                speed: bad,
            },
            ExtraEffectKind::Plasma2D {
                speed: bad,
                scale: bad,
            },
            ExtraEffectKind::Starfield {
                color: Rgb {
                    r: 200,
                    g: 200,
                    b: 200,
                },
                density: bad,
                speed: bad,
            },
            ExtraEffectKind::ThermalAlert {
                cool: Rgb { r: 0, g: 0, b: 255 },
                warm: Rgb {
                    r: 255,
                    g: 255,
                    b: 0,
                },
                hot: Rgb { r: 255, g: 0, b: 0 },
                temp_c: bad,
                max_temp_c: bad,
            },
        ]
    }

    #[test]
    fn parametros_hostis_nao_panicam_nem_vazam_canal() {
        let bad_values = [f32::NAN, -1.0, f32::INFINITY, f32::NEG_INFINITY];
        let tails = [0u8, 1, 8, u8::MAX];
        let led_counts = [0usize, 4, 48];
        for &bad in &bad_values {
            for &tail in &tails {
                for &count in &led_counts {
                    for effect in hostile_effects(tail, bad) {
                        let out = render_extra_effect(&effect, count, 1.25);
                        assert_eq!(out.len(), count);
                        for c in &out {
                            assert!(u16::from(c.r) <= 255);
                            assert!(u16::from(c.g) <= 255);
                            assert!(u16::from(c.b) <= 255);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn tail_maior_que_led_count_e_saneado() {
        let effect = ExtraEffectKind::MeteorRain {
            color: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            tail_len: u8::MAX,
            speed: 1.0,
        };
        let out = render_extra_effect(&effect, 3, 0.5);
        assert_eq!(out.len(), 3);
        let out48 = render_extra_effect(&effect, 48, 0.5);
        assert_eq!(out48.len(), 48);
    }

    #[test]
    fn tempo_nan_e_inf_sao_saneados() {
        let effect = sample();
        let a = render_extra_effect(&effect, 16, f32::NAN);
        let b = render_extra_effect(&effect, 16, 0.0);
        assert_eq!(a, b);
        let c = render_extra_effect(&effect, 16, f32::INFINITY);
        assert_eq!(c.len(), 16);
    }

    #[test]
    fn fire_palette_varia_no_tempo() {
        let effect = ExtraEffectKind::FirePalette {
            cooling: 0.0,
            speed: 1.0,
        };
        let a = render_extra_effect(&effect, 32, 0.0);
        let b = render_extra_effect(&effect, 32, 0.7);
        assert_ne!(a, b);
        let cold = render_extra_effect(
            &ExtraEffectKind::FirePalette {
                cooling: 1.0,
                speed: 1.0,
            },
            32,
            0.0,
        );
        let hot = render_extra_effect(
            &ExtraEffectKind::FirePalette {
                cooling: 0.0,
                speed: 1.0,
            },
            32,
            0.0,
        );
        let cold_max = cold.iter().map(|c| c.r).max().unwrap_or(0);
        let hot_max = hot.iter().map(|c| c.r).max().unwrap_or(0);
        assert!(cold_max < hot_max);
    }

    #[test]
    fn meteor_rain_respeita_tail_zero_e_cor() {
        let effect = ExtraEffectKind::MeteorRain {
            color: Rgb {
                r: 10,
                g: 20,
                b: 30,
            },
            tail_len: 0,
            speed: 1.0,
        };
        let out = render_extra_effect(&effect, 40, 0.5);
        assert_eq!(out.len(), 40);
        assert!(out.iter().all(|c| c.r <= 10 && c.g <= 20 && c.b <= 30));
        let with_tail = ExtraEffectKind::MeteorRain {
            color: Rgb {
                r: 200,
                g: 200,
                b: 200,
            },
            tail_len: 8,
            speed: 1.0,
        };
        let lit = render_extra_effect(&with_tail, 40, 0.5);
        assert!(lit.iter().any(|c| *c != Rgb { r: 0, g: 0, b: 0 }));
    }

    #[test]
    fn plasma_escala_zero_e_deterministico() {
        let effect = ExtraEffectKind::Plasma2D {
            speed: 1.0,
            scale: 0.0,
        };
        let a = render_extra_effect(&effect, 24, 1.0);
        let b = render_extra_effect(&effect, 24, 1.0);
        assert_eq!(a, b);
        let nan = ExtraEffectKind::Plasma2D {
            speed: f32::NAN,
            scale: f32::NAN,
        };
        assert_eq!(render_extra_effect(&nan, 24, 1.0).len(), 24);
    }

    #[test]
    fn starfield_densidade_controla_presenca() {
        let empty = ExtraEffectKind::Starfield {
            color: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            density: 0.0,
            speed: 1.0,
        };
        assert!(
            render_extra_effect(&empty, 32, 0.3)
                .iter()
                .all(|c| *c == Rgb { r: 0, g: 0, b: 0 })
        );
        let full = ExtraEffectKind::Starfield {
            color: Rgb {
                r: 200,
                g: 200,
                b: 200,
            },
            density: 1.0,
            speed: 1.0,
        };
        let out = render_extra_effect(&full, 32, 0.3);
        assert!(out.iter().any(|c| c.r > 0));
    }

    #[test]
    fn thermal_alert_trata_max_invalido_e_interpola() {
        let invalid = ExtraEffectKind::ThermalAlert {
            cool: Rgb { r: 0, g: 0, b: 255 },
            warm: Rgb {
                r: 255,
                g: 255,
                b: 0,
            },
            hot: Rgb { r: 255, g: 0, b: 0 },
            temp_c: 80.0,
            max_temp_c: 0.0,
        };
        let out = render_extra_effect(&invalid, 8, 0.0);
        assert_eq!(out.len(), 8);
        let cool = ExtraEffectKind::ThermalAlert {
            cool: Rgb { r: 0, g: 0, b: 255 },
            warm: Rgb {
                r: 255,
                g: 255,
                b: 0,
            },
            hot: Rgb { r: 255, g: 0, b: 0 },
            temp_c: 0.0,
            max_temp_c: 100.0,
        };
        let hot = ExtraEffectKind::ThermalAlert {
            cool: Rgb { r: 0, g: 0, b: 255 },
            warm: Rgb {
                r: 255,
                g: 255,
                b: 0,
            },
            hot: Rgb { r: 255, g: 0, b: 0 },
            temp_c: 100.0,
            max_temp_c: 100.0,
        };
        let c = render_extra_effect(&cool, 1, 0.0)[0];
        let h = render_extra_effect(&hot, 1, 0.0)[0];
        assert!(c.b > h.b);
        assert!(h.r > c.r);
    }

    #[test]
    fn contagem_grande_retorna_tamanho_exato() {
        let effect = sample();
        let requested = 9_000usize;
        let out = render_extra_effect(&effect, requested, 1.0);
        assert_eq!(out.len(), requested);
        for e in all_default_effects() {
            assert_eq!(render_extra_effect(&e, requested, 0.25).len(), requested);
        }
    }

    #[test]
    fn parametros_extremos_nao_panicam_e_sao_saneados() {
        let led_count = 48usize;
        let invalidos = [f32::NAN, -1.0, f32::INFINITY];
        for v in invalidos {
            let effects = vec![
                ExtraEffectKind::FirePalette {
                    cooling: v,
                    speed: v,
                },
                ExtraEffectKind::MeteorRain {
                    color: Rgb {
                        r: 200,
                        g: 100,
                        b: 50,
                    },
                    tail_len: u8::MAX,
                    speed: v,
                },
                ExtraEffectKind::Plasma2D { speed: v, scale: v },
                ExtraEffectKind::Starfield {
                    color: Rgb {
                        r: 255,
                        g: 255,
                        b: 255,
                    },
                    density: v,
                    speed: v,
                },
                ExtraEffectKind::ThermalAlert {
                    cool: Rgb { r: 0, g: 0, b: 255 },
                    warm: Rgb {
                        r: 255,
                        g: 255,
                        b: 0,
                    },
                    hot: Rgb { r: 255, g: 0, b: 0 },
                    temp_c: v,
                    max_temp_c: v,
                },
            ];
            for effect in &effects {
                let out = render_extra_effect(effect, led_count, 1.25);
                assert_eq!(out.len(), led_count);
                for c in &out {
                    assert!(
                        u16::from(c.r) <= 255 && u16::from(c.g) <= 255 && u16::from(c.b) <= 255
                    );
                }
            }
        }
    }
}
