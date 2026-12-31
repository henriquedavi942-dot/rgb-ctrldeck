//! Pilha de camadas de composição inspirada no Artemis RGB.
//!
//! Tipos puros (sem IO) para mesclar camadas de cor sobre um buffer de LEDs.

use serde::{Deserialize, Serialize};

use crate::color::Rgb;

pub const MAX_LED_COUNT: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
    Max,
}

impl BlendMode {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "add" => Some(Self::Add),
            "multiply" => Some(Self::Multiply),
            "screen" => Some(Self::Screen),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub cpu_load_pct: f32,
    pub gpu_load_pct: f32,
    pub cpu_temp_c: f32,
    pub gpu_temp_c: f32,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self::new(0.0, 0.0, 0.0, 0.0)
    }
}

impl TelemetrySnapshot {
    pub fn new(cpu_load_pct: f32, gpu_load_pct: f32, cpu_temp_c: f32, gpu_temp_c: f32) -> Self {
        Self {
            cpu_load_pct,
            gpu_load_pct,
            cpu_temp_c,
            gpu_temp_c,
        }
    }

    pub fn is_finite(&self) -> bool {
        self.cpu_load_pct.is_finite()
            && self.gpu_load_pct.is_finite()
            && self.cpu_temp_c.is_finite()
            && self.gpu_temp_c.is_finite()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerCondition {
    #[default]
    Always,
    CpuTempAbove(f32),
    GpuTempAbove(f32),
    CpuLoadAbove(f32),
    GpuLoadAbove(f32),
}

impl LayerCondition {
    pub fn is_met(&self, telemetry: &TelemetrySnapshot) -> bool {
        match self {
            Self::Always => true,
            Self::CpuTempAbove(limit) => telemetry.cpu_temp_c > *limit,
            Self::GpuTempAbove(limit) => telemetry.gpu_temp_c > *limit,
            Self::CpuLoadAbove(limit) => telemetry.cpu_load_pct > *limit,
            Self::GpuLoadAbove(limit) => telemetry.gpu_load_pct > *limit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerEntry {
    pub name: String,
    pub enabled: bool,
    pub blend_mode: BlendMode,
    pub opacity: f32,
    pub condition: LayerCondition,
}

impl LayerEntry {
    pub fn new(name: &str, blend_mode: BlendMode, opacity: f32) -> Self {
        Self {
            name: name.to_string(),
            enabled: true,
            blend_mode,
            opacity,
            condition: LayerCondition::Always,
        }
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_condition(mut self, condition: LayerCondition) -> Self {
        self.condition = condition;
        self
    }

    pub fn is_active(&self, telemetry: &TelemetrySnapshot) -> bool {
        self.enabled && self.condition.is_met(telemetry)
    }
}

fn clamp_u8(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    if value <= 0.0 {
        return 0;
    }
    if value >= 255.0 {
        return 255;
    }
    (value + 0.5).floor() as u8
}

fn blend_channel(base: f32, top: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => top,
        BlendMode::Add => base + top,
        BlendMode::Multiply => base * top / 255.0,
        BlendMode::Screen => 255.0 - (255.0 - base) * (255.0 - top) / 255.0,
        BlendMode::Max => base.max(top),
    }
}

pub fn blend_pixel(base: Rgb, top: Rgb, mode: BlendMode, opacity: f32) -> Rgb {
    if !opacity.is_finite() {
        return base;
    }
    let alpha = opacity.clamp(0.0, 1.0);
    let mix = |b: u8, t: u8| -> u8 {
        let bf = b as f32;
        let blended = blend_channel(bf, t as f32, mode).clamp(0.0, 255.0);
        clamp_u8(bf + (blended - bf) * alpha)
    };
    Rgb {
        r: mix(base.r, top.r),
        g: mix(base.g, top.g),
        b: mix(base.b, top.b),
    }
}

/// Erro de composição de camadas.
///
/// Nunca há truncamento silencioso: se o pedido excede `MAX_LED_COUNT`
/// o chamador recebe um erro explícito em vez de um buffer menor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerComposeError {
    /// `led_count` acima do suporte máximo.
    LedCountExceeded { requested: usize, max: usize },
}

impl LayerComposeError {
    /// Quantidade de LEDs pedida pelo chamador.
    pub fn requested(&self) -> usize {
        match self {
            Self::LedCountExceeded { requested, .. } => *requested,
        }
    }

    /// Quantidade máxima suportada.
    pub fn max(&self) -> usize {
        match self {
            Self::LedCountExceeded { max, .. } => *max,
        }
    }
}

impl std::fmt::Display for LayerComposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LedCountExceeded { requested, max } => write!(
                f,
                "compose_layers: led_count excede o limite (pedido {requested}, maximo {max})"
            ),
        }
    }
}

impl std::error::Error for LayerComposeError {}

/// Compoe as camadas ativas sobre um buffer de `led_count` LEDs.
///
/// Retorna `Err(LayerComposeError::LedCountExceeded)` quando
/// `led_count > MAX_LED_COUNT`, sem alocar nenhum buffer.
/// Buffers de camada mais curtos que `led_count` deixam os LEDs
/// restantes inalterados (comportamento já existente).
pub fn compose_layers(
    led_count: usize,
    layers: &[(&LayerEntry, &[Rgb])],
    telemetry: &TelemetrySnapshot,
) -> Result<Vec<Rgb>, LayerComposeError> {
    if led_count > MAX_LED_COUNT {
        return Err(LayerComposeError::LedCountExceeded {
            requested: led_count,
            max: MAX_LED_COUNT,
        });
    }
    let count = led_count;
    let mut out = vec![Rgb { r: 0, g: 0, b: 0 }; count];
    for (entry, buffer) in layers {
        if !entry.is_active(telemetry) {
            continue;
        }
        let span = count.min(buffer.len());
        for i in 0..span {
            out[i] = blend_pixel(out[i], buffer[i], entry.blend_mode, entry.opacity);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[test]
    fn blend_modes_basicos() {
        let base = rgb(10, 200, 30);
        let top = rgb(50, 20, 200);
        assert_eq!(blend_pixel(base, top, BlendMode::Normal, 1.0), top);
        assert_eq!(
            blend_pixel(base, top, BlendMode::Max, 1.0),
            rgb(50, 200, 200)
        );
        assert_eq!(
            blend_pixel(rgb(200, 200, 200), rgb(100, 0, 0), BlendMode::Add, 1.0),
            rgb(255, 200, 200)
        );
        assert_eq!(
            blend_pixel(rgb(200, 100, 50), rgb(2, 2, 2), BlendMode::Multiply, 1.0),
            rgb(2, 1, 0)
        );
        assert_eq!(
            blend_pixel(
                rgb(100, 100, 100),
                rgb(100, 100, 100),
                BlendMode::Screen,
                1.0
            ),
            rgb(161, 161, 161)
        );
    }

    #[test]
    fn opacidade_interpolada_e_clamp() {
        let base = rgb(0, 0, 0);
        let top = rgb(100, 200, 50);
        assert_eq!(blend_pixel(base, top, BlendMode::Normal, 0.0), base);
        assert_eq!(
            blend_pixel(base, top, BlendMode::Normal, 0.5),
            rgb(50, 100, 25)
        );
        assert_eq!(blend_pixel(base, top, BlendMode::Normal, 2.0), top);
        assert_eq!(blend_pixel(base, top, BlendMode::Normal, -1.0), base);
    }

    #[test]
    fn nan_e_inf_retornam_base() {
        let base = rgb(7, 8, 9);
        assert_eq!(
            blend_pixel(base, rgb(1, 2, 3), BlendMode::Add, f32::NAN),
            base
        );
        assert_eq!(
            blend_pixel(base, rgb(1, 2, 3), BlendMode::Add, f32::INFINITY),
            base
        );
        assert_eq!(
            blend_pixel(base, rgb(1, 2, 3), BlendMode::Add, f32::NEG_INFINITY),
            base
        );
    }

    #[test]
    fn condicoes_de_telemetria() {
        let t = TelemetrySnapshot::new(10.0, 90.0, 85.0, 40.0);
        assert!(LayerCondition::Always.is_met(&t));
        assert!(LayerCondition::CpuTempAbove(80.0).is_met(&t));
        assert!(!LayerCondition::CpuTempAbove(90.0).is_met(&t));
        assert!(LayerCondition::GpuLoadAbove(50.0).is_met(&t));
        assert!(!LayerCondition::CpuLoadAbove(50.0).is_met(&t));
        let nan = TelemetrySnapshot::new(f32::NAN, 0.0, f32::NAN, 0.0);
        assert!(!LayerCondition::CpuTempAbove(0.0).is_met(&nan));
        assert!(!LayerCondition::CpuLoadAbove(0.0).is_met(&nan));
    }

    #[test]
    fn pilha_vazia_e_camadas_ignoradas() {
        let t = TelemetrySnapshot::default();
        assert_eq!(
            compose_layers(3, &[], &t).expect("pilha vazia ok"),
            vec![rgb(0, 0, 0); 3]
        );
        let off = LayerEntry::new("off", BlendMode::Normal, 1.0).with_enabled(false);
        let hot = LayerEntry::new("hot", BlendMode::Normal, 1.0)
            .with_condition(LayerCondition::CpuTempAbove(95.0));
        let layers: &[(&LayerEntry, &[Rgb])] = &[
            (&off, &[rgb(255, 0, 0), rgb(255, 0, 0), rgb(255, 0, 0)][..]),
            (&hot, &[rgb(0, 255, 0), rgb(0, 255, 0), rgb(0, 255, 0)][..]),
        ];
        assert_eq!(
            compose_layers(3, layers, &t).expect("camadas ignoradas ok"),
            vec![rgb(0, 0, 0); 3]
        );
    }

    #[test]
    fn composicao_multi_camada_e_buffer_curto() {
        let t = TelemetrySnapshot::default();
        let a = LayerEntry::new("a", BlendMode::Normal, 1.0);
        let b = LayerEntry::new("b", BlendMode::Add, 1.0);
        let layers: &[(&LayerEntry, &[Rgb])] = &[
            (&a, &[rgb(10, 20, 30), rgb(40, 50, 60)][..]),
            (&b, &[rgb(5, 5, 5)][..]),
        ];
        let out = compose_layers(3, layers, &t).expect("composicao ok");
        assert_eq!(out, vec![rgb(15, 25, 35), rgb(40, 50, 60), rgb(0, 0, 0)]);
        assert_eq!(
            compose_layers(0, layers, &t).expect("zero leds ok"),
            Vec::new()
        );
    }

    #[test]
    fn limites_exatos_de_led_count() {
        let t = TelemetrySnapshot::default();
        let a = LayerEntry::new("a", BlendMode::Normal, 1.0);
        let buf = [rgb(10, 20, 30); 8];
        let layers: &[(&LayerEntry, &[Rgb])] = &[(&a, &buf[..])];

        // Exatamente no limite: continua funcionando, sem erro.
        let out = compose_layers(MAX_LED_COUNT, layers, &t).expect("limite exato deve funcionar");
        assert_eq!(out.len(), MAX_LED_COUNT);
        assert_eq!(out[0], rgb(10, 20, 30));
        assert_eq!(out[MAX_LED_COUNT - 1], rgb(0, 0, 0));

        // Acima do limite: erro detectável pelo chamador (sem truncamento silencioso).
        let err =
            compose_layers(MAX_LED_COUNT + 1, layers, &t).expect_err("acima do limite deve falhar");
        assert_eq!(
            err,
            LayerComposeError::LedCountExceeded {
                requested: MAX_LED_COUNT + 1,
                max: MAX_LED_COUNT,
            }
        );
        assert_eq!(err.requested(), MAX_LED_COUNT + 1);
        assert_eq!(err.max(), MAX_LED_COUNT);
        assert!(err.to_string().contains(&MAX_LED_COUNT.to_string()));
    }

    #[test]
    fn parse_blend_mode() {
        assert_eq!(BlendMode::parse(" Screen "), Some(BlendMode::Screen));
        assert_eq!(BlendMode::parse("x"), None);
        assert_eq!(BlendMode::default(), BlendMode::Normal);
    }
}
