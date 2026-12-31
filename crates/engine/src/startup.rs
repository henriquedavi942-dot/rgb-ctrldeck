//! Gerenciamento opt-in de inicialização com o Windows em `HKCU\...\Run\RGBCtrlDeck`.
//! Só escreve no registro quando o usuário ativa explicitamente pela interface.

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY_PATH: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE_NAME: PCWSTR = w!("RGBCtrlDeck");
const LEGACY_VALUE_NAME: PCWSTR = w!("RGB95");

struct OwnedHkey(HKEY);

impl Drop for OwnedHkey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: handle válido retornado por RegOpenKeyExW.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn is_startup_enabled() -> bool {
    let mut hkey = HKEY::default();
    // SAFETY: leitura simples em HKCU Run.
    let opened =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_READ, &mut hkey).is_ok() };
    if !opened {
        return false;
    }
    let _guard = OwnedHkey(hkey);
    let mut size: u32 = 0;
    unsafe {
        RegQueryValueExW(hkey, VALUE_NAME, None, None, None, Some(&mut size)).is_ok()
            || RegQueryValueExW(hkey, LEGACY_VALUE_NAME, None, None, None, Some(&mut size)).is_ok()
    }
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let mut hkey = HKEY::default();
    unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_SET_VALUE, &mut hkey)
            .ok()
            .map_err(|e| format!("Falha ao abrir chave Run do usuário: {e}"))?;
    }
    let _guard = OwnedHkey(hkey);

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Falha ao localizar rgb-ctrldeck-engine.exe: {e}"))?;
        let quoted = format!("\"{}\"", exe.display());
        let wide: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes =
            unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
        unsafe {
            RegSetValueExW(hkey, VALUE_NAME, 0, REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("Falha ao registrar inicialização: {e}"))?;
            let _ = RegDeleteValueW(hkey, LEGACY_VALUE_NAME);
        }
    } else {
        unsafe {
            let _ = RegDeleteValueW(hkey, VALUE_NAME);
            let _ = RegDeleteValueW(hkey, LEGACY_VALUE_NAME);
        }
    }
    Ok(())
}
