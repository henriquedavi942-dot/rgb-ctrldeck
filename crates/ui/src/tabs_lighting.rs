//! Aba **Iluminação**: editor completo de efeitos (incluindo todos os 31 parâmetros
//! 1-para-1 do `5-FILEIRAS-STRIMER`, F1–F5), Gradiente 3 cores, Cor por Carga e Canal individual.
//!
//! Nota de organização: o módulo de testes unitários fica no meio do arquivo (junto aos
//! helpers de Strimer), com itens de UI declarados depois dele. O allow abaixo silencia
//! apenas esse lint de ordenação, sem alterar nenhuma assinatura pública.
#![allow(clippy::items_after_test_module)]

use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};
use rgb_ctrldeck_core::{
    ChannelConfig, EffectKind, FiveRowsStrimerParams, IpcRequest, LoadMetric, Rgb, RowSubEffect,
};

use crate::RgbCtrlDeckApp;
use crate::theme::{ButtonStyle, brutal_panel, current_palette, title_text, win95_button};

const SUB_EFFECTS: [RowSubEffect; 7] = [
    RowSubEffect::Static1,
    RowSubEffect::Static2,
    RowSubEffect::Alternate,
    RowSubEffect::Wave,
    RowSubEffect::Swirl,
    RowSubEffect::Pulse,
    RowSubEffect::Shift,
];

fn sub_effect_label(s: RowSubEffect) -> &'static str {
    match s {
        RowSubEffect::Static1 => "Fixo 1",
        RowSubEffect::Static2 => "Fixo 2",
        RowSubEffect::Alternate => "Alternar",
        RowSubEffect::Wave => "Onda",
        RowSubEffect::Swirl => "Redemoinho",
        RowSubEffect::Pulse => "Pulso",
        RowSubEffect::Shift => "Deslocar",
    }
}

fn color_edit_rgb(ui: &mut egui::Ui, label: &str, rgb: &mut Rgb) -> bool {
    let mut changed = false;
    let mut arr = [rgb.r, rgb.g, rgb.b];
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        if ui.color_edit_button_srgb(&mut arr).changed() {
            rgb.r = arr[0];
            rgb.g = arr[1];
            rgb.b = arr[2];
            changed = true;
        }
        for (hex_tip, preset) in [
            ("Bege Retro (#E8D5B5)", Rgb::new(0xE8, 0xD5, 0xB5)),
            ("Amarelo (#FFD400)", Rgb::new(0xFF, 0xD4, 0x00)),
            ("Ciano (#00E5FF)", Rgb::new(0x00, 0xE5, 0xFF)),
            ("Magenta (#FF3EA5)", Rgb::new(0xFF, 0x3E, 0xA5)),
        ] {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgb(preset.r, preset.g, preset.b),
            );
            ui.painter().rect_stroke(
                rect,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            if resp.on_hover_text(hex_tip).clicked() {
                *rgb = preset;
                changed = true;
            }
        }
    });
    changed
}

