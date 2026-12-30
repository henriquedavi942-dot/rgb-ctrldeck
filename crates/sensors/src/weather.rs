//! Cliente mínimo Open-Meteo via WinHTTP HTTPS nativo (sem TLS extra), cache de 15 min,
//! atualização não bloqueante em thread separada e teto de 32 KB.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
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
                .name("rgb95-weather".to_string())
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

pub fn parse_open_meteo_json(raw: &str) -> Result<WeatherSnapshot, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON Open-Meteo inválido: {e}"))?;
    let current = val
        .get("current")
        .ok_or_else(|| "Campo 'current' ausente na resposta do Open-Meteo.".to_string())?;
    let temp_c = current
        .get("temperature_2m")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "Campo 'temperature_2m' ausente.".to_string())? as f32;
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
    let agent = to_wide("RGBCtrlDeck/0.1");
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
