//! Codec puro do protocolo de rede OpenRGB SDK (porta 6742, cabeçalho `ORGB` little-endian).
//! Nenhum socket real é aberto: apenas buffers em memória, para uso em modo simulado.

use rgb_ctrldeck_core::color::Rgb;

/// Porta TCP padrão do OpenRGB SDK.
pub const OPENRGB_DEFAULT_PORT: u16 = 6742;

/// Tamanho fixo do cabeçalho `NetPacketHeader`.
pub const HEADER_LEN: usize = 16;

/// Tamanho máximo aceito do payload de um pacote.
pub const MAX_PACKET_SIZE: u32 = 1024 * 1024;

/// Comprimento máximo do nome de cliente enviado em `SetClientName`.
pub const MAX_CLIENT_NAME_LEN: usize = 256;

const MAGIC: [u8; 4] = [0x4F, 0x52, 0x47, 0x42];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRgbCommand {
    RequestControllerCount = 0,
    RequestControllerData = 1,
    RequestProtocolVersion = 40,
    SetClientName = 50,
    UpdateLeds = 1050,
    UpdateZoneLeds = 1051,
    UpdateSingleLed = 1052,
    SetCustomMode = 1100,
    UpdateMode = 1101,
}

impl OpenRgbCommand {
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::RequestControllerCount),
            1 => Some(Self::RequestControllerData),
            40 => Some(Self::RequestProtocolVersion),
            50 => Some(Self::SetClientName),
            1050 => Some(Self::UpdateLeds),
            1051 => Some(Self::UpdateZoneLeds),
            1052 => Some(Self::UpdateSingleLed),
            1100 => Some(Self::SetCustomMode),
            1101 => Some(Self::UpdateMode),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetPacketHeader {
    pub device_index: u32,
    pub command_id: u32,
    pub data_size: u32,
}

impl NetPacketHeader {
    pub fn new(device_index: u32, command_id: u32, data_size: u32) -> Result<Self, String> {
        if data_size > MAX_PACKET_SIZE {
            return Err(format!("payload excede {MAX_PACKET_SIZE} bytes"));
        }
        Ok(Self {
            device_index,
            command_id,
            data_size,
        })
    }

    pub fn command(&self) -> Option<OpenRgbCommand> {
        OpenRgbCommand::from_u32(self.command_id)
    }
}

fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

pub fn encode_header(header: &NetPacketHeader) -> [u8; HEADER_LEN] {
    let mut out = [0u8; HEADER_LEN];
    out[0..4].copy_from_slice(&MAGIC);
    out[4..8].copy_from_slice(&header.device_index.to_le_bytes());
    out[8..12].copy_from_slice(&header.command_id.to_le_bytes());
    out[12..16].copy_from_slice(&header.data_size.to_le_bytes());
    out
}

pub fn decode_header(buf: &[u8]) -> Result<NetPacketHeader, String> {
    if buf.len() < HEADER_LEN {
        return Err(format!("cabeçalho OpenRGB exige {HEADER_LEN} bytes"));
    }
    if buf[0..4] != MAGIC {
        return Err("magic OpenRGB inválido".to_string());
    }
    let data_size = read_u32_le(buf, 12);
    if data_size > MAX_PACKET_SIZE {
        return Err(format!("data_size excede {MAX_PACKET_SIZE} bytes"));
    }
    Ok(NetPacketHeader {
        device_index: read_u32_le(buf, 4),
        command_id: read_u32_le(buf, 8),
        data_size,
    })
}

pub fn encode_packet(header: &NetPacketHeader, payload: &[u8]) -> Result<Vec<u8>, String> {
    if payload.len() as u32 != header.data_size {
        return Err("data_size divergente do payload".to_string());
    }
    if payload.len() > MAX_PACKET_SIZE as usize {
        return Err("pacote excede o tamanho máximo".to_string());
    }
    let total = HEADER_LEN + payload.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&encode_header(header));
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn decode_packet(buf: &[u8]) -> Result<(NetPacketHeader, &[u8]), String> {
    let header = decode_header(buf)?;
    let end = HEADER_LEN + header.data_size as usize;
    if buf.len() < end {
        return Err("pacote OpenRGB truncado".to_string());
    }
    Ok((header, &buf[HEADER_LEN..end]))
}