pub fn draw_lighting_tab(app: &mut RgbCtrlDeckApp, ctx: &egui::Context) {
    let pal = current_palette(ctx);

    // ── Barra rápida inferior (Brilho + Hz) ──
    egui::TopBottomPanel::bottom("lighting_quickbar")
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::symmetric(12, 6))
                .stroke(Stroke::new(2.0_f32, pal.border)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(title_text("Brilho Geral:", 13.0));
                let b_resp = ui.add(egui::Slider::new(&mut app.brightness, 0..=100).suffix("%"));
                if b_resp.changed() {
                    app.send_cmd(&IpcRequest::SetBrightness {
                        value: app.brightness,
                    });
                }
                ui.separator();
                ui.label(title_text("Taxa (Hz):", 13.0));
                for (preset, lbl) in [
                    (30u32, "30 Hz"),
                    (60, "60 Hz"),
                    (90, "90 Hz"),
                    (120, "Máx 120"),
                ] {
                    let st = if app.fps_animated == preset {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Default
                    };
                    if win95_button(ui, lbl, st).clicked() {
                        app.fps_animated = preset;
                        app.send_cmd(&IpcRequest::SetFps { fps: preset });
                    }
                }
                let f_resp =
                    ui.add(egui::Slider::new(&mut app.fps_animated, 10..=120).suffix(" Hz"));
                if f_resp.drag_stopped() || (f_resp.lost_focus() && f_resp.changed()) {
                    app.send_cmd(&IpcRequest::SetFps {
                        fps: app.fps_animated,
                    });
                }
            });
        });

    // ── Árvore de canais à esquerda com swatch de cor real ──
    egui::SidePanel::left("lighting_devices")
        .default_width(220.0)
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ctx, |ui| {
            brutal_panel(ui, "Canais (E8 F)", |ui| {
                let is_global = app.selected_channel.is_none();
                if channel_row(
                    ui,
                    "Todos os LEDs (Global)",
                    is_global,
                    Color32::from_rgb(0xFF, 0xD4, 0x00),
                ) {
                    app.selected_channel = None;
                }
                ui.separator();
                for ch in 1..=8u8 {
                    let leds = app.channels.get(usize::from(ch - 1)).map_or(0, Vec::len);
                    let avg = app
                        .channels
                        .get(usize::from(ch - 1))
                        .map(|v| avg_swatch(v))
                        .unwrap_or(Color32::from_rgb(0x28, 0x28, 0x28));
                    let lbl = format!("Ch{ch} — {leds} LEDs");
                    if channel_row(ui, &lbl, app.selected_channel == Some(ch), avg) {
                        app.selected_channel = Some(ch);
                        app.load_channel_editor(ch);
                    }
                }
                ui.separator();
                let mb_ok = app.status.as_ref().is_some_and(|s| s.colorful_connected);
                let ram_ok = app.status.as_ref().is_some_and(|s| s.ram_connected);
                let ram_n = app.status.as_ref().map_or(0, |s| s.ram_sticks);
                crate::icons::draw_status_dot(
                    ui,
                    mb_ok,
                    if mb_ok {
                        "Placa Colorful (OK)"
                    } else {
                        "Placa Colorful (offline)"
                    },
                );
                let ram_lbl = if ram_ok {
                    format!("RAM DDR5 ({ram_n} pentes)")
                } else {
                    "RAM DDR5 (offline)".to_string()
                };
                crate::icons::draw_status_dot(ui, ram_ok, &ram_lbl);
            });
        });

    // ── Inspetor completo à direita ──
    egui::SidePanel::right("lighting_inspector")
        .default_width(350.0)
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ctx, |ui| {
            let panel_title = match app.selected_channel {
                Some(ch) => format!("Canal {ch} — Ajustes"),
                None => "Efeitos & Parâmetros".to_string(),
            };
            brutal_panel(ui, &panel_title, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match app.selected_channel {
                    Some(ch) => draw_channel_inspector(app, ui, ch),
                    None => draw_global_inspector(app, ui),
                });
            });
        });

    // ── Prévia ao vivo interativa no centro (arraste os blocos livremente) ──
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ctx, |ui| {
            let title = format!(
                "Prévia ao Vivo — \"{}\" (arraste os blocos)",
                app.layout.name
            );
            brutal_panel(ui, &title, |ui| {
                app.draw_banners(ui);
                let lcd_ok = app.status.as_ref().is_some_and(|s| s.lcd_connected);
                let moved = crate::preview::draw_live_preview(
                    ui,
                    &mut app.layout,
                    &app.channels,
                    lcd_ok,
                    true,
                    app.selected_channel,
                    &mut app.dragged_comp,
                    app.canvas_bg_tex.as_ref(),
                    app.lcd_preview_tex.as_ref(),
                );
                if moved {
                    app.layout_dirty = true;
                }
                if app.layout_dirty && ui.input(|i| i.pointer.any_released()) {
                    let layout = app.layout.clone();
                    app.layout_dirty = false;
                    app.send_cmd(&IpcRequest::UpdateLayout { layout });
                }
            });
        });
}

/// Limite máximo aceito pelos campos de velocidade do protocolo Strimer.
const STRIMER_SPEED_MAX: f32 = 255.0;
/// Limite mínimo aceito pelos campos de velocidade do protocolo Strimer.
const STRIMER_SPEED_MIN: f32 = 0.0;

