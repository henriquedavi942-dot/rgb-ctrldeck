//! Wrapper mínimo e estritamente somente leitura sobre `PawnIOLib.dll` (`C:\Program Files\PawnIO`).
//!
//! Invariantes de segurança:
//! - Carrega `PawnIOLib.dll` exclusivamente do caminho fixo em `Program Files\PawnIO` com
//!   `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`.
//! - Carrega somente os dois módulos oficiais assinados (`AMDFamily17.bin` e `SmbusPIIX4.bin`,
//!   `namazso/PawnIO.Modules` v0.2.12, LGPL-2.1-or-later) após conferir SHA-256 fixado em código.
//! - Zero caminhos de escrita em MSR ou SMBus; faixa SPD `0x50..=0x57` bloqueada explicitamente.

use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptHash,
    BCryptOpenAlgorithmProvider,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::{HRESULT, HSTRING, PCSTR, PCWSTR};

pub const PAWNIO_DLL_PATH: &str = r"C:\Program Files\PawnIO\PawnIOLib.dll";

/// SHA-256 oficial de `AMDFamily17.bin` (`namazso/PawnIO.Modules` v0.2.12, LGPL-2.1-or-later).
pub const AMDFAMILY17_SHA256: &str =
    "DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91";
/// SHA-256 oficial de `SmbusPIIX4.bin` (`namazso/PawnIO.Modules` v0.2.12, LGPL-2.1-or-later).
pub const SMBUSPIIX4_SHA256: &str =
    "91F9B4B1C39E3D399CE48477A89D8F6BD3E58A2241064A4DAEC3A1513DFF56E5";

const SMN_THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const I2C_SMBUS_READ: u64 = 1;
const I2C_SMBUS_BYTE: u64 = 1;

type PawnIoVersionFn = unsafe extern "system" fn(version: *mut u32) -> HRESULT;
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

pub struct PawnIoLib {
    _module: windows::Win32::Foundation::HMODULE,
    f_version: PawnIoVersionFn,
    f_open: PawnIoOpenFn,
    f_load: PawnIoLoadFn,
    f_execute: PawnIoExecuteFn,
    f_close: PawnIoCloseFn,
}

impl PawnIoLib {
    pub fn load_default() -> Result<Self, String> {
        let path = Path::new(PAWNIO_DLL_PATH);
        if !path.is_file() {
            return Err(format!("PawnIOLib.dll não encontrada em {PAWNIO_DLL_PATH}"));
        }
        let wide = HSTRING::from(PAWNIO_DLL_PATH);
        // SAFETY: caminho fixo e flags seguras que impedem DLL hijacking fora de Program Files/System32.
        let module = unsafe {
            LoadLibraryExW(
                PCWSTR(wide.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| format!("Falha ao carregar PawnIOLib.dll: {e}"))?;

        unsafe fn sym<T: Copy>(
            m: windows::Win32::Foundation::HMODULE,
            name: &CStr,
        ) -> Result<T, String> {
            let p = unsafe { GetProcAddress(m, PCSTR(name.as_ptr() as *const u8)) }
                .ok_or_else(|| format!("Símbolo ausente em PawnIOLib.dll: {:?}", name))?;
            Ok(unsafe { std::mem::transmute_copy::<_, T>(&p) })
        }

        // SAFETY: assinaturas validadas contra `C:\Program Files\PawnIO\PawnIOLib.h`.
        unsafe {
            Ok(Self {
                _module: module,
                f_version: sym(module, c"pawnio_version")?,
                f_open: sym(module, c"pawnio_open")?,
                f_load: sym(module, c"pawnio_load")?,
                f_execute: sym(module, c"pawnio_execute")?,
                f_close: sym(module, c"pawnio_close")?,
            })
        }
    }

    pub fn version(&self) -> Result<u32, String> {
        let mut v = 0u32;
        let hr = unsafe { (self.f_version)(&mut v) };
        if hr.is_ok() {
            Ok(v)
        } else {
            Err(format!("pawnio_version falhou: 0x{:08X}", hr.0 as u32))
        }
    }

    pub fn open_session<'a>(&'a self, module_bytes: &[u8]) -> Result<PawnIoSession<'a>, String> {
        let mut handle = HANDLE::default();
        let hr = unsafe { (self.f_open)(&mut handle) };
        if hr.is_err() || handle.is_invalid() {
            return Err(format!(
                "pawnio_open falhou (requer Administrador / driver ativo): 0x{:08X}",
                hr.0 as u32
            ));
        }
        let session = PawnIoSession { lib: self, handle };
        let lhr =
            unsafe { (self.f_load)(session.handle, module_bytes.as_ptr(), module_bytes.len()) };
        if lhr.is_err() {
            return Err(format!("pawnio_load falhou: 0x{:08X}", lhr.0 as u32));
        }
        Ok(session)
    }
}

