//! Cliente não-bloqueante para leitura unidirecional de `\\.\pipe\rgb-ctrldeck-sensors`
//! servido pelo ajudante elevado opcional `rgb-ctrldeck-sensor-helper.exe`.
//!
//! Quando o ajudante não está em execução (ou está bloqueado por anti-cheat),
//! recua por 5 s entre tentativas para manter uso de CPU próximo de 0%.

use std::time::{Duration, Instant};

use serde::Deserialize;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING,
    ReadFile,
};
use windows::core::{HSTRING, PCWSTR};

pub const SENSOR_PIPE_NAME: &str = r"\\.\pipe\rgb-ctrldeck-sensors";
const RETRY_BACKOFF: Duration = Duration::from_secs(5);
const READ_CAP: usize = 512;

#[derive(Debug, Deserialize)]
struct HelperPayload {
    cpu_temp_c: Option<f32>,
}

pub struct PawnIoClient {
    last_attempt: Option<Instant>,
    last_temp_c: Option<f32>,
}

impl Default for PawnIoClient {
    fn default() -> Self {
        Self::new()
    }
}

impl PawnIoClient {
    pub fn new() -> Self {
        Self {
            last_attempt: None,
            last_temp_c: None,
        }
    }

    pub fn poll_cpu_temp(&mut self) -> Option<f32> {
        let now = Instant::now();
        if let Some(prev) = self.last_attempt
            && self.last_temp_c.is_none()
            && now.duration_since(prev) < RETRY_BACKOFF
        {
            return None;
        }
        self.last_attempt = Some(now);
        let temp = read_helper_cpu_temp_once();
        self.last_temp_c = temp;
        temp
    }
}

fn read_helper_cpu_temp_once() -> Option<f32> {
    let wide = HSTRING::from(SENSOR_PIPE_NAME);
    // SAFETY: abertura somente leitura do pipe unidirecional do mesmo usuário.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()?;

    let mut buf = [0u8; READ_CAP];
    let mut read = 0u32;
    let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut read), None) }.is_ok();
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || read == 0 {
        return None;
    }
    let slice = &buf[..read as usize];
    let parsed: HelperPayload = serde_json::from_slice(slice).ok()?;
    parsed.cpu_temp_c.filter(|t| (-10.0..=135.0).contains(t))
}