pub fn encode_set_client_name(name: &str) -> Result<Vec<u8>, String> {
    if name.is_empty() {
        return Err("nome de cliente vazio".to_string());
    }
    if name.len() > MAX_CLIENT_NAME_LEN {
        return Err("nome de cliente longo demais".to_string());
    }
    if name.as_bytes().contains(&0) {
        return Err("nome de cliente contém NUL".to_string());
    }
    let payload = name.as_bytes().to_vec();
    let header = NetPacketHeader::new(
        0,
        OpenRgbCommand::SetClientName.as_u32(),
        payload.len() as u32,
    )?;
    encode_packet(&header, &payload)
}

/// Codifica `UpdateLeds`: `[data_len u32 LE, count u16 LE, (r, g, b, 0x00) ...]`.
/// `data_len` é o tamanho total do payload (cabeçalho interno + LEDs).
pub fn encode_update_leds(device_index: u32, leds: &[Rgb]) -> Result<Vec<u8>, String> {
    if leds.is_empty() {
        return Err("UpdateLeds sem LEDs".to_string());
    }
    if leds.len() > u16::MAX as usize {
        return Err("UpdateLeds excede 65535 LEDs".to_string());
    }
    let count = leds.len() as u16;
    let data_size = 6 + leds.len() * 4;
    let mut payload = Vec::with_capacity(data_size);
    payload.extend_from_slice(&(data_size as u32).to_le_bytes());
    payload.extend_from_slice(&count.to_le_bytes());
    for led in leds {
        payload.push(led.r);
        payload.push(led.g);
        payload.push(led.b);
        payload.push(0x00);
    }
    let header = NetPacketHeader::new(
        device_index,
        OpenRgbCommand::UpdateLeds.as_u32(),
        data_size as u32,
    )?;
    encode_packet(&header, &payload)
}

