//! Log rotativo leve em `%LOCALAPPDATA%\RGB95\logs\engine.log` (rotação em 1 MB).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1_048_576; // 1 MB
const KEEP_ARCHIVES: usize = 3;

pub struct RollingLogger {
    path: PathBuf,
    lock: Mutex<()>,
}

impl RollingLogger {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGB95").join("logs").join("engine.log")
    }

    pub fn new(path: PathBuf) -> Self {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    pub fn log(&self, level: &str, msg: &str) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(meta) = fs::metadata(&self.path)
            && meta.len() >= MAX_LOG_BYTES
        {
            self.rotate();
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(file, "[{secs}] [{level}] {msg}");
        }
    }

    fn rotate(&self) {
        for idx in (1..KEEP_ARCHIVES).rev() {
            let src = self.path.with_extension(format!("log.{idx}"));
            let dst = self.path.with_extension(format!("log.{}", idx + 1));
            if src.exists() {
                let _ = fs::rename(&src, &dst);
            }
        }
        let first = self.path.with_extension("log.1");
        let _ = fs::rename(&self.path, &first);
    }
}
