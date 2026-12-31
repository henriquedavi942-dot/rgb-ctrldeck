use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::Rgb;

pub const CANVAS_WIDTH: f32 = 320.0;
pub const CANVAS_HEIGHT: f32 = 200.0;

/// Canal máximo da controladora: a regra válida é `1..=MAX_CHANNEL`.
pub const MAX_CHANNEL: u8 = 8;

/// Tamanho do buffer de LEDs por canal da controladora.
///
/// Fonte única de verdade do limite indexado por `sample_layout`: qualquer índice de
/// `led_mapping` `>= MAX_LEDS_PER_CHANNEL` é rejeitado por `CanvasLayout::validate()`
/// antes da amostragem, evitando panic por índice fora do range.
pub const MAX_LEDS_PER_CHANNEL: usize = 512;

/// Componente físico posicionado no canvas 2D (`320×200`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutComponent {
    pub name: String,
    /// Canal da controladora (1..=8).
    pub channel: u8,
    pub width: f32,
    pub height: f32,
    pub led_coordinates: Vec<[f32; 2]>,
    pub led_mapping: Vec<usize>,
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_deg: f32,
    pub flipped_h: bool,
    pub flipped_v: bool,
    pub brightness: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasLayout {
    pub name: String,
    pub brightness: u8,
    pub components: Vec<LayoutComponent>,
}

impl Default for CanvasLayout {
    fn default() -> Self {
        Self::default_phase2()
    }
}