/// Clamp defensivo: garante valor finito dentro da faixa do protocolo.
fn clamp_strimer_speed(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(STRIMER_SPEED_MIN, STRIMER_SPEED_MAX)
    } else {
        STRIMER_SPEED_MIN
    }
}

/// Cópia base imutável dos parâmetros Strimer.
/// O fator de velocidade nunca é aplicado sobre esta base, evitando
/// crescimento exponencial acumulado entre chamadas consecutivas.
fn strimer_base_params(app: &RgbCtrlDeckApp) -> FiveRowsStrimerParams {
    app.strimer_params.clone()
}

/// Aplica o fator de velocidade sobre a cópia base e clampada cada campo.
/// Determinístico: duas chamadas com o mesmo estado produzem params idênticos.
fn strimer_scaled(base: &FiveRowsStrimerParams, speed: f32) -> FiveRowsStrimerParams {
    let s = if speed.is_finite() {
        speed.clamp(0.2, 3.0)
    } else {
        1.0
    };
    let mut p = base.clone();
    p.effect_speed1 = clamp_strimer_speed(p.effect_speed1 * s);
    p.effect_speed2 = clamp_strimer_speed(p.effect_speed2 * s);
    p.speed = clamp_strimer_speed(p.speed * s);
    p.speed_cores = clamp_strimer_speed(p.speed_cores * s);
    p.falling_speed = clamp_strimer_speed(p.falling_speed * s);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strimer_scaled_chamada_repetida_e_identica() {
        let base = FiveRowsStrimerParams::default();
        let a = strimer_scaled(&base, 3.0);
        let b = strimer_scaled(&base, 3.0);
        assert_eq!(a.effect_speed1, b.effect_speed1);
        assert_eq!(a.effect_speed2, b.effect_speed2);
        assert_eq!(a.speed, b.speed);
        assert_eq!(a.speed_cores, b.speed_cores);
        assert_eq!(a.falling_speed, b.falling_speed);
        for v in [
            a.effect_speed1,
            a.effect_speed2,
            a.speed,
            a.speed_cores,
            a.falling_speed,
        ] {
            assert!(v.is_finite());
            assert!((STRIMER_SPEED_MIN..=STRIMER_SPEED_MAX).contains(&v));
        }
        // A base nunca é alterada pelo escalonamento.
        assert_eq!(base.speed, FiveRowsStrimerParams::default().speed);
    }

    #[test]
    fn strimer_scaled_rejeita_valores_nao_finitos() {
        let base = FiveRowsStrimerParams::default();
        let nan = strimer_scaled(&base, f32::NAN);
        assert!(nan.speed.is_finite());
        assert!(nan.effect_speed1.is_finite());
        let inf = strimer_scaled(&base, f32::INFINITY);
        assert!(inf.speed.is_finite());
        assert!(inf.speed_cores.is_finite());
    }

    #[test]
    fn clamp_finite_devolve_minimo_para_nan_e_infinidades() {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(clamp_finite(v, SPEED_MIN, SPEED_MAX), SPEED_MIN);
            assert_eq!(clamp_finite(v, SENS_MIN, SENS_MAX), SENS_MIN);
            assert_eq!(
                clamp_finite(v, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX),
                AMB_SMOOTH_MIN
            );
            assert_eq!(clamp_finite(v, AMB_SAT_MIN, AMB_SAT_MAX), AMB_SAT_MIN);
        }
    }

    #[test]
    fn clamp_finite_limita_valores_fora_do_range() {
        assert_eq!(clamp_finite(-1.0, SPEED_MIN, SPEED_MAX), SPEED_MIN);
        assert_eq!(clamp_finite(99.0, SPEED_MIN, SPEED_MAX), SPEED_MAX);
        assert_eq!(clamp_finite(-5.0, SENS_MIN, SENS_MAX), SENS_MIN);
        assert_eq!(clamp_finite(50.0, SENS_MIN, SENS_MAX), SENS_MAX);
        assert_eq!(
            clamp_finite(-0.5, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX),
            AMB_SMOOTH_MIN
        );
        assert_eq!(
            clamp_finite(1.5, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX),
            AMB_SMOOTH_MAX
        );
        assert_eq!(clamp_finite(0.1, AMB_SAT_MIN, AMB_SAT_MAX), AMB_SAT_MIN);
        assert_eq!(clamp_finite(9.0, AMB_SAT_MIN, AMB_SAT_MAX), AMB_SAT_MAX);
    }

    #[test]
    fn clamp_finite_preserva_valores_dentro_do_range() {
        for v in [0.2, 1.0, 2.5, 3.0] {
            assert_eq!(clamp_finite(v, SPEED_MIN, SPEED_MAX), v);
        }
        for v in [0.3, 1.75, 4.0] {
            assert_eq!(clamp_finite(v, SENS_MIN, SENS_MAX), v);
        }
        for v in [0.0, 0.42, 0.95] {
            assert_eq!(clamp_finite(v, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX), v);
        }
        for v in [0.5, 1.3, 2.2] {
            assert_eq!(clamp_finite(v, AMB_SAT_MIN, AMB_SAT_MAX), v);
        }
    }

    #[test]
    fn campos_sanitizados_sao_sempre_finitos_e_dentro_dos_sliders() {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 1e9] {
            let speed = clamp_finite(v, SPEED_MIN, SPEED_MAX);
            let sens = clamp_finite(v, SENS_MIN, SENS_MAX);
            let smooth = clamp_finite(v, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX);
            let sat = clamp_finite(v, AMB_SAT_MIN, AMB_SAT_MAX);
            for x in [speed, sens, smooth, sat] {
                assert!(x.is_finite());
            }
            assert!((SPEED_MIN..=SPEED_MAX).contains(&speed));
            assert!((SENS_MIN..=SENS_MAX).contains(&sens));
            assert!((AMB_SMOOTH_MIN..=AMB_SMOOTH_MAX).contains(&smooth));
            assert!((AMB_SAT_MIN..=AMB_SAT_MAX).contains(&sat));
        }
    }
}

