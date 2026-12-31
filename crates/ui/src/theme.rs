//! Tema neo-brutalista + Windows 95/98 (Clássico 95 e Escuro Suave padrão)
//! com fontes OFL embutidas (`Pixelify Sans` e `IBM Plex Sans`).
//!
//! O módulo de testes unitários de `UiThemeMode` fica no meio do arquivo
//! (logo após o `impl`), por isso a lint `items_after_test_module` é
//! suprimida aqui em vez de reordenar todo o resto do módulo.
#![allow(clippy::items_after_test_module)]

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Sense, Stroke,
    Vec2,
};

#[allow(dead_code)]
pub const CHROME: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
pub const INK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
pub const YELLOW: Color32 = Color32::from_rgb(0xFF, 0xD4, 0x00);
pub const MAGENTA: Color32 = Color32::from_rgb(0xFF, 0x3E, 0xA5);

pub const FONT_PIXELIFY: &str = "Pixelify";

const PIXELIFY_TTF: &[u8] = include_bytes!("../assets/fonts/PixelifySans-Variable.ttf");
const FAITHFUL_SEMIBOLD_OTF: &[u8] = include_bytes!("../assets/fonts/Faithful32xSemibold.otf");
const IBM_PLEX_TTF: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiThemeMode {
    #[default]
    RetroBeige,
    SoftDark,
    OledPure,
}

