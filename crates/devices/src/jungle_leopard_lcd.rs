//! Driver clean-room para tela LCD Jungle Leopard Pro Flow 240 / TXW818 (`33C3:7788` / `33C3:7792`).
//!
//! Protocolo documentado em `docs/protocolos/jungle-leopard-lcd.md`.
//! Comandos proibidos (Seção 9): `0x23` (`setSerialNum`), `0x01` (`restart`) e qualquer OTA/firmware.
//! Referências creditadas: KruxSYS/jungle-leopard-display e knec14-sketch/EOne-Screen (código escrito do zero).

use std::io::{Read, Write};
use std::time::Duration;

use image::imageops::FilterType;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use serialport::{SerialPort, SerialPortType};

pub const VID: u16 = 0x33C3;
pub const SUPPORTED_PIDS: &[u16] = &[0x7788, 0x7792];
pub const BAUD_RATE: u32 = 2_000_000;
pub const MAGIC: [u8; 2] = [0x55, 0xAA];
pub const KEEPALIVE_INTERVAL_MS: u64 = 1500;
pub const DEFAULT_WIDTH: u16 = 960;
pub const DEFAULT_HEIGHT: u16 = 480;
pub const DEFAULT_MAX_JPEG_KB: usize = 80;

/// Whitelist explícita de comandos seguros permitidos no RGB CtrlDeck.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeCommand {
    SetLight = 0x03,
    GetDeviceInfo = 0x06,
    KeepAlive = 0x11,
    SetMotionBeforeOff = 0x14,
    SetMotionTimeout = 0x15,
    SetRegion = 0x20,
    Close = 0x21,
}

/// Marcador bruto de parada (`stop`, firmware >= 2.8).
pub const RAW_STOP_MARKER: [u8; 4] = [0xFF, 0xD9, 0xFF, 0xD9];
/// Marcador bruto de limpeza após parada na inicialização (`deviceClear`).
pub const RAW_CLEAR_MARKER: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

/// Transporte serial abstrato para permitir modo simulado obrigatório.
pub trait SerialTransport: Send {
    fn write_all_bytes(&mut self, data: &[u8]) -> Result<(), String>;
    fn read_bytes(&mut self, buf: &mut [u8]) -> Result<usize, String>;
    fn flush_output(&mut self) -> Result<(), String>;
    fn is_mock(&self) -> bool {
        false
    }
}

/// Transporte serial real via `serialport`.
pub struct RealSerialTransport {
    port: Box<dyn SerialPort>,
}

impl RealSerialTransport {
    pub fn open_first() -> Result<(Self, String, u16), String> {
        let ports = serialport::available_ports()
            .map_err(|e| format!("Falha ao listar portas seriais: {e}"))?;

        let found = ports.into_iter().find_map(|info| match info.port_type {
            SerialPortType::UsbPort(usb) if usb.vid == VID && SUPPORTED_PIDS.contains(&usb.pid) => {
                Some((info.port_name, usb.pid))
            }
            _ => None,
        });

        let (port_name, pid) = found.ok_or_else(|| {
            "Tela Jungle Leopard LCD (33C3:7788 ou 33C3:7792) não encontrada. \
             Feche o app Jungle Leopard Display antes de conectar."
                .to_string()
        })?;

        let mut port = serialport::new(&port_name, BAUD_RATE)
            .timeout(Duration::from_millis(800))
            .open()
            .map_err(|e| {
                format!(
                    "Falha ao abrir porta serial {port_name} ({pid:04X}): {e}. \
                     Verifique se o app original está fechado."
                )
            })?;

        // node-serialport (app oficial) ativa DTR/RTS; alguns firmwares CDC-ACM exigem para responder.
        let _ = port.write_data_terminal_ready(true);
        let _ = port.write_request_to_send(true);

        Ok((Self { port }, port_name, pid))
    }
}

impl SerialTransport for RealSerialTransport {
    fn write_all_bytes(&mut self, data: &[u8]) -> Result<(), String> {
        self.port
            .write_all(data)
            .map_err(|e| format!("Erro de escrita serial na tela LCD: {e}"))
    }

    fn read_bytes(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.port
            .read(buf)
            .map_err(|e| format!("Erro de leitura serial na tela LCD: {e}"))
    }

    fn flush_output(&mut self) -> Result<(), String> {
        self.port
            .flush()
            .map_err(|e| format!("Erro ao fazer flush serial na tela LCD: {e}"))
    }
}

/// Transporte serial simulado para testes automatizados e execução com `--mock`.
#[derive(Default)]
pub struct MockSerialTransport {
    pub writes: Vec<Vec<u8>>,
    pub next_read: Vec<u8>,
}

