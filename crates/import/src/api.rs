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

    let mut buf = [0u8; 1024];
    let n = match stream.read(&mut buf) {
        Ok(n) => n,
        Err(e) => return ApiProbeResult::Unavailable(e.to_string()),
    };
    let text = String::from_utf8_lossy(&buf[..n]);
    let first_line = text.lines().next().unwrap_or_default();
    if first_line.contains("403") {
        ApiProbeResult::Forbidden
    } else if first_line.contains("200") {
        let body = text.split("\r\n\r\n").nth(1).unwrap_or_default();
        ApiProbeResult::Ok(body.chars().take(200).collect())
    } else {
        ApiProbeResult::Unavailable(first_line.to_string())
    }
}
