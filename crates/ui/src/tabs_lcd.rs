//! Aba **Tela LCD**: estúdio centralizado com espelho ao vivo (`960×480`),
//! **16 temas arquiteturais com mini-preview visual**, **drag-and-drop real** para reordenar módulos
//! e taxa de atualização até **60 Hz**.

// Os helpers de segurança de drag e seus testes unitários ficam juntos no topo;
// por isso o módulo de testes não pode ser o último item do arquivo.
#![allow(clippy::items_after_test_module)]

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use rgb_ctrldeck_core::{
    IpcRequest, LcdColorCalibration, LcdLayerKind, LcdLayoutPreset, LcdMode, LcdRotation, LcdStyle,
    LcdThemeMode,
};

use crate::RgbCtrlDeckApp;
use crate::theme::{
    ButtonStyle, brutal_panel, centered_content, current_palette, title_text, win95_button,
};

/// Sanitiza o índice de arraste: se estiver fora do intervalo atual de camadas
/// (preset trocado, camada removida ou release perdido), o arraste é descartado.
pub fn sanitize_drag_idx(drag_idx: Option<usize>, layers_len: usize) -> Option<usize> {
    match drag_idx {
        Some(from) if from < layers_len => Some(from),
        _ => None,
    }
}

/// Troca duas camadas de forma segura: só executa quando `from` e `to` estão
/// dentro do intervalo. Retorna `true` quando a reordenação foi aplicada.
pub fn apply_layer_swap<T>(layers: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= layers.len() || to >= layers.len() || from == to {
        return false;
    }
    let item = layers.remove(from);
    layers.insert(to.min(layers.len()), item);
    true
}

#[cfg(test)]
mod tests {
    use super::{apply_layer_swap, sanitize_drag_idx};

    #[test]
    fn drag_idx_obsoleto_vira_none() {
        assert_eq!(sanitize_drag_idx(Some(5), 3), None);
        assert_eq!(sanitize_drag_idx(Some(3), 3), None);
        assert_eq!(sanitize_drag_idx(Some(2), 3), Some(2));
        assert_eq!(sanitize_drag_idx(None, 3), None);
    }

    #[test]
    fn swap_obsoleto_nao_panic() {
        let mut layers = vec![1usize, 2, 3];
        assert!(!apply_layer_swap(&mut layers, 5, 1));
        assert!(!apply_layer_swap(&mut layers, 1, 9));
        assert_eq!(layers, vec![1, 2, 3]);
    }

    #[test]
    fn swap_valido_reordena() {
        let mut layers = vec![1usize, 2, 3];
        assert!(apply_layer_swap(&mut layers, 0, 2));
        assert_eq!(layers, vec![2, 3, 1]);
        assert!(!apply_layer_swap(&mut layers, 1, 1));
    }
}

