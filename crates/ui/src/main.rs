#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod ipc_client;
mod preview;
mod tabs_home;
mod tabs_lcd;
mod tabs_lighting;
mod tabs_system;
mod theme;

use std::time::{Duration, Instant};

use eframe::egui::{self, Margin, Stroke, ViewportCommand};
use rgb_ctrldeck_core::{
    CanvasLayout, ChannelConfig, ColorMode, ColorfulSyncMode, DeviceStatus, FiveRowsStrimerParams,
    IpcRequest, LcdSceneConfig, LoadMetric, Profile, Rgb,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::w;

const UI_WINDOW_TITLE: &str = "RGB CtrlDeck — Controlador Unificado";
const BRAND_LOGO_PNG: &[u8] = include_bytes!("../../../assets/brand/logo_64.png");

fn load_window_icon() -> Option<std::sync::Arc<egui::IconData>> {
    let img = image::load_from_memory(BRAND_LOGO_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(std::sync::Arc::new(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    }))
}

struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: handle pertence exclusivamente a este guard.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn focus_existing_ui_window() {
    // SAFETY: consulta padrão Win32 pelo título exato da janela do RGB CtrlDeck.
    unsafe {
        let title = w!("RGB CtrlDeck — Controlador Unificado");
        if let Ok(hwnd) = FindWindowW(None, title)
            && !hwnd.0.is_null()
        {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn acquire_single_instance_or_focus() -> Option<SingleInstanceGuard> {
    // SAFETY: mutex nomeado local por sessão do usuário para impedir instâncias duplicadas da UI.
    let handle =
        unsafe { CreateMutexW(None, false, w!("Local\\RGBCtrlDeck-UI-SingleInstance")) }.ok()?;
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_exists {
        unsafe {
            let _ = CloseHandle(handle);
        }
        focus_existing_ui_window();
        return None;
    }
    Some(SingleInstanceGuard(handle))
}

use crate::theme::{
    ButtonStyle, INK, MAGENTA, UiThemeMode, YELLOW, current_palette, title_text, win95_button,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Home,
    Lighting,
    Lcd,
    Layout,
    System,
}

impl AppTab {
    fn title_pt(self) -> &'static str {
        match self {
            Self::Home => "Início",
            Self::Lighting => "Iluminação",
            Self::Lcd => "Tela LCD",
            Self::Layout => "Layout 2D",
            Self::System => "Configurações",
        }
    }

    fn icon(self) -> icons::UiIcon {
        match self {
            Self::Home => icons::UiIcon::Home,
            Self::Lighting => icons::UiIcon::Lighting,
            Self::Lcd => icons::UiIcon::Lcd,
            Self::Layout => icons::UiIcon::Layout,
            Self::System => icons::UiIcon::Settings,
        }
    }
}

fn current_process_ram_mb() -> f32 {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: GetCurrentProcess() retorna pseudo-handle válido; `pmc` tem tamanho preenchido em `cb`.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) }.is_ok();
    if ok {
        pmc.WorkingSetSize as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

pub struct RgbCtrlDeckApp {
    pub bridge: ipc_client::UiIpcBridge,
    pub active_tab: AppTab,
    pub sidebar_collapsed: bool,
    pub selected_channel: Option<u8>,
    pub last_poll: Instant,
    pub connected: bool,
    pub status: Option<DeviceStatus>,
    pub layout: CanvasLayout,
    pub channels: Vec<Vec<Rgb>>,
    pub channels_config: Vec<ChannelConfig>,
    pub editing_channel: ChannelConfig,
    pub engine_ram_mb: f32,
    pub engine_priv_mb: f32,
    pub ui_ram_mb: f32,
    pub conn_error_banner: Option<String>,
    pub cmd_error_banner: Option<String>,
    pub info_banner: Option<String>,
    pub layout_dirty: bool,
    pub dragged_comp: Option<usize>,
    pub selected_comp_idx: Option<usize>,
    pub lcd_drag_idx: Option<usize>,
    pub ch_drag_idx: Option<usize>,
    // Iluminação
    pub theme_mode: UiThemeMode,
    pub effect_idx: usize,
    pub brightness: u8,
    pub fps_animated: u32,
    pub color_mode: ColorMode,
    pub color_a: Rgb,
    pub color_b: Rgb,
    pub color_c: Rgb,
    pub gradient_reversed: bool,
    pub load_metric: LoadMetric,
    pub speed: f32,
    pub strimer_params: FiveRowsStrimerParams,
    // Áudio & Ambiente de Tela
    pub audio_sensitivity: f32,
    pub ambient_monitor: u8,
    pub ambient_smoothing: f32,
    pub ambient_saturation: f32,
    // LCD
    pub lcd_brightness: u8,
    pub lcd_image_path: String,
    pub lcd_media_path: String,
    pub lcd_scene: LcdSceneConfig,
    pub lcd_preview_tex: Option<egui::TextureHandle>,
    pub canvas_bg_tex: Option<egui::TextureHandle>,
    pub brand_logo_tex: Option<egui::TextureHandle>,
    pub lcd_preview_hash: u64,
    pub last_lcd_preview_poll: Instant,
    // Perfis e modo noturno
    pub profiles: Vec<Profile>,
    pub new_profile_name: String,
    pub new_profile_auto_exe: String,
    pub night_enabled: bool,
    pub night_start: u8,
    pub night_end: u8,
    pub night_brightness: u8,
    // Colorful MB & RAM DDR5
    pub colorful_enabled: bool,
    pub colorful_led_count: u16,
    pub colorful_sync_mode: ColorfulSyncMode,
    pub colorful_solid_color: Rgb,
    pub ram_enabled: bool,
    pub ram_sync_mode: ColorfulSyncMode,
    // Sistema & API Local
    pub startup_enabled: bool,
    pub sensor_autostart_enabled: bool,
    pub local_api_enabled: bool,
    pub local_api_port: u16,
    pub local_api_token: String,
    pub show_api_token: bool,
}

impl RgbCtrlDeckApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let initial_theme = UiThemeMode::load_saved();
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx, initial_theme);
        let default_ch = ChannelConfig {
            index: 1,
            name: "Canal 1".to_string(),
            led_count: 88,
            reversed: false,
            brightness: 100,
            color_correction: [100, 100, 100],
        };
        let brand_logo_tex = image::load_from_memory(BRAND_LOGO_PNG).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx
                .load_texture("brand_logo", color_img, egui::TextureOptions::LINEAR)
        });
        let bridge = ipc_client::UiIpcBridge::spawn(cc.egui_ctx.clone());
        let mut app = Self {
            bridge,
            active_tab: AppTab::Home,
            sidebar_collapsed: false,
            selected_channel: None,
            last_poll: Instant::now() - Duration::from_secs(10),
            connected: false,
            status: None,
            layout: CanvasLayout::default_phase2(),
            channels: (0..8).map(|_| Vec::new()).collect(),
            channels_config: Vec::new(),
            editing_channel: default_ch,
            engine_ram_mb: 0.0,
            engine_priv_mb: 0.0,
            ui_ram_mb: current_process_ram_mb(),
            conn_error_banner: None,
            cmd_error_banner: None,
            info_banner: None,
            layout_dirty: false,
            dragged_comp: None,
            selected_comp_idx: None,
            lcd_drag_idx: None,
            ch_drag_idx: None,
            theme_mode: initial_theme,
            effect_idx: 0,
            brightness: 100,
            fps_animated: 30,
            color_mode: ColorMode::Rgb888,
            color_a: Rgb::new(0x00, 0xE5, 0xFF),
            color_b: Rgb::new(0xFF, 0xD4, 0x00),
            color_c: Rgb::new(0xFF, 0x3E, 0xA5),
            gradient_reversed: false,
            load_metric: LoadMetric::GpuTemp,
            speed: 1.0,
            strimer_params: FiveRowsStrimerParams::preset_branco(),
            audio_sensitivity: 1.4,
            ambient_monitor: 0,
            ambient_smoothing: 0.65,
            ambient_saturation: 1.35,
            lcd_brightness: 80,
            lcd_image_path: String::new(),
            lcd_media_path: String::new(),
            lcd_scene: LcdSceneConfig::default(),
            lcd_preview_tex: None,
            canvas_bg_tex: None,
            brand_logo_tex,
            lcd_preview_hash: 0,
            last_lcd_preview_poll: Instant::now() - Duration::from_secs(5),
            profiles: Vec::new(),
            new_profile_name: String::new(),
            new_profile_auto_exe: String::new(),
            night_enabled: false,
            night_start: 22,
            night_end: 7,
            night_brightness: 25,
            colorful_enabled: true,
            colorful_led_count: 40,
            colorful_sync_mode: ColorfulSyncMode::AverageSmooth,
            colorful_solid_color: Rgb::new(0x00, 0xE5, 0xFF),
            ram_enabled: true,
            ram_sync_mode: ColorfulSyncMode::AverageSmooth,
            startup_enabled: false,
            sensor_autostart_enabled: false,
            local_api_enabled: false,
            local_api_port: 16095,
            local_api_token: String::new(),
            show_api_token: false,
        };
        app.ui_ram_mb = current_process_ram_mb();
        app
    }

    pub fn load_channel_editor(&mut self, ch: u8) {
        if let Some(found) = self.channels_config.iter().find(|c| c.index == ch) {
            self.editing_channel = found.clone();
        } else {
            let leds = self.channels.get(usize::from(ch - 1)).map_or(0, Vec::len) as u16;
            self.editing_channel = ChannelConfig {
                index: ch,
                name: format!("Canal {ch}"),
                led_count: leds,
                reversed: false,
                brightness: 100,
                color_correction: [100, 100, 100],
            };
        }
    }

    pub fn poll_engine(&mut self) {
        self.last_poll = Instant::now();
        self.ui_ram_mb = current_process_ram_mb();
        self.bridge.send(IpcRequest::GetPreviewFrame);
    }

    pub fn refresh_profiles(&mut self) {
        self.bridge.send(IpcRequest::ListProfiles);
    }

    fn drain_bridge(&mut self, ctx: &egui::Context) {
        let (preview, bg_img, profiles, lcd_scene, lcd_img, conn_err, cmd_err, info) = {
            let Ok(mut g) = self.bridge.data.try_lock() else {
                return;
            };
            (
                g.preview.take(),
                g.canvas_bg_image.take(),
                g.profiles.take(),
                g.lcd_scene.take(),
                g.lcd_image.take(),
                g.conn_error.clone(),
                g.cmd_error.clone(),
                g.info_banner.take(),
            )
        };

        if let Some(img) = bg_img {
            match &mut self.canvas_bg_tex {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.canvas_bg_tex =
                        Some(ctx.load_texture("canvas_bg_live", img, egui::TextureOptions::LINEAR));
                }
            }
        }

        self.conn_error_banner = conn_err;
        if let Some(err) = cmd_err {
            self.cmd_error_banner = Some(err);
        }
        if let Some(msg) = info {
            self.info_banner = Some(msg);
        }
        if let Some(list) = profiles {
            self.profiles = list;
        }
        if let Some(scene) = lcd_scene {
            self.lcd_scene = scene;
        }
        if let Some((h, color_img)) = lcd_img
            && h != self.lcd_preview_hash
        {
            self.lcd_preview_hash = h;
            match &mut self.lcd_preview_tex {
                Some(tex) => tex.set(color_img, egui::TextureOptions::LINEAR),
                None => {
                    self.lcd_preview_tex = Some(ctx.load_texture(
                        "lcd_live_preview",
                        color_img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
        if let Some(snap) = preview {
            let first_sync = self.status.is_none();
            self.connected = true;
            self.channels = snap.channels;
            self.channels_config = snap.channels_config;
            if !self.layout_dirty {
                self.layout = snap.layout;
            }
            if first_sync {
                self.brightness = snap.status.brightness;
                self.fps_animated = snap.status.fps_animated.clamp(10, 120);
                self.lcd_brightness = snap.status.lcd_brightness;
                self.night_enabled = snap.status.night_mode_enabled;
                self.colorful_enabled = snap.status.colorful_enabled;
                self.colorful_led_count = snap.status.colorful_led_count.clamp(1, 200);
                self.colorful_sync_mode = snap.status.colorful_sync_mode;
                self.ram_enabled = snap.status.ram_enabled;
                self.ram_sync_mode = snap.status.ram_sync_mode;
                if let ColorfulSyncMode::Solid(c) = snap.status.colorful_sync_mode {
                    self.colorful_solid_color = c;
                }
                let ae = snap.status.active_effect.as_str();
                self.effect_idx = if ae.starts_with("FiveRowsStrimer") {
                    0
                } else if ae.starts_with("Rainbow") {
                    2
                } else if ae.starts_with("Solid") {
                    3
                } else if ae.starts_with("Breathing") {
                    4
                } else if ae.starts_with("Cycle") {
                    5
                } else if ae.starts_with("Wave") {
                    6
                } else if ae.starts_with("Gradient") {
                    7
                } else if ae.starts_with("ColorByLoad") {
                    8
                } else if ae.starts_with("AudioVisualizer") {
                    9
                } else if ae.starts_with("ScreenAmbient") {
                    10
                } else if ae.starts_with("Comet") {
                    11
                } else if ae.starts_with("Twinkle") {
                    12
                } else {
                    self.effect_idx
                };
                self.startup_enabled = snap.status.startup_enabled;
                self.sensor_autostart_enabled = snap.status.sensor_autostart_enabled;
                self.local_api_enabled = snap.status.local_api_enabled;
                self.local_api_port = if snap.status.local_api_port >= 1024 {
                    snap.status.local_api_port
                } else {
                    16095
                };
                if let Some(m) = snap.color_mode {
                    self.color_mode = m;
                }
                if let Some(p) = snap.active_strimer {
                    self.strimer_params = p;
                }
            }
            if !snap.status.local_api_token.is_empty() {
                self.local_api_token = snap.status.local_api_token.clone();
            }
            self.engine_ram_mb = snap.engine_ram_mb;
            self.engine_priv_mb = snap.engine_priv_mb;
            self.status = Some(snap.status);
        }
        if self.conn_error_banner.is_some() {
            self.connected = false;
        }
    }

    pub fn send_cmd(&mut self, req: &IpcRequest) {
        self.bridge.send(req.clone());
    }

    pub fn draw_banners(&mut self, ui: &mut egui::Ui) {
        if let Some(err) = self
            .cmd_error_banner
            .clone()
            .or_else(|| self.conn_error_banner.clone())
        {
            egui::Frame::NONE
                .fill(MAGENTA)
                .stroke(Stroke::new(3.0_f32, INK))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(err).strong().color(INK));
                        if win95_button(ui, "Reconectar", ButtonStyle::Default).clicked() {
                            self.cmd_error_banner = None;
                            self.poll_engine();
                            self.refresh_profiles();
                        }
                    });
                });
        } else if let Some(msg) = &self.info_banner {
            egui::Frame::NONE
                .fill(YELLOW)
                .stroke(Stroke::new(2.0_f32, INK))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(msg).strong().color(INK));
                });
        }
    }
}

