use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::Rgb;

pub const CANVAS_WIDTH: f32 = 320.0;
pub const CANVAS_HEIGHT: f32 = 200.0;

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
        base.join("RGB95").join("layout.json")
    }

    pub fn load_or_default(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default_phase2(),
        }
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

        for (i, &[lx, ly]) in comp.led_coordinates.iter().enumerate() {
            let (px, py) = led_canvas_pos(comp, lx, ly);
            let raw = eval_pixel(px, py).scale_f32(comp_scale);
            let target_idx = comp
                .led_mapping
                .get(i)
                .copied()
                .filter(|&m| m < count)
                .unwrap_or(i);
            buf[base_offset + target_idx] = raw;
        }
    }
}

#[cfg(test)]
mod tests {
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
}
