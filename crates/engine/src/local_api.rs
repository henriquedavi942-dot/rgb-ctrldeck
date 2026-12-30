//! API HTTP local estritamente em `127.0.0.1:<porta>` com token Bearer obrigatório
//! + endpoint `POST /gsi` para Game State Integration (CS2/Dota 2).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use rgb95_core::{EffectKind, Rgb};

use crate::logger::RollingLogger;
use crate::worker::EngineState;

const MAX_HTTP_BYTES: usize = 16 * 1024;

pub struct LocalApiServer {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl LocalApiServer {
    pub fn start(
        port: u16,
        token: String,
        state: Arc<EngineState>,
        logger: Arc<RollingLogger>,
    ) -> Result<Self, String> {
        let addr = format!("127.0.0.1:{port}");
        let listener = TcpListener::bind(&addr)
            .map_err(|e| format!("Falha ao iniciar API local em {addr}: {e}"))?;
        let _ = listener.set_nonblocking(true);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let log_clone = Arc::clone(&logger);
        logger.log("INFO", &format!("API local ativa em http://{addr}"));

        let handle = std::thread::Builder::new()
            .name("rgb95-local-api".to_string())
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                            handle_connection(stream, &token, &state, &log_clone);
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("Falha ao criar thread da API local: {e}"))?;

        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for LocalApiServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    token: &str,
    state: &Arc<EngineState>,
    logger: &RollingLogger,
) {
    let mut buf = vec![0u8; MAX_HTTP_BYTES];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let raw = String::from_utf8_lossy(&buf[..n]);
    let (method, path, auth_bearer, body) = parse_http_request(&raw);

    let (status, content_type, resp_body) = if method == "GET" && path == "/" {
        (
            "200 OK",
            "text/html; charset=utf-8",
            MOBILE_HTML.to_string(),
        )
    } else {
        let (st, body) = route_request(method, path, auth_bearer, body, token, state, logger);
        (st, "application/json", body)
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
        resp_body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

const MOBILE_HTML: &str = r#"<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>RGB CtrlDeck</title>
<style>
body{margin:0;padding:16px;background:#DDD3BA;color:#1A1612;font-family:system-ui,sans-serif}
.card{max-width:420px;margin:0 auto;background:#F5EFE0;border:3px solid #000;box-shadow:4px 4px 0 #000;padding:14px}
h1{margin:0 0 10px;font-size:20px;color:#23395B}
button{width:100%;margin:6px 0;padding:12px;font-weight:700;border:2px solid #000;background:#FFD400;box-shadow:2px 2px 0 #000;cursor:pointer}
button.alt{background:#DDD3BA}button.off{background:#DF4F7A;color:#fff}
input{width:100%;box-sizing:border-box;padding:10px;margin:6px 0;border:2px solid #000}
pre{background:#fff;border:2px solid #000;padding:8px;font-size:12px;overflow:auto}
</style></head><body><div class="card"><h1>RGB CtrlDeck</h1>
<input id="tok" placeholder="Bearer Token (local)" type="password">
<button onclick="call('POST','/api/v1/lights/on')">Reacender Luzes</button>
<button class="off" onclick="call('POST','/api/v1/lights/off')">Apagar Luzes</button>
<button class="alt" onclick="call('GET','/api/v1/status')">Atualizar Status</button>
<pre id="out">Pronto.</pre></div>
<script>
const tokEl=document.getElementById('tok');tokEl.value=sessionStorage.getItem('rgb_tok')||'';
tokEl.onchange=()=>sessionStorage.setItem('rgb_tok',tokEl.value.trim());
async function call(m,p){sessionStorage.setItem('rgb_tok',tokEl.value.trim());
const r=await fetch(p,{method:m,headers:{'Authorization':'Bearer '+tokEl.value.trim()}});
document.getElementById('out').textContent=await r.text();}
</script></body></html>"#;

pub fn parse_http_request(raw: &str) -> (&str, &str, Option<&str>, &str) {
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .or_else(|| raw.split_once("\n\n"))
        .unwrap_or((raw, ""));
    let mut lines = head.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut bearer = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("authorization")
        {
            let trimmed = v.trim();
            if let Some(tok) = trimmed.strip_prefix("Bearer ") {
                bearer = Some(tok.trim());
            }
        }
    }
    (method, path, bearer, body)
}

/// Compara dois slices em tempo constante: acumula XOR de todos os bytes
/// sem early-exit no laço. Retorna `false` se os tamanhos diferirem.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Compara o token fornecido com o esperado usando comparação em tempo constante.
fn token_matches(provided: Option<&str>, expected: &str) -> bool {
    match provided {
        Some(p) => constant_time_eq(p.as_bytes(), expected.as_bytes()),
        None => false,
    }
}

fn route_request(
    method: &str,
    path: &str,
    auth_bearer: Option<&str>,
    body: &str,
    expected_token: &str,
    state: &Arc<EngineState>,
    logger: &RollingLogger,
) -> (&'static str, String) {
    if expected_token.is_empty() {
        return (
            "403 Forbidden",
            r#"{"error":"token nao configurado"}"#.to_string(),
        );
    }

    if path == "/gsi" && method == "POST" {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
            return (
                "400 Bad Request",
                r#"{"error":"json invalido"}"#.to_string(),
            );
        };
        let body_tok = val
            .get("auth")
            .and_then(|a| a.get("token"))
            .and_then(|t| t.as_str());
        if !token_matches(auth_bearer, expected_token) && !token_matches(body_tok, expected_token) {
            return (
                "401 Unauthorized",
                r#"{"error":"token invalido"}"#.to_string(),
            );
        }
        apply_gsi_state(&val, state);
        return ("200 OK", r#"{"ok":true}"#.to_string());
    }

    if !token_matches(auth_bearer, expected_token) {
        return (
            "401 Unauthorized",
            r#"{"error":"token invalido"}"#.to_string(),
        );
    }

    match (method, path) {
        ("GET", "/api/v1/status") => {
            let resp = state.handle_request(rgb95_core::IpcRequest::Status, logger);
            ("200 OK", serde_json::to_string(&resp).unwrap_or_default())
        }
        ("POST", "/api/v1/lights/off") => {
            state.set_effect(EffectKind::Off);
            ("200 OK", r#"{"ok":true}"#.to_string())
        }
        ("POST", "/api/v1/lights/on") => {
            state.restore_last_effect();
            ("200 OK", r#"{"ok":true}"#.to_string())
        }
        ("POST", "/api/v1/color") => {
            let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
                return (
                    "400 Bad Request",
                    r#"{"error":"json invalido"}"#.to_string(),
                );
            };
            let Some(hex) = val.get("hex").and_then(|v| v.as_str()) else {
                return (
                    "400 Bad Request",
                    r#"{"error":"campo hex ausente"}"#.to_string(),
                );
            };
            match Rgb::from_hex(hex) {
                Ok(color) => {
                    state.set_effect(EffectKind::Solid { color });
                    ("200 OK", r#"{"ok":true}"#.to_string())
                }
                Err(_) => ("400 Bad Request", r#"{"error":"hex invalido"}"#.to_string()),
            }
        }
        _ => (
            "404 Not Found",
            r#"{"error":"rota nao encontrada"}"#.to_string(),
        ),
    }
}

fn apply_gsi_state(val: &serde_json::Value, state: &Arc<EngineState>) {
    let flashed = val
        .pointer("/player/state/flashed")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let health = val
        .pointer("/player/state/health")
        .and_then(|v| v.as_u64())
        .unwrap_or(100);
    let bomb = val
        .pointer("/round/bomb")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if flashed > 100 {
        state.set_effect(EffectKind::Solid { color: Rgb::WHITE });
    } else if health < 25 {
        state.set_effect(EffectKind::Breathing {
            color: Rgb::new(255, 20, 20),
            speed: 2.0,
        });
    } else if bomb == "planted" {
        state.set_effect(EffectKind::Breathing {
            color: Rgb::new(255, 160, 0),
            speed: 1.8,
        });
    }
}

/// Gera token hexadecimal pseudo-aleatório de 32 caracteres sem dependências externas.
pub fn generate_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = u128::from(std::process::id());
    let mut x = nanos ^ (pid << 64) ^ 0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C834;
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.push_str(&format!("{:016x}", (x >> 64) as u64));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_http_and_auth() {
        let req = "POST /api/v1/color HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer abc123\r\n\r\n{\"hex\":\"#FF0000\"}";
        let (method, path, bearer, body) = parse_http_request(req);
        assert_eq!(method, "POST");
        assert_eq!(path, "/api/v1/color");
        assert_eq!(bearer, Some("abc123"));
        assert_eq!(body, "{\"hex\":\"#FF0000\"}");
    }

    #[test]
    fn parse_http_request_lowercase_authorization() {
        let req = "POST /api/v1/color HTTP/1.1\r\nHost: 127.0.0.1\r\nauthorization: Bearer abc123\r\n\r\n{\"hex\":\"#FF0000\"}";
        let (method, path, bearer, body) = parse_http_request(req);
        assert_eq!(method, "POST");
        assert_eq!(path, "/api/v1/color");
        assert_eq!(bearer, Some("abc123"));
        assert_eq!(body, "{\"hex\":\"#FF0000\"}");
    }

    #[test]
    fn parse_http_request_without_authorization() {
        let req = "GET /api/v1/status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        let (method, path, bearer, body) = parse_http_request(req);
        assert_eq!(method, "GET");
        assert_eq!(path, "/api/v1/status");
        assert_eq!(bearer, None);
        assert_eq!(body, "");
    }

    #[test]
    fn constant_time_eq_basics() {
        assert!(constant_time_eq(b"abc123", b"abc123"));
        assert!(!constant_time_eq(b"abc123", b"xbc123"));
        assert!(!constant_time_eq(b"abc123", b"abc124"));
        assert!(!constant_time_eq(b"abc123", b"abc12"));
        assert!(!constant_time_eq(b"abc123", b"abc1234"));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"", b"x"));
    }

    #[test]
    fn token_matches_basics() {
        assert!(token_matches(Some("abc123"), "abc123"));
        assert!(!token_matches(Some("abc124"), "abc123"));
        assert!(!token_matches(None, "abc123"));
        assert!(!token_matches(Some(""), "abc123"));
    }
}