pub fn encode_update_single_led(
    device_index: u32,
    led_index: u32,
    color: Rgb,
) -> Result<Vec<u8>, String> {
    let mut payload = Vec::with_capacity(8);
    payload.extend_from_slice(&led_index.to_le_bytes());
    payload.push(color.r);
    payload.push(color.g);
    payload.push(color.b);
    payload.push(0x00);
    let header = NetPacketHeader::new(
        device_index,
        OpenRgbCommand::UpdateSingleLed.as_u32(),
        payload.len() as u32,
    )?;
    encode_packet(&header, &payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[test]
    fn header_round_trip() {
        let header = NetPacketHeader::new(3, OpenRgbCommand::UpdateLeds.as_u32(), 8).unwrap();
        let raw = encode_header(&header);
        assert_eq!(raw.len(), HEADER_LEN);
        assert_eq!(&raw[0..4], b"ORGB");
        let decoded = decode_header(&raw).unwrap();
        assert_eq!(decoded, header);
        assert_eq!(decoded.command(), Some(OpenRgbCommand::UpdateLeds));
    }

    #[test]
    fn packet_round_trip() {
        let header =
            NetPacketHeader::new(1, OpenRgbCommand::RequestControllerCount.as_u32(), 4).unwrap();
        let buf = encode_packet(&header, &[9, 8, 7, 6]).unwrap();
        let (decoded, payload) = decode_packet(&buf).unwrap();
        assert_eq!(decoded, header);
        assert_eq!(payload, &[9, 8, 7, 6]);
    }

    #[test]
    fn rejects_bad_magic_and_short_buffer() {
        let mut raw = encode_header(&NetPacketHeader::new(0, 0, 0).unwrap());
        raw[0] = b'X';
        assert!(decode_header(&raw).is_err());
        assert!(decode_header(&raw[..HEADER_LEN - 1]).is_err());
        assert!(decode_packet(&raw[..HEADER_LEN - 1]).is_err());
    }

    #[test]
    fn rejects_oversized_payload() {
        assert!(NetPacketHeader::new(0, 0, MAX_PACKET_SIZE + 1).is_err());
        let mut raw = encode_header(&NetPacketHeader::new(0, 0, 0).unwrap());
        raw[12..16].copy_from_slice(&(MAX_PACKET_SIZE + 1).to_le_bytes());
        assert!(decode_header(&raw).is_err());
        let header = NetPacketHeader::new(0, 0, 4).unwrap();
        assert!(encode_packet(&header, &[1, 2, 3]).is_err());
    }

    #[test]
    fn rejects_truncated_packet() {
        let header = NetPacketHeader::new(0, 50, 8).unwrap();
        let buf = encode_packet(&header, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert!(decode_packet(&buf[..HEADER_LEN + 4]).is_err());
    }

    #[test]
    fn update_leds_layout() {
        let buf = encode_update_leds(2, &[rgb(1, 2, 3), rgb(4, 5, 6)]).unwrap();
        let (header, payload) = decode_packet(&buf).unwrap();
        assert_eq!(header.device_index, 2);
        assert_eq!(header.command(), Some(OpenRgbCommand::UpdateLeds));
        assert_eq!(payload, &[14, 0, 0, 0, 2, 0, 1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(read_u32_le(payload, 0), 14);
        assert_eq!(u16::from_le_bytes([payload[4], payload[5]]), 2);
    }

    #[test]
    fn update_leds_edge_cases() {
        assert!(encode_update_leds(0, &[]).is_err());
        let many = vec![rgb(0, 0, 0); u16::MAX as usize + 1];
        assert!(encode_update_leds(0, &many).is_err());
        let max_ok = vec![rgb(7, 8, 9); u16::MAX as usize];
        assert!(encode_update_leds(0, &max_ok).is_ok());
    }

    #[test]
    fn update_single_led_layout() {
        let buf = encode_update_single_led(5, 12, rgb(10, 20, 30)).unwrap();
        let (header, payload) = decode_packet(&buf).unwrap();
        assert_eq!(header.device_index, 5);
        assert_eq!(header.command(), Some(OpenRgbCommand::UpdateSingleLed));
        assert_eq!(payload, &[12, 0, 0, 0, 10, 20, 30, 0]);
    }

    #[test]
    fn set_client_name_layout() {
        let buf = encode_set_client_name("CtrlDeck").unwrap();
        let (header, payload) = decode_packet(&buf).unwrap();
        assert_eq!(header.command(), Some(OpenRgbCommand::SetClientName));
        assert_eq!(payload, b"CtrlDeck");
        assert!(encode_set_client_name("").is_err());
        assert!(encode_set_client_name("a\u{0}b").is_err());
        let long = "x".repeat(MAX_CLIENT_NAME_LEN + 1);
        assert!(encode_set_client_name(&long).is_err());
        assert!(encode_set_client_name("y".repeat(MAX_CLIENT_NAME_LEN).as_str()).is_ok());
    }

    #[test]
    fn decode_packet_rejects_empty_and_truncated_buffers() {
        // Tamanho fixo do cabeçalho `NetPacketHeader` da especificação OpenRGB.
        const HEADER_LEN: usize = 16;

        // 1) Buffer vazio: deve falhar de forma limpa, sem pânico.
        assert!(decode_packet(&[]).is_err());

        // 2) Buffers menores que o cabeçalho (inclusive com magic parcial).
        for len in 1..HEADER_LEN {
            let mut buf = vec![0u8; len];
            buf[0] = b'O';
            if len > 1 {
                buf[1] = b'R';
            }
            if len > 2 {
                buf[2] = b'G';
            }
            if len > 3 {
                buf[3] = b'B';
            }
            assert!(
                decode_packet(&buf).is_err(),
                "buffer de {len} bytes (menor que o cabeçalho) deveria falhar"
            );
        }

        // 3) Cabeçalho válido, porém payload truncado (faltam bytes anunciados).
        let full = encode_set_client_name("CtrlDeck").unwrap();
        assert!(
            full.len() > HEADER_LEN,
            "pacote de referência deveria ter payload"
        );
        for len in HEADER_LEN..full.len() {
            let truncated = &full[..len];
            assert!(
                decode_packet(truncated).is_err(),
                "payload truncado em {len} bytes deveria falhar"
            );
        }

        // 4) Magic inválido: cabeçalho completo e payload coerente, porém os
        //    primeiros 4 bytes não são a assinatura `"ORGB"`. Sem esta checagem,
        //    uma regressão passaria invisível.
        let mut bad_magic = full.clone();
        bad_magic[..4].copy_from_slice(&[b'O', b'R', b'G', b'B' ^ 0x01]);
        assert!(
            decode_packet(&bad_magic).is_err(),
            "magic inválido (último byte trocado) deveria ser rejeitado"
        );

        // 5) Magic zerado mantendo `pkt_size` válido: apenas a checagem de
        //    assinatura pode justificar o erro.
        let mut zero_magic = full.clone();
        zero_magic[..4].copy_from_slice(&[0u8; 4]);
        assert!(
            decode_packet(&zero_magic).is_err(),
            "magic zerado deveria ser rejeitado"
        );

        // 6) Assinatura em ordem errada também é rejeitada.
        let mut swapped = full.clone();
        swapped[..4].copy_from_slice(b"GRBO");
        assert!(
            decode_packet(&swapped).is_err(),
            "assinatura fora de ordem deveria ser rejeitada"
        );

        //sanity: o pacote completo continua decodificando corretamente
        assert!(decode_packet(&full).is_ok());
    }

    #[test]
    fn client_name_limit_is_measured_in_bytes_not_chars() {
        // "ç" é 1 char, porém 2 bytes em UTF-8.
        let multibyte = "ç".repeat(MAX_CLIENT_NAME_LEN);
        assert_eq!(multibyte.chars().count(), MAX_CLIENT_NAME_LEN);
        assert!(multibyte.len() > MAX_CLIENT_NAME_LEN);
        assert!(encode_set_client_name(&multibyte).is_err());

        // Nome multibyte misto ("çãõ" = 6 bytes / 3 chars) estourando o limite em bytes.
        let mixed = "çãõ".repeat(MAX_CLIENT_NAME_LEN / 2 + 1);
        assert!(mixed.len() > MAX_CLIENT_NAME_LEN);
        assert!(encode_set_client_name(&mixed).is_err());

        // Ainda é aceito quando o total em bytes é exatamente o limite.
        if MAX_CLIENT_NAME_LEN >= 2 {
            let exact = "ç".repeat(MAX_CLIENT_NAME_LEN / 2);
            assert_eq!(exact.len(), MAX_CLIENT_NAME_LEN);
            assert!(encode_set_client_name(&exact).is_ok());
        }
    }

    #[test]
    fn command_ids_match_spec() {
        assert_eq!(OpenRgbCommand::RequestControllerCount.as_u32(), 0);
        assert_eq!(OpenRgbCommand::RequestControllerData.as_u32(), 1);
        assert_eq!(OpenRgbCommand::RequestProtocolVersion.as_u32(), 40);
        assert_eq!(OpenRgbCommand::SetClientName.as_u32(), 50);
        assert_eq!(OpenRgbCommand::UpdateLeds.as_u32(), 1050);
        assert_eq!(OpenRgbCommand::UpdateZoneLeds.as_u32(), 1051);
        assert_eq!(OpenRgbCommand::UpdateSingleLed.as_u32(), 1052);
        assert_eq!(OpenRgbCommand::SetCustomMode.as_u32(), 1100);
        assert_eq!(OpenRgbCommand::UpdateMode.as_u32(), 1101);
        assert_eq!(
            OpenRgbCommand::from_u32(1052),
            Some(OpenRgbCommand::UpdateSingleLed)
        );
        assert_eq!(OpenRgbCommand::from_u32(9999), None);
        assert_eq!(OPENRGB_DEFAULT_PORT, 6742);
    }
}