impl MockSerialTransport {
    pub fn with_mock_device_info() -> Self {
        let json = r#"{"width":960,"height":480,"angle":0,"version":"4.1","model":"TXW818-MOCK"}"#;
        let mut resp = vec![0x55, 0xAA, 0x00, 0x00, SafeCommand::GetDeviceInfo as u8];
        resp.extend_from_slice(json.as_bytes());
        let len = (resp.len() + 2) as u16;
        resp[2] = (len & 0xFF) as u8;
        resp[3] = (len >> 8) as u8;
        let csum = checksum_u16_le(&resp);
        resp.extend_from_slice(&csum);
        Self {
            writes: Vec::new(),
            next_read: resp,
        }
    }
}

impl SerialTransport for MockSerialTransport {
    fn write_all_bytes(&mut self, data: &[u8]) -> Result<(), String> {
        self.writes.push(data.to_vec());
        Ok(())
    }

    fn read_bytes(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        if self.next_read.is_empty() {
            return Ok(0);
        }
        let n = buf.len().min(self.next_read.len());
        buf[..n].copy_from_slice(&self.next_read[..n]);
        self.next_read.drain(..n);
        Ok(n)
    }

    fn flush_output(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn is_mock(&self) -> bool {
        true
    }
}

/// Soma aditiva módulo 65536 em little-endian.
pub fn checksum_u16_le(bytes: &[u8]) -> [u8; 2] {
    let sum: u32 = bytes.iter().map(|&b| u32::from(b)).sum();
    let cs = (sum & 0xFFFF) as u16;
    cs.to_le_bytes()
}

/// Monta pacote de comando: `[0x55, 0xAA, len_lo, len_hi, cmd, ...payload, csum_lo, csum_hi]`.
pub fn build_cmd_packet(cmd: SafeCommand, payload: &[u8]) -> Vec<u8> {
    let total_len = payload.len() + 7;
    let mut pkt = Vec::with_capacity(total_len);
    pkt.extend_from_slice(&MAGIC);
    pkt.extend_from_slice(&(total_len as u16).to_le_bytes());
    pkt.push(cmd as u8);
    pkt.extend_from_slice(payload);
    let csum = checksum_u16_le(&pkt);
    pkt.extend_from_slice(&csum);
    pkt
}

/// Monta quadro JPEG ao vivo: `[len_u32_le, ...jpeg_bytes, csum_u16_le]`.
pub fn build_jpeg_frame(jpeg_bytes: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(4 + jpeg_bytes.len() + 2);
    frame.extend_from_slice(&(jpeg_bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(jpeg_bytes);
    let csum = checksum_u16_le(&frame);
    frame.extend_from_slice(&csum);
    frame
}

/// Extrai e valida framing (`MAGIC`, `len`, `checksum_u16_le`) e JSON de `GetDeviceInfo`.
pub fn parse_device_info_response(raw: &[u8]) -> Result<serde_json::Value, String> {
    if raw.len() < 7 {
        return Err(format!(
            "Resposta getDeviceInfo muito curta ({} bytes)",
            raw.len()
        ));
    }
    if raw[0..2] != MAGIC {
        return Err(format!(
            "Cabeçalho mágico inválido em getDeviceInfo: {:02X} {:02X}",
            raw[0], raw[1]
        ));
    }
    let declared_len = usize::from(u16::from_le_bytes([raw[2], raw[3]]));
    if declared_len < 7 || raw.len() < declared_len {
        return Err(format!(
            "Tamanho de resposta getDeviceInfo incompleto: recebido {}, declarado {declared_len}",
            raw.len()
        ));
    }
    let pkt = &raw[..declared_len];
    let expected = checksum_u16_le(&pkt[..declared_len - 2]);
    let actual = [pkt[declared_len - 2], pkt[declared_len - 1]];
    if actual != expected {
        return Err(format!(
            "Checksum inválido em getDeviceInfo: recebido {:02X}{:02X}, esperado {:02X}{:02X}",
            actual[0], actual[1], expected[0], expected[1]
        ));
    }
    let body = &pkt[5..declared_len - 2];
    serde_json::from_slice(body)
        .map_err(|e| format!("Falha ao interpretar JSON de getDeviceInfo: {e}"))
}

/// Codifica buffer RGB24 para JPEG usando `jpeg-encoder` com redução adaptativa de qualidade.
pub fn encode_rgb_to_jpeg(
    rgb: &[u8],
    width: u16,
    height: u16,
    initial_quality: u8,
    max_kb: usize,
) -> Result<(Vec<u8>, u8), String> {
    let expected = usize::from(width) * usize::from(height) * 3;
    if rgb.len() != expected {
        return Err(format!(
            "Tamanho de imagem inválido: {} bytes (esperado {expected} para {width}x{height} RGB)",
            rgb.len()
        ));
    }

    let max_bytes = max_kb * 1024;
    let mut quality = initial_quality.clamp(1, 100);
    loop {
        let mut out = Vec::new();
        let mut encoder = Encoder::new(&mut out, quality);
        encoder.set_sampling_factor(SamplingFactor::F_2_2);
        encoder
            .encode(rgb, width, height, ColorType::Rgb)
            .map_err(|e| format!("Falha ao codificar JPEG: {e}"))?;
        if out.len() <= max_bytes || quality <= 1 {
            return Ok((out, quality));
        }
        quality = quality.saturating_sub(2).max(1);
    }
}

/// Carrega imagem (PNG/JPEG) do disco e redimensiona para `width x height` RGB24.
pub fn load_image_rgb(path: &str, width: u16, height: u16) -> Result<Vec<u8>, String> {
    let img = image::open(path)
        .map_err(|e| format!("Falha ao abrir imagem '{path}': {e}"))?
        .resize_exact(u32::from(width), u32::from(height), FilterType::Triangle)
        .to_rgb8();
    Ok(img.into_raw())
}

/// Gera padrão de teste visual neo-brutalista Win95 (`#C0C0C0`, `#000080`, `#FFD400`, `#FF3EA5` + barras R/G/B/W).
pub fn generate_test_pattern_rgb(width: u16, height: u16) -> Vec<u8> {
    let w = usize::from(width);
    let h = usize::from(height);
    let mut rgb = vec![0u8; w * h * 3];

    let set_px = |buf: &mut [u8], x: usize, y: usize, c: [u8; 3]| {
        let idx = (y * w + x) * 3;
        buf[idx] = c[0];
        buf[idx + 1] = c[1];
        buf[idx + 2] = c[2];
    };

    for y in 0..h {
        for x in 0..w {
            let color = if x < 8 || y < 8 || x >= w - 8 || y >= h - 8 {
                [0x00, 0x00, 0x00] // borda preta
            } else if y < h / 5 {
                [0x00, 0x00, 0x80] // barra marinho Win95
            } else if y < (h * 3) / 5 {
                // 4 blocos neo-brutalistas
                let q = (x * 4) / w;
                match q {
                    0 => [0xFF, 0xD4, 0x00], // amarelo
                    1 => [0xFF, 0x3E, 0xA5], // magenta
                    2 => [0xC0, 0xC0, 0xC0], // cinza 95
                    _ => [0xFF, 0xFF, 0xFF], // branco
                }
            } else {
                // Barras de conferência RGB + W
                let q = (x * 4) / w;
                match q {
                    0 => [0xFF, 0x00, 0x00],
                    1 => [0x00, 0xFF, 0x00],
                    2 => [0x00, 0x00, 0xFF],
                    _ => [0xFF, 0xFF, 0xFF],
                }
            };
            set_px(&mut rgb, x, y, color);
        }
    }
    rgb
}

/// Driver de alto nível com cache `dirty-only`, handshake live e contador de keepalives.
pub struct JungleLeopardLcdDriver<T: SerialTransport> {
    transport: T,
    last_frame_hash: Option<u64>,
    in_live_mode: bool,
    pub frames_sent: u64,
    pub keepalives_sent: u64,
    pub device_info_summary: Option<String>,
}

impl<T: SerialTransport> JungleLeopardLcdDriver<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            last_frame_hash: None,
            in_live_mode: false,
            frames_sent: 0,
            keepalives_sent: 0,
            device_info_summary: None,
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn is_live(&self) -> bool {
        self.in_live_mode
    }

    pub fn send_stop_marker(&mut self) -> Result<(), String> {
        self.in_live_mode = false;
        self.transport.write_all_bytes(&RAW_STOP_MARKER)?;
        self.transport.flush_output()
    }

    /// Sequência `deviceClear` oficial antes de `getDeviceInfo`.
    pub fn device_clear(&mut self) -> Result<(), String> {
        self.in_live_mode = false;
        if !self.transport.is_mock() {
            std::thread::sleep(Duration::from_millis(500));
        }
        self.transport.write_all_bytes(&RAW_STOP_MARKER)?;
        self.transport.flush_output()?;
        self.transport.write_all_bytes(&RAW_CLEAR_MARKER)?;
        self.transport.flush_output()?;
        if !self.transport.is_mock() {
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Desativa timeout de movimento antes do modo live (`cmd 0x15`, payload `[0, 3]`).
    pub fn set_motion_timeout(&mut self, enabled: u8, seconds: u8) -> Result<(), String> {
        let pkt = build_cmd_packet(SafeCommand::SetMotionTimeout, &[enabled, seconds]);
        self.transport.write_all_bytes(&pkt)?;
        self.transport.flush_output()?;
        // Drena ACK opcional sem falhar caso o firmware não responda imediatamente.
        if !self.transport.is_mock() {
            let mut ack = [0u8; 64];
            let _ = self.transport.read_bytes(&mut ack);
        }
        Ok(())
    }

    /// Entra no modo live enviando `cmd 0x11` conforme sequência do app oficial.
    pub fn enter_live_mode(&mut self) -> Result<(), String> {
        if self.in_live_mode {
            return Ok(());
        }
        if !self.transport.is_mock() {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.send_keepalive()?;
        self.transport.flush_output()?;
        if !self.transport.is_mock() {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.in_live_mode = true;
        Ok(())
    }

    /// Handshake completo de sessão: clear → info → motion timeout → brightness → live.
    /// Retorna `(Option<info>, Option<info_err>)` para que erros sejam logados sem esconder causa.
    pub fn initialize_session(
        &mut self,
        brightness: u8,
    ) -> Result<(Option<String>, Option<String>), String> {
        self.device_clear()?;
        let (info, info_err) = match self.get_device_info() {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(e)),
        };
        let _ = self.set_motion_timeout(0, 3);
        self.set_brightness(brightness)?;
        self.enter_live_mode()?;
        Ok((info, info_err))
    }

    /// Ajusta brilho interrompendo e retomando o modo live (exigência do firmware TXW818).
    pub fn change_brightness_live(&mut self, value: u8) -> Result<(), String> {
        self.send_stop_marker()?;
        self.set_brightness(value)?;
        self.enter_live_mode()?;
        self.invalidate_cache();
        Ok(())
    }

    pub fn get_device_info(&mut self) -> Result<String, String> {
        let pkt = build_cmd_packet(SafeCommand::GetDeviceInfo, &[]);
        self.transport.write_all_bytes(&pkt)?;
        self.transport.flush_output()?;

        let mut acc = Vec::with_capacity(512);
        let mut chunk = [0u8; 256];
        let mut expected_len: Option<usize> = None;
        for _ in 0..8 {
            let n = match self.transport.read_bytes(&mut chunk) {
                Ok(n) => n,
                Err(_) if !acc.is_empty() => break,
                Err(e) => return Err(e),
            };
            if n == 0 {
                break;
            }
            acc.extend_from_slice(&chunk[..n]);
            if expected_len.is_none() && acc.len() >= 4 && acc[0..2] == MAGIC {
                expected_len = Some(usize::from(u16::from_le_bytes([acc[2], acc[3]])));
            }
            if let Some(len) = expected_len
                && acc.len() >= len
            {
                break;
            }
        }
        let val = parse_device_info_response(&acc)?;
        let summary = val.to_string();
        self.device_info_summary = Some(summary.clone());
        Ok(summary)
    }

    pub fn set_brightness(&mut self, value: u8) -> Result<(), String> {
        let pkt = build_cmd_packet(SafeCommand::SetLight, &[value.min(100)]);
        self.transport.write_all_bytes(&pkt)?;
        self.transport.flush_output()
    }

    pub fn send_keepalive(&mut self) -> Result<(), String> {
        let pkt = build_cmd_packet(SafeCommand::KeepAlive, &[]);
        self.transport.write_all_bytes(&pkt)?;
        self.keepalives_sent += 1;
        Ok(())
    }

    /// Envia quadro JPEG somente se o conteúdo mudou (`dirty-only`), garantindo modo live ativo.
    pub fn send_rgb_frame(
        &mut self,
        rgb: &[u8],
        width: u16,
        height: u16,
        max_kb: usize,
    ) -> Result<bool, String> {
        self.send_rgb_frame_with_quality(rgb, width, height, 88, max_kb)
    }

    /// Igual a `send_rgb_frame`, mas permite escolher a qualidade JPEG inicial (ex.: 78 para 30–60 Hz).
    pub fn send_rgb_frame_with_quality(
        &mut self,
        rgb: &[u8],
        width: u16,
        height: u16,
        initial_quality: u8,
        max_kb: usize,
    ) -> Result<bool, String> {
        if !self.in_live_mode {
            self.enter_live_mode()?;
        }
        let hash = fnv1a_64(rgb);
        if self.last_frame_hash == Some(hash) {
            return Ok(false);
        }
        let (jpeg, _q) = encode_rgb_to_jpeg(rgb, width, height, initial_quality, max_kb)?;
        let frame = build_jpeg_frame(&jpeg);
        self.transport.flush_output()?;
        self.transport.write_all_bytes(&frame)?;
        self.frames_sent += 1;
        self.last_frame_hash = Some(hash);
        Ok(true)
    }

    pub fn invalidate_cache(&mut self) {
        self.last_frame_hash = None;
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_packet_format_and_checksum() {
        let pkt = build_cmd_packet(SafeCommand::SetLight, &[80]);
        assert_eq!(pkt.len(), 8);
        assert_eq!(pkt[0], 0x55);
        assert_eq!(pkt[1], 0xAA);
        assert_eq!(u16::from_le_bytes([pkt[2], pkt[3]]), 8);
        assert_eq!(pkt[4], 0x03);
        assert_eq!(pkt[5], 80);
        let expected_csum = checksum_u16_le(&pkt[..6]);
        assert_eq!([pkt[6], pkt[7]], expected_csum);
    }

    #[test]
    fn jpeg_frame_framing_and_checksum() {
        let fake_jpeg = vec![0xFF, 0xD8, 0x11, 0x22, 0xFF, 0xD9];
        let frame = build_jpeg_frame(&fake_jpeg);
        assert_eq!(frame.len(), 4 + fake_jpeg.len() + 2);
        assert_eq!(
            u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]),
            fake_jpeg.len() as u32
        );
        let expected = checksum_u16_le(&frame[..frame.len() - 2]);
        assert_eq!([frame[frame.len() - 2], frame[frame.len() - 1]], expected);
    }

    #[test]
    fn mock_driver_info_keepalive_and_dirty_only() {
        let mock = MockSerialTransport::with_mock_device_info();
        let mut drv = JungleLeopardLcdDriver::new(mock);

        let (info, err) = drv.initialize_session(80).unwrap();
        assert!(err.is_none());
        assert!(info.unwrap().contains("TXW818-MOCK"));
        assert!(drv.is_live());

        let pattern = generate_test_pattern_rgb(960, 480);
        assert!(drv.send_rgb_frame(&pattern, 960, 480, 80).unwrap());
        assert_eq!(drv.frames_sent, 1);

        // Mesmo padrão deve ser pulado (dirty-only).
        assert!(!drv.send_rgb_frame(&pattern, 960, 480, 80).unwrap());
        assert_eq!(drv.frames_sent, 1);

        let ka_before = drv.keepalives_sent;
        drv.send_keepalive().unwrap();
        assert_eq!(drv.keepalives_sent, ka_before + 1);
    }

    #[test]
    fn adaptive_jpeg_quality_respects_budget() {
        let pattern = generate_test_pattern_rgb(960, 480);
        let (jpeg, q) = encode_rgb_to_jpeg(&pattern, 960, 480, 96, 60).unwrap();
        assert!(jpeg.len() <= 60 * 1024 || q == 1);
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert!(jpeg.ends_with(&[0xFF, 0xD9]));
    }

    #[test]
    fn jpeg_always_uses_yuv420_sampling() {
        let pattern = generate_test_pattern_rgb(960, 480);
        let (jpeg, _q) = encode_rgb_to_jpeg(&pattern, 960, 480, 95, 200).unwrap();
        // Procura segmento SOF0 (FF C0) e confirma sampling factor 0x22 (YUV 4:2:0) no componente Y.
        let mut found_sof0 = false;
        let mut i = 0;
        while i + 12 < jpeg.len() {
            if jpeg[i] == 0xFF && jpeg[i + 1] == 0xC0 {
                // +2..+4 len, +4 precision, +5..+7 height, +7..+9 width, +9 ncomp, +10 comp_id, +11 sampling
                assert_eq!(
                    jpeg[i + 11],
                    0x22,
                    "Esperado YUV 4:2:0 (0x22), encontrado 0x{:02X}",
                    jpeg[i + 11]
                );
                found_sof0 = true;
                break;
            }
            i += 1;
        }
        assert!(found_sof0, "Segmento SOF0 (FF C0) não encontrado no JPEG");
    }

    #[test]
    fn rejects_bad_magic_and_checksum() {
        let mock = MockSerialTransport::with_mock_device_info();
        let mut bad_magic = mock.next_read.clone();
        bad_magic[0] = 0x00;
        assert!(parse_device_info_response(&bad_magic).is_err());

        let mut bad_csum = mock.next_read.clone();
        let last = bad_csum.len() - 1;
        bad_csum[last] ^= 0xFF;
        assert!(parse_device_info_response(&bad_csum).is_err());
    }
}