impl UiThemeMode {
    pub fn short_label_pt(self) -> &'static str {
        match self {
            Self::RetroBeige => "Retro Bege (Padrão)",
            Self::SoftDark => "Escuro Padrão",
            Self::OledPure => "OLED Puro",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "dark" | "soft_dark" => Self::SoftDark,
            "oled" | "oled_pure" => Self::OledPure,
            _ => Self::RetroBeige,
        }
    }

    pub fn to_key(self) -> &'static str {
        match self {
            Self::RetroBeige => "beige",
            Self::SoftDark => "dark",
            Self::OledPure => "oled",
        }
    }

    /// Diretório base de configuração do usuário.
    ///
    /// Ordem: `LOCALAPPDATA` (Windows) -> `APPDATA` -> `XDG_CONFIG_HOME` -> `HOME/.config`.
    /// Valores relativos ou vazios são rejeitados: nunca usamos o CWD como base.
    fn config_base_from(
        lookup: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Option<std::path::PathBuf> {
        for key in ["LOCALAPPDATA", "APPDATA", "XDG_CONFIG_HOME"] {
            if let Some(value) = lookup(key) {
                let path = std::path::PathBuf::from(value);
                if path.is_absolute() {
                    return Some(path);
                }
            }
        }
        if let Some(value) = lookup("HOME") {
            let path = std::path::PathBuf::from(value);
            if path.is_absolute() {
                return Some(path.join(".config"));
            }
        }
        None
    }

    /// Caminho absoluto do arquivo de preferências, ou `None` se não houver
    /// diretório de configuração do usuário disponível (sem criar nada no CWD).
    pub fn prefs_path() -> Option<std::path::PathBuf> {
        Self::prefs_path_with(|key| std::env::var_os(key))
    }

    /// Variante pura/injetável de [`UiThemeMode::prefs_path`], usada nos testes.
    pub fn prefs_path_with(
        lookup: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Option<std::path::PathBuf> {
        let base = Self::config_base_from(lookup)?;
        Some(base.join("RGBCtrlDeck").join("ui_prefs.json"))
    }

    pub fn load_saved() -> Self {
        Self::load_saved_from(Self::prefs_path())
    }

    /// [`UiThemeMode::load_saved`] com caminho injetável: `None` é no-op e
    /// devolve o padrão (`RetroBeige`) sem tocar o disco.
    fn load_saved_from(path: Option<std::path::PathBuf>) -> Self {
        let Some(path) = path else {
            return Self::RetroBeige;
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::RetroBeige;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return Self::RetroBeige;
        };
        v.get("theme")
            .and_then(|x| x.as_str())
            .map(Self::from_key)
            .unwrap_or(Self::RetroBeige)
    }

    pub fn save(self) {
        Self::save_to(self, Self::prefs_path())
    }

    /// [`UiThemeMode::save`] com caminho injetável: `None` é no-op, ou seja,
    /// nunca cria arquivo no diretório de trabalho atual.
    fn save_to(self, path: Option<std::path::PathBuf>) {
        let Some(path) = path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = serde_json::json!({ "theme": self.to_key() }).to_string();
        let _ = std::fs::write(path, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Normaliza separadores para `/` a fim de comparar sufixos de caminho.
    fn sufixo(path: &std::path::Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn prefs_path_absoluto_com_env_presente() {
        let base = if cfg!(windows) {
            "C:/Users/dev/AppData/Local"
        } else {
            "/tmp/rgb-ctrldeck-local"
        };
        let path = UiThemeMode::prefs_path_with(|key| match key {
            "LOCALAPPDATA" => Some(std::ffi::OsString::from(base)),
            _ => None,
        })
        .expect("deve existir base de config");
        assert!(path.is_absolute(), "caminho deve ser absoluto");
        assert!(
            path.starts_with(base),
            "prefixo inesperado: {}",
            path.display()
        );
        assert!(sufixo(&path).ends_with("RGBCtrlDeck/ui_prefs.json"));
    }

    #[test]
    fn prefs_path_fallback_home_sem_localappdata() {
        let home = if cfg!(windows) {
            "C:/Users/dev"
        } else {
            "/home/dev"
        };
        let path = UiThemeMode::prefs_path_with(|key| match key {
            "HOME" => Some(std::ffi::OsString::from(home)),
            _ => None,
        })
        .expect("deve cair em HOME/.config");
        assert!(path.is_absolute(), "caminho deve ser absoluto");
        assert!(
            path.starts_with(home),
            "prefixo inesperado: {}",
            path.display()
        );
        assert!(sufixo(&path).ends_with("/.config/RGBCtrlDeck/ui_prefs.json"));
    }

    #[test]
    fn load_e_save_sao_noop_sem_base_de_config() {
        assert_eq!(
            UiThemeMode::load_saved_from(None),
            UiThemeMode::RetroBeige,
            "sem base de config o padrão deve ser RetroBeige"
        );
        UiThemeMode::SoftDark.save_to(None);
        assert_eq!(
            UiThemeMode::load_saved_from(None),
            UiThemeMode::RetroBeige,
            "save(None) não pode criar arquivo no CWD"
        );
    }

    #[test]
    fn round_trip_em_diretorio_de_config_absoluto() {
        let dir = std::env::temp_dir();
        assert!(dir.is_absolute(), "diretório temporário deve ser absoluto");
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("rgb-ctrldeck-ui-prefs-{nanos}.json"));
        UiThemeMode::OledPure.save_to(Some(path.clone()));
        assert_eq!(
            UiThemeMode::load_saved_from(Some(path.clone())),
            UiThemeMode::OledPure
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn prefs_path_none_sem_base_e_rejeita_relativo() {
        let sem_base = UiThemeMode::prefs_path_with(|_| None);
        assert!(sem_base.is_none(), "sem env não deve criar caminho no CWD");

        let relativo = UiThemeMode::prefs_path_with(|key| match key {
            "LOCALAPPDATA" => Some(std::ffi::OsString::from(".")),
            _ => None,
        });
        assert!(relativo.is_none(), "caminho relativo deve ser rejeitado");
    }

    #[test]
    fn caminho_real_do_env_e_ou_none_ou_absoluto() {
        if let Some(path) = UiThemeMode::prefs_path() {
            assert!(path.is_absolute());
            assert!(path.ends_with("RGBCtrlDeck/ui_prefs.json"));
        }
    }
}

#[derive(Clone, Copy)]
pub struct UiPalette {
    pub chrome: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub border: Color32,
    pub navy: Color32,
    pub bevel_light: Color32,
    pub yellow: Color32,
    pub magenta: Color32,
    pub title_accent: Color32,
    pub focus_ring: Color32,
}

pub fn palette_for(mode: UiThemeMode) -> UiPalette {
    match mode {
        UiThemeMode::SoftDark => UiPalette {
            chrome: Color32::from_rgb(0x3A, 0x3D, 0x42),
            surface: Color32::from_rgb(0x25, 0x28, 0x2C),
            text: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            border: Color32::from_rgb(0x00, 0x00, 0x00),
            navy: Color32::from_rgb(0x1A, 0x2B, 0x6D),
            bevel_light: Color32::from_rgb(0x64, 0x69, 0x70),
            yellow: YELLOW,
            magenta: MAGENTA,
            title_accent: YELLOW,
            focus_ring: YELLOW,
        },
        UiThemeMode::RetroBeige => UiPalette {
            chrome: Color32::from_rgb(0xDD, 0xD3, 0xBA),
            surface: Color32::from_rgb(0xF5, 0xEF, 0xE0),
            text: Color32::from_rgb(0x1A, 0x16, 0x12),
            border: INK,
            navy: Color32::from_rgb(0x23, 0x39, 0x5B),
            bevel_light: Color32::from_rgb(0xFA, 0xF6, 0xEB),
            yellow: YELLOW,
            magenta: Color32::from_rgb(0xDF, 0x4F, 0x7A),
            title_accent: Color32::from_rgb(0x23, 0x39, 0x5B),
            focus_ring: Color32::from_rgb(0x23, 0x39, 0x5B),
        },
        UiThemeMode::OledPure => UiPalette {
            chrome: Color32::from_rgb(0x00, 0x00, 0x00),
            surface: Color32::from_rgb(0x0C, 0x0D, 0x12),
            text: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            border: Color32::from_rgb(0x2D, 0x33, 0x40),
            navy: Color32::from_rgb(0x13, 0x22, 0x57),
            bevel_light: Color32::from_rgb(0x3A, 0x41, 0x52),
            yellow: YELLOW,
            magenta: MAGENTA,
            title_accent: YELLOW,
            focus_ring: YELLOW,
        },
    }
}

pub fn current_palette(ctx: &egui::Context) -> UiPalette {
    let mode = ctx
        .data(|d| d.get_temp::<UiThemeMode>(egui::Id::new("rgb_ctrldeck_theme_mode")))
        .unwrap_or_default();
    palette_for(mode)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "pixelify".to_owned(),
        FontData::from_static(PIXELIFY_TTF).into(),
    );
    fonts.font_data.insert(
        "faithful32x".to_owned(),
        FontData::from_static(FAITHFUL_SEMIBOLD_OTF).into(),
    );
    fonts.font_data.insert(
        "ibm_plex".to_owned(),
        FontData::from_static(IBM_PLEX_TTF).into(),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "ibm_plex".to_owned());
    fonts.families.insert(
        FontFamily::Name(FONT_PIXELIFY.into()),
        vec!["faithful32x".to_owned(), "pixelify".to_owned()],
    );
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, mode: UiThemeMode) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("rgb_ctrldeck_theme_mode"), mode));
    let pal = palette_for(mode);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.interact_size = Vec2::new(40.0, 28.0);
    style.spacing.window_margin = egui::Margin::same(8);

    let mut vis = match mode {
        UiThemeMode::SoftDark | UiThemeMode::OledPure => egui::Visuals::dark(),
        UiThemeMode::RetroBeige => egui::Visuals::light(),
    };
    vis.window_fill = pal.chrome;
    vis.panel_fill = pal.chrome;
    vis.extreme_bg_color = pal.surface;
    vis.faint_bg_color = pal.chrome;
    vis.window_corner_radius = CornerRadius::ZERO;
    vis.menu_corner_radius = CornerRadius::ZERO;
    vis.override_text_color = None;
    vis.selection.bg_fill = pal.navy;
    vis.selection.stroke = Stroke::new(2.0_f32, Color32::WHITE);
    vis.widgets.noninteractive.bg_fill = pal.surface;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(2.0_f32, pal.border);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    vis.widgets.noninteractive.corner_radius = CornerRadius::ZERO;
    vis.widgets.inactive.bg_fill = pal.chrome;
    vis.widgets.inactive.bg_stroke = Stroke::new(2.0_f32, pal.border);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    vis.widgets.inactive.corner_radius = CornerRadius::ZERO;
    vis.widgets.hovered.bg_fill = pal.yellow;
    vis.widgets.hovered.bg_stroke = Stroke::new(2.0_f32, pal.border);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, INK);
    vis.widgets.hovered.corner_radius = CornerRadius::ZERO;
    match mode {
        UiThemeMode::SoftDark | UiThemeMode::OledPure => {
            vis.widgets.active.bg_fill = pal.navy;
            vis.widgets.active.fg_stroke = Stroke::new(1.5_f32, pal.text);
        }
        UiThemeMode::RetroBeige => {
            vis.widgets.active.bg_fill = pal.yellow;
            vis.widgets.active.fg_stroke = Stroke::new(1.5_f32, INK);
        }
    }
    vis.widgets.active.bg_stroke = Stroke::new(3.0_f32, pal.border);
    vis.widgets.active.corner_radius = CornerRadius::ZERO;
    style.visuals = vis;

    ctx.set_style(style);
}