pub fn draw_lcd_tab(app: &mut RgbCtrlDeckApp, ctx: &egui::Context) {
    // Sanitização defensiva no início do frame: qualquer caminho externo que
    // recrie/reduza `layers` (preset, remoção de camada, release perdido) deixa
    // o índice obsoleto; aqui ele é invalidado antes de qualquer uso.
    app.lcd_drag_idx = sanitize_drag_idx(app.lcd_drag_idx, app.lcd_scene.layers.len());

    let pal = current_palette(ctx);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(12)),
        )
        .show(ctx, |ui| {
            app.draw_banners(ui);
            let mut changed = false;

            egui::ScrollArea::vertical()
                .id_salt("lcd_studio_scroll")
                .show(ui, |ui| {
                    centered_content(ui, 1120.0, |ui| {
                        // ── 1) Preview ao Vivo centralizado + controles essenciais ──
                        brutal_panel(ui, "Tela LCD ao Vivo (960×480)", |ui| {
                            let max_pw = (ui.available_width() - 16.0).clamp(280.0, 620.0);
                            let ph = max_pw * 0.5;
                            let pad = ((ui.available_width() - max_pw) * 0.5).max(0.0);
                            ui.horizontal(|ui| {
                                if pad > 0.0 {
                                    ui.add_space(pad);
                                }
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(0x0E, 0x10, 0x14))
                                    .stroke(Stroke::new(3.0_f32, pal.border))
                                    .inner_margin(egui::Margin::same(4))
                                    .show(ui, |ui| {
                                        if let Some(tex) = &app.lcd_preview_tex {
                                            ui.add(egui::Image::new(tex).fit_to_exact_size(
                                                egui::vec2(max_pw - 8.0, ph - 8.0),
                                            ));
                                        } else {
                                            ui.allocate_ui(
                                                egui::vec2(max_pw - 8.0, ph - 8.0),
                                                |ui| {
                                                    ui.centered_and_justified(|ui| {
                                                        ui.label("Aguardando quadro ao vivo…");
                                                    });
                                                },
                                            );
                                        }
                                    });
                            });

                            ui.add_space(8.0);
                            // Controles rápidos essenciais
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Brilho:");
                                let b = ui.add(
                                    egui::Slider::new(&mut app.lcd_brightness, 0..=100).suffix("%"),
                                );
                                if b.changed() {
                                    app.send_cmd(&IpcRequest::SetLcdBrightness {
                                        value: app.lcd_brightness,
                                    });
                                }
                                ui.separator();
                                ui.label("Taxa LCD:");
                                for (hz, lbl) in
                                    [(1u8, "1 Hz"), (15, "15 Hz"), (30, "30 Hz"), (60, "Máx 60")]
                                {
                                    let st = if app.lcd_scene.refresh_hz == hz {
                                        ButtonStyle::Primary
                                    } else {
                                        ButtonStyle::Default
                                    };
                                    if win95_button(ui, lbl, st).clicked() {
                                        app.lcd_scene.refresh_hz = hz;
                                        changed = true;
                                    }
                                }
                                let mut hz_val = app.lcd_scene.refresh_hz.clamp(1, 60);
                                if ui
                                    .add(egui::Slider::new(&mut hz_val, 1..=60).suffix(" Hz"))
                                    .changed()
                                {
                                    app.lcd_scene.refresh_hz = hz_val;
                                    changed = true;
                                }
                            });
                        });

                        ui.add_space(12.0);

                        // ── 2) Galeria de 16 Temas com Mini-Preview Visual ──
                        brutal_panel(ui, "Temas da Tela (16 estilos únicos)", |ui| {
                            let cols =
                                ((ui.available_width() / 152.0).floor() as usize).clamp(2, 6);
                            let card_w = ((ui.available_width() - (cols as f32 - 1.0) * 8.0)
                                / cols as f32)
                                .max(124.0);
                            for row in LcdStyle::ALL.chunks(cols) {
                                ui.horizontal(|ui| {
                                    for &style in row {
                                        let selected = app.lcd_scene.style == Some(style);
                                        if draw_lcd_theme_card(ui, style, selected, card_w) {
                                            app.lcd_scene.style = Some(style);
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                            }
                        });

                        ui.add_space(12.0);

                        // ── 3) Módulos com Drag-and-Drop Real + Presets ──
                        ui.columns(2, |cols| {
                            brutal_panel(&mut cols[0], "Módulos (arraste para reordenar)", |ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "Arraste pela alça à esquerda para reordenar ao vivo.",
                                    )
                                    .size(12.0)
                                    .color(pal.text),
                                );
                                ui.add_space(6.0);

                                let mut swap_req: Option<(usize, usize)> = None;
                                let mut row_rects: Vec<Rect> =
                                    Vec::with_capacity(app.lcd_scene.layers.len());
                                let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                                let released = ui.input(|i| i.pointer.any_released());

                                for idx in 0..app.lcd_scene.layers.len() {
                                    let is_dragging_this = app.lcd_drag_idx == Some(idx);
                                    let fill = if is_dragging_this {
                                        pal.chrome
                                    } else {
                                        pal.surface
                                    };
                                    let frame_resp = egui::Frame::NONE
                                        .fill(fill)
                                        .stroke(Stroke::new(
                                            if is_dragging_this { 3.0_f32 } else { 2.0_f32 },
                                            if is_dragging_this {
                                                pal.yellow
                                            } else {
                                                pal.border
                                            },
                                        ))
                                        .inner_margin(egui::Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (grip_rect, handle) = ui.allocate_exact_size(
                                                    Vec2::splat(28.0),
                                                    Sense::drag(),
                                                );
                                                if handle.dragged() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::Grabbing,
                                                    );
                                                } else if handle.hovered() {
                                                    ui.ctx()
                                                        .set_cursor_icon(egui::CursorIcon::Grab);
                                                }
                                                crate::icons::draw_icon(
                                                    ui.painter(),
                                                    grip_rect.shrink(4.0),
                                                    crate::icons::UiIcon::Grip,
                                                    pal.text,
                                                );
                                                if handle.drag_started() {
                                                    app.lcd_drag_idx = Some(idx);
                                                }
                                                let layer = &mut app.lcd_scene.layers[idx];
                                                if ui
                                                    .checkbox(&mut layer.enabled, &layer.label)
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let wt_lbl = if layer.weight >= 2 {
                                                            "2×"
                                                        } else {
                                                            "1×"
                                                        };
                                                        if win95_button(
                                                            ui,
                                                            wt_lbl,
                                                            if layer.weight >= 2 {
                                                                ButtonStyle::Primary
                                                            } else {
                                                                ButtonStyle::Default
                                                            },
                                                        )
                                                        .on_hover_text("Alternar largura (1× / 2×)")
                                                        .clicked()
                                                        {
                                                            layer.weight = if layer.weight >= 2 {
                                                                1
                                                            } else {
                                                                2
                                                            };
                                                            changed = true;
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    row_rects.push(frame_resp.response.rect);
                                    ui.add_space(4.0);
                                }

                                // Invalida arraste obsoleto (preset trocado, camada removida, etc.)
                                app.lcd_drag_idx = sanitize_drag_idx(
                                    app.lcd_drag_idx,
                                    app.lcd_scene.layers.len(),
                                );
                                // `row_rects` tem apenas uma linha por camada renderizada: se for
                                // menor que a lista de camadas, o índice de arraste não pode ser
                                // usado para indexar os retângulos nem para o swap (evita pânico).
                                if app.lcd_drag_idx.is_some_and(|i| i >= row_rects.len()) {
                                    app.lcd_drag_idx = None;
                                }

                                // Indicador visual de destino e finalização do drag-and-drop
                                if let (Some(from), Some(pos)) = (app.lcd_drag_idx, pointer_pos) {
                                    let mut target = from;
                                    for (i, r) in row_rects.iter().enumerate() {
                                        if pos.y >= r.min.y && pos.y <= r.max.y {
                                            target = i;
                                            break;
                                        }
                                    }
                                    if target != from {
                                        let line_y = if target < from {
                                            row_rects[target].min.y - 2.0
                                        } else {
                                            row_rects[target].max.y + 2.0
                                        };
                                        let x0 = row_rects[target].min.x;
                                        let x1 = row_rects[target].max.x;
                                        ui.painter().line_segment(
                                            [Pos2::new(x0, line_y), Pos2::new(x1, line_y)],
                                            Stroke::new(4.0_f32, pal.yellow),
                                        );
                                    }
                                    if released {
                                        if target != from {
                                            swap_req = Some((from, target));
                                        }
                                        app.lcd_drag_idx = None;
                                    }
                                } else if released {
                                    app.lcd_drag_idx = None;
                                }

                                if let Some((from, to)) = swap_req
                                    && from < app.lcd_scene.layers.len()
                                    && to < app.lcd_scene.layers.len()
                                    && apply_layer_swap(&mut app.lcd_scene.layers, from, to)
                                {
                                    changed = true;
                                }

                                // Campo rápido para GIF quando GifTile estiver ativo
                                if let Some(gif_layer) = app.lcd_scene.layers.iter_mut().find(|l| {
                                    l.enabled && matches!(l.kind, LcdLayerKind::GifTile { .. })
                                }) && let LcdLayerKind::GifTile { path } = &mut gif_layer.kind
                                {
                                    ui.separator();
                                    ui.label("Caminho do GIF (vazio = animação retrô):");
                                    if ui.text_edit_singleline(path).lost_focus() {
                                        changed = true;
                                    }
                                }
                            });

                            brutal_panel(&mut cols[1], "Layout & Mídia", |ui| {
                                ui.label(title_text("Presets Rápidos", 13.0));
                                ui.horizontal_wrapped(|ui| {
                                    for preset in [
                                        LcdLayoutPreset::FullDashboard,
                                        LcdLayoutPreset::MinimalLarge,
                                        LcdLayoutPreset::MediaWeather,
                                    ] {
                                        let st = if app.lcd_scene.preset == preset {
                                            ButtonStyle::Primary
                                        } else {
                                            ButtonStyle::Default
                                        };
                                        if win95_button(ui, preset.label_pt(), st).clicked() {
                                            app.lcd_scene.preset = preset;
                                            app.lcd_scene.layers = preset.build_layers();
                                            // Trocar de preset reconstrói as camadas: o arraste
                                            // em andamento é sempre descartado, mesmo que o novo
                                            // preset tenha o mesmo número (ou mais) de itens.
                                            app.lcd_drag_idx = None;
                                            changed = true;
                                        }
                                    }
                                });

                                ui.separator();
                                ui.label(title_text("Modo da Tela", 13.0));
                                ui.horizontal_wrapped(|ui| {
                                    if win95_button(
                                        ui,
                                        "Painel",
                                        if matches!(app.lcd_scene.mode, LcdMode::Dashboard) {
                                            ButtonStyle::Primary
                                        } else {
                                            ButtonStyle::Default
                                        },
                                    )
                                    .clicked()
                                    {
                                        app.lcd_scene.mode = LcdMode::Dashboard;
                                        changed = true;
                                    }
                                    if win95_button(ui, "Teste", ButtonStyle::Default).clicked() {
                                        app.lcd_scene.mode = LcdMode::TestPattern;
                                        changed = true;
                                    }
                                });

                                ui.add_space(4.0);
                                ui.label("Imagem estática:");
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut app.lcd_image_path);
                                    if win95_button(ui, "Usar", ButtonStyle::Default).clicked()
                                        && !app.lcd_image_path.trim().is_empty()
                                    {
                                        app.lcd_scene.mode = LcdMode::StaticImage {
                                            path: app.lcd_image_path.trim().to_string(),
                                        };
                                        changed = true;
                                    }
                                });

                                ui.add_space(4.0);
                                ui.label("GIF ou vídeo MJPEG:");
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut app.lcd_media_path);
                                    if win95_button(ui, "GIF", ButtonStyle::Default).clicked()
                                        && !app.lcd_media_path.trim().is_empty()
                                    {
                                        app.lcd_scene.mode = LcdMode::AnimatedGif {
                                            path: app.lcd_media_path.trim().to_string(),
                                        };
                                        changed = true;
                                    }
                                    if win95_button(ui, "MJPEG", ButtonStyle::Default).clicked()
                                        && !app.lcd_media_path.trim().is_empty()
                                    {
                                        app.lcd_scene.mode = LcdMode::MjpegVideo {
                                            path: app.lcd_media_path.trim().to_string(),
                                        };
                                        changed = true;
                                    }
                                });

                                ui.separator();
                                ui.label(title_text("Playlist da Tela", 13.0));
                                let mut remove_pl: Option<usize> = None;
                                for (i, entry) in app.lcd_scene.playlist.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("{}. {}", i + 1, entry.label));
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut entry.duration_secs)
                                                    .range(2..=300)
                                                    .suffix(" s"),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if win95_button(ui, "X", ButtonStyle::Alert).clicked() {
                                            remove_pl = Some(i);
                                        }
                                    });
                                }
                                if let Some(ri) = remove_pl {
                                    app.lcd_scene.playlist.remove(ri);
                                    changed = true;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if win95_button(ui, "+ Painel (10s)", ButtonStyle::Default)
                                        .clicked()
                                    {
                                        app.lcd_scene.playlist.push(rgb_ctrldeck_core::PlaylistEntry {
                                            label: "Painel ao Vivo".to_string(),
                                            mode_tag: "dashboard".to_string(),
                                            duration_secs: 10,
                                        });
                                        changed = true;
                                    }
                                    if win95_button(ui, "+ Teste (5s)", ButtonStyle::Default)
                                        .clicked()
                                    {
                                        app.lcd_scene.playlist.push(rgb_ctrldeck_core::PlaylistEntry {
                                            label: "Padrão de Teste".to_string(),
                                            mode_tag: "test".to_string(),
                                            duration_secs: 5,
                                        });
                                        changed = true;
                                    }
                                    if !app.lcd_scene.playlist.is_empty()
                                        && win95_button(ui, "Rodar Playlist", ButtonStyle::Primary)
                                            .clicked()
                                    {
                                        app.lcd_scene.mode = LcdMode::Playlist {
                                            entries: app.lcd_scene.playlist.clone(),
                                        };
                                        changed = true;
                                    }
                                });

                                ui.separator();
                                // Avançado recolhido por padrão para manter a interface limpa!
                                egui::CollapsingHeader::new(title_text(
                                    "Avançado: Calibração, Rotação & Clima",
                                    13.0,
                                ))
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if win95_button(ui, "ST7701S", ButtonStyle::Primary)
                                            .clicked()
                                        {
                                            app.lcd_scene.color_cal =
                                                LcdColorCalibration::st7701s_calibrated();
                                            changed = true;
                                        }
                                        if win95_button(ui, "Quente", ButtonStyle::Default)
                                            .clicked()
                                        {
                                            app.lcd_scene.color_cal =
                                                LcdColorCalibration::warm_cinema();
                                            changed = true;
                                        }
                                        if win95_button(ui, "Neutro", ButtonStyle::Default)
                                            .clicked()
                                        {
                                            app.lcd_scene.color_cal =
                                                LcdColorCalibration::neutral_srgb();
                                            changed = true;
                                        }
                                    });
                                    let c = &mut app.lcd_scene.color_cal;
                                    let r = ui
                                        .add(
                                            egui::Slider::new(&mut c.gamma, 0.8..=2.0)
                                                .text("Gamma"),
                                        )
                                        .on_hover_text(
                                            "Ajusta curva de luminosidade (padrão ST7701S: 1.15–1.30)",
                                        );
                                    if r.drag_stopped() || (r.lost_focus() && r.changed()) {
                                        changed = true;
                                    }
                                    let r = ui
                                        .add(
                                            egui::Slider::new(&mut c.black_cut, 0..=32)
                                                .text("Corte Preto"),
                                        )
                                        .on_hover_text(
                                            "Eleva o ponto de preto para evitar lavado no painel",
                                        );
                                    if r.drag_stopped() || (r.lost_focus() && r.changed()) {
                                        changed = true;
                                    }
                                    let r = ui
                                        .add(
                                            egui::Slider::new(&mut c.saturation, 0.7..=1.6)
                                                .text("Saturação"),
                                        )
                                        .on_hover_text(
                                            "Reforça ou reduz a vivacidade das cores (Rec.709)",
                                        );
                                    if r.drag_stopped() || (r.lost_focus() && r.changed()) {
                                        changed = true;
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label("Rotação:");
                                        for rot in [
                                            LcdRotation::Deg0,
                                            LcdRotation::Deg90,
                                            LcdRotation::Deg180,
                                            LcdRotation::Deg270,
                                        ] {
                                            if win95_button(
                                                ui,
                                                &format!("{}°", rot.degrees()),
                                                if app.lcd_scene.rotation == rot {
                                                    ButtonStyle::Primary
                                                } else {
                                                    ButtonStyle::Default
                                                },
                                            )
                                            .clicked()
                                            {
                                                app.lcd_scene.rotation = rot;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Tema:");
                                        for t in [
                                            LcdThemeMode::Night,
                                            LcdThemeMode::Day,
                                            LcdThemeMode::Auto,
                                        ] {
                                            if win95_button(
                                                ui,
                                                t.label_pt(),
                                                if app.lcd_scene.theme == t {
                                                    ButtonStyle::Primary
                                                } else {
                                                    ButtonStyle::Default
                                                },
                                            )
                                            .clicked()
                                            {
                                                app.lcd_scene.theme = t;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Cidade:");
                                        if ui
                                            .text_edit_singleline(&mut app.lcd_scene.weather_city)
                                            .lost_focus()
                                        {
                                            changed = true;
                                        }
                                    });
                                    if ui
                                        .checkbox(
                                            &mut app.lcd_scene.media_show_cover,
                                            "Mostrar capa do álbum na mídia",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                });
                            });
                        });
                    });
                });

            if changed {
                let scene = app.lcd_scene.clone();
                app.send_cmd(&IpcRequest::SetLcdScene {
                    scene: Box::new(scene),
                });
            }
        });
}

