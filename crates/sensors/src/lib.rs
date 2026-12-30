//! Sensores de hardware, áudio WASAPI FFT, captura GDI de tela, clima (Open-Meteo) e mídia (GSMTC).
//! Temperatura de CPU permanece `None` sem ajudante PawnIO elevado.

pub mod audio;
pub mod media;
pub mod pawnio_client;
pub mod screen;
pub mod system;
pub mod weather;

pub use audio::{AudioLoopbackWorker, BAND_COUNT, compute_spectrum_bands};
pub use media::{MediaMonitor, MediaSnapshot};
pub use pawnio_client::PawnIoClient;
pub use screen::{GRID_H, GRID_W, ScreenCapturer};
pub use system::{HISTORY_LEN, TelemetryCollector, TelemetrySnapshot};
pub use weather::{WeatherCache, WeatherSnapshot, parse_open_meteo_json, wmo_description_pt};

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::system::push_history;

    #[test]
    fn wmo_descriptions_pt() {
        assert_eq!(wmo_description_pt(0), "Céu limpo");
        assert_eq!(wmo_description_pt(63), "Chuva");
        assert_eq!(wmo_description_pt(95), "Tempestade");
    }

    #[test]
    fn parse_open_meteo_sample() {
        let json = r#"{"current":{"temperature_2m":24.6,"weather_code":2,"is_day":1}}"#;
        let snap = parse_open_meteo_json(json).unwrap();
        assert!((snap.temp_c - 24.6).abs() < 0.01);
        assert_eq!(snap.weather_code, 2);
        assert_eq!(snap.description, "Poucas nuvens");
        assert!(snap.is_day);
    }

    #[test]
    fn history_caps_at_60() {
        let mut q = VecDeque::new();
        for i in 0..80 {
            push_history(&mut q, i as f32);
        }
        assert_eq!(q.len(), HISTORY_LEN);
        assert_eq!(*q.back().unwrap(), 79.0);
    }
}
