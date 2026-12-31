//! Aba **Início**: painel unificado com status de todos os aparelhos, telemetria,
//! perfis rápidos e previews compactos lado a lado (LEDs + LCD).

use eframe::egui::{self, Stroke};
use rgb_ctrldeck_core::IpcRequest;

use crate::theme::{
    ButtonStyle, brutal_panel, centered_content, current_palette, title_text, win95_button,
};
use crate::{AppTab, RgbCtrlDeckApp};

pub fn draw_home_tab(app: &mut RgbCtrlDeckApp, ctx: &egui::Context) {
    let pal = current_palette(ctx);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(12)),
        )
        .show(ctx, |ui| {
            app.draw_banners(ui);
            egui::ScrollArea::vertical()
                .id_salt("home_scroll")
                .show(ui, |ui| {
                    centered_content(ui, 1080.0, |ui| {
                        // ── Cartões de status de hardware ──
                        let (e8_ok, lcd_ok, mb_ok, ram_ok, ram_n, cpu_t, leds, rgb_hz, lcd_hz) =
                            match &app.status {
                                Some(s) => (
                                    s.e8_connected,
                                    s.lcd_connected,
                                    s.colorful_connected,
                                    s.ram_connected,
                                    s.ram_sticks,
                                    s.cpu_temp_c,
                                    s.total_leds,
                                    s.effective_rgb_hz,
                                    s.effective_lcd_hz,
                                ),
                                None => (false, false, false, false, 0, None, 0, 0, 0),
                            };

                        ui.columns(4, |cols| {
                            status_card(
                                &mut cols[0],
                                "DeepRGB E8 F",
                                if e8_ok { "ONLINE" } else { "OFFLINE" },
                                &format!("{leds} LEDs • {rgb_hz} Hz"),
                                e8_ok,
                            );
                            status_card(
                                &mut cols[1],
                                "Placa Colorful",
                                if mb_ok { "ONLINE" } else { "OFFLINE" },
                                "ARGB onboard • sync",
                                mb_ok,
                            );
                            status_card(
                                &mut cols[2],
                                "RAM DDR5",
                                if ram_ok { "ONLINE" } else { "OFFLINE" },
                                &format!("{ram_n} pentes • sync"),
                                ram_ok,
                            );
                            let cpu_lbl = match cpu_t {
                                Some(t) => format!("CPU {t:.0}°C • {lcd_hz} Hz"),
                                None => format!("{lcd_hz} Hz • sensor off"),
                            };
                            status_card(
                                &mut cols[3],
                                "Tela LCD",
                                if lcd_ok { "ONLINE" } else { "OFFLINE" },
                                &cpu_lbl,
                                lcd_ok,
                            );
                        });

                        ui.add_space(12.0);

                        // ── Previews lado a lado + ações rápidas ──
                        ui.columns(2, |cols| {
                            brutal_panel(&mut cols[0], "LEDs ao Vivo", |ui| {
                                let mut dummy_drag = None;
                                crate::preview::draw_live_preview(
                                    ui,
                                    &mut app.layout,
                                    &app.channels,
                                    lcd_ok,
                                    false,
                                    None,
                                    &mut dummy_drag,
                                    app.canvas_bg_tex.as_ref(),
                                    app.lcd_preview_tex.as_ref(),
                                );
                                ui.add_space(6.0);
                                if win95_button(ui, "Editar Iluminação →", ButtonStyle::Primary)
                                    .clicked()
                                {
                                    app.active_tab = AppTab::Lighting;
                                }
                            });

                            brutal_panel(&mut cols[1], "Tela LCD (960×480)", |ui| {
                                let aw = ui.available_width().clamp(220.0, 510.0);
                                let ah = aw * 0.5;
                                egui::Frame::NONE
                                    .fill(egui::Color32::from_rgb(0x11, 0x13, 0x18))
                                    .stroke(Stroke::new(3.0_f32, pal.border))
                                    .inner_margin(egui::Margin::same(3))
                                    .show(ui, |ui| {
                                        if let Some(tex) = &app.lcd_preview_tex {
                                            ui.add(
                                                egui::Image::new(tex).fit_to_exact_size(
                                                    egui::vec2(aw - 6.0, ah - 6.0),
                                                ),
                                            );
                                        } else {
                                            ui.allocate_ui(egui::vec2(aw - 6.0, ah - 6.0), |ui| {
                                                ui.centered_and_justified(|ui| {
                                                    ui.label("Aguardando quadro ao vivo…");
                                                });
                                            });
                                        }
                                    });
                                ui.add_space(6.0);
                                if win95_button(ui, "Abrir Estúdio LCD →", ButtonStyle::Primary)
                                    .clicked()
                                {
                                    app.active_tab = AppTab::Lcd;
                                }
                            });
                        });

                        ui.add_space(12.0);

                        // ── Perfis rápidos ──
                        brutal_panel(ui, "Perfis Rápidos", |ui| {
                            let names: Vec<String> =
                                app.profiles.iter().map(|p| p.name.clone()).collect();
                            ui.horizontal_wrapped(|ui| {
                                for name in names {
                                    if win95_button(ui, &name, ButtonStyle::Default).clicked() {
                                        app.send_cmd(&IpcRequest::LoadProfile { name });
                                    }
                                }
                                if win95_button(ui, "Configurações →", ButtonStyle::Default)
                                    .clicked()
                                {
                                    app.active_tab = AppTab::System;
                                }
                            });
                        });
                    });
                });
        });
}

fn status_card(ui: &mut egui::Ui, title: &str, state: &str, detail: &str, ok: bool) {
    let pal = current_palette(ui.ctx());
    egui::Frame::NONE
        .fill(pal.surface)
        .stroke(Stroke::new(3.0_f32, pal.border))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.label(title_text(title, 13.0));
            let badge_bg = if ok {
                egui::Color32::from_rgb(0x4A, 0xDE, 0x80)
            } else {
                pal.magenta
            };
            egui::Frame::NONE
                .fill(badge_bg)
                .stroke(Stroke::new(2.0_f32, pal.border))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(state)
                            .strong()
                            .size(11.0)
                            .color(egui::Color32::BLACK),
                    );
                });
            ui.add_space(2.0);
            ui.label(egui::RichText::new(detail).size(12.0).color(pal.text));
        });
}