/// Limites dos sliders da UI (usados como fronteira de sanitização do IPC).
const SPEED_MIN: f32 = 0.2;
const SPEED_MAX: f32 = 3.0;
const SENS_MIN: f32 = 0.3;
const SENS_MAX: f32 = 4.0;
const AMB_SMOOTH_MIN: f32 = 0.0;
const AMB_SMOOTH_MAX: f32 = 0.95;
const AMB_SAT_MIN: f32 = 0.5;
const AMB_SAT_MAX: f32 = 2.2;

/// Sanitiza um valor `f32` para uso em `EffectKind`/`IpcRequest`.
///
/// Retorna `min` quando `v` não é finito (NaN, +Inf, -Inf) e, caso contrário,
/// limita `v` ao intervalo fechado `min..=max`. Função pura e determinística.
fn clamp_finite(v: f32, min: f32, max: f32) -> f32 {
    if !v.is_finite() {
        return min;
    }
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

fn build_effect_for_idx(app: &RgbCtrlDeckApp) -> IpcRequest {
    // Sanitização defensiva: nenhum campo numérico de `EffectKind` pode receber
    // NaN/Inf. Os limites seguem exatamente os ranges dos sliders da UI.
    let speed = clamp_finite(app.speed, SPEED_MIN, SPEED_MAX);
    let sensitivity = clamp_finite(app.audio_sensitivity, SENS_MIN, SENS_MAX);
    let smoothing = clamp_finite(app.ambient_smoothing, AMB_SMOOTH_MIN, AMB_SMOOTH_MAX);
    let saturation = clamp_finite(app.ambient_saturation, AMB_SAT_MIN, AMB_SAT_MAX);
    match app.effect_idx {
        0 | 1 => {
            // Cópia base imutável: o fator `s` é aplicado apenas sobre a cópia,
            // nunca sobre `app.strimer_params`, e cada campo é clampado.
            let base = strimer_base_params(app);
            IpcRequest::SetStrimerParams {
                params: Box::new(strimer_scaled(&base, app.speed)),
            }
        }
        2 => IpcRequest::SetEffect {
            effect: EffectKind::Rainbow { speed },
        },
        3 => IpcRequest::SetSolid { color: app.color_a },
        4 => IpcRequest::SetEffect {
            effect: EffectKind::Breathing {
                color: app.color_a,
                speed,
            },
        },
        5 => IpcRequest::SetEffect {
            effect: EffectKind::Cycle { speed },
        },
        6 => IpcRequest::SetEffect {
            effect: EffectKind::Wave {
                color_a: app.color_a,
                color_b: app.color_b,
                speed,
            },
        },
        7 => IpcRequest::SetEffect {
            effect: EffectKind::Gradient {
                color_a: app.color_a,
                color_b: app.color_b,
                color_c: app.color_c,
                speed,
                reversed: app.gradient_reversed,
            },
        },
        8 => IpcRequest::SetEffect {
            effect: EffectKind::ColorByLoad {
                low: app.color_a,
                mid: app.color_b,
                high: app.color_c,
                metric: app.load_metric,
            },
        },
        9 => IpcRequest::SetEffect {
            effect: EffectKind::AudioVisualizer {
                color_low: app.color_a,
                color_high: app.color_c,
                sensitivity,
            },
        },
        10 => IpcRequest::SetEffect {
            effect: EffectKind::ScreenAmbient {
                monitor_index: app.ambient_monitor,
                smoothing,
                saturation,
            },
        },
        11 => IpcRequest::SetEffect {
            effect: EffectKind::Comet {
                color: app.color_a,
                speed,
            },
        },
        _ => IpcRequest::SetEffect {
            effect: EffectKind::Twinkle {
                color: app.color_a,
                speed,
            },
        },
    }
}

fn draw_global_inspector(app: &mut RgbCtrlDeckApp, ui: &mut egui::Ui) {
    let names = [
        (0, "STRIMER Branco"),
        (1, "STRIMER Laranja"),
        (2, "Arco-íris"),
        (3, "Cor fixa"),
        (4, "Respiração"),
        (5, "Ciclo"),
        (6, "Onda"),
        (7, "Gradiente"),
        (8, "Carga/Temp"),
        (9, "Áudio FFT"),
        (10, "Ambiente Tela"),
        (11, "Cometa"),
        (12, "Cintilar"),
    ];
    let mut dirty = false;

    ui.label(title_text("Efeitos (tempo real)", 13.0));
    ui.horizontal_wrapped(|ui| {
        for (idx, lbl) in names {
            let active = app.effect_idx == idx;
            let st = if active {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Default
            };
            if win95_button(ui, lbl, st).clicked() {
                app.effect_idx = idx;
                if idx == 0 {
                    app.strimer_params = FiveRowsStrimerParams::preset_branco();
                } else if idx == 1 {
                    app.strimer_params = FiveRowsStrimerParams::preset_laranja();
                }
                dirty = true;
            }
        }
    });

    ui.separator();

    match app.effect_idx {
        0 | 1 => {
            dirty |= ui
                .add(egui::Slider::new(&mut app.speed, 0.2..=3.0).text("Multiplicador Vel."))
                .changed();
            dirty |= draw_strimer_editor(&mut app.strimer_params, ui);
        }
        2 | 5 => {
            dirty |= ui
                .add(egui::Slider::new(&mut app.speed, 0.2..=3.0).text("Velocidade"))
                .changed();
        }
        3 => {
            dirty |= color_edit_rgb(ui, "Cor:", &mut app.color_a);
        }
        4 | 11 | 12 => {
            dirty |= color_edit_rgb(ui, "Cor:", &mut app.color_a);
            dirty |= ui
                .add(egui::Slider::new(&mut app.speed, 0.2..=3.0).text("Velocidade"))
                .changed();
        }
        6 => {
            dirty |= color_edit_rgb(ui, "Cor A:", &mut app.color_a);
            dirty |= color_edit_rgb(ui, "Cor B:", &mut app.color_b);
            dirty |= ui
                .add(egui::Slider::new(&mut app.speed, 0.2..=3.0).text("Velocidade"))
                .changed();
        }
        7 => {
            dirty |= color_edit_rgb(ui, "Cor A:", &mut app.color_a);
            dirty |= color_edit_rgb(ui, "Cor B:", &mut app.color_b);
            dirty |= color_edit_rgb(ui, "Cor C:", &mut app.color_c);
            dirty |= ui
                .checkbox(&mut app.gradient_reversed, "Inverter direção")
                .changed();
            dirty |= ui
                .add(egui::Slider::new(&mut app.speed, 0.2..=3.0).text("Velocidade"))
                .changed();
        }
        8 => {
            egui::ComboBox::from_label("Métrica")
                .selected_text(app.load_metric.label_pt())
                .show_ui(ui, |ui| {
                    for m in [
                        LoadMetric::CpuLoad,
                        LoadMetric::GpuLoad,
                        LoadMetric::GpuTemp,
                    ] {
                        if ui
                            .selectable_value(&mut app.load_metric, m, m.label_pt())
                            .changed()
                        {
                            dirty = true;
                        }
                    }
                });
            dirty |= color_edit_rgb(ui, "Baixo (0%):", &mut app.color_a);
            dirty |= color_edit_rgb(ui, "Médio (50%):", &mut app.color_b);
            dirty |= color_edit_rgb(ui, "Alto (100%):", &mut app.color_c);
        }
        9 => {
            dirty |= color_edit_rgb(ui, "Graves:", &mut app.color_a);
            dirty |= color_edit_rgb(ui, "Agudos:", &mut app.color_c);
            dirty |= ui
                .add(egui::Slider::new(&mut app.audio_sensitivity, 0.3..=4.0).text("Sensibilidade"))
                .changed();
        }
        _ => {
            dirty |= ui
                .add(
                    egui::DragValue::new(&mut app.ambient_monitor)
                        .range(0..=3)
                        .prefix("Monitor: "),
                )
                .changed();
            dirty |= ui
                .add(egui::Slider::new(&mut app.ambient_smoothing, 0.0..=0.95).text("Suavização"))
                .changed();
            dirty |= ui
                .add(egui::Slider::new(&mut app.ambient_saturation, 0.5..=2.2).text("Saturação"))
                .changed();
        }
    }

    if dirty {
        // Sanitiza os parâmetros numéricos antes de montar/enviar o efeito:
        // NaN/Inf viram o valor padrão (mínimo do range da UI) e valores
        // fora do range são clampados. Valores válidos ficam inalterados.
        app.speed = sanitize_f32(app.speed, 0.2, 3.0);
        app.audio_sensitivity = sanitize_f32(app.audio_sensitivity, 0.3, 4.0);
        app.ambient_smoothing = sanitize_f32(app.ambient_smoothing, 0.0, 0.95);
        app.ambient_saturation = sanitize_f32(app.ambient_saturation, 0.5, 2.2);
        let req = build_effect_for_idx(app);
        app.send_cmd(&req);
    }
}

/// Sanitiza um valor numérico vindo da UI.
///
/// - `NaN`, `INFINITY` e `-INFINITY` são substituídos por `min` (valor padrão seguro).
/// - Valores finitos fora de `[min, max]` são clampados nas bordas.
/// - Valores já válidos são devolvidos exatamente inalterados.
pub fn sanitize_f32(v: f32, min: f32, max: f32) -> f32 {
    if !v.is_finite() {
        return min;
    }
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

#[cfg(test)]
mod sanitize_tests {
    use super::sanitize_f32;

    #[test]
    fn substitui_nan_e_inf_pelo_padrao() {
        assert_eq!(sanitize_f32(f32::NAN, 0.2, 3.0), 0.2);
        assert_eq!(sanitize_f32(f32::INFINITY, 0.2, 3.0), 0.2);
        assert_eq!(sanitize_f32(f32::NEG_INFINITY, 0.2, 3.0), 0.2);
    }

    #[test]
    fn clamp_valores_fora_do_range() {
        assert_eq!(sanitize_f32(-1.0, 0.2, 3.0), 0.2);
        assert_eq!(sanitize_f32(999.0, 0.2, 3.0), 3.0);
        assert_eq!(sanitize_f32(-1.0, 0.0, 100.0), 0.0);
        assert_eq!(sanitize_f32(999.0, 0.0, 100.0), 100.0);
    }

    #[test]
    fn preserva_valores_validos_sem_clamp_indevido() {
        assert_eq!(sanitize_f32(1.5, 0.2, 3.0), 1.5);
        assert_eq!(sanitize_f32(0.2, 0.2, 3.0), 0.2);
        assert_eq!(sanitize_f32(3.0, 0.2, 3.0), 3.0);
        assert_eq!(sanitize_f32(0.0, 0.0, 100.0), 0.0);
        assert_eq!(sanitize_f32(100.0, 0.0, 100.0), 100.0);
    }
}

fn draw_strimer_editor(p: &mut FiveRowsStrimerParams, ui: &mut egui::Ui) -> bool {
    let mut dirty = false;
    egui::CollapsingHeader::new("Fileira 1 (Esquerda Grande)")
        .default_open(true)
        .show(ui, |ui| {
            dirty |= color_edit_rgb(ui, "Cor A:", &mut p.effect_a);
            dirty |= color_edit_rgb(ui, "Cor B:", &mut p.effect_b);
            egui::ComboBox::from_id_salt("strimer_f1_sub")
                .selected_text(sub_effect_label(p.effect_left_big))
                .show_ui(ui, |ui| {
                    for s in SUB_EFFECTS {
                        if ui
                            .selectable_value(&mut p.effect_left_big, s, sub_effect_label(s))
                            .changed()
                        {
                            dirty = true;
                        }
                    }
                });
            dirty |= ui
                .add(egui::Slider::new(&mut p.effect_speed1, 0.0..=100.0).text("Velocidade 1"))
                .changed();
        });

    egui::CollapsingHeader::new("Fileira 2 (Direita Grande)").show(ui, |ui| {
        dirty |= color_edit_rgb(ui, "Cor C:", &mut p.effect_c);
        dirty |= color_edit_rgb(ui, "Cor D:", &mut p.effect_d);
        egui::ComboBox::from_id_salt("strimer_f2_sub")
            .selected_text(sub_effect_label(p.effect_right_big))
            .show_ui(ui, |ui| {
                for s in SUB_EFFECTS {
                    if ui
                        .selectable_value(&mut p.effect_right_big, s, sub_effect_label(s))
                        .changed()
                    {
                        dirty = true;
                    }
                }
            });
        dirty |= ui
            .add(egui::Slider::new(&mut p.effect_speed2, 0.0..=100.0).text("Velocidade 2"))
            .changed();
    });

    // Sanitiza as velocidades da Strimer antes de qualquer envio de comando.
    p.effect_speed1 = sanitize_f32(p.effect_speed1, 0.0, 100.0);
    p.effect_speed2 = sanitize_f32(p.effect_speed2, 0.0, 100.0);

    egui::CollapsingHeader::new("Fileira 3 (Blocos Caindo/Stack)").show(ui, |ui| {
        dirty |= color_edit_rgb(ui, "Fundo:", &mut p.background_color);
        dirty |= color_edit_rgb(ui, "Bloco:", &mut p.block_color);
        dirty |= ui
            .add(egui::Slider::new(&mut p.falling_speed, 0.5..=40.0).text("Vel. Queda"))
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.block_size, 4.0..=60.0).text("Tam. Bloco"))
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.seconds_before_clearing, 0.5..=10.0).text("Limpar (s)"))
            .changed();
        dirty |= ui
            .checkbox(&mut p.rainbow_stack, "Arco-íris no Stack")
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.rainbow_speed, 0.0..=100.0).text("Vel. Arco-íris"))
            .changed();
        dirty |= ui
            .checkbox(&mut p.color_cycle_enabled, "Ciclo de Cores")
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.color_cycle_speed, 0.0..=100.0).text("Vel. Ciclo"))
            .changed();
    });

    egui::CollapsingHeader::new("Fileira 4 (Barra)").show(ui, |ui| {
        dirty |= color_edit_rgb(ui, "Cor Barra:", &mut p.color);
        dirty |= color_edit_rgb(ui, "Fundo:", &mut p.bg_color);
        dirty |= ui
            .checkbox(&mut p.random_colors, "Cores Aleatórias")
            .changed();
        dirty |= ui.checkbox(&mut p.loop_mode, "Modo Loop").changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.speed, 1.0..=100.0).text("Velocidade"))
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.bar_width, 4.0..=80.0).text("Largura Barra"))
            .changed();
    });

    egui::CollapsingHeader::new("Fileira 5 (8 Listras)").show(ui, |ui| {
        dirty |= color_edit_rgb(ui, "Fundo:", &mut p.bg_color_bottom);
        dirty |= ui
            .add(egui::Slider::new(&mut p.bar_thickness, 2.0..=60.0).text("Espessura"))
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.bar_spacing, 10.0..=150.0).text("Espaçamento"))
            .changed();
        dirty |= ui
            .add(egui::Slider::new(&mut p.speed_cores, 1.0..=100.0).text("Vel. Listras"))
            .changed();
        for (i, col) in p.colors.iter_mut().enumerate() {
            dirty |= color_edit_rgb(ui, &format!("Listra {}:", i + 1), col);
        }
    });
    dirty
}

