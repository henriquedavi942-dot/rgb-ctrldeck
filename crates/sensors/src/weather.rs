//! Cliente mínimo Open-Meteo via WinHTTP HTTPS nativo (sem TLS extra), cache de 15 min,
//! atualização não bloqueante em thread separada e teto de 32 KB.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::PCWSTR;

const CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_RESPONSE_BYTES: usize = 32 * 1024;
const HTTP_TIMEOUT_MS: i32 = 3000;

#[derive(Debug, Clone, Default)]
pub struct WeatherSnapshot {
    pub temp_c: f32,
    pub weather_code: u16,
    pub description: String,
    pub is_day: bool,
}

struct OwnedWinHttp(*mut c_void);

impl Drop for OwnedWinHttp {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub struct WeatherCache {
    last_key: String,
    last_fetch: Option<Instant>,
    cached: Arc<Mutex<Option<WeatherSnapshot>>>,
    in_flight: Arc<AtomicBool>,
}

impl Default for WeatherCache {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherCache {
    pub fn new() -> Self {
        Self {
            last_key: String::new(),
            last_fetch: None,
            cached: Arc::new(Mutex::new(None)),
            in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Retorna imediatamente o cache atual e dispara busca HTTPS em background quando expirado.
    pub fn get_or_fetch(&mut self, lat: f64, lon: f64) -> Option<WeatherSnapshot> {
        let key = format!("{lat:.3},{lon:.3}");
        let fresh = self
            .last_fetch
            .map(|t| t.elapsed() < CACHE_TTL)
            .unwrap_or(false);
        let should_fetch = (key != self.last_key || !fresh)
            && self
                .in_flight
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok();
        if should_fetch {
            self.last_key = key;
            self.last_fetch = Some(Instant::now());
            let cached = Arc::clone(&self.cached);
            let in_flight = Arc::clone(&self.in_flight);
            let _ = std::thread::Builder::new()
                .name("rgb-ctrldeck-weather".to_string())
                .spawn(move || {
                    if let Ok(snap) = fetch_open_meteo(lat, lon)
                        && let Ok(mut g) = cached.lock()
                    {
                        *g = Some(snap);
                    }
                    in_flight.store(false, Ordering::Release);
                });
        }
        self.cached.lock().ok().and_then(|g| g.clone())
    }
}

pub fn wmo_description_pt(code: u16) -> &'static str {
    match code {
        0 => "Céu limpo",
        1 | 2 => "Poucas nuvens",
        3 => "Nublado",
        45 | 48 => "Neblina",
        51 | 53 | 55 => "Garoa",
        61 | 63 | 65 => "Chuva",
        71 | 73 | 75 => "Neve",
        80..=82 => "Pancadas",
        95..=99 => "Tempestade",
        _ => "Variável",
    }
}

/// Validação defensiva de coordenadas geográficas (100% safe).
///
/// Garante que ambos os valores sejam finitos e estejam dentro das faixas
/// válidas: latitude em `-90..=90` e longitude em `-180..=180`.
pub fn validate_coords(lat: f64, lon: f64) -> Result<(), String> {
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err("Latitude inválida (esperado -90..=90).".to_string());
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err("Longitude inválida (esperado -180..=180).".to_string());
    }
    Ok(())
}

pub fn parse_open_meteo_json(raw: &str) -> Result<WeatherSnapshot, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON Open-Meteo inválido: {e}"))?;
    let current = val
        .get("current")
        .ok_or_else(|| "Campo 'current' ausente na resposta do Open-Meteo.".to_string())?;
    let temp_c = current
        .get("temperature_2m")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "Campo 'temperature_2m' ausente.".to_string())?;
    if !temp_c.is_finite() {
        return Err("Temperatura inválida na resposta do Open-Meteo.".to_string());
    }
    let temp_c = temp_c as f32;
    let weather_code = current
        .get("weather_code")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u16;
    let is_day = current
        .get("is_day")
        .and_then(|v| v.as_u64())
        .map(|v| v != 0)
        .unwrap_or(true);
    Ok(WeatherSnapshot {
        temp_c,
        weather_code,
        description: wmo_description_pt(weather_code).to_string(),
        is_day,
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fetch_open_meteo(lat: f64, lon: f64) -> Result<WeatherSnapshot, String> {
    validate_coords(lat, lon)?;
    let agent = to_wide("RGBCtrlDeck/1.0");
    let host = to_wide("api.open-meteo.com");
    let path_str = format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code,is_day"
    );
    let path = to_wide(&path_str);
    let verb = to_wide("GET");

    let body = unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen falhou.".to_string());
        }
        let session = OwnedWinHttp(session);

        let _ = WinHttpSetTimeouts(
            session.0,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
        );

        let conn = WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0);
        if conn.is_null() {
            return Err("WinHttpConnect falhou.".to_string());
        }
        let conn = OwnedWinHttp(conn);

