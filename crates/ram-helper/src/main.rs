#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Ajudante isolado mínimo `rgb-ctrldeck-ram-helper` para controle **somente volátil** de RAM RGB
//! ENE SMBus (`0x70..=0x77`, ex.: Asgard Valkyrie DDR5 em `0x71`/`0x73`) via PawnIO `SmbusPIIX4.bin`.
//!
//! Segurança inviolável:
//! - Carrega `PawnIOLib.dll` exclusivamente de `C:\Program Files\PawnIO\PawnIOLib.dll` com
//!   `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` e `Drop -> FreeLibrary`.
//! - Verifica SHA-256 oficial de `SmbusPIIX4.bin` (CNG `BCryptHash`) antes de `pawnio_load`.
//! - Bloqueia explicitamente `0x50..=0x57` (SPD) e nunca grava `0xAA` (flash/EEPROM).
//! - Pipe endurecido `\\.\pipe\rgb-ctrldeck-ram` (`D:P`, `FILE_FLAG_FIRST_PIPE_INSTANCE`,
//!   `PIPE_REJECT_REMOTE_CLIENTS`), aceitando exclusivamente cores RGB (limite 2 KB).

use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rgb_ctrldeck_core::Rgb;
use rgb_ctrldeck_devices::ene_dram::{
    EneDramController, EneSmbusTransport, EneStickInfo, probe_ene_stick, validate_ene_dram_addr,
};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, FreeLibrary, HANDLE, HLOCAL, HMODULE, LocalFree,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptHash,
    BCryptOpenAlgorithmProvider,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};
use windows::core::{HRESULT, HSTRING, PCSTR, PCWSTR, PWSTR};

const PAWNIO_DLL_PATH: &str = r"C:\Program Files\PawnIO\PawnIOLib.dll";
const SMBUSPIIX4_SHA256: &str = "91F9B4B1C39E3D399CE48477A89D8F6BD3E58A2241064A4DAEC3A1513DFF56E5";
const RAM_PIPE_NAME: &str = r"\\.\pipe\rgb-ctrldeck-ram";
const MAX_CMD_BYTES: usize = 2048;

const I2C_SMBUS_READ: u64 = 1;
const I2C_SMBUS_WRITE: u64 = 0;
const I2C_SMBUS_BYTE_DATA: u64 = 2;
const I2C_SMBUS_WORD_DATA: u64 = 3;
const I2C_SMBUS_BLOCK_DATA: u64 = 5;
const I2C_SMBUS_BLOCK_MAX: usize = 32;
/// `SleepMode_AlwaysSleep` (`sleepmode.inc` do `PawnIO.Modules`): usa sleep cooperativo
/// no kernel em vez de busy-spin (`KeStallExecutionProcessor`), evitando travamento do mouse.
const SLEEP_MODE_ALWAYS_SLEEP: u64 = 2;

type PawnIoOpenFn = unsafe extern "system" fn(handle: *mut HANDLE) -> HRESULT;
type PawnIoLoadFn =
    unsafe extern "system" fn(handle: HANDLE, blob: *const u8, size: usize) -> HRESULT;
type PawnIoExecuteFn = unsafe extern "system" fn(
    handle: HANDLE,
    name: PCSTR,
    input: *const u64,
    in_size: usize,
    output: *mut u64,
    out_size: usize,
    return_size: *mut usize,
) -> HRESULT;
type PawnIoCloseFn = unsafe extern "system" fn(handle: HANDLE) -> HRESULT;

struct PawnIoLib {
    module: HMODULE,
    f_open: PawnIoOpenFn,
    f_load: PawnIoLoadFn,
    f_execute: PawnIoExecuteFn,
    f_close: PawnIoCloseFn,
}