impl eframe::App for RgbCtrlDeckApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        let focused = ctx.input(|i| i.focused);
        self.bridge
            .ui_focused
            .store(focused, std::sync::atomic::Ordering::Relaxed);
        self.bridge.want_lcd_preview.store(
            matches!(
                self.active_tab,
                AppTab::Home | AppTab::Lcd | AppTab::Lighting | AppTab::Layout
            ),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.drain_bridge(ctx);
        if self.last_poll.elapsed() >= Duration::from_secs(1) {
            self.ui_ram_mb = current_process_ram_mb();
            self.last_poll = Instant::now();
        }

        let pal = current_palette(ctx);
        let win_w = ctx.screen_rect().width();
        let collapsed = self.sidebar_collapsed || win_w < 980.0;
        let rail_w = if collapsed { 68.0 } else { 212.0 };

        // ── Sidebar Vertical de Navegação (ícones vetoriais, zero `?`, sem cortes) ──
        egui::SidePanel::left("rgb_ctrldeck_nav_rail")
            .exact_width(rail_w)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(pal.surface)
                    .inner_margin(Margin::symmetric(8, 10))
                    .stroke(Stroke::new(3.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                if collapsed {
                    ui.vertical_centered(|ui| {
                        if let Some(tex) = &self.brand_logo_tex {
                            ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(28.0, 28.0)));
                        }
                        ui.add_space(6.0);
                        if icons::nav_button(
                            ui,
                            icons::UiIcon::ChevronRight,
                            None,
                            false,
                            egui::vec2(44.0, 26.0),
                        )
                        .on_hover_text("Expandir barra lateral")
                        .clicked()
                        {
                            self.sidebar_collapsed = false;
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        if let Some(tex) = &self.brand_logo_tex {
                            ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(24.0, 24.0)));
                        }
                        ui.label(title_text("RGB CtrlDeck", 15.0).color(pal.title_accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::nav_button(
                                ui,
                                icons::UiIcon::ChevronLeft,
                                None,
                                false,
                                egui::vec2(26.0, 26.0),
                            )
                            .on_hover_text("Recolher barra lateral")
                            .clicked()
                            {
                                self.sidebar_collapsed = true;
                            }
                        });
                    });
                }
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                for tab in [
                    AppTab::Home,
                    AppTab::Lighting,
                    AppTab::Lcd,
                    AppTab::Layout,
                    AppTab::System,
                ] {
                    let active = self.active_tab == tab;
                    if collapsed {
                        ui.vertical_centered(|ui| {
                            if icons::nav_button(
                                ui,
                                tab.icon(),
                                None,
                                active,
                                egui::vec2(46.0, 34.0),
                            )
                            .on_hover_text(tab.title_pt())
                            .clicked()
                            {
                                self.active_tab = tab;
                            }
                        });
                    } else {
                        let w = ui.available_width();
                        if icons::nav_button(
                            ui,
                            tab.icon(),
                            Some(tab.title_pt()),
                            active,
                            egui::vec2(w, 34.0),
                        )
                        .clicked()
                        {
                            self.active_tab = tab;
                        }
                    }
                    ui.add_space(6.0);
                }

                // Rodapé fixo enxuto com bolinhas pintadas (zero glifos `?`)
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    if let Some(s) = &self.status {
                        if !collapsed {
                            ui.horizontal(|ui| {
                                icons::draw_status_dot(ui, s.ram_connected, "RAM");
                                ui.add_space(8.0);
                                icons::draw_status_dot(ui, s.lcd_connected, "LCD");
                            });
                            ui.horizontal(|ui| {
                                icons::draw_status_dot(ui, s.e8_connected, "E8");
                                ui.add_space(16.0);
                                icons::draw_status_dot(ui, s.colorful_connected, "MB");
                            });
                            let cpu_txt = s
                                .cpu_temp_c
                                .map(|t| format!("CPU {t:.0}°C  •  {:.0} MB", self.engine_ram_mb))
                                .unwrap_or_else(|| format!("Motor {:.0} MB", self.engine_ram_mb));
                            ui.label(egui::RichText::new(cpu_txt).size(11.0).color(pal.text));
                        } else {
                            ui.vertical_centered(|ui| {
                                icons::draw_status_dot(ui, self.connected, "");
                            });
                        }
                    }
                    ui.separator();
                });
            });

        // ── Cabeçalho contextual enxuto ──
        egui::TopBottomPanel::top("menubar")
            .frame(
                egui::Frame::NONE
                    .fill(pal.chrome)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(Stroke::new(2.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(title_text(self.active_tab.title_pt(), 18.0).color(pal.title_accent));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if win95_button(ui, "Fechar UI", ButtonStyle::Default).clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        let lights_off = self.status.as_ref().is_some_and(|s| s.lights_off);
                        if lights_off {
                            if win95_button(ui, "Reacender Luzes", ButtonStyle::Primary).clicked() {
                                self.send_cmd(&IpcRequest::SetLightsOn);
                            }
                        } else if win95_button(ui, "Apagar Luzes", ButtonStyle::Alert).clicked() {
                            self.send_cmd(&IpcRequest::SetLightsOff);
                        }
                        let b_resp = ui.add(
                            egui::Slider::new(&mut self.brightness, 0..=100)
                                .suffix("%")
                                .show_value(true),
                        );
                        if b_resp.changed() {
                            self.send_cmd(&IpcRequest::SetBrightness {
                                value: self.brightness,
                            });
                        }
                        ui.label("Brilho:");
                    });
                });
            });

        // ── Barra de status inferior enxuta ──
        egui::TopBottomPanel::bottom("statusbar")
            .frame(
                egui::Frame::NONE
                    .fill(pal.chrome)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(3.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let conn_bg = if self.connected { YELLOW } else { MAGENTA };
                    let conn_txt = if let Some(s) = &self.status {
                        format!(
                            "Conectado • LEDs {} Hz • LCD {} Hz",
                            if s.effective_rgb_hz > 0 {
                                s.effective_rgb_hz
                            } else {
                                s.fps_animated as u16
                            },
                            s.effective_lcd_hz
                        )
                    } else {
                        "Desconectado".to_string()
                    };
                    egui::Frame::NONE
                        .fill(conn_bg)
                        .stroke(Stroke::new(2.0_f32, pal.border))
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(conn_txt).strong().color(INK));
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!(
                            "Motor {:.1} MB  •  UI {:.1} MB",
                            self.engine_ram_mb, self.ui_ram_mb
                        ));
                    });
                });
            });

        match self.active_tab {
            AppTab::Home => tabs_home::draw_home_tab(self, ctx),
            AppTab::Lighting => tabs_lighting::draw_lighting_tab(self, ctx),
            AppTab::Lcd => tabs_lcd::draw_lcd_tab(self, ctx),
            AppTab::Layout => tabs_system::draw_layout_tab(self, ctx),
            AppTab::System => tabs_system::draw_system_tab(self, ctx),
        }
    }
}

fn main() -> eframe::Result<()> {
    let Some(_single_instance) = acquire_single_instance_or_focus() else {
        return Ok(());
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240.0, 760.0])
        .with_min_inner_size([920.0, 600.0])
        .with_title(UI_WINDOW_TITLE);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "RGB CtrlDeck",
        options,
        Box::new(|cc| Ok(Box::new(RgbCtrlDeckApp::new(cc)))),
    )
}
