//! Log rotativo leve em `%LOCALAPPDATA%\RGBCtrlDeck\logs\engine.log` (rotação em 1 MB).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1_048_576; // 1 MB
const KEEP_ARCHIVES: usize = 3;
/// Teto de bytes de uma única linha de log (~4 KB).
/// Evita uma escrita descomunal que estourasse o limite de rotação
/// (a rotação só é verificada antes da escrita).
const MAX_LINE_BYTES: usize = 4 * 1024;

/// Sanitiza `msg` para caber em uma única linha de log:
/// substitui `'\n'` e `'\r'` por espaço e trunca em `MAX_LINE_BYTES` bytes,
/// sem nunca cortar um caractere UTF-8 ao meio.
///
/// Função pura e determinística (sem IO), usada por [`RollingLogger::log`].
pub fn sanitize_line(msg: &str) -> String {
    let mut out = String::with_capacity(msg.len().min(MAX_LINE_BYTES));
    for ch in msg.chars() {
        if out.len() + ch.len_utf8() > MAX_LINE_BYTES {
            break;
        }
        out.push(if ch == '\n' || ch == '\r' { ' ' } else { ch });
    }
    out
}

pub struct RollingLogger {
    path: PathBuf,
    lock: Mutex<()>,
}

impl RollingLogger {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("RGBCtrlDeck").join("logs").join("engine.log")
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
        let line = sanitize_line(msg);
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(file, "[{secs}] [{level}] {line}");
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
        // Poda: nunca mantem arquivos de arquivo alem de KEEP_ARCHIVES.
        let overflow = self
            .path
            .with_extension(format!("log.{}", KEEP_ARCHIVES + 1));
        if overflow.exists() {
            let _ = fs::remove_file(&overflow);
        }
        let first = self.path.with_extension("log.1");
        let _ = fs::rename(&self.path, &first);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_LINE_BYTES, MAX_LOG_BYTES, RollingLogger, sanitize_line};
    use std::fs;
    use std::path::PathBuf;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rgb_ctrldeck_logger_{tag}"));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn sanitize_substitui_newline_e_cr() {
        assert_eq!(sanitize_line("a\nb\r\nc"), "a b  c");
        assert_eq!(sanitize_line("\r\n"), "  ");
    }

    #[test]
    fn sanitize_msg_vazia() {
        assert_eq!(sanitize_line(""), "");
    }

    #[test]
    fn sanitize_trunca_no_limite() {
        let big = "y".repeat(MAX_LINE_BYTES * 2);
        let out = sanitize_line(&big);
        assert_eq!(out.len(), MAX_LINE_BYTES);
        assert!(out.chars().all(|c| c == 'y'));
    }

    #[test]
    fn sanitize_trunca_sem_cortar_utf8() {
        let big = "é".repeat(MAX_LINE_BYTES);
        let out = sanitize_line(&big);
        assert!(out.len() <= MAX_LINE_BYTES);
        assert!(std::str::from_utf8(out.as_bytes()).is_ok());
    }

    #[test]
    fn log_grava_sem_quebras_internas() {
        let dir = tmp_dir("lines");
        let path = dir.join("engine.log");
        let _ = fs::remove_file(&path);
        let logger = RollingLogger::new(path.clone());
        logger.log("info", "linha\nfalsa\rsegunda");
        logger.log("info", &"z".repeat(MAX_LINE_BYTES * 2));
        let content = fs::read_to_string(&path).unwrap_or_default();
        let lines: Vec<&str> = content.lines().collect();
        assert!(lines.len() >= 2);
        for line in &lines {
            assert!(!line.contains('\n'));
            assert!(!line.contains('\r'));
            assert!(line.len() <= MAX_LINE_BYTES + 64);
        }
    }

    #[test]
    fn log_nao_propaga_erro_quando_arquivo_inacessivel() {
        let dir = tmp_dir("blocked");
        let logger = RollingLogger::new(dir);
        logger.log("info", "deve falhar silenciosamente");
    }

    #[test]
    fn log_rotaciona_e_poda_arquivos_além_de_keep_archives() {
        let dir = tmp_dir("rotate");
        let path = dir.join("engine.log");
        let _ = fs::remove_file(&path);

        // Sentinels .1..=.4 (o .4 deve ser removido pelo pruning).
        for idx in 1..=4 {
            let archive = dir.join(format!("engine.log.{idx}"));
            let _ = fs::remove_file(&archive);
            let written = fs::write(&archive, format!("sentinel {idx}"));
            assert!(
                written.is_ok(),
                "falha ao criar o arquivo {}",
                archive.display()
            );
        }

        // engine.log acima do limite de rotação (1 MB + 100 bytes).
        let filler = vec![b'x'; (MAX_LOG_BYTES as usize) + 100];
        let written = fs::write(&path, &filler);
        assert!(
            written.is_ok(),
            "falha ao criar o arquivo {}",
            path.display()
        );

        let logger = RollingLogger::new(path.clone());
        logger.log("info", "pos-rotacao");

        let first = dir.join("engine.log.1");
        assert!(
            first.exists(),
            "engine.log.1 deveria existir apos a rotacao"
        );

        let fourth = dir.join("engine.log.4");
        assert!(
            !fourth.exists(),
            "engine.log.4 deveria ter sido removido pelo pruning"
        );

        match fs::metadata(&path) {
            Ok(meta) => assert!(
                meta.len() < MAX_LOG_BYTES,
                "novo engine.log deveria ficar abaixo do limite ({} bytes)",
                meta.len()
            ),
            Err(err) => panic!("novo engine.log deveria existir: {err}"),
        }
    }
}