impl Drop for PawnIoLib {
    fn drop(&mut self) {
        if !self._module.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self._module);
            }
        }
    }
}

pub struct PawnIoSession<'a> {
    lib: &'a PawnIoLib,
    handle: HANDLE,
}

impl PawnIoSession<'_> {
    pub fn execute(
        &self,
        fn_name: &CStr,
        input: &[u64],
        output: &mut [u64],
    ) -> Result<usize, String> {
        let mut ret_size = 0usize;
        let hr = unsafe {
            (self.lib.f_execute)(
                self.handle,
                PCSTR(fn_name.as_ptr() as *const u8),
                if input.is_empty() {
                    std::ptr::null()
                } else {
                    input.as_ptr()
                },
                input.len(),
                if output.is_empty() {
                    std::ptr::null_mut()
                } else {
                    output.as_mut_ptr()
                },
                output.len(),
                &mut ret_size,
            )
        };
        if hr.is_err() {
            return Err(format!(
                "pawnio_execute({:?}) falhou: 0x{:08X}",
                fn_name, hr.0 as u32
            ));
        }
        Ok(ret_size)
    }

    /// Lê a temperatura Tctl do Ryzen Zen 4 (SMN `0x00059800`) sob mutex `Global\Access_PCI`.
    pub fn read_amd_zen_cpu_temp(&self) -> Result<f32, String> {
        let _guard = NamedMutexGuard::acquire(r"Global\Access_PCI", 100)?;
        let mut out = [0u64; 1];
        let written = self.execute(c"ioctl_read_smn", &[SMN_THM_TCON_CUR_TMP], &mut out)?;
        if written < 1 {
            return Err("ioctl_read_smn retornou 0 valores".to_string());
        }
        decode_amd_zen_tctl(out[0] as u32)
            .ok_or_else(|| format!("Valor térmico Tctl fora da faixa: 0x{:08X}", out[0] as u32))
    }

    /// Identifica o controlador SMBus PIIX4 (somente leitura).
    pub fn smbus_identity(&self) -> Result<(u64, u64, u64), String> {
        let mut out = [0u64; 3];
        let written = self.execute(c"ioctl_identity", &[], &mut out)?;
        if written < 3 {
            return Err("ioctl_identity retornou menos de 3 campos".to_string());
        }
        Ok((out[0], out[1], out[2]))
    }

    /// Varredura estritamente SOMENTE LEITURA de um endereço SMBus (`0x70..=0x77`).
    /// Bloqueia explicitamente qualquer acesso à faixa SPD `0x50..=0x57`.
    pub fn smbus_probe_read_only(&self, addr: u8) -> Result<Option<u8>, String> {
        check_smbus_addr_allowed(addr)?;
        let _guard = NamedMutexGuard::acquire(r"Global\Access_SMBUS.HTP.Method", 200)?;
        // in = [address, read_write=READ(1), command=0, protocol=I2C_SMBUS_BYTE(1)]
        let input = [u64::from(addr), I2C_SMBUS_READ, 0u64, I2C_SMBUS_BYTE];
        let mut out = [0u64; 5];
        match self.execute(c"ioctl_smbus_xfer", &input, &mut out) {
            Ok(n) if n >= 1 => Ok(Some((out[0] & 0xFF) as u8)),
            Ok(_) => Ok(None),
            Err(_) => Ok(None),
        }
    }
}

