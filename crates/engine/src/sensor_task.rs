//! Tarefa agendada do Windows para iniciar `rgb-ctrldeck-sensor-helper.exe --serve`
//! automaticamente no logon com privilégios elevados (sem pop-up de UAC).

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const TASK_NAME: &str = "RGBCtrlDeck-SensorHelper";
pub const RAM_TASK_NAME: &str = "RGBCtrlDeck-RamHelper";

fn schtasks_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join("schtasks.exe")
}

pub fn is_sensor_task_installed() -> bool {
    Command::new(schtasks_path())
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|out| out.status.success())
}

pub fn set_sensor_task_enabled(enabled: bool) -> Result<String, String> {
    let schtasks = schtasks_path();
    if !enabled {
        let out = Command::new(&schtasks)
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Falha ao executar schtasks: {e}"))?;
        if out.status.success() {
            let _ = Command::new(&schtasks)
                .args(["/Delete", "/TN", RAM_TASK_NAME, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            return Ok("Autostart dos ajudantes PawnIO desativado".to_string());
        }
        let _ = launch_schtasks_elevated(&format!("/Delete /TN \"{RAM_TASK_NAME}\" /F"));
        return launch_schtasks_elevated(&format!("/Delete /TN \"{TASK_NAME}\" /F"))
            .map(|_| "Solicitação UAC enviada para remover tarefas de sensores e RAM".to_string());
    }

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .ok_or_else(|| "Pasta do executável indisponível".to_string())?;
    let helper = exe_dir.join("rgb-ctrldeck-sensor-helper.exe");
    if !helper.is_file() {
        return Err(
            "rgb-ctrldeck-sensor-helper.exe não encontrado na pasta de release".to_string(),
        );
    }
    let helper_str = helper.to_string_lossy();
    let tr = format!("\"{helper_str}\" --serve");
    let create = Command::new(&schtasks)
        .args([
            "/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Falha ao executar schtasks: {e}"))?;

    if create.status.success() {
        let _ = Command::new(&schtasks)
            .args(["/Run", "/TN", TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let ram_helper = exe_dir.join("rgb-ctrldeck-ram-helper.exe");
        if ram_helper.is_file() {
            let ram_tr = format!("\"{}\" --serve", ram_helper.to_string_lossy());
            let _ = Command::new(&schtasks)
                .args([
                    "/Create",
                    "/TN",
                    RAM_TASK_NAME,
                    "/TR",
                    &ram_tr,
                    "/SC",
                    "ONLOGON",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            let _ = Command::new(&schtasks)
                .args(["/Run", "/TN", RAM_TASK_NAME])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        return Ok("Ajudantes CPU e RAM configurados para iniciar no logon".to_string());
    }

    let params = format!(
        "/Create /TN \"{TASK_NAME}\" /TR \"\\\"{helper_str}\\\" --serve\" /SC ONLOGON /RL HIGHEST /F"
    );
    let ram_helper = exe_dir.join("rgb-ctrldeck-ram-helper.exe");
    if ram_helper.is_file() {
        let ram_params = format!(
            "/Create /TN \"{RAM_TASK_NAME}\" /TR \"\\\"{}\\\" --serve\" /SC ONLOGON /RL HIGHEST /F",
            ram_helper.to_string_lossy()
        );
        let _ = launch_schtasks_elevated(&ram_params);
    }
    launch_schtasks_elevated(&params)
        .map(|_| "Solicitação UAC enviada para ativar sensores CPU e RAM no logon".to_string())
}

fn launch_schtasks_elevated(params: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{HSTRING, PCWSTR};

    let verb = HSTRING::from("runas");
    let schtasks = schtasks_path();
    let file = HSTRING::from(schtasks.to_string_lossy().as_ref());
    let p = HSTRING::from(params);
    // SAFETY: caminho absoluto em System32 e disparo UAC apenas após ação explícita do usuário.
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(p.as_ptr()),
            None,
            SW_HIDE,
        )
    };
    if res.0 as isize > 32 {
        Ok(())
    } else {
        Err("Falha ao abrir schtasks elevado (UAC cancelado)".to_string())
    }
}