impl CanvasLayout {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGBCtrlDeck").join("layout.json")
    }

    /// Carrega o layout do disco com validação estrutural.
    ///
    /// Um `layout.json` corrompido ou inconsistente **não** é descartado em silêncio:
    /// o motivo é informado em PT-BR e o layout padrão é usado como fallback, garantindo
    /// que `sample_layout` nunca receba mapeamentos fora do range.
    pub fn load_or_default(path: &Path) -> Self {
        match Self::load_validated(path) {
            Ok(layout) => layout,
            Err(reason) => {
                eprintln!("[layout] {reason} — aplicando o layout padrão.");
                Self::default_phase2()
            }
        }
    }

    /// Variante estrita: lê e valida o layout, devolvendo o motivo do erro em PT-BR.
    pub fn load_validated(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Falha ao ler layout em {}: {e}", path.display()))?;
        let layout: CanvasLayout = serde_json::from_str(&raw)
            .map_err(|e| format!("JSON de layout inválido em {}: {e}", path.display()))?;
        layout.validate()?;
        Ok(layout)
    }

    /// Valida a consistência estrutural do layout antes de qualquer amostragem.
    ///
    /// Regras verificadas:
    /// - `channel` em `1..=8`;
    /// - `led_mapping.len() == led_coordinates.len()`;
    /// - todo índice de `led_mapping` dentro do buffer do canal (`MAX_LEDS_PER_CHANNEL`);
    /// - `width`, `height`, `scale_x` e `scale_y` finitos e estritamente positivos.
    pub fn validate(&self) -> Result<(), String> {
        // Layout sem componentes é aceito: simplesmente não há nada para amostrar.
        for (i, comp) in self.components.iter().enumerate() {
            comp.validate(i)?;
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao criar pasta do layout: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Falha ao serializar layout: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Falha ao salvar layout: {e}"))
    }

    /// Geometria padrão equivalente ao layout descoberto na Fase 2 (sem UUIDs/seriais).
    pub fn default_phase2() -> Self {
        let strip_coords: Vec<[f32; 2]> = (0..22).map(|i| [i as f32, 0.0]).collect();
        let strip_map: Vec<usize> = (0..22).collect();
        let pump_coords = vec![
            [1.0, 0.0],
            [2.0, 0.0],
            [3.0, 0.0],
            [0.0, 1.0],
            [4.0, 1.0],
            [0.0, 2.0],
            [4.0, 2.0],
            [0.0, 3.0],
            [4.0, 3.0],
            [1.0, 4.0],
            [2.0, 4.0],
            [3.0, 4.0],
        ];
        let pump_map = vec![6, 7, 8, 5, 9, 4, 10, 3, 11, 2, 1, 0];
        let fan_coords = vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [3.0, 0.0],
            [4.0, 0.0],
            [5.0, 0.0],
            [0.0, 1.0],
            [5.0, 1.0],
            [0.0, 2.0],
            [5.0, 2.0],
            [0.0, 3.0],
            [5.0, 3.0],
            [0.0, 4.0],
            [5.0, 4.0],
            [0.0, 5.0],
            [5.0, 5.0],
            [0.0, 6.0],
            [5.0, 6.0],
            [0.0, 7.0],
            [1.0, 7.0],
            [2.0, 7.0],
            [3.0, 7.0],
            [4.0, 7.0],
            [5.0, 7.0],
        ];
        let fan_map = vec![
            0, 1, 2, 3, 4, 5, 23, 6, 22, 7, 21, 8, 20, 9, 19, 10, 18, 11, 17, 16, 15, 14, 13, 12,
        ];

        Self {
            name: "lk (padrão)".to_string(),
            brightness: 100,
            components: vec![
                LayoutComponent {
                    name: "Fita 1 (22 LEDs)".to_string(),
                    channel: 1,
                    width: 22.0,
                    height: 1.0,
                    led_coordinates: strip_coords.clone(),
                    led_mapping: strip_map.clone(),
                    x: 1.0,
                    y: 161.0,
                    scale_x: 4.045_454_5,
                    scale_y: 6.0,
                    rotation_deg: 180.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Fita 2 (22 LEDs)".to_string(),
                    channel: 1,
                    width: 22.0,
                    height: 1.0,
                    led_coordinates: strip_coords.clone(),
                    led_mapping: strip_map.clone(),
                    x: 76.0,
                    y: 171.0,
                    scale_x: 4.045_454_5,
                    scale_y: 6.0,
                    rotation_deg: 180.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Fita 3 (22 LEDs)".to_string(),
                    channel: 1,
                    width: 22.0,
                    height: 1.0,
                    led_coordinates: strip_coords.clone(),
                    led_mapping: strip_map.clone(),
                    x: 151.0,
                    y: 182.0,
                    scale_x: 4.045_454_5,
                    scale_y: 6.0,
                    rotation_deg: 180.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Fita 4 (22 LEDs)".to_string(),
                    channel: 1,
                    width: 22.0,
                    height: 1.0,
                    led_coordinates: strip_coords,
                    led_mapping: strip_map,
                    x: 228.0,
                    y: 193.0,
                    scale_x: 4.045_454_5,
                    scale_y: 6.0,
                    rotation_deg: 180.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "DeepCool LS Pump (12 LEDs)".to_string(),
                    channel: 2,
                    width: 5.0,
                    height: 5.0,
                    led_coordinates: pump_coords,
                    led_mapping: pump_map,
                    x: 91.0,
                    y: 5.0,
                    scale_x: 4.8,
                    scale_y: 5.2,
                    rotation_deg: 90.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Montech AX140 #1 (24 LEDs)".to_string(),
                    channel: 3,
                    width: 6.0,
                    height: 8.0,
                    led_coordinates: fan_coords.clone(),
                    led_mapping: fan_map.clone(),
                    x: 13.0,
                    y: -5.0,
                    scale_x: 3.333_333_3,
                    scale_y: 5.375,
                    rotation_deg: 90.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Montech AX140 #2 (24 LEDs)".to_string(),
                    channel: 5,
                    width: 6.0,
                    height: 8.0,
                    led_coordinates: fan_coords.clone(),
                    led_mapping: fan_map.clone(),
                    x: 282.0,
                    y: 7.0,
                    scale_x: 3.166_666_7,
                    scale_y: 5.5,
                    rotation_deg: 90.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
                LayoutComponent {
                    name: "Montech AX140 #3 (24 LEDs)".to_string(),
                    channel: 6,
                    width: 6.0,
                    height: 8.0,
                    led_coordinates: fan_coords,
                    led_mapping: fan_map,
                    x: 281.0,
                    y: -12.0,
                    scale_x: 3.333_333_3,
                    scale_y: 5.375,
                    rotation_deg: 90.0,
                    flipped_h: false,
                    flipped_v: false,
                    brightness: 100,
                },
            ],
        }
    }
}

