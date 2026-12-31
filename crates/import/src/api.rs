//! Tentativa leve somente leitura na API local do SignalRGB (`localhost:16038`).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiProbeResult {
    Ok(String),
    Forbidden,
    Unavailable(String),
}

pub fn probe_lighting_api() -> ApiProbeResult {
    let addr: SocketAddr = match "127.0.0.1:16038".parse() {
        Ok(a) => a,
        Err(e) => return ApiProbeResult::Unavailable(e.to_string()),
    };

    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
        Ok(s) => s,
        Err(e) => return ApiProbeResult::Unavailable(e.to_string()),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));

    let req =
        b"GET /api/v1/lighting HTTP/1.1\r\nHost: localhost:16038\r\nConnection: close\r\n\r\n";
    if let Err(e) = stream.write_all(req) {
        return ApiProbeResult::Unavailable(e.to_string());
    }

    // Um único `read` pode devolver apenas o cabeçalho (ou 0 bytes): acumulamos
    // em loop até EOF, timeout ou teto de bytes antes de interpretar a resposta.
    let mut acc: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        if acc.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let space = MAX_RESPONSE_BYTES - acc.len();
                acc.extend_from_slice(&chunk[..n.min(space)]);
            }
            Err(e) => {
                // Timeout/erro antecipado: aproveita o que já foi acumulado.
                if acc.is_empty() {
                    return ApiProbeResult::Unavailable(e.to_string());
                }
                break;
            }
        }
    }
    if acc.is_empty() {
        return ApiProbeResult::Unavailable(EMPTY_RESPONSE_MSG.to_string());
    }
    let text = String::from_utf8_lossy(&acc).into_owned();
    parse_http_response(&text)
}

/// Teto de bytes acumulados da resposta (evita alocação descontrolada).
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024;

/// Máximo de caracteres do corpo devolvido em `ApiProbeResult::Ok`.
pub const MAX_BODY_CHARS: usize = 200;

/// Mensagem usada quando o servidor não devolve nenhuma linha de status.
const EMPTY_RESPONSE_MSG: &str = "resposta vazia do SignalRGB";

/// Interpreta uma resposta HTTP já acumulada em memória (lógica pura e testável).
///
/// - primeira linha vazia/ausente -> `Unavailable` com mensagem PT-BR;
/// - status com `403` -> `Forbidden`;
/// - status com `200` -> `Ok` com o corpo limitado a `MAX_BODY_CHARS`;
/// - demais casos -> `Unavailable` com a própria primeira linha.
pub fn parse_http_response(raw: &str) -> ApiProbeResult {
    let first_line = match raw.lines().next() {
        Some(line) if !line.trim().is_empty() => line.trim(),
        _ => return ApiProbeResult::Unavailable(EMPTY_RESPONSE_MSG.to_string()),
    };
    if first_line.contains("403") {
        ApiProbeResult::Forbidden
    } else if first_line.contains("200") {
        let body = raw.split("\r\n\r\n").nth(1).unwrap_or_default();
        let body = body.trim();
        if body.is_empty() {
            ApiProbeResult::Unavailable("resposta 200 sem corpo do SignalRGB".to_string())
        } else {
            ApiProbeResult::Ok(body.chars().take(MAX_BODY_CHARS).collect())
        }
    } else {
        ApiProbeResult::Unavailable(first_line.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resposta_200_com_corpo() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"leds\":1}";
        assert_eq!(
            parse_http_response(raw),
            ApiProbeResult::Ok("{\"leds\":1}".to_string())
        );
    }

    #[test]
    fn resposta_403_proibida() {
        let raw = "HTTP/1.1 403 Forbidden\r\n\r\n";
        assert_eq!(parse_http_response(raw), ApiProbeResult::Forbidden);
    }

    #[test]
    fn cabecalho_sem_corpo() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
        match parse_http_response(raw) {
            ApiProbeResult::Unavailable(msg) => assert!(!msg.is_empty()),
            other => panic!("esperado Unavailable, recebido {:?}", other),
        }
    }

    #[test]
    fn resposta_vazia() {
        match parse_http_response("") {
            ApiProbeResult::Unavailable(msg) => {
                assert_eq!(msg, EMPTY_RESPONSE_MSG);
                assert!(!msg.is_empty());
            }
            other => panic!("esperado Unavailable, recebido {:?}", other),
        }
    }

    #[test]
    fn corpo_limitado_a_max_body_chars() {
        let body = "a".repeat(MAX_BODY_CHARS * 3);
        let raw = format!("HTTP/1.1 200 OK\r\n\r\n{body}");
        match parse_http_response(&raw) {
            ApiProbeResult::Ok(s) => assert_eq!(s.chars().count(), MAX_BODY_CHARS),
            other => panic!("esperado Ok, recebido {:?}", other),
        }
    }

    #[test]
    fn status_desconhecido_vira_unavailable() {
        let raw = "HTTP/1.1 500 Internal Server Error\r\n\r\n";
        match parse_http_response(raw) {
            ApiProbeResult::Unavailable(msg) => assert!(msg.contains("500")),
            other => panic!("esperado Unavailable, recebido {:?}", other),
        }
    }
}