/// Desenha um card mini-preview interativo para cada um dos 16 temas do LCD.
fn draw_lcd_theme_card(ui: &mut egui::Ui, style: LcdStyle, selected: bool, width: f32) -> bool {
    let pal = current_palette(ui.ctx());
    let size = Vec2::new(width, 84.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();

    let (bg, card, accent, border, chrome) = theme_thumb_colors(style);
    let frame_border = if selected || resp.has_focus() {
        pal.yellow
    } else if resp.hovered() {
        pal.title_accent
    } else {
        pal.border
    };

    // Sombra dura + corpo do card
    p.rect_filled(
        rect.translate(Vec2::new(3.0, 3.0)),
        CornerRadius::ZERO,
        pal.border,
    );
    p.rect_filled(rect, CornerRadius::ZERO, pal.surface);

    // Miniatura superior (56 px)
    let thumb = Rect::from_min_max(
        rect.min + Vec2::new(5.0, 5.0),
        Pos2::new(rect.max.x - 5.0, rect.min.y + 58.0),
    );
    p.rect_filled(thumb, CornerRadius::ZERO, bg);

    match style {
        LcdStyle::CockpitRacing => {
            // Shift-light RPM no topo + 2 cards chanfrados
            for i in 0..8 {
                let col = if i < 3 {
                    Color32::from_rgb(0x22, 0xC5, 0x5E)
                } else if i < 6 {
                    Color32::from_rgb(0xFF, 0xD0, 0x00)
                } else {
                    Color32::from_rgb(0xE1, 0x06, 0x00)
                };
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(thumb.min.x + 6.0 + i as f32 * 13.0, thumb.min.y + 4.0),
                        Vec2::new(10.0, 5.0),
                    ),
                    CornerRadius::same(2),
                    col,
                );
            }
            let c1 = Rect::from_min_size(thumb.min + Vec2::new(6.0, 14.0), Vec2::new(48.0, 32.0));
            let c2 = Rect::from_min_size(thumb.min + Vec2::new(60.0, 14.0), Vec2::new(48.0, 32.0));
            p.rect_filled(c1, CornerRadius::ZERO, card);
            p.rect_filled(c2, CornerRadius::ZERO, card);
            p.rect_filled(
                Rect::from_min_size(c1.min, Vec2::new(48.0, 3.0)),
                CornerRadius::ZERO,
                accent,
            );
            p.circle_stroke(
                c2.center() + Vec2::new(0.0, 2.0),
                10.0,
                Stroke::new(2.5_f32, accent),
            );
        }
        LcdStyle::Synthwave84 => {
            p.circle_filled(
                Pos2::new(thumb.center().x, thumb.min.y + 24.0),
                14.0,
                Color32::from_rgb(0xFF, 0x6B, 0x9C),
            );
            let hy = thumb.min.y + 32.0;
            p.line_segment(
                [Pos2::new(thumb.min.x, hy), Pos2::new(thumb.max.x, hy)],
                Stroke::new(2.0_f32, accent),
            );
            for i in 1..=3 {
                let y = hy + i as f32 * 6.5;
                p.line_segment(
                    [Pos2::new(thumb.min.x, y), Pos2::new(thumb.max.x, y)],
                    Stroke::new(1.0_f32, chrome),
                );
            }
            p.rect_stroke(
                thumb.shrink(6.0),
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, accent),
                egui::StrokeKind::Inside,
            );
        }
        LcdStyle::NixieTube => {
            for i in 0..4 {
                let r = Rect::from_min_size(
                    Pos2::new(thumb.min.x + 12.0 + i as f32 * 24.0, thumb.min.y + 10.0),
                    Vec2::new(18.0, 34.0),
                );
                p.rect_filled(
                    r,
                    CornerRadius::same(5),
                    Color32::from_rgb(0x14, 0x0B, 0x06),
                );
                p.rect_stroke(
                    r,
                    CornerRadius::same(5),
                    Stroke::new(1.5_f32, border),
                    egui::StrokeKind::Inside,
                );
                p.circle_filled(r.center(), 4.5, accent);
            }
        }
        LcdStyle::MatrixRain => {
            for i in 0..10 {
                let x = thumb.min.x + 8.0 + i as f32 * 11.0;
                let y = thumb.min.y + 6.0 + ((i * 13) % 24) as f32;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(3.0, 14.0)),
                    CornerRadius::ZERO,
                    accent,
                );
            }
            let inner = thumb.shrink(10.0);
            p.rect_filled(inner, CornerRadius::ZERO, card);
            p.rect_stroke(
                inner,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );
        }
        LcdStyle::EditorialPaper => {
            for i in 0..2 {
                let x = thumb.min.x + 8.0 + i as f32 * (thumb.width() * 0.5);
                let w = thumb.width() * 0.42;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x, thumb.min.y + 8.0), Vec2::new(w, 4.0)),
                    CornerRadius::ZERO,
                    border,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x, thumb.min.y + 20.0), Vec2::new(w * 0.7, 14.0)),
                    CornerRadius::ZERO,
                    accent,
                );
                p.line_segment(
                    [
                        Pos2::new(x, thumb.max.y - 6.0),
                        Pos2::new(x + w, thumb.max.y - 6.0),
                    ],
                    Stroke::new(1.0_f32, border),
                );
            }
        }
        LcdStyle::OledPure | LcdStyle::NordicFrost => {
            let r = 8u8;
            let c1 = Rect::from_min_size(
                thumb.min + Vec2::new(6.0, 8.0),
                Vec2::new(thumb.width() * 0.42, 36.0),
            );
            let c2 = Rect::from_min_size(
                Pos2::new(c1.max.x + 6.0, thumb.min.y + 8.0),
                Vec2::new(thumb.width() * 0.42, 36.0),
            );
            p.rect_filled(c1, CornerRadius::same(r), card);
            p.rect_stroke(
                c1,
                CornerRadius::same(r),
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );
            p.circle_stroke(c1.center(), 10.0, Stroke::new(2.5_f32, accent));
            p.rect_filled(c2, CornerRadius::same(r), card);
            p.rect_stroke(
                c2,
                CornerRadius::same(r),
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(c2.min.x + 8.0, c2.max.y - 10.0),
                    Vec2::new(28.0, 4.0),
                ),
                CornerRadius::same(2),
                accent,
            );
        }
        LcdStyle::TacticalPip => {
            let r = thumb.shrink(7.0);
            p.rect_filled(r, CornerRadius::ZERO, card);
            let arm = 8.0;
            for (px, py, dx, dy) in [
                (r.min.x, r.min.y, 1.0, 1.0),
                (r.max.x, r.min.y, -1.0, 1.0),
                (r.min.x, r.max.y, 1.0, -1.0),
                (r.max.x, r.max.y, -1.0, -1.0),
            ] {
                p.line_segment(
                    [Pos2::new(px, py), Pos2::new(px + arm * dx, py)],
                    Stroke::new(2.0_f32, accent),
                );
                p.line_segment(
                    [Pos2::new(px, py), Pos2::new(px, py + arm * dy)],
                    Stroke::new(2.0_f32, accent),
                );
            }
            p.line_segment(
                [
                    Pos2::new(thumb.min.x, thumb.center().y),
                    Pos2::new(thumb.max.x, thumb.center().y),
                ],
                Stroke::new(1.5_f32, border),
            );
        }
        LcdStyle::VaporMac => {
            let r = thumb.shrink(6.0);
            p.rect_filled(r, CornerRadius::ZERO, card);
            p.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );
            for i in 0..4 {
                let y = r.min.y + 3.0 + i as f32 * 3.0;
                p.line_segment(
                    [Pos2::new(r.min.x + 4.0, y), Pos2::new(r.max.x - 4.0, y)],
                    Stroke::new(1.0_f32, border),
                );
            }
            p.rect_filled(
                Rect::from_min_size(r.min + Vec2::new(6.0, 3.0), Vec2::new(6.0, 6.0)),
                CornerRadius::ZERO,
                card,
            );
            p.rect_stroke(
                Rect::from_min_size(r.min + Vec2::new(6.0, 3.0), Vec2::new(6.0, 6.0)),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, border),
                egui::StrokeKind::Inside,
            );
        }
        _ => {
            let r = thumb.shrink(6.0);
            p.rect_filled(r, CornerRadius::ZERO, card);
            p.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(2.0_f32, border),
                egui::StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_min_size(r.min, Vec2::new(r.width(), 10.0)),
                CornerRadius::ZERO,
                chrome,
            );
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.min.x + 8.0, r.max.y - 12.0),
                    Vec2::new(r.width() * 0.55, 6.0),
                ),
                CornerRadius::ZERO,
                accent,
            );
        }
    }

    p.rect_stroke(
        thumb,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, pal.border),
        egui::StrokeKind::Inside,
    );

    // Rótulo do tema abaixo da miniatura
    p.text(
        Pos2::new(rect.center().x, rect.max.y - 13.0),
        egui::Align2::CENTER_CENTER,
        style.label_pt(),
        egui::FontId::proportional(11.5),
        pal.text,
    );

    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(if selected { 3.5_f32 } else { 2.0_f32 }, frame_border),
        egui::StrokeKind::Inside,
    );

    resp.on_hover_text(style.subtitle_pt()).clicked()
}

