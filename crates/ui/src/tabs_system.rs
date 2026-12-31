//! Abas **Layout 2D** e **Perfis & Sistema**.

use eframe::egui;
use rgb_ctrldeck_core::{ColorMode, ColorfulSyncMode, IpcRequest, LayoutComponent};

use crate::RgbCtrlDeckApp;
use crate::theme::{
    ButtonStyle, brutal_panel, centered_content, current_palette, title_text, win95_button,
};

pub fn draw_layout_tab(app: &mut RgbCtrlDeckApp, ctx: &egui::Context) {
    let pal = current_palette(ctx);

    egui::SidePanel::right("layout_inspector")
        .default_width(280.0)
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ctx, |ui| {
            brutal_panel(ui, "Editor de Layout", |ui| {
                ui.label(title_text("Modelos Rápidos", 14.0));
                ui.horizontal_wrapped(|ui| {
                    if win95_button(ui, "+ Ventoinha (24)", ButtonStyle::Default).clicked() {
                        let coords: Vec<[f32; 2]> = (0..24)
                            .map(|i| {
                                let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                                [10.0 + a.cos() * 8.0, 10.0 + a.sin() * 8.0]
                            })
                            .collect();
                        app.layout.components.push(LayoutComponent {
                            name: format!("Ventoinha {}", app.layout.components.len() + 1),
                            channel: 3,
                            x: 120.0,
                            y: 80.0,
                            width: 24.0,
                            height: 24.0,
                            scale_x: 1.0,
                            scale_y: 1.0,
                            rotation_deg: 0.0,
                            flipped_h: false,
                            flipped_v: false,
                            brightness: 100,
                            led_coordinates: coords,
                            led_mapping: (0..24).collect(),
                        });
                        app.layout_dirty = true;
                    }
                    if win95_button(ui, "+ Fita (22)", ButtonStyle::Default).clicked() {
                        let coords: Vec<[f32; 2]> = (0..22).map(|i| [i as f32, 0.0]).collect();
                        app.layout.components.push(LayoutComponent {
                            name: format!("Fita {}", app.layout.components.len() + 1),
                            channel: 1,
                            x: 40.0,
                            y: 150.0,
                            width: 22.0,
                            height: 4.0,
                            scale_x: 2.0,
                            scale_y: 2.0,
                            rotation_deg: 0.0,
                            flipped_h: false,
                            flipped_v: false,
                            brightness: 100,
                            led_coordinates: coords,
                            led_mapping: (0..22).collect(),
                        });
                        app.layout_dirty = true;
                    }
                });

                ui.separator();
                if let Some(idx) = app.selected_comp_idx
                    && let Some(comp) = app.layout.components.get_mut(idx)
                {
                    ui.label(title_text(&comp.name, 14.0));
                    if ui
                        .add(egui::DragValue::new(&mut comp.x).prefix("X: "))
                        .changed()
                    {
                        app.layout_dirty = true;
                    }
                    if ui
                        .add(egui::DragValue::new(&mut comp.y).prefix("Y: "))
                        .changed()
                    {
                        app.layout_dirty = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut comp.scale_x)
                                .speed(0.1)
                                .range(0.2..=8.0)
                                .prefix("Escala X: "),
                        )
                        .changed()
                    {
                        app.layout_dirty = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut comp.scale_y)
                                .speed(0.1)
                                .range(0.2..=8.0)
                                .prefix("Escala Y: "),
                        )
                        .changed()
                    {
                        app.layout_dirty = true;
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut comp.rotation_deg)
                                .range(-180.0..=180.0)
                                .prefix("Rotação °: "),
                        )
                        .changed()
                    {
                        app.layout_dirty = true;
                    }
                    if ui.checkbox(&mut comp.flipped_h, "Espelhar H").changed() {
                        app.layout_dirty = true;
                    }
                    if ui.checkbox(&mut comp.flipped_v, "Espelhar V").changed() {
                        app.layout_dirty = true;
                    }
                } else {
                    ui.label("Arraste qualquer bloco no canvas ao lado.");
                }

                ui.separator();
                if win95_button(ui, "Salvar Layout", ButtonStyle::Primary).clicked() {
                    let layout = app.layout.clone();
                    app.layout_dirty = false;
                    app.send_cmd(&IpcRequest::UpdateLayout { layout });
                }
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ctx, |ui| {
            let title = format!("Canvas 2D — \"{}\"", app.layout.name);
            brutal_panel(ui, &title, |ui| {
                app.draw_banners(ui);
                let lcd_ok = app.status.as_ref().is_some_and(|s| s.lcd_connected);
                if crate::preview::draw_live_preview(
                    ui,
                    &mut app.layout,
                    &app.channels,
                    lcd_ok,
                    true,
                    app.selected_channel,
                    &mut app.dragged_comp,
                    app.canvas_bg_tex.as_ref(),
                    app.lcd_preview_tex.as_ref(),
                ) {
                    app.layout_dirty = true;
                    app.selected_comp_idx = app.dragged_comp;
                }
            });
        });
}