impl LayoutComponent {
    /// Valida um componente individual; `index` é usado apenas para mensagens de erro.
    pub fn validate(&self, index: usize) -> Result<(), String> {
        let label = format!("componente #{} (\"{}\")", index + 1, self.name);

        if !(1..=MAX_CHANNEL).contains(&self.channel) {
            return Err(format!(
                "{label}: canal inválido {} (esperado 1..={MAX_CHANNEL}).",
                self.channel
            ));
        }

        if !self.width.is_finite() || self.width <= 0.0 {
            return Err(format!(
                "{label}: width inválido ({}) — precisa ser finito e > 0.",
                self.width
            ));
        }
        if !self.height.is_finite() || self.height <= 0.0 {
            return Err(format!(
                "{label}: height inválido ({}) — precisa ser finito e > 0.",
                self.height
            ));
        }
        if !self.scale_x.is_finite() || self.scale_x <= 0.0 {
            return Err(format!(
                "{label}: scale_x inválido ({}) — precisa ser finito e > 0.",
                self.scale_x
            ));
        }
        if !self.scale_y.is_finite() || self.scale_y <= 0.0 {
            return Err(format!(
                "{label}: scale_y inválido ({}) — precisa ser finito e > 0.",
                self.scale_y
            ));
        }

        if !self.rotation_deg.is_finite() {
            return Err(format!(
                "{label}: rotation_deg inválido ({}) — precisa ser finito (evita NaN na rotação).",
                self.rotation_deg
            ));
        }
        if !self.x.is_finite() {
            return Err(format!(
                "{label}: posição x inválida ({}) — precisa ser finita.",
                self.x
            ));
        }
        if !self.y.is_finite() {
            return Err(format!(
                "{label}: posição y inválida ({}) — precisa ser finita.",
                self.y
            ));
        }

        if self.led_mapping.len() != self.led_coordinates.len() {
            return Err(format!(
                "{label}: mapeamento inconsistente — {} índices para {} coordenadas.",
                self.led_mapping.len(),
                self.led_coordinates.len()
            ));
        }

        for (k, coord) in self.led_coordinates.iter().enumerate() {
            if !coord[0].is_finite() || !coord[1].is_finite() {
                return Err(format!(
                    "{label}: coordenada do LED #{k} não finita ({}, {}) — precisa ser finita.",
                    coord[0], coord[1]
                ));
            }
        }

        for (k, idx) in self.led_mapping.iter().enumerate() {
            if *idx >= MAX_LEDS_PER_CHANNEL {
                return Err(format!(
                    "{label}: índice de mapeamento {idx} (posição {k}) fora do buffer do canal {} (máx. {}).",
                    self.channel,
                    MAX_LEDS_PER_CHANNEL - 1
                ));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_component() -> LayoutComponent {
        LayoutComponent {
            name: "Fita teste".to_string(),
            channel: 1,
            width: 22.0,
            height: 1.0,
            led_coordinates: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]],
            led_mapping: vec![0, 1, 2],
            x: 1.0,
            y: 10.0,
            scale_x: 2.0,
            scale_y: 3.0,
            rotation_deg: 0.0,
            flipped_h: false,
            flipped_v: false,
            brightness: 100,
        }
    }

    fn layout_with(comp: LayoutComponent) -> CanvasLayout {
        CanvasLayout {
            name: "teste".to_string(),
            brightness: 100,
            components: vec![comp],
        }
    }

    #[test]
    fn layout_padrao_passa_na_validacao() {
        assert!(CanvasLayout::default_phase2().validate().is_ok());
    }

    #[test]
    fn layout_valido_legitimo_passa_na_validacao() {
        assert!(layout_with(valid_component()).validate().is_ok());
    }

    #[test]
    fn canal_zero_e_rejeitado() {
        let mut c = valid_component();
        c.channel = 0;
        let err = layout_with(c).validate().expect_err("canal 0 deve falhar");
        assert!(err.contains("canal"), "mensagem inesperada: {err}");
    }

    #[test]
    fn canal_acima_de_oito_e_rejeitado() {
        let mut c = valid_component();
        c.channel = 9;
        let err = layout_with(c.clone())
            .validate()
            .expect_err("canal 9 deve falhar");
        assert!(err.contains("canal"), "mensagem inesperada: {err}");

        let mut c2 = valid_component();
        c2.channel = 200;
        let err2 = layout_with(c2)
            .validate()
            .expect_err("canal 200 deve falhar");
        assert!(err2.contains("canal"), "mensagem inesperada: {err2}");

        let mut c8 = valid_component();
        c8.channel = MAX_CHANNEL;
        assert!(layout_with(c8).validate().is_ok());
    }

    #[test]
    fn tamanhos_divergentes_sao_rejeitados() {
        let mut c = valid_component();
        c.led_mapping.push(3);
        let err = layout_with(c)
            .validate()
            .expect_err("lengths devem divergir");
        assert!(err.contains("mapeamento"), "mensagem inesperada: {err}");
    }

    #[test]
    fn indice_de_mapeamento_fora_do_buffer_e_rejeitado() {
        let mut c = valid_component();
        c.led_mapping[2] = MAX_LEDS_PER_CHANNEL;
        let err = layout_with(c)
            .validate()
            .expect_err("índice excedente deve falhar");
        assert!(err.contains("buffer"), "mensagem inesperada: {err}");

        let mut ok = valid_component();
        ok.led_mapping[2] = MAX_LEDS_PER_CHANNEL - 1;
        assert!(layout_with(ok).validate().is_ok());
    }

    #[test]
    fn escala_nan_e_inf_sao_rejeitadas() {
        let mut c = valid_component();
        c.scale_x = f32::NAN;
        assert!(layout_with(c.clone()).validate().is_err());

        c.scale_x = 2.0;
        c.scale_y = f32::INFINITY;
        assert!(layout_with(c.clone()).validate().is_err());

        c.scale_y = 3.0;
        c.scale_y = f32::NEG_INFINITY;
        assert!(layout_with(c).validate().is_err());
    }

    #[test]
    fn width_e_height_invalidos_sao_rejeitados() {
        let mut c = valid_component();
        c.width = 0.0;
        assert!(layout_with(c.clone()).validate().is_err());

        c.width = 22.0;
        c.height = f32::NAN;
        assert!(layout_with(c).validate().is_err());
    }

    #[test]
    fn rotacao_nan_e_infinita_sao_rejeitadas() {
        let mut c = valid_component();
        c.rotation_deg = f32::NAN;
        let err = layout_with(c.clone())
            .validate()
            .expect_err("rotation_deg NaN deve falhar");
        assert!(err.contains("rotation_deg"), "mensagem inesperada: {err}");

        c.rotation_deg = f32::INFINITY;
        let err = layout_with(c.clone())
            .validate()
            .expect_err("rotation_deg +inf deve falhar");
        assert!(err.contains("rotation_deg"), "mensagem inesperada: {err}");

        c.rotation_deg = f32::NEG_INFINITY;
        assert!(layout_with(c).validate().is_err());
    }

    #[test]
    fn posicao_x_e_y_nao_finitas_sao_rejeitadas() {
        let mut c = valid_component();
        c.x = f32::NAN;
        let err = layout_with(c.clone())
            .validate()
            .expect_err("x NaN deve falhar");
        assert!(err.contains("x"), "mensagem inesperada: {err}");

        c.x = f32::INFINITY;
        assert!(layout_with(c.clone()).validate().is_err());

        c.x = 1.0;
        c.y = f32::NAN;
        let err = layout_with(c.clone())
            .validate()
            .expect_err("y NaN deve falhar");
        assert!(err.contains("y"), "mensagem inesperada: {err}");

        c.y = f32::NEG_INFINITY;
        assert!(layout_with(c).validate().is_err());
    }

    #[test]
    fn coordenadas_de_led_nao_finitas_sao_rejeitadas() {
        let mut c = valid_component();
        c.led_coordinates[1] = [f32::NAN, 0.0];
        let err = layout_with(c.clone())
            .validate()
            .expect_err("coordenada NaN deve falhar");
        assert!(err.contains("coordenada"), "mensagem inesperada: {err}");

        c.led_coordinates[1] = [0.0, 0.0];
        c.led_coordinates[2] = [0.0, f32::INFINITY];
        assert!(layout_with(c).validate().is_err());
    }

    #[test]
    fn componente_valido_produz_posicoes_finitas_no_canvas() {
        let c = valid_component();
        assert!(layout_with(c.clone()).validate().is_ok());
        for coord in c.led_coordinates.iter() {
            let (px, py) = led_canvas_pos(&c, coord[0], coord[1]);
            assert!(
                px.is_finite() && py.is_finite(),
                "posição não finita: ({px}, {py})"
            );
        }
    }

    #[test]
    fn load_or_default_descarta_layout_corrompido_informando_motivo() {
        let path = std::env::temp_dir().join("rgb_ctrldeck_layout_corrompido_teste.json");
        fs::write(&path, "{\"name\": \"x\"}").expect("escrita de teste falhou");

        let loaded = CanvasLayout::load_or_default(&path);
        assert_eq!(loaded, CanvasLayout::default_phase2());

        let err = CanvasLayout::load_validated(&path).expect_err("JSON incompleto deve falhar");
        assert!(err.contains("inválido"), "mensagem inesperada: {err}");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn load_validated_rejeita_mapeamento_fora_do_buffer() {
        let path = std::env::temp_dir().join("rgb_ctrldeck_layout_mapeamento_invalido_teste.json");
        let mut layout = layout_with(valid_component());
        layout.components[0].led_mapping[0] = MAX_LEDS_PER_CHANNEL + 1;
        layout.save(&path).expect("salvar layout de teste falhou");

        let err =
            CanvasLayout::load_validated(&path).expect_err("mapeamento fora do buffer deve falhar");
        assert!(err.contains("buffer"), "mensagem inesperada: {err}");

        assert_eq!(
            CanvasLayout::load_or_default(&path),
            CanvasLayout::default_phase2()
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn layout_valido_salvo_recarrega_sem_perda() {
        let path = std::env::temp_dir().join("rgb_ctrldeck_layout_valido_teste.json");
        let layout = layout_with(valid_component());
        layout.save(&path).expect("salvar layout de teste falhou");

        let reloaded = CanvasLayout::load_validated(&path).expect("layout válido deve carregar");
        assert_eq!(reloaded, layout);
        assert_eq!(CanvasLayout::load_or_default(&path), layout);

        let _ = fs::remove_file(&path);
    }
}

/// Projeta a coordenada local de um LED para o canvas 2D (`0..320` × `0..200`).
pub fn led_canvas_pos(comp: &LayoutComponent, local_x: f32, local_y: f32) -> (f32, f32) {
    let w = comp.width.max(1.0);
    let h = comp.height.max(1.0);
    let mut lx = local_x + 0.5;
    let mut ly = local_y + 0.5;

    if comp.flipped_h {
        lx = w - lx;
    }
    if comp.flipped_v {
        ly = h - ly;
    }

    let cx = w * 0.5;
    let cy = h * 0.5;
    let dx = (lx - cx) * comp.scale_x;
    let dy = (ly - cy) * comp.scale_y;

    let rad = comp.rotation_deg.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let rx = dx * cos_r - dy * sin_r;
    let ry = dx * sin_r + dy * cos_r;

    let scaled_w = w * comp.scale_x;
    let scaled_h = h * comp.scale_y;
    let px = (comp.x + scaled_w * 0.5 + rx).clamp(0.0, CANVAS_WIDTH - 0.01);
    let py = (comp.y + scaled_h * 0.5 + ry).clamp(0.0, CANVAS_HEIGHT - 0.01);
    (px, py)
}

/// Avalia o efeito diretamente nos LEDs do layout (sem renderizar 64.000 pixels à toa).
pub fn sample_layout<F: Fn(f32, f32) -> Rgb>(
    layout: &CanvasLayout,
    global_brightness: u8,
    eval_pixel: F,
    out_channels: &mut [Vec<Rgb>],
) {
    for buf in out_channels.iter_mut() {
        buf.clear();
    }

    let layout_scale = f32::from(global_brightness.min(100)) / 100.0
        * (f32::from(layout.brightness.min(100)) / 100.0);

    for comp in &layout.components {
        if comp.channel == 0 {
            continue;
        }
        let ch_idx = usize::from(comp.channel - 1);
        if ch_idx >= out_channels.len() {
            continue;
        }
        let buf = &mut out_channels[ch_idx];
        let base_offset = buf.len();
        let count = comp.led_coordinates.len();
        buf.resize(base_offset + count, Rgb::BLACK);

        let comp_scale = layout_scale * (f32::from(comp.brightness.min(100)) / 100.0);

        // Validação do mapeamento com bitmap de ocupação: exige uma permutação
        // completa (mesmo tamanho de `led_coordinates`, sem duplicados e sem
        // índices fora de `count`). Qualquer falha cai no mapeamento identidade,
        // evitando que dois LEDs colidam no mesmo slot e apaguem LEDs.
        let mapping_valid = comp.led_mapping.len() == count && {
            let mut seen = vec![false; count];
            let mut ok = true;
            for &m in &comp.led_mapping {
                if m >= count || seen[m] {
                    ok = false;
                    break;
                }
                seen[m] = true;
            }
            ok
        };

        for (i, &[lx, ly]) in comp.led_coordinates.iter().enumerate() {
            let (px, py) = led_canvas_pos(comp, lx, ly);
            let raw = eval_pixel(px, py).scale_f32(comp_scale);
            let target_idx = if mapping_valid {
                comp.led_mapping[i]
            } else {
                i
            };
            buf[base_offset + target_idx] = raw;
        }
    }
}

#[cfg(test)]
mod layout_validation_tests {
    use super::*;

    #[test]
    fn default_phase2_layout_maps_172_leds_in_expected_rows() {
        let layout = CanvasLayout::default_phase2();
        let total: usize = layout
            .components
            .iter()
            .map(|c| c.led_coordinates.len())
            .sum();
        assert_eq!(total, 172);

        // Todas as 4 fitas do Canal 1 devem cair na Fileira 5 (y >= 160).
        for comp in layout.components.iter().filter(|c| c.channel == 1) {
            for &[lx, ly] in &comp.led_coordinates {
                let (_x, y) = led_canvas_pos(comp, lx, ly);
                assert!(
                    (160.0..CANVAS_HEIGHT).contains(&y),
                    "Fita fora de F5: y={y}"
                );
            }
        }

        // Bomba (Ch2) e fans (Ch3/Ch5/Ch6) devem estar majoritariamente em F1 (y < 45).
        for comp in layout.components.iter().filter(|c| c.channel >= 2) {
            let avg_y: f32 = comp
                .led_coordinates
                .iter()
                .map(|&[lx, ly]| led_canvas_pos(comp, lx, ly).1)
                .sum::<f32>()
                / comp.led_coordinates.len() as f32;
            assert!(avg_y < 45.0, "{} fora do topo: avg_y={avg_y}", comp.name);
        }
    }

    #[test]
    fn sample_layout_respects_led_mapping_and_brightness() {
        let layout = CanvasLayout {
            name: "test".to_string(),
            brightness: 50,
            components: vec![LayoutComponent {
                name: "Strip".to_string(),
                channel: 1,
                width: 2.0,
                height: 1.0,
                led_coordinates: vec![[0.0, 0.0], [1.0, 0.0]],
                led_mapping: vec![1, 0],
                x: 0.0,
                y: 0.0,
                scale_x: 10.0,
                scale_y: 10.0,
                rotation_deg: 0.0,
                flipped_h: false,
                flipped_v: false,
                brightness: 100,
            }],
        };
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        sample_layout(
            &layout,
            100,
            |x, _y| {
                if x < 10.0 {
                    Rgb::new(200, 0, 0)
                } else {
                    Rgb::new(0, 0, 200)
                }
            },
            &mut out,
        );
        // led_mapping inverteu índice 0 <-> 1 e brilho 50% escalou 200 -> 100.
        assert_eq!(out[0][0], Rgb::new(0, 0, 100));
        assert_eq!(out[0][1], Rgb::new(100, 0, 0));
    }

    fn dup_layout(mapping: Vec<usize>) -> CanvasLayout {
        CanvasLayout {
            name: "test".to_string(),
            brightness: 100,
            components: vec![LayoutComponent {
                name: "Strip".to_string(),
                channel: 1,
                width: 2.0,
                height: 1.0,
                led_coordinates: vec![[0.0, 0.0], [1.0, 0.0]],
                led_mapping: mapping,
                x: 0.0,
                y: 0.0,
                scale_x: 10.0,
                scale_y: 10.0,
                rotation_deg: 0.0,
                flipped_h: false,
                flipped_v: false,
                brightness: 100,
            }],
        }
    }

    #[test]
    fn sample_layout_falls_back_to_identity_on_duplicate_mapping() {
        let layout = dup_layout(vec![0, 0]);
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        sample_layout(
            &layout,
            100,
            |x, _y| {
                if x < 10.0 {
                    Rgb::new(200, 0, 0)
                } else {
                    Rgb::new(0, 0, 200)
                }
            },
            &mut out,
        );
        // Mapping duplicado => identidade: cada LED escreve no seu próprio slot.
        assert_eq!(out[0][0], Rgb::new(200, 0, 0));
        assert_eq!(out[0][1], Rgb::new(0, 0, 200));
    }

    #[test]
    fn sample_layout_falls_back_to_identity_on_short_mapping() {
        let layout = dup_layout(vec![1]);
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        sample_layout(
            &layout,
            100,
            |x, _y| {
                if x < 10.0 {
                    Rgb::new(200, 0, 0)
                } else {
                    Rgb::new(0, 0, 200)
                }
            },
            &mut out,
        );
        // Mapping mais curto que `led_coordinates` => identidade completa.
        assert_eq!(out[0][0], Rgb::new(200, 0, 0));
        assert_eq!(out[0][1], Rgb::new(0, 0, 200));
    }

    #[test]
    fn sample_layout_falls_back_to_identity_on_out_of_range_mapping() {
        let layout = dup_layout(vec![0, 5]);
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();
        sample_layout(
            &layout,
            100,
            |x, _y| {
                if x < 10.0 {
                    Rgb::new(200, 0, 0)
                } else {
                    Rgb::new(0, 0, 200)
                }
            },
            &mut out,
        );
        // Índice 5 >= count (2) => mapeamento inválido => identidade completa.
        assert_eq!(out[0][0], Rgb::new(200, 0, 0));
        assert_eq!(out[0][1], Rgb::new(0, 0, 200));
    }

    #[test]
    fn sample_layout_skips_zero_and_out_of_range_channels() {
        let mut out: Vec<Vec<Rgb>> = (0..8).map(|_| Vec::new()).collect();

        // Canal 0 é reservado: nenhum buffer deve ser escrito.
        let zero_channel = CanvasLayout {
            name: "test".to_string(),
            brightness: 100,
            components: vec![LayoutComponent {
                name: "Strip".to_string(),
                channel: 0,
                width: 2.0,
                height: 1.0,
                led_coordinates: vec![[0.0, 0.0], [1.0, 0.0]],
                led_mapping: vec![0, 1],
                x: 0.0,
                y: 0.0,
                scale_x: 10.0,
                scale_y: 10.0,
                rotation_deg: 0.0,
                flipped_h: false,
                flipped_v: false,
                brightness: 100,
            }],
        };
        sample_layout(&zero_channel, 100, |_x, _y| Rgb::new(200, 0, 0), &mut out);
        assert!(
            out.iter().all(|buf| buf.is_empty()),
            "canal 0 não deve escrever em nenhum buffer"
        );

        // Canal acima de `out_channels.len()` também é ignorado, sem panic.
        let oob_channel = CanvasLayout {
            name: "test".to_string(),
            brightness: 100,
            components: vec![LayoutComponent {
                name: "Strip".to_string(),
                channel: 9,
                width: 2.0,
                height: 1.0,
                led_coordinates: vec![[0.0, 0.0], [1.0, 0.0]],
                led_mapping: vec![0, 1],
                x: 0.0,
                y: 0.0,
                scale_x: 10.0,
                scale_y: 10.0,
                rotation_deg: 0.0,
                flipped_h: false,
                flipped_v: false,
                brightness: 100,
            }],
        };
        sample_layout(&oob_channel, 100, |_x, _y| Rgb::new(200, 0, 0), &mut out);
        assert!(
            out.iter().all(|buf| buf.is_empty()),
            "canal fora de faixa não deve escrever em nenhum buffer"
        );
    }
}