pub fn title_text(text: &str, size: f32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name(FONT_PIXELIFY.into()))
        .size(size)
        .strong()
}

#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Default,
    Primary,
    Alert,
}

/// Botão com bisel Win95 (afunda ao clicar), destaque de hover, cursor mão e contraste WCAG >= 6:1.
pub fn win95_button(ui: &mut egui::Ui, label: &str, style: ButtonStyle) -> egui::Response {
    let pal = current_palette(ui.ctx());
    let (base_bg, base_fg) = match style {
        ButtonStyle::Default => (pal.chrome, pal.text),
        ButtonStyle::Primary => (pal.yellow, INK),
        ButtonStyle::Alert => (pal.magenta, INK),
    };
    let font_id = egui::FontId::proportional(13.0);
    let probe_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), base_fg);
    let desired = Vec2::new((probe_galley.size().x + 20.0).max(28.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();

    let pressed = resp.is_pointer_button_down_on();
    let (bg, fg) = if resp.hovered() && matches!(style, ButtonStyle::Default) {
        (pal.bevel_light, pal.text)
    } else {
        (base_bg, base_fg)
    };
    let galley = painter.layout_no_wrap(label.to_owned(), font_id, fg);
    painter.rect_filled(rect, CornerRadius::ZERO, bg);

    let top_left = if pressed {
        pal.border
    } else if resp.hovered() {
        pal.yellow
    } else {
        pal.bevel_light
    };
    let bottom_right = if pressed { pal.bevel_light } else { pal.border };
    let t = 3.0_f32;
    painter.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(t, top_left),
    );
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(t, top_left),
    );
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(t, bottom_right),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(t, bottom_right),
    );

    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(1.5),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, pal.focus_ring),
            egui::StrokeKind::Outside,
        );
    }

    let offset = if pressed {
        Vec2::new(1.0, 1.0)
    } else {
        Vec2::ZERO
    };
    painter.galley(rect.center() - galley.size() * 0.5 + offset, galley, fg);
    resp
}

