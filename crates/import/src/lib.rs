//! Importação somente leitura do SignalRGB (registro do Windows + tentativa opcional na API local).
//!
//! Nunca modifica o registro nem copia código dos efeitos do SignalRGB.

pub mod api;
pub mod qvariant;
pub mod registry;

use rgb_ctrldeck_core::{CanvasLayout, ChannelConfig, FiveRowsStrimerParams};

pub use api::{ApiProbeResult, probe_lighting_api};

pub struct SignalRgbImport {
    pub channels: Vec<ChannelConfig>,
    pub layout: CanvasLayout,
    pub brightness: u8,
    pub active_effect_id: Option<String>,
    pub active_effect_name: Option<String>,
    pub active_preset: Option<String>,
    pub strimer_params: Option<FiveRowsStrimerParams>,
    pub api_probe: ApiProbeResult,
}

impl SignalRgbImport {
    pub fn summary(&self) -> String {
        let total_leds: usize = self.channels.iter().map(|c| usize::from(c.led_count)).sum();
        let active_chs = self.channels.iter().filter(|c| c.led_count > 0).count();
        let api_str = match &self.api_probe {
            ApiProbeResult::Ok(_) => "OK (200)",
            ApiProbeResult::Forbidden => {
                "403 Forbidden (exige Pro/desligada — seguindo pelo registro)"
            }
            ApiProbeResult::Unavailable(_) => "indisponível (seguindo pelo registro)",
        };
        format!(
            "Importado do SignalRGB (somente leitura): {active_chs}/8 canais ({total_leds} LEDs), \
             layout='{}' ({} componentes), brilho={}%, efeito='{}' (preset={:?}), API 16038={api_str}",
            self.layout.name,
            self.layout.components.len(),
            self.brightness,
            self.active_effect_name
                .as_deref()
                .or(self.active_effect_id.as_deref())
                .unwrap_or("desconhecido"),
            self.active_preset,
        )
    }
}

/// Executa a importação completa em modo somente leitura.
pub fn import_from_signalrgb() -> Result<SignalRgbImport, String> {
    let api_probe = api::probe_lighting_api();
    let reg = registry::read_signalrgb_registry()?;
    Ok(SignalRgbImport {
        channels: reg.channels,
        layout: reg.layout,
        brightness: reg.brightness,
        active_effect_id: reg.active_effect_id,
        active_effect_name: reg.active_effect_name,
        active_preset: reg.active_preset,
        strimer_params: reg.strimer_params,
        api_probe,
    })
}
