#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Ajudante mínimo elevado `rgb-ctrldeck-sensor-helper` — exclusivamente leitura de sensores via PawnIO.
//!
//! Segurança (Seções 3 e 9):
//! - Não executa comandos arbitrários nem carrega plugins externos.
//! - Não possui `.NET`.
//! - Pipe unidirecional `\\.\pipe\rgb-ctrldeck-sensors` (`PIPE_ACCESS_OUTBOUND`) com SDDL restrita ao
//!   usuário atual (`GR`), `SYSTEM` (`GA`) e `Administradores` (`GA`).
//! - Varredura SMBus estritamente somente leitura com bloqueio explícito em `0x50..=0x57`.

mod pawnio;

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_OUTBOUND, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use pawnio::{
    AMDFAMILY17_SHA256, PawnIoLib, SMBUSPIIX4_SHA256, default_modules_dir, load_verified_module,
};

const SENSOR_PIPE_NAME: &str = r"\\.\pipe\rgb-ctrldeck-sensors";

#[derive(Debug, Clone, Serialize)]
struct HelperReading {
    cpu_temp_c: Option<f32>,
    updated_ms: u64,
    pawnio_version: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct SmbusScanReport {
    controller_id: String,
    io_base: String,
    pci_ids: String,
    blocked_spd_range: &'static str,
    probed_range: &'static str,
    responding_addresses: Vec<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_modules_dir(args: &[String]) -> PathBuf {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == "--modules-dir" {
            return PathBuf::from(&args[i + 1]);
        }
        i += 1;
    }
    default_modules_dir()
}

fn read_with_cache(
    modules_dir: &std::path::Path,
    cached: &mut Option<(PawnIoLib, Vec<u8>, Option<String>)>,
) -> HelperReading {
    if cached.is_none() {
        let lib = match PawnIoLib::load_default() {
            Ok(l) => l,
            Err(e) => {
                return HelperReading {
                    cpu_temp_c: None,
                    updated_ms: now_ms(),
                    pawnio_version: None,
                    error: Some(e),
                };
            }
        };
        let ver = lib
            .version()
            .ok()
            .map(|v| format!("{}.{}.{}", (v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF));
        let blob = match load_verified_module(modules_dir, "AMDFamily17.bin", AMDFAMILY17_SHA256) {
            Ok(b) => b,
            Err(e) => {
                return HelperReading {
                    cpu_temp_c: None,
                    updated_ms: now_ms(),
                    pawnio_version: ver,
                    error: Some(e),
                };
            }
        };
        *cached = Some((lib, blob, ver));
    }

    let Some((lib, blob, ver)) = cached.as_ref() else {
        return HelperReading {
            cpu_temp_c: None,
            updated_ms: now_ms(),
            pawnio_version: None,
            error: Some("Cache PawnIO indisponível".to_string()),
        };
    };

    let session = match lib.open_session(blob) {
        Ok(s) => s,
        Err(e) => {
            return HelperReading {
                cpu_temp_c: None,
                updated_ms: now_ms(),
                pawnio_version: ver.clone(),
                error: Some(e),
            };
        }
    };
    match session.read_amd_zen_cpu_temp() {
        Ok(t) => HelperReading {
            cpu_temp_c: Some(t),
            updated_ms: now_ms(),
            pawnio_version: ver.clone(),
            error: None,
        },
        Err(e) => HelperReading {
            cpu_temp_c: None,
            updated_ms: now_ms(),
            pawnio_version: ver.clone(),
            error: Some(e),
        },
    }
}

fn read_once(modules_dir: &std::path::Path) -> HelperReading {
    let mut cached = None;
    read_with_cache(modules_dir, &mut cached)
}

fn run_smbus_scan(modules_dir: &std::path::Path) -> Result<SmbusScanReport, String> {
    let lib = PawnIoLib::load_default()?;
    let blob = load_verified_module(modules_dir, "SmbusPIIX4.bin", SMBUSPIIX4_SHA256)?;
    let session = lib.open_session(&blob)?;
    let (ctrl, io_base, pci_ids) = session.smbus_identity()?;

    let mut found = Vec::new();
    for addr in 0x70u8..=0x77u8 {
        if let Ok(Some(val)) = session.smbus_probe_read_only(addr) {
            found.push(format!("0x{addr:02X} (read=0x{val:02X})"));
        }
    }
    Ok(SmbusScanReport {
        controller_id: format!("0x{ctrl:X}"),
        io_base: format!("0x{io_base:X}"),
        pci_ids: format!("0x{pci_ids:016X}"),
        blocked_spd_range: "0x50..=0x57 (nunca acessado)",
        probed_range: "0x70..=0x77 (somente leitura)",
        responding_addresses: found,
    })
}

fn current_user_sid_string() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("OpenProcessToken falhou: {e}"))?;

