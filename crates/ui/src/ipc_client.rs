//! Bridge IPC assíncrono em thread de fundo para `\\.\pipe\rgb-ctrldeck-ipc`.
//! Garante que `eframe::App::update()` **nunca** bloqueie a thread Win32 da janela ao mover/arrastar,
//! mesmo durante reconexões, comandos de slider ou decodificação de preview JPEG do LCD.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use rgb_ctrldeck_core::{
    IpcRequest, IpcResponse, LcdSceneConfig, PIPE_NAME, PreviewSnapshot, Profile,
};

const MAX_OPEN_RETRIES: usize = 6;
const RETRY_DELAY_MS: u64 = 12;

fn open_pipe_with_retry() -> Result<std::fs::File, std::io::Error> {
    let mut last_err = None;
    for attempt in 0..MAX_OPEN_RETRIES {
        match OpenOptions::new().read(true).write(true).open(PIPE_NAME) {
            Ok(f) => return Ok(f),
            Err(e) => {
                let raw = e.raw_os_error();
                let transient = matches!(raw, Some(2) | Some(231));
                last_err = Some(e);
                if !transient || attempt + 1 == MAX_OPEN_RETRIES {
                    break;
                }
                thread::sleep(Duration::from_millis(RETRY_DELAY_MS));
            }
        }
    }
    Err(last_err
        .unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "pipe indisponível")))
}

pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
    let mut pipe = open_pipe_with_retry().map_err(|_| {
        "Motor não respondeu. Clique em \"Reconectar\" ou abra o RGB CtrlDeck pela bandeja."
            .to_string()
    })?;

    let mut payload = serde_json::to_string(req).map_err(|e| format!("Erro IPC JSON: {e}"))?;
    payload.push('\n');
    pipe.write_all(payload.as_bytes())
        .map_err(|e| format!("Falha ao enviar comando ao motor: {e}. Tente reconectar."))?;
    pipe.flush()
        .map_err(|e| format!("Falha ao concluir envio ao motor: {e}. Tente reconectar."))?;

    let mut reader = BufReader::new(pipe);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("Falha ao ler resposta do motor: {e}. Tente reconectar."))?;
    serde_json::from_str(line.trim())
        .map_err(|e| format!("Resposta inválida do motor ({e}). Reinicie o motor na bandeja."))
}

/// Dados publicados pela thread de fundo para leitura sem bloqueio na UI.
#[derive(Default)]
pub struct BridgeData {
    pub preview: Option<PreviewSnapshot>,
    pub canvas_bg_image: Option<egui::ColorImage>,
    pub profiles: Option<Vec<Profile>>,
    pub lcd_scene: Option<LcdSceneConfig>,
    pub lcd_image: Option<(u64, egui::ColorImage)>,
    pub conn_error: Option<String>,
    pub cmd_error: Option<String>,
    pub info_banner: Option<String>,
}

pub struct UiIpcBridge {
    cmd_tx: Sender<IpcRequest>,
    pub data: Arc<Mutex<BridgeData>>,
    pub want_lcd_preview: Arc<AtomicBool>,
    pub ui_focused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl UiIpcBridge {
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<IpcRequest>();
        let data = Arc::new(Mutex::new(BridgeData::default()));
        let want_lcd_preview = Arc::new(AtomicBool::new(true));
        let ui_focused = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));

        let data_bg = Arc::clone(&data);
        let want_bg = Arc::clone(&want_lcd_preview);
        let focused_bg = Arc::clone(&ui_focused);
        let stop_bg = Arc::clone(&stop);

        let _ = thread::Builder::new()
            .name("rgbctrldeck-ui-ipc".to_string())
            .spawn(move || {
                run_bridge_loop(egui_ctx, cmd_rx, data_bg, want_bg, focused_bg, stop_bg);
            });

        Self {
            cmd_tx,
            data,
            want_lcd_preview,
            ui_focused,
            stop,
        }
    }

    /// Enfileira um comando para execução imediata em segundo plano (nunca bloqueia a UI).
    pub fn send(&self, req: IpcRequest) {
        let _ = self.cmd_tx.send(req);
    }
}

impl Drop for UiIpcBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Coalesce comandos de slider repetitivos (mantendo apenas o último valor na fila).
fn drain_coalesced(rx: &Receiver<IpcRequest>) -> VecDeque<IpcRequest> {
    let mut out = VecDeque::new();
    while let Ok(req) = rx.try_recv() {
        match &req {
            IpcRequest::SetBrightness { .. } => {
                out.retain(|r| !matches!(r, IpcRequest::SetBrightness { .. }));
            }
            IpcRequest::SetLcdBrightness { .. } => {
                out.retain(|r| !matches!(r, IpcRequest::SetLcdBrightness { .. }));
            }
            IpcRequest::SetFps { .. } => {
                out.retain(|r| !matches!(r, IpcRequest::SetFps { .. }));
            }
            IpcRequest::UpdateLayout { .. } => {
                out.retain(|r| !matches!(r, IpcRequest::UpdateLayout { .. }));
            }
            IpcRequest::SetLcdScene { .. } => {
                out.retain(|r| !matches!(r, IpcRequest::SetLcdScene { .. }));
            }
            _ => {}
        }
        out.push_back(req);
    }
    out
}

