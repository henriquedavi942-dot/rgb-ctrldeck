//! Prévia ao vivo marcante: blocos grossos neo-brutalistas com cores reais + editor de layout 2D.

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use rgb_ctrldeck_core::{CANVAS_HEIGHT, CANVAS_WIDTH, CanvasLayout, Rgb};

use crate::theme::{INK, NAVY, SURFACE};

fn avg_color(colors: &[Rgb]) -> Color32 {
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

/// Renderiza o canvas 320×200 escalado com o **efeito de fundo ao vivo estilo SignalRGB**,
/// grade 16 px, blocos grossos translúcidos acendendo nas cores reais e miniatura real da tela LCD.
/// Retorna `true` se o usuário arrastou algum componente no modo de edição de layout.
#[allow(clippy::too_many_arguments)]
pub fn draw_live_preview(
    ui: &mut egui::Ui,
    layout: &mut CanvasLayout,
    channels: &[Vec<Rgb>],
    lcd_connected: bool,
    edit_mode: bool,
    selected_channel: Option<u8>,
    dragged_idx: &mut Option<usize>,
    canvas_bg_tex: Option<&egui::TextureHandle>,
    lcd_preview_tex: Option<&egui::TextureHandle>,
) -> bool {
    let avail = ui.available_size();
    let stage_h = (avail.y - 8.0).max(260.0);
    let stage_size = Vec2::new(avail.x.max(320.0), stage_h);
    let (stage_rect, resp) = ui.allocate_exact_size(stage_size, Sense::click_and_drag());
    let p = ui.painter();

    // Fundo escuro para destacar as cores reais dos LEDs
    p.rect_filled(
        stage_rect,
        CornerRadius::ZERO,
        Color32::from_rgb(0x14, 0x14, 0x14),
    );
    p.rect_stroke(
        stage_rect,
        CornerRadius::ZERO,
        Stroke::new(3.0_f32, INK),
        egui::StrokeKind::Inside,
    );

    // Grade sutil de 16 px
    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 18);
    let mut gx = stage_rect.min.x + 16.0;
    while gx < stage_rect.max.x {
        p.line_segment(
            [
                Pos2::new(gx, stage_rect.min.y),
                Pos2::new(gx, stage_rect.max.y),
            ],
            Stroke::new(1.0_f32, grid_col),
        );
        gx += 16.0;
    }
    let mut gy = stage_rect.min.y + 16.0;
    while gy < stage_rect.max.y {
        p.line_segment(
            [
                Pos2::new(stage_rect.min.x, gy),
                Pos2::new(stage_rect.max.x, gy),
            ],
            Stroke::new(1.0_f32, grid_col),
        );
        gy += 16.0;
    }

    let pad = 16.0;
    let inner_w = (stage_rect.width() - pad * 2.0).max(100.0);
    let inner_h = (stage_rect.height() - pad * 2.0).max(100.0);
    let scale = (inner_w / CANVAS_WIDTH).min(inner_h / CANVAS_HEIGHT);
    let origin = Pos2::new(
        stage_rect.min.x + (stage_rect.width() - CANVAS_WIDTH * scale) * 0.5,
        stage_rect.min.y + (stage_rect.height() - CANVAS_HEIGHT * scale) * 0.5,
    );
    let canvas_rect = Rect::from_min_size(
        origin,
        Vec2::new(CANVAS_WIDTH * scale, CANVAS_HEIGHT * scale),
    );

    // Fundo animado ao vivo estilo SignalRGB (80×50 RGB24 filtrado linearmente)
    if let Some(tex) = canvas_bg_tex {
        p.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, 230),
        );
        p.rect_stroke(
            canvas_rect,
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
            egui::StrokeKind::Inside,
        );
        // Grade sutil sobre o efeito para manter precisão de alinhamento
        let ov_grid = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
        let mut gx2 = canvas_rect.min.x + 16.0;
        while gx2 < canvas_rect.max.x {
            p.line_segment(
                [
                    Pos2::new(gx2, canvas_rect.min.y),
                    Pos2::new(gx2, canvas_rect.max.y),
                ],
                Stroke::new(1.0_f32, ov_grid),
            );
            gx2 += 16.0;
        }
        let mut gy2 = canvas_rect.min.y + 16.0;
        while gy2 < canvas_rect.max.y {
            p.line_segment(
                [
                    Pos2::new(canvas_rect.min.x, gy2),
                    Pos2::new(canvas_rect.max.x, gy2),
                ],
                Stroke::new(1.0_f32, ov_grid),
            );
            gy2 += 16.0;
        }
    }

    // Calcula offset de cada componente dentro do vetor do canal
    let mut ch_cursors = [0usize; 8];
    let mut modified = false;

    for (idx, comp) in layout.components.iter_mut().enumerate() {
        let ch_i = usize::from(comp.channel.saturating_sub(1));
        let count = comp.led_coordinates.len();
        let slice = if comp.channel >= 1 && ch_i < channels.len() && ch_i < 8 {
            let start = ch_cursors[ch_i];
            ch_cursors[ch_i] += count;
            let end = (start + count).min(channels[ch_i].len());
            if start < end {
                &channels[ch_i][start..end]
            } else {
                &[]
            }
        } else {
            &[]
        };

        let w = (comp.width * comp.scale_x * scale).max(48.0);
        let h = (comp.height * comp.scale_y * scale).max(28.0);
        let x =
            (origin.x + comp.x * scale).clamp(stage_rect.min.x + 6.0, stage_rect.max.x - w - 6.0);
        let y =
            (origin.y + comp.y * scale).clamp(stage_rect.min.y + 6.0, stage_rect.max.y - h - 6.0);
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));

        if edit_mode {
            if resp.drag_started()
                && let Some(pos) = resp.interact_pointer_pos()
                && rect.contains(pos)
            {
                *dragged_idx = Some(idx);
            }
            if *dragged_idx == Some(idx) && resp.dragged() {
                let d = resp.drag_delta() / scale.max(0.1);
                comp.x = (comp.x + d.x).clamp(0.0, CANVAS_WIDTH - 10.0);
                comp.y = (comp.y + d.y).clamp(0.0, CANVAS_HEIGHT - 10.0);
                modified = true;
            }
        }

        // Sombra dura 4 px
        p.rect_filled(rect.translate(Vec2::new(4.0, 4.0)), CornerRadius::ZERO, INK);

        // Fundo levemente translúcido para o efeito de fundo brilhar atrás (estilo SignalRGB)
        let avg = avg_color(slice);
        let fill = if canvas_bg_tex.is_some() {
            Color32::from_rgba_unmultiplied(avg.r(), avg.g(), avg.b(), 155)
        } else {
            avg
        };
        p.rect_filled(rect, CornerRadius::ZERO, fill);

        // Borda destacada se selecionado
        let border_col = if selected_channel == Some(comp.channel) {
            Color32::from_rgb(0xFF, 0xD4, 0x00)
        } else {
            INK
        };
        p.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(3.0_f32, border_col),
            egui::StrokeKind::Inside,
        );

        // LEDs individuais em tempo real (anel circular em ventoinhas/bomba, pontos ao longo das fitas)
        if !slice.is_empty() {
            let ratio = w / h.max(1.0);
            if (0.65..=1.55).contains(&ratio) && w.min(h) >= 42.0 {
                // Ventoinha / bomba: anel circular de LEDs reais
                let cx = rect.center().x;
                let cy = rect.center().y;
                let radius = (w.min(h) * 0.36).max(12.0);
                let dot_r = (w.min(h) * 0.065).clamp(2.5, 5.5);
                let n = slice.len();
                for (li, px_rgb) in slice.iter().enumerate() {
                    let ang = (li as f32 / n as f32) * std::f32::consts::TAU
                        - std::f32::consts::FRAC_PI_2;
                    let pt = Pos2::new(cx + ang.cos() * radius, cy + ang.sin() * radius);
                    p.circle_filled(pt, dot_r + 1.0, INK);
                    p.circle_filled(pt, dot_r, Color32::from_rgb(px_rgb.r, px_rgb.g, px_rgb.b));
                }
            } else if w > 40.0 {
                // Fita / Strimer: pontos LED individuais ao longo da largura
                let strip_h = 8.0_f32.min(h * 0.32);
                let seg_w = w / slice.len() as f32;
                let y_mid = rect.max.y - strip_h * 0.5;
                let dot_r = (seg_w * 0.42).min(strip_h * 0.48).clamp(1.6, 4.5);
                for (li, px_rgb) in slice.iter().enumerate() {
                    let x_mid = rect.min.x + (li as f32 + 0.5) * seg_w;
                    p.circle_filled(Pos2::new(x_mid, y_mid), dot_r + 0.6, INK);
                    p.circle_filled(
                        Pos2::new(x_mid, y_mid),
                        dot_r,
                        Color32::from_rgb(px_rgb.r, px_rgb.g, px_rgb.b),
                    );
                }
            }
        }

        // Selo sólido de alto contraste (21:1) — WCAG 2.2 AA
        let short_label = format!("Ch{}", comp.channel);
        let badge_size = Vec2::new(44.0, 18.0);
        let badge_rect = Rect::from_center_size(rect.center(), badge_size);
        p.rect_filled(badge_rect, CornerRadius::ZERO, INK);
        p.rect_stroke(
            badge_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, SURFACE),
            egui::StrokeKind::Inside,
        );
        p.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            short_label,
            FontId::proportional(11.0),
            SURFACE,
        );
    }

    if edit_mode && resp.drag_stopped() {
        *dragged_idx = None;
    }

    // Bloco representativo da tela LCD 960×480
    let lcd_rect = Rect::from_min_size(
        Pos2::new(origin.x + 96.0 * scale, origin.y + 82.0 * scale),
        Vec2::new(128.0 * scale, 64.0 * scale),
    );
    if lcd_rect.width() >= 90.0 && lcd_rect.height() >= 40.0 {
        p.rect_filled(
            lcd_rect.translate(Vec2::new(4.0, 4.0)),
            CornerRadius::ZERO,
            INK,
        );
        p.rect_filled(lcd_rect, CornerRadius::ZERO, NAVY);
        if let Some(tex) = lcd_preview_tex {
            p.image(
                tex.id(),
                lcd_rect.shrink(3.0),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let lcd_txt = if lcd_connected {
                "LCD 960×480 • LIVE"
            } else {
                "LCD • Desconectada"
            };
            p.text(
                lcd_rect.center(),
                egui::Align2::CENTER_CENTER,
                lcd_txt,
                FontId::proportional(11.0),
                SURFACE,
            );
        }
        p.rect_stroke(
            lcd_rect,
            CornerRadius::ZERO,
            Stroke::new(3.0_f32, INK),
            egui::StrokeKind::Inside,
        );
    }

    modified
}