    let mut size = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut size) };
    if (size as usize) < std::mem::size_of::<TOKEN_USER>() {
        unsafe {
            let _ = CloseHandle(token);
        }
        return Err("Buffer de TOKEN_USER inválido".to_string());
    }
    let words = (size as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buf = vec![0u64; words];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            size,
            &mut size,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
    }
    ok.map_err(|e| format!("GetTokenInformation falhou: {e}"))?;

    // SAFETY: `buf` é `Vec<u64>` (alinhamento >= align_of::<TOKEN_USER>()) e tem tamanho verificado.
    let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut str_sid = PWSTR::null();
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut str_sid) }
        .map_err(|e| format!("ConvertSidToStringSidW falhou: {e}"))?;
    let sid = unsafe { str_sid.to_string() }.unwrap_or_default();
    unsafe {
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(str_sid.0 as *mut c_void));
    }
    if sid.is_empty() {
        return Err("SID do usuário vazio".to_string());
    }
    Ok(sid)
}

fn create_outbound_sensor_pipe() -> Result<HANDLE, String> {
    let user_sid = current_user_sid_string()?;
    // DACL protegida (D:P): SYSTEM (GA), Administradores (GA), Usuário atual (GR - somente leitura).
    let sddl = format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;{user_sid})S:(ML;;NW;;;ME)");
    let sddl_w = HSTRING::from(sddl);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(|e| format!("SDDL do pipe falhou: {e}"))?;

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let name_w = HSTRING::from(SENSOR_PIPE_NAME);
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            512,
            0,
            1000,
            Some(&sa),
        )
    };
    unsafe {
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(sd.0));
    }
    if handle.is_invalid() {
        return Err("CreateNamedPipeW falhou para rgb-ctrldeck-sensors".to_string());
    }
    Ok(handle)
}

fn run_serve(modules_dir: PathBuf) -> Result<(), String> {
    let pipe = create_outbound_sensor_pipe()?;
    let initial = HelperReading {
        cpu_temp_c: None,
        updated_ms: now_ms(),
        pawnio_version: None,
        error: Some("Inicializando...".to_string()),
    };
    let shared = Arc::new(Mutex::new(initial));
    let shared_bg = Arc::clone(&shared);

    thread::spawn(move || {
        let mut cached = None;
        loop {
            let reading = read_with_cache(&modules_dir, &mut cached);
            if let Ok(mut guard) = shared_bg.lock() {
                *guard = reading;
            }
            thread::sleep(Duration::from_millis(1000));
        }
    });

    loop {
        let connected = unsafe { ConnectNamedPipe(pipe, None) };
        let ok = connected.is_ok()
            || connected.is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
        if ok {
            let payload = {
                let guard = shared.lock().ok();
                let mut line = guard
                    .and_then(|g| serde_json::to_string(&*g).ok())
                    .unwrap_or_else(|| "{}".to_string());
                line.push('\n');
                line
            };
            let mut written = 0u32;
            let _ = unsafe { WriteFile(pipe, Some(payload.as_bytes()), Some(&mut written), None) };
            let _ = unsafe { FlushFileBuffers(pipe) };
            let _ = unsafe { DisconnectNamedPipe(pipe) };
        } else {
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let modules_dir = parse_modules_dir(&args);

    if args.iter().any(|a| a == "--scan-smbus") {
        match run_smbus_scan(&modules_dir) {
            Ok(report) => println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
            ),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }

    if args.iter().any(|a| a == "--once") {
        let reading = read_once(&modules_dir);
        println!(
            "{}",
            serde_json::to_string_pretty(&reading).unwrap_or_else(|_| "{}".to_string())
        );
        return;
    }

    if let Err(e) = run_serve(modules_dir) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::pawnio::{check_smbus_addr_allowed, decode_amd_zen_tctl, sha256_hex_upper};

    #[test]
    fn amd_zen_tctl_decode_normal_and_range_sel() {
        // 50.0°C sem bit 19: 50 / 0.125 = 400
        let raw = 400u32 << 21;
        assert!((decode_amd_zen_tctl(raw).unwrap() - 50.0).abs() < 0.01);
        // Com bit 19 (range_sel = -49°C): 400 * 0.125 - 49 = 1.0°C
        let raw_neg = (400u32 << 21) | (1 << 19);
        assert!((decode_amd_zen_tctl(raw_neg).unwrap() - 1.0).abs() < 0.01);
        // Fora da faixa -> None
        assert!(decode_amd_zen_tctl(2000u32 << 21).is_none());
    }

    #[test]
    fn smbus_blocks_spd_range() {
        for addr in 0x50u8..=0x57u8 {
            assert!(check_smbus_addr_allowed(addr).is_err());
        }
        for addr in 0x70u8..=0x77u8 {
            assert!(check_smbus_addr_allowed(addr).is_ok());
        }
        assert!(check_smbus_addr_allowed(0x20).is_err());
    }

    #[test]
    fn sha256_matches_known_vector() {
        let h = sha256_hex_upper(b"abc").unwrap();
        assert_eq!(
            h,
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        );
    }
}
