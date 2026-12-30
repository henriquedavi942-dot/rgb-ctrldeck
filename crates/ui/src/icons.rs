//! Ícones vetoriais desenhados diretamente com `egui::Painter` (estilo Windows 95 / neo-brutalismo).
//! Imunes à ausência de glifos Unicode nas fontes OFL embutidas (`Pixelify Sans` e `IBM Plex Sans`).

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Vec2};

use crate::theme::{INK, current_palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiIcon {
    Home,
    Lighting,
    Lcd,
    Layout,
    Settings,
    Grip,
    ChevronLeft,
    ChevronRight,
}

/// Desenha um ícone vetorial nítido centralizado em `rect`.
pub fn draw_icon(painter: &egui::Painter, rect: Rect, icon: UiIcon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.42;
    let stroke = Stroke::new(1.8_f32, color);

    match icon {
        UiIcon::Home => {
            // Telhado em triângulo
            painter.line_segment([Pos2::new(c.x - s, c.y), Pos2::new(c.x, c.y - s)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s), Pos2::new(c.x + s, c.y)], stroke);
            // Corpo da casa
            let body = Rect::from_min_max(
                Pos2::new(c.x - s * 0.68, c.y),
                Pos2::new(c.x + s * 0.68, c.y + s * 0.85),
            );
            painter.rect_stroke(body, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
            // Porta
            let door = Rect::from_min_max(
                Pos2::new(c.x - s * 0.22, c.y + s * 0.30),
                Pos2::new(c.x + s * 0.22, c.y + s * 0.85),
            );
            painter.rect_filled(door, CornerRadius::ZERO, color);
        }
        UiIcon::Lighting => {
            // Sol central + 8 raios curtos
            painter.circle_filled(c, s * 0.42, color);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = ang.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + cs * s * 0.62, c.y + sn * s * 0.62),
                        Pos2::new(c.x + cs * s * 0.96, c.y + sn * s * 0.96),
                    ],
                    stroke,
                );
            }
        }
        UiIcon::Lcd => {
            // Monitor 2:1 com pedestal
            let scr = Rect::from_center_size(
                Pos2::new(c.x, c.y - s * 0.14),
                Vec2::new(s * 1.9, s * 1.15),
            );
            painter.rect_stroke(scr, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(
                scr.shrink(3.0),
                CornerRadius::ZERO,
                color.gamma_multiply(0.35),
            );
            painter.line_segment(
                [Pos2::new(c.x, scr.max.y), Pos2::new(c.x, c.y + s * 0.78)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.48, c.y + s * 0.78),
                    Pos2::new(c.x + s * 0.48, c.y + s * 0.78),
                ],
                stroke,
            );
        }
        UiIcon::Layout => {
            // Grade 2×2 de blocos
            let g = s * 0.18;
            let b = s * 0.72;
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let min_x = if dx < 0.0 { c.x - g - b } else { c.x + g };
                let min_y = if dy < 0.0 { c.y - g - b } else { c.y + g };
                let r = Rect::from_min_size(Pos2::new(min_x, min_y), Vec2::splat(b));
                painter.rect_stroke(r, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
            }
        }
        UiIcon::Settings => {
            // Engrenagem simplificada (anel + 8 dentes curtos + furo)
            painter.circle_stroke(c, s * 0.56, Stroke::new(2.2_f32, color));
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = ang.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + cs * s * 0.65, c.y + sn * s * 0.65),
                        Pos2::new(c.x + cs * s * 0.96, c.y + sn * s * 0.96),
                    ],
                    Stroke::new(2.4_f32, color),
                );
            }
            painter.circle_filled(c, s * 0.22, color);
        }
        UiIcon::Grip => {
            // 6 quadradinhos (2×3) como alça de arrastar
            for row in -1..=1 {
                for col in [-0.45_f32, 0.45_f32] {
                    let pt = Pos2::new(c.x + col * s * 0.85, c.y + (row as f32) * s * 0.62);
                    let r = Rect::from_center_size(pt, Vec2::splat(3.0));
                    painter.rect_filled(r, CornerRadius::ZERO, color);
                }
            }
        }
        UiIcon::ChevronLeft => {
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.35, c.y - s * 0.65),
                    Pos2::new(c.x - s * 0.35, c.y),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.35, c.y),
                    Pos2::new(c.x + s * 0.35, c.y + s * 0.65),
                ],
                Stroke::new(2.2_f32, color),
            );
        }
        UiIcon::ChevronRight => {
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.35, c.y - s * 0.65),
                    Pos2::new(c.x + s * 0.35, c.y),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.35, c.y),
                    Pos2::new(c.x - s * 0.35, c.y + s * 0.65),
                ],
                Stroke::new(2.2_f32, color),
            );
        }
    }
}

/// Indicador de status com bolinha pintada (verde online / cinza offline) + rótulo.
pub fn draw_status_dot(ui: &mut egui::Ui, ok: bool, label: &str) {
    let pal = current_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
        let fill = if ok {
            Color32::from_rgb(0x4A, 0xDE, 0x80)
        } else {
            Color32::from_rgb(0x71, 0x71, 0x7A)
        };
        ui.painter().circle_filled(rect.center(), 4.5, fill);
        ui.painter()
            .circle_stroke(rect.center(), 4.5, Stroke::new(1.4_f32, pal.border));
        if !label.is_empty() {
            ui.label(egui::RichText::new(label).size(11.5).color(pal.text));
        }
    });
}

/// Botão de navegação neo-brutalista com ícone vetorial + rótulo opcional (para sidebar recolhida).
pub fn nav_button(
    ui: &mut egui::Ui,
    icon: UiIcon,
    label: Option<&str>,
    active: bool,
    size: Vec2,
) -> Response {
    let pal = current_palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let pressed = resp.is_pointer_button_down_on();
    let hovered = resp.hovered();

    let (bg, fg) = if active {
        (pal.yellow, INK)
    } else if hovered {
        (pal.bevel_light, pal.text)
    } else {
        (pal.chrome, pal.text)
    };

    let p = ui.painter();
    if !pressed {
        p.rect_filled(
            rect.translate(Vec2::new(2.0, 2.0)),
            CornerRadius::ZERO,
            pal.border,
        );
    }
    let body = if pressed {
        rect.translate(Vec2::new(1.0, 1.0))
    } else {
        rect
    };
    p.rect_filled(body, CornerRadius::ZERO, bg);
    p.rect_stroke(
        body,
        CornerRadius::ZERO,
        Stroke::new(2.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );

    if resp.has_focus() {
        p.rect_stroke(
            body.expand(2.0),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, pal.focus_ring),
            egui::StrokeKind::Outside,
        );
    }

    match label {
        None => {
            let icon_rect = Rect::from_center_size(body.center(), Vec2::splat(20.0));
            draw_icon(p, icon_rect, icon, fg);
        }
        Some(text) => {
            let icon_rect = Rect::from_center_size(
                Pos2::new(body.min.x + 19.0, body.center().y),
                Vec2::splat(17.0),
            );
            draw_icon(p, icon_rect, icon, fg);
            p.text(
                Pos2::new(body.min.x + 36.0, body.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(13.5),
                fg,
            );
        }
    }
    resp
}
