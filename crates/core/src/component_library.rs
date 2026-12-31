use serde::Serialize;

use crate::layout::LayoutComponent;

/// Presets de componentes 2D reutilizaveis (biblioteca estilo SignalRGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ComponentPreset {
    Fan12,
    Fan16,
    Fan24,
    Strip30,
    Strip60,
    RamDdr5,
    GpuBar,
    AioBlock,
    Matrix8x8,
}

impl ComponentPreset {
    pub fn all_presets() -> &'static [ComponentPreset] {
        &[
            ComponentPreset::Fan12,
            ComponentPreset::Fan16,
            ComponentPreset::Fan24,
            ComponentPreset::Strip30,
            ComponentPreset::Strip60,
            ComponentPreset::RamDdr5,
            ComponentPreset::GpuBar,
            ComponentPreset::AioBlock,
            ComponentPreset::Matrix8x8,
        ]
    }

    pub fn label_pt(self) -> &'static str {
        match self {
            ComponentPreset::Fan12 => "Ventoinha 12 LEDs",
            ComponentPreset::Fan16 => "Ventoinha 16 LEDs",
            ComponentPreset::Fan24 => "Ventoinha 24 LEDs",
            ComponentPreset::Strip30 => "Fita 30 LEDs",
            ComponentPreset::Strip60 => "Fita 60 LEDs",
            ComponentPreset::RamDdr5 => "Memória DDR5",
            ComponentPreset::GpuBar => "Barra de GPU",
            ComponentPreset::AioBlock => "Bloco AIO",
            ComponentPreset::Matrix8x8 => "Matriz 8x8",
        }
    }

    pub fn led_count(self) -> usize {
        match self {
            ComponentPreset::Fan12 => 12,
            ComponentPreset::Fan16 => 16,
            ComponentPreset::Fan24 => 24,
            ComponentPreset::Strip30 => 30,
            ComponentPreset::Strip60 => 60,
            ComponentPreset::RamDdr5 => 8,
            ComponentPreset::GpuBar => 16,
            ComponentPreset::AioBlock => 12,
            ComponentPreset::Matrix8x8 => 64,
        }
    }

    pub fn coordinates(self) -> Vec<[f32; 2]> {
        match self {
            ComponentPreset::Fan12 => ring(12, 40.0),
            ComponentPreset::Fan16 => ring(16, 40.0),
            ComponentPreset::Fan24 => ring(24, 40.0),
            ComponentPreset::Strip30 => line(30, 4.0),
            ComponentPreset::Strip60 => line(60, 4.0),
            ComponentPreset::RamDdr5 => line(8, 8.0),
            ComponentPreset::GpuBar => line(16, 8.0),
            ComponentPreset::AioBlock => ring(12, 24.0),
            ComponentPreset::Matrix8x8 => grid(8, 8, 8.0),
        }
    }

    pub fn build_component(
        self,
        name: &str,
        channel: u8,
        x: f32,
        y: f32,
    ) -> Result<LayoutComponent, String> {
        if channel == 0 || channel > 8 {
            return Err(format!("canal inválido: {channel} (esperado 1..=8)"));
        }
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("nome do componente vazio".to_string());
        }
        if !x.is_finite() || !y.is_finite() {
            return Err("coordenadas não finitas".to_string());
        }
        let led_coordinates = self.coordinates();
        let led_mapping: Vec<usize> = (0..led_coordinates.len()).collect();
        let (width, height) = span(&led_coordinates);
        Ok(LayoutComponent {
            name: trimmed.to_string(),
            channel,
            width,
            height,
            led_coordinates,
            led_mapping,
            x,
            y,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
            flipped_h: false,
            flipped_v: false,
            brightness: 100,
        })
    }
}

fn ring(count: usize, radius: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(count);
    if count == 0 {
        return out;
    }
    let step = std::f32::consts::TAU / count as f32;
    for i in 0..count {
        let angle = step * i as f32;
        out.push([radius * angle.cos(), radius * angle.sin()]);
    }
    out
}

fn line(count: usize, spacing: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push([spacing * i as f32, 0.0]);
    }
    out
}

fn grid(rows: usize, cols: usize, spacing: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(rows.saturating_mul(cols));
    for r in 0..rows {
        for c in 0..cols {
            out.push([spacing * c as f32, spacing * r as f32]);
        }
    }
    out
}