impl PawnIoLib {
    fn load_default() -> Result<Self, String> {
        if !Path::new(PAWNIO_DLL_PATH).is_file() {
            return Err(format!("PawnIOLib.dll não encontrada em {PAWNIO_DLL_PATH}"));
        }
        let wide = HSTRING::from(PAWNIO_DLL_PATH);
        let module = unsafe {
            LoadLibraryExW(
                PCWSTR(wide.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| format!("Falha ao carregar PawnIOLib.dll: {e}"))?;

        struct ModuleGuard(HMODULE);
        impl Drop for ModuleGuard {
            fn drop(&mut self) {
                if !self.0.is_invalid() {
                    unsafe {
                        let _ = FreeLibrary(self.0);
                    }
                }
            }
        }
        let guard = ModuleGuard(module);

        unsafe fn sym<T: Copy>(m: HMODULE, name: &CStr) -> Result<T, String> {
            let p = unsafe { GetProcAddress(m, PCSTR(name.as_ptr() as *const u8)) }
                .ok_or_else(|| format!("Símbolo ausente em PawnIOLib.dll: {:?}", name))?;
            Ok(unsafe { std::mem::transmute_copy::<_, T>(&p) })
        }

        let lib = unsafe {
            Self {
                module: guard.0,
                f_open: sym(guard.0, c"pawnio_open")?,
                f_load: sym(guard.0, c"pawnio_load")?,
                f_execute: sym(guard.0, c"pawnio_execute")?,
                f_close: sym(guard.0, c"pawnio_close")?,
            }
        };
        std::mem::forget(guard);
        Ok(lib)
    }

    fn open_session<'a>(&'a self, blob: &[u8]) -> Result<Piix4Session<'a>, String> {
        let mut handle = HANDLE::default();
        let hr = unsafe { (self.f_open)(&mut handle) };
        if hr.is_err() || handle.is_invalid() {
            return Err(format!("pawnio_open falhou: 0x{:08X}", hr.0 as u32));
        }
        let session = Piix4Session { lib: self, handle };
        let lhr = unsafe { (self.f_load)(session.handle, blob.as_ptr(), blob.len()) };
        if lhr.is_err() {
            return Err(format!("pawnio_load falhou: 0x{:08X}", lhr.0 as u32));
        }
        // Ativa `SleepMode_AlwaysSleep` se o módulo exportar `ioctl_set_sleep_mode` (SmbusPIIX4.bin).
        let sleep_in = [SLEEP_MODE_ALWAYS_SLEEP];
        let mut written = 0usize;
        // SAFETY: handle válido e recém-carregado; `sleep_in` tem 1 `u64` e `output` é nulo com tamanho 0.
        let _ = unsafe {
            (self.f_execute)(
                session.handle,
                PCSTR(c"ioctl_set_sleep_mode".as_ptr() as *const u8),
                sleep_in.as_ptr(),
                sleep_in.len(),
                std::ptr::null_mut(),
                0,
                &mut written,
            )
        };
        Ok(session)
    }
}

impl Drop for PawnIoLib {
    fn drop(&mut self) {
        if !self.module.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

struct Piix4Session<'a> {
    lib: &'a PawnIoLib,
    handle: HANDLE,
}

impl Piix4Session<'_> {
    fn xfer(&self, input: &[u64], output: &mut [u64]) -> Result<usize, String> {
        let mut written = 0usize;
        let hr = unsafe {
            (self.lib.f_execute)(
                self.handle,
                PCSTR(c"ioctl_smbus_xfer".as_ptr() as *const u8),
                input.as_ptr(),
                input.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        };
        if hr.is_err() {
            return Err(format!("ioctl_smbus_xfer falhou: 0x{:08X}", hr.0 as u32));
        }
        Ok(written)
    }
}

impl Drop for Piix4Session<'_> {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = (self.lib.f_close)(self.handle);
            }
        }
    }
}