impl Drop for PawnIoSession<'_> {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = (self.lib.f_close)(self.handle);
            }
        }
    }
}

struct NamedMutexGuard(HANDLE);

impl NamedMutexGuard {
    fn acquire(name: &str, timeout_ms: u32) -> Result<Self, String> {
        let wide = HSTRING::from(name);
        let h = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
            .map_err(|e| format!("Falha ao abrir mutex {name}: {e}"))?;
        let wait = unsafe { WaitForSingleObject(h, timeout_ms) };
        if wait == WAIT_OBJECT_0 || wait.0 == 0x80
        /* WAIT_ABANDONED */
        {
            Ok(Self(h))
        } else {
            unsafe {
                let _ = CloseHandle(h);
            }
            if wait == WAIT_TIMEOUT {
                Err(format!("Timeout ao aguardar mutex {name}"))
            } else {
                Err(format!("Erro ao aguardar mutex {name}: {}", wait.0))
            }
        }
    }
}

impl Drop for NamedMutexGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Bloqueia explicitamente a faixa SPD `0x50..=0x57` e restringe a varredura à faixa RGB de DIMMs.
pub fn check_smbus_addr_allowed(addr: u8) -> Result<(), String> {
    if (0x50..=0x57).contains(&addr) {
        return Err(format!(
            "Bloqueado por segurança: endereço SPD 0x{addr:02X}"
        ));
    }
    if !(0x70..=0x77).contains(&addr) {
        return Err(format!(
            "Endereço SMBus 0x{addr:02X} fora da faixa permitida (0x70..=0x77)"
        ));
    }
    Ok(())
}

/// Decodifica o registro `THM_TCON_CUR_TMP` (`SMN 0x00059800`) para AMD Family 17h–1Ah (k10temp).
pub fn decode_amd_zen_tctl(raw: u32) -> Option<f32> {
    let raw_temp = ((raw >> 21) & 0x7FF) as f32 * 0.125;
    let range_sel = (raw & (1 << 19)) != 0;
    let temp = if range_sel { raw_temp - 49.0 } else { raw_temp };
    if (-10.0..=135.0).contains(&temp) {
        Some(temp)
    } else {
        None
    }
}

pub fn default_modules_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("RGBCtrlDeck").join("pawnio")
}

/// Lê e valida um módulo PawnIO `.bin` contra o SHA-256 oficial fixado em compilação.
pub fn load_verified_module(
    dir: &Path,
    filename: &str,
    expected_sha256: &str,
) -> Result<Vec<u8>, String> {
    let full = dir.join(filename);
    let bytes =
        std::fs::read(&full).map_err(|e| format!("Falha ao ler módulo {}: {e}", full.display()))?;
    if bytes.len() > 256 * 1024 {
        return Err(format!("Módulo {filename} excede 256 KB"));
    }
    let got = sha256_hex_upper(&bytes)?;
    if !got.eq_ignore_ascii_case(expected_sha256) {
        return Err(format!(
            "SHA-256 inválido para {filename}: obtido {got}, esperado {expected_sha256}"
        ));
    }
    Ok(bytes)
}

/// SHA-256 nativo do Windows CNG (`BCryptHash`), sem crates externos de criptografia.
pub fn sha256_hex_upper(data: &[u8]) -> Result<String, String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    let st = unsafe {
        BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, None, Default::default())
    };
    if st.is_err() {
        return Err(format!(
            "BCryptOpenAlgorithmProvider falhou: 0x{:08X}",
            st.0 as u32
        ));
    }
    let mut digest = [0u8; 32];
    let hst = unsafe { BCryptHash(alg, None, data, &mut digest) };
    unsafe {
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
    }
    if hst.is_err() {
        return Err(format!("BCryptHash falhou: 0x{:08X}", hst.0 as u32));
    }
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02X}"));
    }
    Ok(hex)
}

/// Mantém referência para evitar warning de cast não usado em plataformas futuras.
#[allow(dead_code)]
fn _unused_marker(_: *const c_char, _: *mut c_void) {}
