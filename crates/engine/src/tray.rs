//! Janela oculta Win32 + ícone na bandeja + notificações de bloqueio/suspensão.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use rgb_ctrldeck_core::{EffectKind, Rgb};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, HICON, IDI_APPLICATION, LoadIconW, MF_CHECKED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetMenuDefaultItem, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu,
    TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::logger::RollingLogger;
use crate::worker::EngineState;

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_TRAY_QUIT: u32 = WM_APP + 2;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;
const PBT_APMSUSPEND: usize = 4;
const PBT_APMRESUMEAUTOMATIC: usize = 18;

const CMD_OPEN_UI: usize = 1001;
const CMD_TOGGLE_LIGHTS: usize = 1002;
const CMD_TOGGLE_NIGHT: usize = 1003;
const CMD_RECONNECT: usize = 1004;
const CMD_EXIT: usize = 1099;

const CMD_FALLBACK_STRIMER: usize = 1101;
const CMD_FALLBACK_YELLOW: usize = 1102;
const CMD_FALLBACK_RAINBOW: usize = 1103;

const CMD_BRIGHT_100: usize = 1201;
const CMD_BRIGHT_75: usize = 1202;
const CMD_BRIGHT_50: usize = 1203;
const CMD_BRIGHT_25: usize = 1204;
const CMD_BRIGHT_10: usize = 1205;

const CMD_LCD_DASHBOARD: usize = 1301;
const CMD_LCD_BRIGHT_100: usize = 1310;
const CMD_LCD_BRIGHT_80: usize = 1311;
const CMD_LCD_BRIGHT_40: usize = 1312;
const CMD_LCD_BRIGHT_0: usize = 1313;

const CMD_PROFILE_BASE: usize = 2000;
const MAX_TRAY_PROFILES: usize = 16;

const HOTKEY_TOGGLE_LIGHTS: i32 = 1;
const HOTKEY_TOGGLE_NIGHT: i32 = 2;

const LED_BRIGHT_PRESETS: &[(usize, u8, &str)] = &[
    (CMD_BRIGHT_100, 100, "100%"),
    (CMD_BRIGHT_75, 75, "75%"),
    (CMD_BRIGHT_50, 50, "50%"),
    (CMD_BRIGHT_25, 25, "25%"),
    (CMD_BRIGHT_10, 10, "10%"),
];

const LCD_BRIGHT_PRESETS: &[(usize, u8, &str)] = &[
    (CMD_LCD_BRIGHT_100, 100, "Brilho LCD 100%"),
    (CMD_LCD_BRIGHT_80, 80, "Brilho LCD 80%"),
    (CMD_LCD_BRIGHT_40, 40, "Brilho LCD 40%"),
    (CMD_LCD_BRIGHT_0, 0, "Apagar Tela (0%)"),
];

struct TrayContext {
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
}

static TRAY_CTX: OnceLock<TrayContext> = OnceLock::new();

pub(crate) fn format_tray_header(version: &str, online: u8, total: u8) -> String {
    format!("RGB CtrlDeck v{version}  •  {online}/{total} online")
}

pub(crate) fn profile_cmd_index(cmd: usize) -> Option<usize> {
    if (CMD_PROFILE_BASE..CMD_PROFILE_BASE + MAX_TRAY_PROFILES).contains(&cmd) {
        Some(cmd - CMD_PROFILE_BASE)
    } else {
        None
    }
}

pub(crate) fn brightness_from_cmd(cmd: usize) -> Option<u8> {
    LED_BRIGHT_PRESETS
        .iter()
        .find(|(id, _, _)| *id == cmd)
        .map(|(_, pct, _)| *pct)
}

pub(crate) fn lcd_brightness_from_cmd(cmd: usize) -> Option<u8> {
    LCD_BRIGHT_PRESETS
        .iter()
        .find(|(id, _, _)| *id == cmd)
        .map(|(_, pct, _)| *pct)
}