impl EneSmbusTransport for Piix4Session<'_> {
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        let input = [
            u64::from(addr),
            I2C_SMBUS_WRITE,
            u64::from(command),
            I2C_SMBUS_WORD_DATA,
            u64::from(value),
        ];
        let mut out = [0u64; 1];
        self.xfer(&input, &mut out).map(|_| ())
    }

    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8, String> {
        validate_ene_dram_addr(addr)?;
        let input = [
            u64::from(addr),
            I2C_SMBUS_READ,
            u64::from(command),
            I2C_SMBUS_BYTE_DATA,
        ];
        let mut out = [0u64; 2];
        let n = self.xfer(&input, &mut out)?;
        if n >= 1 {
            Ok((out[0] & 0xFF) as u8)
        } else {
            Err("Leitura SMBus retornou vazio".to_string())
        }
    }

    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        let input = [
            u64::from(addr),
            I2C_SMBUS_WRITE,
            u64::from(command),
            I2C_SMBUS_BYTE_DATA,
            u64::from(value),
        ];
        let mut out = [0u64; 1];
        self.xfer(&input, &mut out).map(|_| ())
    }

    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        if data.is_empty() || data.len() > I2C_SMBUS_BLOCK_MAX {
            return Err(format!(
                "Bloco SMBus inválido: {} bytes (esperado 1..={I2C_SMBUS_BLOCK_MAX})",
                data.len()
            ));
        }
        // Conforme `SmbusPIIX4.p`: `unpack_bytes_le(in, in_data, 33, 4 * 8, 0)`
        // onde `in_data[0]` é o comprimento e `in_data[1..=len]` são os bytes.
        let mut raw = [0u8; 40];
        raw[0] = data.len() as u8;
        raw[1..1 + data.len()].copy_from_slice(data);
        let cell = |idx: usize| -> u64 {
            let start = idx * 8;
            let mut b = [0u8; 8];
            b.copy_from_slice(&raw[start..start + 8]);
            u64::from_le_bytes(b)
        };
        let input = [
            u64::from(addr),
            I2C_SMBUS_WRITE,
            u64::from(command),
            I2C_SMBUS_BLOCK_DATA,
            cell(0),
            cell(1),
            cell(2),
            cell(3),
            cell(4),
        ];
        let mut out = [0u64; 1];
        self.xfer(&input, &mut out).map(|_| ())
    }
}

struct SmbusMutex(HANDLE);

impl SmbusMutex {
    fn acquire() -> Result<Self, String> {
        let name = HSTRING::from(r"Global\Access_SMBUS.HTP.Method");
        let h = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .map_err(|e| format!("Falha ao abrir mutex SMBus: {e}"))?;
        let wait = unsafe { WaitForSingleObject(h, 250) };
        if wait == WAIT_OBJECT_0 || wait.0 == 0x80 {
            Ok(Self(h))
        } else {
            unsafe {
                let _ = CloseHandle(h);
            }
            if wait == WAIT_TIMEOUT {
                Err("Timeout aguardando mutex SMBus".to_string())
            } else {
                Err("Erro aguardando mutex SMBus".to_string())
            }
        }
    }
}

impl Drop for SmbusMutex {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

fn sha256_hex_upper(data: &[u8]) -> Result<String, String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    let st = unsafe {
        BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, None, Default::default())
    };
    if st.is_err() {
        return Err(format!(
            "BCryptOpenAlgorithmProvider: 0x{:08X}",
            st.0 as u32
        ));
    }
    let mut digest = [0u8; 32];
    let hst = unsafe { BCryptHash(alg, None, data, &mut digest) };
    unsafe {
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
    }
    if hst.is_err() {
        return Err(format!("BCryptHash: 0x{:08X}", hst.0 as u32));
    }
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02X}"));
    }
    Ok(hex)
}

fn load_verified_piix4() -> Result<Vec<u8>, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let path = base
        .join("RGBCtrlDeck")
        .join("pawnio")
        .join("SmbusPIIX4.bin");
    let bytes =
        std::fs::read(&path).map_err(|e| format!("Falha ao ler {}: {e}", path.display()))?;
    if bytes.len() > 256 * 1024 {
        return Err("SmbusPIIX4.bin excede 256 KB".to_string());
    }
    let got = sha256_hex_upper(&bytes)?;
    if !got.eq_ignore_ascii_case(SMBUSPIIX4_SHA256) {
        return Err(format!("SHA-256 inválido para SmbusPIIX4.bin: {got}"));
    }
    Ok(bytes)
}

