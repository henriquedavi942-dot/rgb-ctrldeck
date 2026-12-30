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

use rgb95_core::EngineConfig;

use crate::logger::RollingLogger;
use crate::worker::EngineState;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mock_mode = args.iter().any(|a| a == "--mock");
    let headless = args.iter().any(|a| a == "--headless");

    let logger = Arc::new(RollingLogger::new(RollingLogger::default_path()));
    let cfg_path = EngineConfig::default_path();
    let config = EngineConfig::load_or_default(&cfg_path);

    logger.log(
        "INFO",
        &format!(
            "Iniciando rgb95-engine (mock={mock_mode}, headless={headless}, total_leds={})",
            config.total_leds()
        ),
    );

    let state = Arc::new(EngineState::new(mock_mode, config.clone()));
    if config.local_api_enabled {
        let _ = state.sync_local_api(
            true,
            config.local_api_port,
            config.local_api_token,
            Arc::clone(&logger),
        );
    }
    let stop_flag = Arc::new(AtomicBool::new(false));
    let tray_hwnd = Arc::new(AtomicUsize::new(0));

    let rgb_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb95-rgb".to_string())
            .spawn(move || worker::run_rgb_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread RGB")
    };

    let lcd_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb95-lcd".to_string())
            .spawn(move || worker::run_lcd_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread LCD")
    };

    let ram_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb95-ram".to_string())
            .spawn(move || worker::run_ram_worker(state, logger, stop_flag))
            .expect("Falha ao criar thread RAM")
    };

    let auto_handle = {
        let state = Arc::clone(&state);
        let logger = Arc::clone(&logger);
        let stop_flag = Arc::clone(&stop_flag);
        thread::Builder::new()
            .name("rgb95-auto-profile".to_string())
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
            .name("rgb95-pipe".to_string())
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
    logger.log("INFO", "rgb95-engine encerrado");
}