/// Painel neo-brutalista: borda preta 3 px, cantos retos e sombra dura 4 px sem blur.
pub fn brutal_panel(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    let pal = current_palette(ui.ctx());
    let outer = egui::Frame::NONE
        .fill(pal.surface)
        .stroke(Stroke::new(3.0_f32, pal.border))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(egui::Margin::same(0))
        .show(ui, |ui| {
            // Barra de título interna
            let (hdr_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(hdr_rect, CornerRadius::ZERO, pal.chrome);
            p.line_segment(
                [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
                Stroke::new(3.0_f32, pal.border),
            );
            p.text(
                hdr_rect.left_center() + Vec2::new(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::new(15.0, FontFamily::Name(FONT_PIXELIFY.into())),
                pal.text,
            );
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(8))
                .show(ui, add_contents);
        });

    // Sombra dura 4 px deslocada sem blur (desenhada nas bordas direita e inferior)
    let r = outer.response.rect;
    let p = ui.painter();
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(r.max.x, r.min.y + 4.0),
            egui::pos2(r.max.x + 4.0, r.max.y + 4.0),
        ),
        CornerRadius::ZERO,
        pal.border,
    );
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(r.min.x + 4.0, r.max.y),
            egui::pos2(r.max.x + 4.0, r.max.y + 4.0),
        ),
        CornerRadius::ZERO,
        pal.border,
    );
}

/// Centraliza o conteúdo principal dentro de uma largura máxima equilibrada
/// (excelente em monitores 2560×1440 sem quebrar janelas menores).
pub fn centered_content(
    ui: &mut egui::Ui,
    max_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let avail = ui.available_width();
    let target_w = avail.min(max_width);
    let pad = ((avail - target_w) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        if pad > 0.0 {
            ui.add_space(pad);
        }
        ui.allocate_ui_with_layout(
            egui::vec2(target_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(target_w);
                add_contents(ui);
            },
        );
    });
}