fn current_user_sid_string() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("OpenProcessToken: {e}"))?;
    let mut size = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut size) };
    if (size as usize) < std::mem::size_of::<TOKEN_USER>() {
        unsafe {
            let _ = CloseHandle(token);
        }
        return Err("Buffer TOKEN_USER inválido".to_string());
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
    ok.map_err(|e| format!("GetTokenInformation: {e}"))?;
    let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut str_sid = PWSTR::null();
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut str_sid) }
        .map_err(|e| format!("ConvertSidToStringSidW: {e}"))?;
    let sid = unsafe { str_sid.to_string() }.unwrap_or_default();
    unsafe {
        let _ = LocalFree(HLOCAL(str_sid.0 as *mut c_void));
    }
    if sid.is_empty() {
        return Err("SID vazio".to_string());
    }
    Ok(sid)
}

fn create_ram_pipe() -> Result<HANDLE, String> {
    let sid = current_user_sid_string()?;
    let sddl = format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{sid})S:(ML;;NW;;;ME)");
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
    .map_err(|e| format!("SDDL falhou: {e}"))?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let name_w = HSTRING::from(RAM_PIPE_NAME);
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1024,
            MAX_CMD_BYTES as u32,
            1000,
            Some(&sa),
        )
    };
    unsafe {
        let _ = LocalFree(HLOCAL(sd.0));
    }
    if handle.is_invalid() {
        return Err("CreateNamedPipeW falhou para rgb-ctrldeck-ram".to_string());
    }
    Ok(handle)
}

#[derive(Debug, Deserialize)]
struct RamCommand {
    colors: Vec<[u8; 3]>,
}

#[derive(Debug, Serialize)]
struct RamStatus {
    sticks: Vec<EneStickInfo>,
    packets_sent: u64,
    error: Option<String>,
}

fn probe_all(session: &mut Piix4Session<'_>) -> Vec<EneStickInfo> {
    let mut found = Vec::new();
    let Ok(_guard) = SmbusMutex::acquire() else {
        return found;
    };
    for addr in 0x70u8..=0x77u8 {
        if let Ok(Some(info)) = probe_ene_stick(session, addr) {
            found.push(info);
        }
    }
    found
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lib = match PawnIoLib::load_default() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let blob = match load_verified_piix4() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let mut session = match lib.open_session(&blob) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let sticks = probe_all(&mut session);
    if args.iter().any(|a| a == "--probe") {
        let out = serde_json::to_string_pretty(&sticks).unwrap_or_else(|_| "[]".to_string());
        println!("{out}");
        return;
    }

    let mut ctrls: Vec<EneDramController> =
        sticks.into_iter().map(EneDramController::new).collect();
    let pipe = match create_ram_pipe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    loop {
        let conn = unsafe { ConnectNamedPipe(pipe, None) };
        let ok = conn.is_ok() || conn.is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
        if !ok {
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let mut buf = [0u8; MAX_CMD_BYTES];
        let mut read = 0u32;
        let mut err_msg = None;
        if unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut read), None) }.is_ok() && read > 0 {
            if let Ok(cmd) = serde_json::from_slice::<RamCommand>(&buf[..read as usize]) {
                if !cmd.colors.is_empty() {
                    let rgbs: Vec<Rgb> = cmd
                        .colors
                        .iter()
                        .take(16)
                        .map(|c| Rgb::new(c[0], c[1], c[2]))
                        .collect();
                    for (idx, ctrl) in ctrls.iter_mut().enumerate() {
                        if idx > 0 {
                            thread::sleep(Duration::from_millis(1));
                        }
                        if let Ok(_guard) = SmbusMutex::acquire()
                            && let Err(e) = ctrl.set_colors_direct(&mut session, &rgbs)
                        {
                            err_msg = Some(e);
                        }
                    }
                }
            } else {
                err_msg = Some("Comando JSON inválido".to_string());
            }
        }
        let status = RamStatus {
            sticks: ctrls.iter().map(|c| c.info.clone()).collect(),
            packets_sent: ctrls.iter().map(|c| c.packets_sent).sum(),
            error: err_msg,
        };
        let mut line = serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_string());
        line.push('\n');
        let mut written = 0u32;
        let _ = unsafe { WriteFile(pipe, Some(line.as_bytes()), Some(&mut written), None) };
        let _ = unsafe { FlushFileBuffers(pipe) };
        let _ = unsafe { DisconnectNamedPipe(pipe) };
    }
}