pub fn run_tray_loop(
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
    tray_hwnd: Arc<std::sync::atomic::AtomicUsize>,
) {
    let _ = TRAY_CTX.set(TrayContext {
        state: state.clone(),
        logger: logger.clone(),
        stop_flag: stop_flag.clone(),
    });

    let class_name = w!("RGBCtrlDeck_HiddenTrayWindow");

    // SAFETY: chamadas padrão de registro e criação de janela oculta Win32.
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("RGB CtrlDeck Engine"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .unwrap_or_default();

        if hwnd.0.is_null() {
            logger.log("ERROR", "Falha ao criar janela oculta da bandeja");
            stop_flag.store(true, Ordering::Relaxed);
            state.notify_all();
            return;
        }

        // Publica o HWND imediatamente para que IpcRequest::Shutdown consiga fechar a bandeja.
        tray_hwnd.store(hwnd.0 as usize, Ordering::Release);

        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        // Atalhos globais: Ctrl+Alt+L (alternar luzes) e Ctrl+Alt+N (alternar modo noturno).
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_TOGGLE_LIGHTS,
            MOD_CONTROL | MOD_ALT,
            b'L' as u32,
        );
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_TOGGLE_NIGHT,
            MOD_CONTROL | MOD_ALT,
            b'N' as u32,
        );

        // MAKEINTRESOURCEW(1): recurso de ícone #1 embutido via assets/brand/app.rc.
        #[allow(clippy::manual_dangling_ptr)]
        let icon_res = PCWSTR(1usize as *const u16);
        let icon: HICON = LoadIconW(hinstance, icon_res)
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();
        let mut tip = [0u16; 128];
        let text = format!("RGB CtrlDeck v{}", env!("CARGO_PKG_VERSION"));
        for (i, ch) in text.encode_utf16().take(127).enumerate() {
            tip[i] = ch;
        }

        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            szTip: tip,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg = MSG::default();
        // Checa `.0 > 0` para não entrar em loop infinito caso GetMessageW retorne -1 (erro).
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_LIGHTS);
        let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_NIGHT);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let _ = WTSUnRegisterSessionNotification(hwnd);
        tray_hwnd.store(0, Ordering::Release);
        stop_flag.store(true, Ordering::Relaxed);
        state.notify_all();
    }
}