fn run_bridge_loop(
    egui_ctx: egui::Context,
    cmd_rx: Receiver<IpcRequest>,
    data: Arc<Mutex<BridgeData>>,
    want_lcd_preview: Arc<AtomicBool>,
    ui_focused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let mut last_poll = Instant::now() - Duration::from_secs(5);
    let mut last_lcd = Instant::now() - Duration::from_secs(5);
    let mut last_lcd_hash = 0u64;
    let mut initial_fetched = false;

    while !stop.load(Ordering::Relaxed) {
        let mut dirty = false;
        // 1. Executa comandos enfileirados primeiro (resposta instantânea)
        let queue = drain_coalesced(&cmd_rx);
        let had_cmd = !queue.is_empty();
        for req in queue {
            let is_profile_fetch = matches!(req, IpcRequest::ListProfiles);
            let is_scene_fetch = matches!(req, IpcRequest::GetLcdScene);
            match send_request(&req) {
                Ok(IpcResponse::Ok { message }) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.cmd_error = None;
                    g.conn_error = None;
                    g.info_banner = Some(message);
                    last_poll = Instant::now() - Duration::from_secs(1);
                    dirty = true;
                }
                Ok(IpcResponse::Profiles(list)) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.profiles = Some(list);
                    dirty = true;
                }
                Ok(IpcResponse::LcdScene(scene)) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.lcd_scene = Some(*scene);
                    dirty = true;
                }
                Ok(IpcResponse::Error { message }) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.cmd_error = Some(message);
                    dirty = true;
                }
                Err(e) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    if is_profile_fetch || is_scene_fetch {
                        g.conn_error = Some(e);
                    } else {
                        g.cmd_error = Some(e);
                    }
                    dirty = true;
                }
                _ => {}
            }
        }

        // 2. Carregamento inicial único de perfis e cena LCD
        if !initial_fetched {
            initial_fetched = true;
            if let Ok(IpcResponse::Profiles(list)) = send_request(&IpcRequest::ListProfiles) {
                let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                g.profiles = Some(list);
                dirty = true;
            }
            if let Ok(IpcResponse::LcdScene(scene)) = send_request(&IpcRequest::GetLcdScene) {
                let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                g.lcd_scene = Some(*scene);
                dirty = true;
            }
        }

        let focused = ui_focused.load(Ordering::Relaxed);
        let poll_interval = if focused {
            Duration::from_millis(120)
        } else {
            Duration::from_millis(800)
        };

        // 3. Snapshot de preview dos LEDs + textura 80×50 do efeito de fundo (SignalRGB)
        if last_poll.elapsed() >= poll_interval {
            last_poll = Instant::now();
            match send_request(&IpcRequest::GetPreviewFrame) {
                Ok(IpcResponse::Preview(mut snap)) => {
                    let bg_img = if snap.canvas_bg_rgb.len() == 80 * 50 * 3 {
                        let raw = std::mem::take(&mut snap.canvas_bg_rgb);
                        Some(egui::ColorImage::from_rgb([80, 50], &raw))
                    } else {
                        None
                    };
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.conn_error = None;
                    g.preview = Some(*snap);
                    if let Some(img) = bg_img {
                        g.canvas_bg_image = Some(img);
                    }
                    dirty = true;
                }
                Ok(IpcResponse::Error { message }) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.conn_error = Some(message);
                    dirty = true;
                }
                Err(e) => {
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.conn_error = Some(e);
                    dirty = true;
                }
                _ => {}
            }
        }

        // 4. Preview LCD já decodificado para ColorImage em background!
        if focused
            && want_lcd_preview.load(Ordering::Relaxed)
            && last_lcd.elapsed() >= Duration::from_millis(400)
        {
            last_lcd = Instant::now();
            if let Ok(IpcResponse::LcdPreview { jpeg_bytes, .. }) =
                send_request(&IpcRequest::GetLcdPreview)
                && !jpeg_bytes.is_empty()
            {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                jpeg_bytes.hash(&mut hasher);
                let h = hasher.finish();
                if h != last_lcd_hash
                    && let Ok(img) = image::load_from_memory(&jpeg_bytes)
                {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    last_lcd_hash = h;
                    let mut g = data.lock().unwrap_or_else(|e| e.into_inner());
                    g.lcd_image = Some((h, color_img));
                    dirty = true;
                }
            }
        }

        if dirty {
            egui_ctx.request_repaint();
        }
        if !had_cmd {
            thread::sleep(Duration::from_millis(24));
        }
    }
}