fn draw_channel_inspector(app: &mut RgbCtrlDeckApp, ui: &mut egui::Ui, ch: u8) {
    if win95_button(ui, "← Voltar para Global", ButtonStyle::Default).clicked() {
        app.selected_channel = None;
        return;
    }
    ui.separator();

    let mut dirty = false;
    let cfg: &mut ChannelConfig = &mut app.editing_channel;
    ui.label(title_text(&format!("Canal {ch} — {}", cfg.name), 14.0));
    dirty |= ui
        .add(
            egui::DragValue::new(&mut cfg.led_count)
                .range(0..=132)
                .prefix("LEDs: "),
        )
        .changed();
    dirty |= ui
        .checkbox(&mut cfg.reversed, "Inverter direção dos LEDs")
        .changed();
    dirty |= ui
        .add(egui::Slider::new(&mut cfg.brightness, 0..=100).text("Brilho do Canal %"))
        .changed();
    ui.label("Correção de Cor (RGB %):");
    dirty |= ui
        .add(egui::Slider::new(&mut cfg.color_correction[0], 0..=100).text("R %"))
        .changed();
    dirty |= ui
        .add(egui::Slider::new(&mut cfg.color_correction[1], 0..=100).text("G %"))
        .changed();
    dirty |= ui
        .add(egui::Slider::new(&mut cfg.color_correction[2], 0..=100).text("B %"))
        .changed();

    if dirty {
        let updated = app.editing_channel.clone();
        app.send_cmd(&IpcRequest::UpdateChannel { channel: updated });
    }

    ui.separator();
    color_edit_rgb(ui, "Cor de teste:", &mut app.color_a);
    if win95_button(ui, "Isolar este canal", ButtonStyle::Default).clicked() {
        app.send_cmd(&IpcRequest::SetChannelTest {
            channel: ch,
            color: app.color_a,
        });
    }
}

