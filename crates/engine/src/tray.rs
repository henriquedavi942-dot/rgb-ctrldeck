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
    DispatchMessageW, GetCursorPos, GetMessageW, HICON, IDI_APPLICATION, LoadIconW, MF_SEPARATOR,
    MF_STRING, MSG, PostQuitMessage, RegisterClassW, SetForegroundWindow, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONDBLCLK, WM_POWERBROADCAST, WM_RBUTTONUP, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

use crate::logger::RollingLogger;
use crate::worker::EngineState;

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_TRAY_QUIT: u32 = WM_APP + 2;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;
const PBT_APMSUSPEND: usize = 4;
const PBT_APMRESUMEAUTOMATIC: usize = 18;

const CMD_SOLID_YELLOW: usize = 1001;
const CMD_RAINBOW: usize = 1002;
const CMD_OFF: usize = 1003;
const CMD_ON: usize = 1005;
const CMD_STRIMER: usize = 1004;
const CMD_BRIGHT_100: usize = 1010;
const CMD_BRIGHT_50: usize = 1011;
const CMD_BRIGHT_25: usize = 1012;
const CMD_BRIGHT_0: usize = 1013;
const CMD_OPEN_UI: usize = 1020;
const CMD_EXIT: usize = 1099;

const HOTKEY_TOGGLE_LIGHTS: i32 = 1;
const HOTKEY_TOGGLE_NIGHT: i32 = 2;

struct TrayContext {
    state: Arc<EngineState>,
    logger: Arc<RollingLogger>,
    stop_flag: Arc<AtomicBool>,
}

static TRAY_CTX: OnceLock<TrayContext> = OnceLock::new();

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
        let text = "RGB CtrlDeck (ativo)";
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
            } else if ev == WM_LBUTTONDBLCLK {
                launch_ui();
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            if let Some(ctx) = TRAY_CTX.get() {
                match cmd {
                    CMD_STRIMER => ctx.state.set_effect(EffectKind::FiveRowsStrimer(Box::new(
                        rgb_ctrldeck_core::FiveRowsStrimerParams::preset_branco(),
                    ))),
                    CMD_SOLID_YELLOW => ctx.state.set_effect(EffectKind::Solid {
                        color: Rgb::new(0xFF, 0xD4, 0x00),
                    }),
                    CMD_RAINBOW => ctx.state.set_effect(EffectKind::Rainbow { speed: 1.0 }),
                    CMD_OFF => ctx.state.set_effect(EffectKind::Off),
                    CMD_ON => ctx.state.restore_last_effect(),
                    CMD_BRIGHT_100 => ctx.state.set_brightness(100),
                    CMD_BRIGHT_50 => ctx.state.set_brightness(50),
                    CMD_BRIGHT_25 => ctx.state.set_brightness(25),
                    CMD_BRIGHT_0 => ctx.state.set_brightness(0),
                    CMD_OPEN_UI => launch_ui(),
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

unsafe fn show_context_menu(hwnd: HWND) {
    // SAFETY: criação e exibição padrão de menu popup Win32 na thread da UI.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_STRIMER,
            PCWSTR(w!("Perfil: 5-FILEIRAS-STRIMER").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_SOLID_YELLOW,
            PCWSTR(w!("Perfil: Amarelo RGB CtrlDeck").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_RAINBOW,
            PCWSTR(w!("Perfil: Arco-íris").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_ON,
            PCWSTR(w!("Reacender Luzes").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_OFF,
            PCWSTR(w!("Apagar Luzes").as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_BRIGHT_100,
            PCWSTR(w!("Brilho 100%").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_BRIGHT_50,
            PCWSTR(w!("Brilho 50%").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_BRIGHT_25,
            PCWSTR(w!("Brilho 25%").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_BRIGHT_0,
            PCWSTR(w!("Brilho 0%").as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_OPEN_UI,
            PCWSTR(w!("Abrir Interface").as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(w!("Sair").as_ptr()));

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