fn span(coords: &[[f32; 2]]) -> (f32, f32) {
    if coords.is_empty() {
        return (0.0, 0.0);
    }
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for [x, y] in coords {
        min_x = min_x.min(*x);
        max_x = max_x.max(*x);
        min_y = min_y.min(*y);
        max_y = max_y.max(*y);
    }
    (max_x - min_x + 1.0, max_y - min_y + 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contagem_esperada_por_preset() {
        let expected = [
            (ComponentPreset::Fan12, 12usize),
            (ComponentPreset::Fan16, 16),
            (ComponentPreset::Fan24, 24),
            (ComponentPreset::Strip30, 30),
            (ComponentPreset::Strip60, 60),
            (ComponentPreset::RamDdr5, 8),
            (ComponentPreset::GpuBar, 16),
            (ComponentPreset::AioBlock, 12),
            (ComponentPreset::Matrix8x8, 64),
        ];
        for (preset, count) in expected {
            assert_eq!(preset.led_count(), count);
            assert_eq!(preset.coordinates().len(), count);
            assert!(!preset.label_pt().is_empty());
        }
    }

    #[test]
    fn all_presets_cobre_nove_itens() {
        let all = ComponentPreset::all_presets();
        assert_eq!(all.len(), 9);
        for preset in all {
            assert!(all.contains(preset));
        }
    }

    #[test]
    fn mapeamento_consistente_para_todos_os_presets() {
        for preset in ComponentPreset::all_presets() {
            let comp = preset
                .build_component("componente", 3, 10.0, 20.0)
                .expect("preset valido");
            assert_eq!(comp.name, "componente");
            assert_eq!(comp.channel, 3);
            assert_eq!(comp.led_coordinates.len(), preset.led_count());
            assert_eq!(comp.led_mapping.len(), comp.led_coordinates.len());
            let mut seen = vec![false; preset.led_count()];
            for &idx in &comp.led_mapping {
                assert!(idx < preset.led_count());
                assert!(!seen[idx]);
                seen[idx] = true;
            }
            assert!(seen.iter().all(|v| *v));
            assert!(comp.width > 0.0 && comp.height > 0.0);
            assert_eq!(comp.brightness, 100);
            assert_eq!(comp.x, 10.0);
            assert_eq!(comp.y, 20.0);
        }
    }

    #[test]
    fn rejeita_canal_invalido() {
        for channel in [0u8, 9, 200, 255] {
            assert!(
                ComponentPreset::Fan12
                    .build_component("ventoinha", channel, 0.0, 0.0)
                    .is_err()
            );
        }
        assert!(
            ComponentPreset::Fan12
                .build_component("ventoinha", 1, 0.0, 0.0)
                .is_ok()
        );
        assert!(
            ComponentPreset::Fan12
                .build_component("ventoinha", 8, 0.0, 0.0)
                .is_ok()
        );
    }

    #[test]
    fn rejeita_coordenadas_nao_finitas() {
        let nan = f32::NAN;
        let inf = f32::INFINITY;
        assert!(
            ComponentPreset::Strip30
                .build_component("fita", 1, nan, 0.0)
                .is_err()
        );
        assert!(
            ComponentPreset::Strip30
                .build_component("fita", 1, 0.0, inf)
                .is_err()
        );
        assert!(
            ComponentPreset::Strip30
                .build_component("fita", 1, -inf, 0.0)
                .is_err()
        );
    }

    #[test]
    fn rejeita_nome_vazio_e_aplica_trim() {
        assert!(
            ComponentPreset::GpuBar
                .build_component("", 2, 0.0, 0.0)
                .is_err()
        );
        assert!(
            ComponentPreset::GpuBar
                .build_component("   ", 2, 0.0, 0.0)
                .is_err()
        );
        let comp = ComponentPreset::GpuBar
            .build_component("  GPU  ", 2, 0.0, 0.0)
            .expect("nome valido");
        assert_eq!(comp.name, "GPU");
        assert_eq!(comp.brightness, 100);
    }

    #[test]
    fn geometria_dos_presets() {
        let fan = ComponentPreset::Fan12.coordinates();
        for [x, y] in fan {
            let radius = (x * x + y * y).sqrt();
            assert!((radius - 40.0).abs() < 0.01);
        }
        let strip = ComponentPreset::Strip30.coordinates();
        assert_eq!(strip[0], [0.0, 0.0]);
        assert!(strip[29][0] > strip[1][0]);
        let matrix = ComponentPreset::Matrix8x8.coordinates();
        assert_eq!(matrix[9], [8.0, 8.0]);
        assert_eq!(matrix[63], [56.0, 56.0]);
        let ram = ComponentPreset::RamDdr5.coordinates();
        assert_eq!(ram.len(), 8);
        assert_eq!(ram[7], [56.0, 0.0]);
    }
}
