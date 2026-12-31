#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod local_api;
mod logger;
mod pipe;
mod sensor_task;
mod startup;
mod tray;
mod worker;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use rgb_ctrldeck_core::EngineConfig;

use crate::logger::RollingLogger;
use crate::worker::EngineState;

/// Copia configurações e módulos PawnIO da pasta legada `%LOCALAPPDATA%\RGB95`
/// para `%LOCALAPPDATA%\RGBCtrlDeck` na primeira execução após o rename.
/// Mantém a pasta antiga intacta como backup.
fn migrate_legacy_data_dir() {
    let Some(base) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) else {
        return;
    };
    let legacy = base.join("RGB95");
    let target = base.join("RGBCtrlDeck");
    if !legacy.is_dir() || target.join("config.json").is_file() {
        return;
    }
    if std::fs::create_dir_all(&target).is_err() {
        return;
    }
    for name in [
        "config.json",
        "layout.json",
        "lcd_scene.json",
        "ui_prefs.json",
    ] {
        let src = legacy.join(name);
        let dst = target.join(name);
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
    let legacy_pawnio = legacy.join("pawnio");
    let target_pawnio = target.join("pawnio");
    if legacy_pawnio.is_dir()
        && std::fs::create_dir_all(&target_pawnio).is_ok()
        && let Ok(entries) = std::fs::read_dir(&legacy_pawnio)
    {
        for entry in entries.flatten() {
            let src = entry.path();
            if src.is_file() {
                let dst = target_pawnio.join(entry.file_name());
                if !dst.exists() {
                    let _ = std::fs::copy(&src, &dst);
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mock_mode = args.iter().any(|a| a == "--mock");
    let headless = args.iter().any(|a| a == "--headless");

    migrate_legacy_data_dir();

    let logger = Arc::new(RollingLogger::new(RollingLogger::default_path()));
    let cfg_path = EngineConfig::default_path();
    let config = EngineConfig::load_or_default(&cfg_path);

    logger.log(
        "INFO",
        &format!(
            "Iniciando rgb-ctrldeck-engine (mock={mock_mode}, headless={headless}, total_leds={})",
            config.total_leds()
        ),
    );

    let state = Arc::new(EngineState::new(mock_mode, config.clone()));
    if config.local_api_enabled {
        match validate_local_api(config.local_api_port, &config.local_api_token) {
            Ok(()) => match state.sync_local_api(
                true,
                config.local_api_port,
                config.local_api_token,
                Arc::clone(&logger),
            ) {
                Ok(_) => logger.log(
                    "INFO",
                    &format!("API local iniciada na porta {}", config.local_api_port),
                ),
                Err(erro) => logger.log(
                    "WARN",
                    &format!(
                        "API local não iniciada na porta {}: {erro}",
                        config.local_api_port
                    ),
                ),
            },
            Err(motivo) => logger.log(
                "WARN",
                &format!(
                    "API local não iniciada na porta {}: configuração inválida — {motivo}",
                    config.local_api_port
                ),
            ),
        }
    }
    let stop_flag = Arc::new(AtomicBool::new(false));
    let tray_hwnd = Arc::new(AtomicUsize::new(0));

    let rgb_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb-ctrldeck-rgb".to_string())
            .spawn(move || worker::run_rgb_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread RGB")
    };

    let lcd_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb-ctrldeck-lcd".to_string())
            .spawn(move || worker::run_lcd_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread LCD")
    };

    let ram_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb-ctrldeck-ram".to_string())
            .spawn(move || worker::run_ram_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread RAM")
    };

    let auto_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb-ctrldeck-auto-profile".to_string())
            .spawn(move || worker::run_profile_auto_watcher(state, logger, stop_flag))
            .expect("Falha ao criar thread auto-perfil")
    };

    let on_shutdown: Arc<dyn Fn() + Send + Sync> = {
        let stop_flag = Arc::clone(&stop_flag);
        let tray_hwnd = Arc::clone(&tray_hwnd);
        let state = Arc::clone(&state);
        Arc::new(move || {
            stop_flag.store(true, Ordering::Relaxed);
            state.notify_all();
            tray::post_quit_to_tray(tray_hwnd.load(Ordering::Acquire));
        })
    };

    let _pipe_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb-ctrldeck-pipe".to_string())
            .spawn(move || pipe::run_pipe_server(state, logger, stop_flag, on_shutdown))
            .expect("Falha ao criar thread IPC")
    };

    if headless {
        while !stop_flag.load(Ordering::Relaxed) {
            thread::sleep(std::time::Duration::from_millis(100));
        }
    } else {
        tray::run_tray_loop(
            Arc::clone(&state),
            Arc::clone(&logger),
            Arc::clone(&stop_flag),
            Arc::clone(&tray_hwnd),
        );
    }

    stop_flag.store(true, Ordering::Relaxed);
    state.notify_all();
    let _ = rgb_handle.join();
    let _ = lcd_handle.join();
    let _ = ram_handle.join();
    let _ = auto_handle.join();
    logger.log("INFO", "rgb-ctrldeck-engine encerrado");
}

/// Valida as configurações da API local antes de iniciar o servidor.
///
/// Regras (função pura, sem IO):
/// - `port` deve estar entre `1` e `65535`; a porta `0` é reservada para
///   atribuição efêmera pelo sistema e o log "iniciada na porta 0" seria enganoso;
/// - `token` não pode ser vazio nem composto apenas de espaços em branco.
///
/// Retorna `Ok(())` quando a configuração é utilizável ou uma descrição do
/// motivo da rejeição, para ser registrada como WARN em PT-BR.
pub fn validate_local_api(port: u16, token: &str) -> Result<(), String> {
    if port == 0 {
        return Err(
            "porta 0 é inválida (0 significa porta efêmera); informe um valor entre 1 e 65535"
                .to_string(),
        );
    }
    if token.trim().is_empty() {
        return Err("token da API local vazio ou composto apenas por espaços".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_local_api;

    #[test]
    fn token_vazio_rejeita() {
        let erro = validate_local_api(8080, "").expect_err("token vazio deve falhar");
        assert!(erro.contains("token"));
    }

    #[test]
    fn token_apenas_espaços_rejeita() {
        let erro = validate_local_api(8080, "   \t ").expect_err("token só espaços deve falhar");
        assert!(erro.contains("token"));
    }

    #[test]
    fn porta_zero_rejeita() {
        let erro = validate_local_api(0, "segredo").expect_err("porta 0 deve falhar");
        assert!(erro.contains("porta 0"));
    }

    #[test]
    fn porta_valida_com_token_valido_aceita() {
        assert!(validate_local_api(8080, "segredo").is_ok());
    }

    #[test]
    fn limites_de_porta_aceitos() {
        assert!(validate_local_api(1, "segredo").is_ok());
        assert!(validate_local_api(65535, "segredo").is_ok());
    }

    #[test]
    fn porta_invalida_e_token_invalido_combinados() {
        assert!(validate_local_api(0, "  ").is_err());
    }
}