fn theme_thumb_colors(style: LcdStyle) -> (Color32, Color32, Color32, Color32, Color32) {
    let rgb = |r, g, b| Color32::from_rgb(r, g, b);
    match style {
        LcdStyle::Win95SoftDark => (
            rgb(0x3A, 0x3D, 0x42),
            rgb(0x25, 0x28, 0x2C),
            rgb(0xFF, 0xD4, 0x00),
            rgb(0x00, 0x00, 0x00),
            rgb(0x1A, 0x2B, 0x6D),
        ),
        LcdStyle::Win95Classic => (
            rgb(0xC0, 0xC0, 0xC0),
            rgb(0xFF, 0xFF, 0xFF),
            rgb(0x00, 0x00, 0x80),
            rgb(0x00, 0x00, 0x00),
            rgb(0x00, 0x00, 0x80),
        ),
        LcdStyle::Win95Beige => (
            rgb(0xDF, 0xD3, 0xBC),
            rgb(0xFB, 0xF6, 0xEB),
            rgb(0xC2, 0x41, 0x0C),
            rgb(0x2A, 0x21, 0x1B),
            rgb(0x7C, 0x2D, 0x12),
        ),
        LcdStyle::CyberPhosphor => (
            rgb(0x05, 0x0E, 0x08),
            rgb(0x0A, 0x1A, 0x0F),
            rgb(0x4A, 0xDE, 0x80),
            rgb(0x22, 0xC5, 0x5E),
            rgb(0x0E, 0x2F, 0x1A),
        ),
        LcdStyle::BrutalMinimal => (
            rgb(0xF5, 0xF0, 0xE6),
            rgb(0xFF, 0xFF, 0xFF),
            rgb(0x04, 0x78, 0x57),
            rgb(0x00, 0x00, 0x00),
            rgb(0x00, 0x00, 0x00),
        ),
        LcdStyle::OledPure => (
            rgb(0x00, 0x00, 0x00),
            rgb(0x0B, 0x0D, 0x12),
            rgb(0x38, 0xBD, 0xF8),
            rgb(0x26, 0x32, 0x44),
            rgb(0x12, 0x18, 0x24),
        ),
        LcdStyle::Synthwave84 => (
            rgb(0x12, 0x04, 0x28),
            rgb(0x1B, 0x08, 0x38),
            rgb(0x22, 0xD3, 0xEE),
            rgb(0xF4, 0x3F, 0x9C),
            rgb(0x6D, 0x28, 0xD9),
        ),
        LcdStyle::NordicFrost => (
            rgb(0xE8, 0xEE, 0xF5),
            rgb(0xFF, 0xFF, 0xFF),
            rgb(0x25, 0x63, 0xEB),
            rgb(0xCB, 0xD5, 0xE1),
            rgb(0x3B, 0x82, 0xF6),
        ),
        LcdStyle::TacticalPip => (
            rgb(0x0B, 0x12, 0x0D),
            rgb(0x10, 0x1D, 0x14),
            rgb(0x4A, 0xDE, 0x80),
            rgb(0x1E, 0x4E, 0x2A),
            rgb(0x16, 0x30, 0x1D),
        ),
        LcdStyle::EditorialPaper => (
            rgb(0xF6, 0xF4, 0xEF),
            rgb(0xF6, 0xF4, 0xEF),
            rgb(0x11, 0x11, 0x11),
            rgb(0x11, 0x11, 0x11),
            rgb(0x11, 0x11, 0x11),
        ),
        LcdStyle::CockpitRacing => (
            rgb(0x0E, 0x0F, 0x12),
            rgb(0x18, 0x1B, 0x22),
            rgb(0xE1, 0x06, 0x00),
            rgb(0x33, 0x38, 0x44),
            rgb(0xE1, 0x06, 0x00),
        ),
        LcdStyle::NixieTube => (
            rgb(0x16, 0x10, 0x0C),
            rgb(0x21, 0x17, 0x11),
            rgb(0xFF, 0x8C, 0x24),
            rgb(0x8A, 0x5A, 0x2B),
            rgb(0x3D, 0x26, 0x14),
        ),
        LcdStyle::MatrixRain => (
            rgb(0x03, 0x0A, 0x05),
            rgb(0x07, 0x15, 0x0B),
            rgb(0x4A, 0xDE, 0x80),
            rgb(0x22, 0xC5, 0x5E),
            rgb(0x0D, 0x2E, 0x16),
        ),
        LcdStyle::VaporMac => (
            rgb(0xB9, 0xB9, 0xB9),
            rgb(0xFF, 0xFF, 0xFF),
            rgb(0x00, 0x00, 0x00),
            rgb(0x00, 0x00, 0x00),
            rgb(0xE6, 0xE6, 0xE6),
        ),
        LcdStyle::CyberDeck => (
            rgb(0x08, 0x0D, 0x16),
            rgb(0x0E, 0x18, 0x28),
            rgb(0x22, 0xD3, 0xEE),
            rgb(0x22, 0xD3, 0xEE),
            rgb(0x0E, 0x74, 0x90),
        ),
        LcdStyle::LoFiPixel => (
            rgb(0x2D, 0x23, 0x2E),
            rgb(0xF1, 0xE3, 0xD3),
            rgb(0xB4, 0x53, 0x09),
            rgb(0x3B, 0x28, 0x2E),
            rgb(0x9B, 0x50, 0x4C),
        ),
    }
}