fn avg_swatch(colors: &[Rgb]) -> Color32 {
    if colors.is_empty() {
        return Color32::from_rgb(0x28, 0x28, 0x28);
    }
    let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
    for c in colors {
        r += u64::from(c.r);
        g += u64::from(c.g);
        b += u64::from(c.b);
    }
    let n = colors.len() as u64;
    Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
}

fn channel_row(ui: &mut egui::Ui, label: &str, selected: bool, swatch: Color32) -> bool {
    let pal = current_palette(ui.ctx());
    let desired = Vec2::new(ui.available_width(), 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if selected {
        pal.navy
    } else if resp.hovered() {
        pal.chrome
    } else {
        pal.surface
    };
    let text_col = if selected { Color32::WHITE } else { pal.text };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, fill);
    if selected {
        p.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, pal.border),
            egui::StrokeKind::Inside,
        );
    }
    if resp.has_focus() {
        p.rect_stroke(
            rect.expand(1.5),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, if selected { pal.yellow } else { pal.focus_ring }),
            egui::StrokeKind::Outside,
        );
    }
    let dot_rect = egui::Rect::from_center_size(
        egui::pos2(rect.min.x + 14.0, rect.center().y),
        Vec2::new(12.0, 12.0),
    );
    p.rect_filled(dot_rect, CornerRadius::ZERO, swatch);
    p.rect_stroke(
        dot_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.left_center() + Vec2::new(28.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        text_col,
    );
    resp.clicked()
}