        let req = WinHttpOpenRequest(
            conn.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            return Err("WinHttpOpenRequest falhou.".to_string());
        }
        let req = OwnedWinHttp(req);

        WinHttpSendRequest(req.0, None, None, 0, 0, 0)
            .map_err(|e| format!("WinHttpSendRequest falhou: {e}"))?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse falhou: {e}"))?;

        let mut status_code: u32 = 0;
        let mut status_size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_size,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("WinHttpQueryHeaders falhou: {e}"))?;
        if status_code != 200 {
            return Err(format!("Open-Meteo retornou HTTP {status_code}."));
        }

        let mut buf: Vec<u8> = Vec::with_capacity(1024);
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail).is_err() || avail == 0 {
                break;
            }
            let remaining = MAX_RESPONSE_BYTES.saturating_sub(buf.len());
            if remaining == 0 {
                break;
            }
            let to_read = (avail as usize).min(remaining);
            let mut chunk = vec![0u8; to_read];
            let mut read = 0u32;
            if WinHttpReadData(
                req.0,
                chunk.as_mut_ptr() as *mut c_void,
                to_read as u32,
                &mut read,
            )
            .is_err()
                || read == 0
            {
                break;
            }
            buf.extend_from_slice(&chunk[..read as usize]);
        }
        buf
    };

    let text = String::from_utf8(body).map_err(|e| format!("UTF-8 inválido do Open-Meteo: {e}"))?;
    parse_open_meteo_json(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_coords_aceita_coordenadas_validas() {
        assert!(validate_coords(0.0, 0.0).is_ok());
        assert!(validate_coords(-90.0, -180.0).is_ok());
        assert!(validate_coords(90.0, 180.0).is_ok());
        assert!(validate_coords(-3.7568, -52.9121).is_ok());
    }

    #[test]
    fn validate_coords_rejeita_nan_e_fora_da_faixa() {
        assert!(validate_coords(f64::NAN, 0.0).is_err());
        assert!(validate_coords(0.0, f64::NAN).is_err());
        assert!(validate_coords(f64::INFINITY, 0.0).is_err());
        assert!(validate_coords(0.0, f64::NEG_INFINITY).is_err());
        assert!(validate_coords(91.0, 0.0).is_err());
        assert!(validate_coords(-91.0, 0.0).is_err());
        assert!(validate_coords(0.0, 181.0).is_err());
        assert!(validate_coords(0.0, -181.0).is_err());
    }

    #[test]
    fn validate_coords_mensagens_em_pt_br() {
        let err = validate_coords(120.0, 0.0).expect_err("latitude inválida");
        assert!(err.contains("Latitude inválida"));
        let err = validate_coords(0.0, -400.0).expect_err("longitude inválida");
        assert!(err.contains("Longitude inválida"));
    }

    #[test]
    fn parse_open_meteo_json_aceita_payload_valido() {
        let raw = r#"{"current":{"temperature_2m":21.5,"weather_code":3,"is_day":1}}"#;
        let snap = parse_open_meteo_json(raw).expect("payload válido");
        assert!((snap.temp_c - 21.5).abs() < 1e-3);
        assert_eq!(snap.weather_code, 3);
        assert!(snap.is_day);
        assert_eq!(snap.description, wmo_description_pt(3).to_string());
    }

    #[test]
    fn parse_open_meteo_json_rejeita_temperature_2m_null() {
        let raw = r#"{"current":{"temperature_2m":null}}"#;
        let err = parse_open_meteo_json(raw).expect_err("temperature_2m não numérica");
        assert!(err.contains("temperature_2m"));
    }

    #[test]
    fn parse_open_meteo_json_exige_campo_current() {
        let raw = r#"{"hourly":{}}"#;
        let err = parse_open_meteo_json(raw).expect_err("sem 'current'");
        assert!(err.contains("current"));
    }

    #[test]
    fn parse_open_meteo_json_exige_temperature_2m() {
        let raw = r#"{"current":{"weather_code":0,"is_day":1}}"#;
        let err = parse_open_meteo_json(raw).expect_err("sem 'temperature_2m'");
        assert!(err.contains("temperature_2m"));
    }

    #[test]
    fn parse_open_meteo_json_rejeita_json_invalido() {
        assert!(parse_open_meteo_json("não sou json").is_err());
        assert!(parse_open_meteo_json("").is_err());
    }
}