pub fn draw_system_tab(app: &mut RgbCtrlDeckApp, ctx: &egui::Context) {
    let pal = current_palette(ctx);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(pal.chrome)
                .inner_margin(egui::Margin::same(12)),
        )
        .show(ctx, |ui| {
            app.draw_banners(ui);
            centered_content(ui, 1080.0, |ui| {
                ui.columns(2, |cols| {
                    // ── Coluna Esquerda: Perfis ──
                    brutal_panel(&mut cols[0], "Perfis Salvos", |ui| {
                        let list: Vec<(String, Option<String>)> = app
                            .profiles
                            .iter()
                            .map(|p| (p.name.clone(), p.auto_exe.clone()))
                            .collect();
                        for (name, auto) in list {
                            let lbl = match auto {
                                Some(exe) if !exe.is_empty() => {
                                    format!("Carregar: {name} (auto: {exe})")
                                }
                                _ => format!("Carregar: {name}"),
                            };
                            if win95_button(ui, &lbl, ButtonStyle::Default).clicked() {
                                app.send_cmd(&IpcRequest::LoadProfile { name });
                            }
                        }
                        ui.separator();
                        ui.label(title_text("Novo Perfil", 14.0));
                        ui.horizontal(|ui| {
                            ui.label("Nome:");
                            ui.text_edit_singleline(&mut app.new_profile_name);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Auto .exe:");
                            ui.text_edit_singleline(&mut app.new_profile_auto_exe);
                        });
                        if win95_button(ui, "Salvar Perfil", ButtonStyle::Primary).clicked()
                            && !app.new_profile_name.trim().is_empty()
                        {
                            let name = app.new_profile_name.trim().to_string();
                            let auto_exe = if app.new_profile_auto_exe.trim().is_empty() {
                                None
                            } else {
                                Some(app.new_profile_auto_exe.trim().to_string())
                            };
                            app.new_profile_name.clear();
                            app.new_profile_auto_exe.clear();
                            app.send_cmd(&IpcRequest::SaveProfile { name, auto_exe });
                            app.refresh_profiles();
                        }
                    });

                    // ── Coluna Direita: Aparência, Dispositivos, Sensores, API & Backup ──
                    brutal_panel(&mut cols[1], "Aparência, Dispositivos & Sistema", |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("sys_right_scroll")
                            .show(ui, |ui| {
                                ui.label(title_text("Aparência do App", 14.0));
                                ui.horizontal(|ui| {
                                    for mode in [
                                        crate::theme::UiThemeMode::RetroBeige,
                                        crate::theme::UiThemeMode::SoftDark,
                                        crate::theme::UiThemeMode::OledPure,
                                    ] {
                                        let active = app.theme_mode == mode;
                                        if draw_app_theme_card(ui, mode, active) {
                                            app.theme_mode = mode;
                                            mode.save();
                                            crate::theme::apply_theme(ctx, mode);
                                        }
                                    }
                                });
                                ui.separator();
                                ui.label(title_text("Modo Noturno", 14.0));
                                ui.checkbox(&mut app.night_enabled, "Ativar redução automática");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut app.night_start)
                                            .range(0..=23)
                                            .prefix("Início: "),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut app.night_end)
                                            .range(0..=23)
                                            .prefix("Fim: "),
                                    );
                                });
                                ui.add(
                                    egui::Slider::new(&mut app.night_brightness, 0..=100)
                                        .text("Brilho noturno %"),
                                );
                                if win95_button(ui, "Aplicar Modo Noturno", ButtonStyle::Default)
                                    .clicked()
                                {
                                    app.send_cmd(&IpcRequest::SetNightMode {
                                        enabled: app.night_enabled,
                                        start_hour: app.night_start,
                                        end_hour: app.night_end,
                                        brightness: app.night_brightness,
                                    });
                                }

                                ui.separator();
                                ui.label(title_text("Transmissão DeepRGB E8 F", 14.0));
                                ui.horizontal(|ui| {
                                    let st888 = if app.color_mode == ColorMode::Rgb888 {
                                        ButtonStyle::Primary
                                    } else {
                                        ButtonStyle::Default
                                    };
                                    if win95_button(ui, "RGB888 (suave)", st888).clicked() {
                                        app.color_mode = ColorMode::Rgb888;
                                        app.send_cmd(&IpcRequest::SetColorMode {
                                            mode: ColorMode::Rgb888,
                                        });
                                    }
                                    let st4 = if app.color_mode == ColorMode::Compressed4Bit {
                                        ButtonStyle::Primary
                                    } else {
                                        ButtonStyle::Default
                                    };
                                    if win95_button(ui, "4-bit (menos USB)", st4).clicked() {
                                        app.color_mode = ColorMode::Compressed4Bit;
                                        app.send_cmd(&IpcRequest::SetColorMode {
                                            mode: ColorMode::Compressed4Bit,
                                        });
                                    }
                                });

                                ui.separator();
                                ui.label(title_text("Placa-mãe Colorful (2F4C:1000)", 14.0));
                                ui.checkbox(
                                    &mut app.colorful_enabled,
                                    "Sincronizar ARGB onboard (25 Hz suave)",
                                );
                                egui::ComboBox::from_id_salt("colorful_sync_mode")
                                    .selected_text(app.colorful_sync_mode.label_pt())
                                    .show_ui(ui, |ui| {
                                        let is_avg = matches!(
                                            app.colorful_sync_mode,
                                            ColorfulSyncMode::AverageSmooth
                                        );
                                        if ui.selectable_label(is_avg, "Cor Média Suave").clicked()
                                        {
                                            app.colorful_sync_mode =
                                                ColorfulSyncMode::AverageSmooth;
                                        }
                                        let is_c1 = matches!(
                                            app.colorful_sync_mode,
                                            ColorfulSyncMode::MirrorChannel1
                                        );
                                        if ui.selectable_label(is_c1, "Espelhar Canal 1").clicked()
                                        {
                                            app.colorful_sync_mode =
                                                ColorfulSyncMode::MirrorChannel1;
                                        }
                                        let is_c2 = matches!(
                                            app.colorful_sync_mode,
                                            ColorfulSyncMode::MirrorChannel2
                                        );
                                        if ui.selectable_label(is_c2, "Espelhar Canal 2").clicked()
                                        {
                                            app.colorful_sync_mode =
                                                ColorfulSyncMode::MirrorChannel2;
                                        }
                                        let is_sol = matches!(
                                            app.colorful_sync_mode,
                                            ColorfulSyncMode::Solid(_)
                                        );
                                        if ui.selectable_label(is_sol, "Cor Fixa").clicked() {
                                            app.colorful_sync_mode =
                                                ColorfulSyncMode::Solid(app.colorful_solid_color);
                                        }
                                    });
                                if matches!(app.colorful_sync_mode, ColorfulSyncMode::Solid(_)) {
                                    let mut arr = [
                                        app.colorful_solid_color.r,
                                        app.colorful_solid_color.g,
                                        app.colorful_solid_color.b,
                                    ];
                                    if ui.color_edit_button_srgb(&mut arr).changed() {
                                        app.colorful_solid_color =
                                            rgb_ctrldeck_core::Rgb::new(arr[0], arr[1], arr[2]);
                                        app.colorful_sync_mode =
                                            ColorfulSyncMode::Solid(app.colorful_solid_color);
                                    }
                                }
                                ui.add(
                                    egui::DragValue::new(&mut app.colorful_led_count)
                                        .range(1..=200)
                                        .prefix("LEDs: "),
                                );
                                if win95_button(ui, "Aplicar Placa-mãe", ButtonStyle::Default)
                                    .clicked()
                                {
                                    app.send_cmd(&IpcRequest::SetColorfulConfig {
                                        enabled: app.colorful_enabled,
                                        led_count: app.colorful_led_count,
                                        sync_mode: app.colorful_sync_mode,
                                    });
                                }

                                ui.separator();
                                ui.label(title_text("RAM Asgard DDR5 (0x71 / 0x73)", 14.0));
                                ui.checkbox(
                                    &mut app.ram_enabled,
                                    "Sincronizar RAM ENE SMBus (volátil, zero impacto no mouse)",
                                );
                                egui::ComboBox::from_id_salt("ram_sync_mode")
                                    .selected_text(app.ram_sync_mode.label_pt())
                                    .show_ui(ui, |ui| {
                                        for (lbl, val) in [
                                            (
                                                "Cor do Efeito (Zero Latência Mouse)",
                                                ColorfulSyncMode::EffectAccent,
                                            ),
                                            (
                                                "Pulso Uniforme Suave (4 Hz)",
                                                ColorfulSyncMode::AverageSmooth,
                                            ),
                                            ("Espelhar Canal 1", ColorfulSyncMode::MirrorChannel1),
                                            ("Espelhar Canal 2", ColorfulSyncMode::MirrorChannel2),
                                        ] {
                                            let active = std::mem::discriminant(&app.ram_sync_mode)
                                                == std::mem::discriminant(&val);
                                            if ui.selectable_label(active, lbl).clicked() {
                                                app.ram_sync_mode = val;
                                            }
                                        }
                                        let is_sol =
                                            matches!(app.ram_sync_mode, ColorfulSyncMode::Solid(_));
                                        if ui.selectable_label(is_sol, "Cor Fixa").clicked() {
                                            app.ram_sync_mode =
                                                ColorfulSyncMode::Solid(app.colorful_solid_color);
                                        }
                                    });
                                if let ColorfulSyncMode::Solid(c) = app.ram_sync_mode {
                                    let mut arr = [c.r, c.g, c.b];
                                    if ui.color_edit_button_srgb(&mut arr).changed() {
                                        app.ram_sync_mode = ColorfulSyncMode::Solid(
                                            rgb_ctrldeck_core::Rgb::new(arr[0], arr[1], arr[2]),
                                        );
                                    }
                                }
                                if win95_button(ui, "Aplicar RAM DDR5", ButtonStyle::Default)
                                    .clicked()
                                {
                                    app.send_cmd(&IpcRequest::SetRamConfig {
                                        enabled: app.ram_enabled,
                                        sync_mode: app.ram_sync_mode,
                                    });
                                }

                                ui.separator();
                                ui.label(title_text("Sensores CPU (PawnIO)", 14.0));
                                let cpu_status =
                                    match app.status.as_ref().and_then(|s| s.cpu_temp_c) {
                                        Some(t) => format!("Ativo — Ryzen CPU: {t:.0}°C"),
                                        None => "Inativo (opcional — requer Admin)".to_string(),
                                    };
                                ui.label(cpu_status);
                                if ui
                                    .checkbox(
                                        &mut app.sensor_autostart_enabled,
                                        "Iniciar sensores CPU automaticamente no logon (sem UAC)",
                                    )
                                    .changed()
                                {
                                    app.send_cmd(&IpcRequest::SetSensorAutoStart {
                                        enabled: app.sensor_autostart_enabled,
                                    });
                                }
                                if win95_button(
                                    ui,
                                    "Iniciar Sensor CPU (Admin)",
                                    ButtonStyle::Default,
                                )
                                .clicked()
                                {
                                    launch_sensor_helper_elevated();
                                }

                                ui.separator();
                                ui.label(title_text("Sistema, Atalhos & API Local", 14.0));
                                if ui
                                    .checkbox(
                                        &mut app.startup_enabled,
                                        "Iniciar com o Windows (HKCU Run)",
                                    )
                                    .changed()
                                {
                                    app.send_cmd(&IpcRequest::SetStartup {
                                        enabled: app.startup_enabled,
                                    });
                                }
                                ui.label("Atalhos: Ctrl+Alt+L (Luzes) • Ctrl+Alt+N (Noturno)");
                                ui.checkbox(
                                    &mut app.local_api_enabled,
                                    "API Local & GSI (somente 127.0.0.1)",
                                );
                                ui.add(
                                    egui::DragValue::new(&mut app.local_api_port)
                                        .range(1024..=65535)
                                        .prefix("Porta: "),
                                );
                                if !app.local_api_token.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        if app.show_api_token {
                                            ui.add(
                                                egui::Label::new(format!(
                                                    "Token: {}",
                                                    app.local_api_token
                                                ))
                                                .wrap(),
                                            );
                                        } else {
                                            ui.label("Token: ••••••••••••••••");
                                        }
                                        if win95_button(
                                            ui,
                                            if app.show_api_token {
                                                "Ocultar"
                                            } else {
                                                "Mostrar"
                                            },
                                            ButtonStyle::Default,
                                        )
                                        .clicked()
                                        {
                                            app.show_api_token = !app.show_api_token;
                                        }
                                    });
                                }
                                if win95_button(ui, "Aplicar API Local", ButtonStyle::Default)
                                    .clicked()
                                {
                                    app.send_cmd(&IpcRequest::SetLocalApi {
                                        enabled: app.local_api_enabled,
                                        port: app.local_api_port,
                                    });
                                }

                                ui.separator();
                                ui.label(title_text("Integração & Backup", 14.0));
                                ui.horizontal(|ui| {
                                    if win95_button(ui, "Importar SignalRGB", ButtonStyle::Primary)
                                        .clicked()
                                    {
                                        app.send_cmd(&IpcRequest::ImportSignalRgb);
                                    }
                                    if win95_button(ui, "Backup Config", ButtonStyle::Default)
                                        .clicked()
                                    {
                                        let base = std::env::var_os("LOCALAPPDATA")
                                            .map(std::path::PathBuf::from)
                                            .unwrap_or_else(|| std::path::PathBuf::from("."));
                                        let path = base
                                            .join("RGBCtrlDeck")
                                            .join("config.backup.json")
                                            .to_string_lossy()
                                            .to_string();
                                        app.send_cmd(&IpcRequest::BackupConfig { path });
                                    }
                                });
                            });
                    });
                });
            });
        });
}