/// Solicita encerramento limpo do loop de mensagens Win32 via mensagem dedicada.
pub fn post_quit_to_tray(hwnd_raw: usize) {
    if hwnd_raw != 0 {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        // SAFETY: PostMessageW com WM_TRAY_QUIT é seguro entre threads; wnd_proc chama DestroyWindow.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd,
                WM_TRAY_QUIT,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = lparam.0 as u32;
            if ev == WM_RBUTTONUP {
                // SAFETY: chamado na thread da janela oculta com HWND válido.
                unsafe { show_context_menu(hwnd) };
            } else if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                launch_ui();
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            if let Some(ctx) = TRAY_CTX.get() {
                if let Some(idx) = profile_cmd_index(cmd) {
                    ctx.state.load_profile_by_index(idx, &ctx.logger);
                } else if let Some(pct) = brightness_from_cmd(cmd) {
                    ctx.state.set_brightness(pct);
                } else if let Some(pct) = lcd_brightness_from_cmd(cmd) {
                    ctx.state.set_lcd_brightness_quick(pct, &ctx.logger);
                } else {
                    match cmd {
                        CMD_OPEN_UI => launch_ui(),
                        CMD_TOGGLE_LIGHTS => ctx.state.toggle_lights(),
                        CMD_TOGGLE_NIGHT => ctx.state.toggle_night_mode(),
                        CMD_RECONNECT => ctx.state.trigger_reconnect(&ctx.logger),
                        CMD_LCD_DASHBOARD => ctx.state.set_lcd_dashboard(),
                        CMD_FALLBACK_STRIMER => {
                            ctx.state.set_effect(EffectKind::FiveRowsStrimer(Box::new(
                                rgb_ctrldeck_core::FiveRowsStrimerParams::preset_branco(),
                            )));
                        }
                        CMD_FALLBACK_YELLOW => ctx.state.set_effect(EffectKind::Solid {
                            color: Rgb::new(0xFF, 0xD4, 0x00),
                        }),
                        CMD_FALLBACK_RAINBOW => {
                            ctx.state.set_effect(EffectKind::Rainbow { speed: 1.0 });
                        }
                        CMD_EXIT => {
                            ctx.stop_flag.store(true, Ordering::Relaxed);
                            ctx.state.notify_all();
                            // SAFETY: destrói a janela oculta na própria thread Win32, disparando WM_DESTROY.
                            unsafe {
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY_QUIT => {
            if let Some(ctx) = TRAY_CTX.get() {
                ctx.stop_flag.store(true, Ordering::Relaxed);
                ctx.state.notify_all();
            }
            // SAFETY: destrói a janela oculta na própria thread Win32.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            if let Some(ctx) = TRAY_CTX.get() {
                if wparam.0 == WTS_SESSION_LOCK {
                    ctx.state.set_locked_or_suspended(true, &ctx.logger);
                } else if wparam.0 == WTS_SESSION_UNLOCK {
                    ctx.state.set_locked_or_suspended(false, &ctx.logger);
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if let Some(ctx) = TRAY_CTX.get() {
                if wparam.0 == PBT_APMSUSPEND {
                    ctx.state.set_locked_or_suspended(true, &ctx.logger);
                } else if wparam.0 == PBT_APMRESUMEAUTOMATIC {
                    ctx.state.set_locked_or_suspended(false, &ctx.logger);
                }
            }
            LRESULT(1)
        }
        WM_HOTKEY => {
            if let Some(ctx) = TRAY_CTX.get() {
                if wparam.0 == HOTKEY_TOGGLE_LIGHTS as usize {
                    ctx.state.toggle_lights();
                } else if wparam.0 == HOTKEY_TOGGLE_NIGHT as usize {
                    ctx.state.toggle_night_mode();
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Some(ctx) = TRAY_CTX.get() {
                ctx.stop_flag.store(true, Ordering::Relaxed);
                ctx.state.notify_all();
            }
            // SAFETY: encerra o message loop da thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: encaminha mensagens não tratadas ao handler padrão do Windows.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn append_text(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
    id: usize,
    text: &str,
) {
    let wtext = HSTRING::from(text);
    // SAFETY: `wtext` vive até o retorno de `AppendMenuW` e o Windows copia a string.
    unsafe {
        let _ = AppendMenuW(menu, flags, id, PCWSTR(wtext.as_ptr()));
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Some(ctx) = TRAY_CTX.get() else {
        return;
    };
    let snap = ctx.state.tray_snapshot();

    // SAFETY: criação e exibição padrão de menu popup Win32 na thread da UI.
    // `DestroyMenu(menu)` libera automaticamente todos os submenus anexados via `MF_POPUP`.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        // Cabeçalho informativo (não clicável).
        let header = format_tray_header(
            env!("CARGO_PKG_VERSION"),
            snap.devices_online,
            snap.devices_total,
        );
        append_text(menu, MF_STRING | MF_GRAYED, 0, &header);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Ação principal em negrito (clique padrão).
        append_text(menu, MF_STRING, CMD_OPEN_UI, "Abrir RGB CtrlDeck");
        let _ = SetMenuDefaultItem(menu, CMD_OPEN_UI as u32, 0);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Controles rápidos com atalho global e estado atual.
        let toggle_label = if snap.lights_off {
            "Reacender Luzes\tCtrl+Alt+L"
        } else {
            "Apagar Luzes\tCtrl+Alt+L"
        };
        append_text(menu, MF_STRING, CMD_TOGGLE_LIGHTS, toggle_label);
        let night_flags = if snap.night_mode {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        append_text(
            menu,
            night_flags,
            CMD_TOGGLE_NIGHT,
            "Modo Noturno\tCtrl+Alt+N",
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Submenu: Perfis reais salvos no config.json.
        if let Ok(profiles_menu) = CreatePopupMenu() {
            if snap.profiles.is_empty() {
                append_text(
                    profiles_menu,
                    MF_STRING,
                    CMD_FALLBACK_STRIMER,
                    "STRIMER Branco",
                );
                append_text(
                    profiles_menu,
                    MF_STRING,
                    CMD_FALLBACK_YELLOW,
                    "Amarelo RGB CtrlDeck",
                );
                append_text(profiles_menu, MF_STRING, CMD_FALLBACK_RAINBOW, "Arco-íris");
            } else {
                for (idx, name) in snap.profiles.iter().take(MAX_TRAY_PROFILES).enumerate() {
                    append_text(profiles_menu, MF_STRING, CMD_PROFILE_BASE + idx, name);
                }
            }
            let lbl = HSTRING::from("Perfis");
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                profiles_menu.0 as usize,
                PCWSTR(lbl.as_ptr()),
            );
        }

        // Submenu: Brilho global dos LEDs.
        if let Ok(bright_menu) = CreatePopupMenu() {
            for &(id, pct, label) in LED_BRIGHT_PRESETS {
                let flags = if snap.brightness == pct {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                append_text(bright_menu, flags, id, label);
            }
            let lbl = HSTRING::from(format!("Brilho LEDs ({}%)", snap.brightness));
            let _ = AppendMenuW(menu, MF_POPUP, bright_menu.0 as usize, PCWSTR(lbl.as_ptr()));
        }

        // Submenu: Tela LCD.
        if let Ok(lcd_menu) = CreatePopupMenu() {
            let mode_txt = format!("Modo atual: {}", snap.lcd_mode_label);
            append_text(lcd_menu, MF_STRING | MF_GRAYED, 0, &mode_txt);
            append_text(lcd_menu, MF_STRING, CMD_LCD_DASHBOARD, "Painel ao Vivo");
            let _ = AppendMenuW(lcd_menu, MF_SEPARATOR, 0, PCWSTR::null());
            for &(id, pct, label) in LCD_BRIGHT_PRESETS {
                let flags = if snap.lcd_brightness == pct {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                append_text(lcd_menu, flags, id, label);
            }
            let lbl = HSTRING::from(format!("Tela LCD ({}%)", snap.lcd_brightness));
            let _ = AppendMenuW(menu, MF_POPUP, lcd_menu.0 as usize, PCWSTR(lbl.as_ptr()));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        append_text(menu, MF_STRING, CMD_RECONNECT, "Reconectar Dispositivos");
        append_text(menu, MF_STRING, CMD_EXIT, "Sair do RGB CtrlDeck");

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}

fn launch_ui() {
    // SAFETY: consulta padrão Win32 pelo título da janela da UI para focar instância já aberta.
    unsafe {
        if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
            None,
            w!("RGB CtrlDeck — Controlador Unificado"),
        ) && !hwnd.0.is_null()
        {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::SW_RESTORE,
            );
            let _ = SetForegroundWindow(hwnd);
            return;
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let ui_exe = dir.join("rgb-ctrldeck-ui.exe");
        if ui_exe.exists() {
            let _ = std::process::Command::new(ui_exe).spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_includes_version_and_online_ratio() {
        let h = format_tray_header("1.2.2", 4, 4);
        assert_eq!(h, "RGB CtrlDeck v1.2.2  •  4/4 online");
    }

    #[test]
    fn command_id_mappings_are_bounded() {
        assert_eq!(profile_cmd_index(CMD_PROFILE_BASE), Some(0));
        assert_eq!(
            profile_cmd_index(CMD_PROFILE_BASE + MAX_TRAY_PROFILES - 1),
            Some(MAX_TRAY_PROFILES - 1)
        );
        assert_eq!(
            profile_cmd_index(CMD_PROFILE_BASE + MAX_TRAY_PROFILES),
            None
        );
        assert_eq!(profile_cmd_index(CMD_OPEN_UI), None);

        assert_eq!(brightness_from_cmd(CMD_BRIGHT_100), Some(100));
        assert_eq!(brightness_from_cmd(CMD_BRIGHT_75), Some(75));
        assert_eq!(brightness_from_cmd(CMD_BRIGHT_10), Some(10));
        assert_eq!(brightness_from_cmd(CMD_EXIT), None);

        assert_eq!(lcd_brightness_from_cmd(CMD_LCD_BRIGHT_80), Some(80));
        assert_eq!(lcd_brightness_from_cmd(CMD_LCD_BRIGHT_0), Some(0));
        assert_eq!(lcd_brightness_from_cmd(CMD_OPEN_UI), None);
    }
}