fn draw_app_theme_card(ui: &mut egui::Ui, mode: crate::theme::UiThemeMode, selected: bool) -> bool {
    let pal = current_palette(ui.ctx());
    let size = egui::vec2(142.0, 74.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let (bg, card, accent, text_bar) = match mode {
        crate::theme::UiThemeMode::RetroBeige => (
            egui::Color32::from_rgb(0xDF, 0xD3, 0xBC),
            egui::Color32::from_rgb(0xFB, 0xF6, 0xEB),
            egui::Color32::from_rgb(0xFF, 0xD4, 0x00),
            egui::Color32::from_rgb(0x2A, 0x21, 0x1B),
        ),
        crate::theme::UiThemeMode::SoftDark => (
            egui::Color32::from_rgb(0x3A, 0x3D, 0x42),
            egui::Color32::from_rgb(0x25, 0x28, 0x2C),
            egui::Color32::from_rgb(0xFF, 0xD4, 0x00),
            egui::Color32::from_rgb(0xE8, 0xEA, 0xED),
        ),
        crate::theme::UiThemeMode::OledPure => (
            egui::Color32::from_rgb(0x00, 0x00, 0x00),
            egui::Color32::from_rgb(0x0B, 0x0D, 0x12),
            egui::Color32::from_rgb(0x38, 0xBD, 0xF8),
            egui::Color32::from_rgb(0xFF, 0xFF, 0xFF),
        ),
    };
    let border_col = if selected || resp.has_focus() {
        pal.yellow
    } else if resp.hovered() {
        pal.title_accent
    } else {
        pal.border
    };
    p.rect_filled(
        rect.translate(egui::vec2(3.0, 3.0)),
        egui::CornerRadius::ZERO,
        pal.border,
    );
    p.rect_filled(rect, egui::CornerRadius::ZERO, pal.surface);
    let thumb = egui::Rect::from_min_max(
        rect.min + egui::vec2(5.0, 5.0),
        egui::pos2(rect.max.x - 5.0, rect.min.y + 48.0),
    );
    p.rect_filled(thumb, egui::CornerRadius::ZERO, bg);
    // Sidebar + painel principal miniaturizados
    let rail = egui::Rect::from_min_size(thumb.min + egui::vec2(4.0, 4.0), egui::vec2(22.0, 35.0));
    let main = egui::Rect::from_min_size(
        egui::pos2(rail.max.x + 4.0, thumb.min.y + 4.0),
        egui::vec2(thumb.width() - 34.0, 35.0),
    );
    p.rect_filled(rail, egui::CornerRadius::ZERO, card);
    p.rect_filled(main, egui::CornerRadius::ZERO, card);
    p.rect_filled(
        egui::Rect::from_min_size(
            main.min + egui::vec2(5.0, 6.0),
            egui::vec2(main.width() - 10.0, 5.0),
        ),
        egui::CornerRadius::ZERO,
        accent,
    );
    p.rect_filled(
        egui::Rect::from_min_size(
            main.min + egui::vec2(5.0, 16.0),
            egui::vec2(main.width() * 0.65, 4.0),
        ),
        egui::CornerRadius::ZERO,
        text_bar,
    );
    p.rect_stroke(
        thumb,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(1.5_f32, pal.border),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(rect.center().x, rect.max.y - 12.0),
        egui::Align2::CENTER_CENTER,
        mode.short_label_pt(),
        egui::FontId::proportional(11.5),
        pal.text,
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(if selected { 3.5_f32 } else { 2.0_f32 }, border_col),
        egui::StrokeKind::Inside,
    );
    resp.clicked()
}

fn launch_sensor_helper_elevated() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    let Some(dir) = exe_dir else {
        return;
    };
    let helper = dir.join("rgb-ctrldeck-sensor-helper.exe");
    if !helper.is_file() {
        return;
    }
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{HSTRING, PCWSTR};

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(helper.to_string_lossy().as_ref());
    let params = HSTRING::from("--serve");
    // SAFETY: dispara UAC explícito do Windows apenas após clique do usuário.
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            None,
            SW_HIDE,
        );
    }
}
