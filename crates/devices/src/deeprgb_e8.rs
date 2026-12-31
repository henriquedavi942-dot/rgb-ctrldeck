//! Driver clean-room para controladora DeepRGB E8 / E8 F (`2023:1408` / `2023:1407`).
//!
//! Protocolo documentado em `docs/protocolos/deeprgb-e8.md`.
//! Créditos de referência: OpenRGB `Controllers/DRGBController/DRGBController.cpp`
//! (Zhi Yan, GPL-2.0-or-later) para o keepalive `0x65`.
//! Não implementa gravação de firmware/bootloader nem controle de ventoinhas.

use hidapi::{HidApi, HidDevice};
use rgb_ctrldeck_core::{ColorMode, Rgb};

pub const VID: u16 = 0x2023;
pub const PID_E8F: u16 = 0x1408;
pub const PID_E8: u16 = 0x1407;
pub const PACKET_SIZE: usize = 65;
pub const MAX_PAYLOAD_BYTES: usize = 63;
pub const MAX_CHANNELS: usize = 8;
pub const MAX_LEDS_PER_CHANNEL: usize = 132;
pub const MAX_TOTAL_LEDS: usize = 1024;
pub const MAX_LEDS_PER_PACKET_RGB888: usize = 21;

pub const CMD_QUERY_FIRMWARE: u8 = 0x02;
pub const CMD_FRAME_HEADER: u8 = 0x46;
pub const CMD_KEEPALIVE: u8 = 0x65;
pub const KEEPALIVE_INTERVAL_MS: u64 = 450;
pub const DATA_SEQ_BASE: u8 = 0x47;
pub const DATA_SEQ_LAST_OFFSET: u8 = 0x5C; // 92 decimal
pub const MODE_COMPRESSED_4BIT: u8 = 0xAA;
pub const MODE_RGB888: u8 = 0xBB;

/// Transporte HID abstrato para permitir modo simulado obrigatório.
pub trait HidTransport: Send {
    fn write_report(&mut self, data: &[u8; PACKET_SIZE]) -> Result<(), String>;
    fn read_report(&mut self, buf: &mut [u8]) -> Result<usize, String>;
}

/// Transporte HID real usando `hidapi` (Windows native).
pub struct RealHidTransport {
    device: HidDevice,
}

impl RealHidTransport {
    pub fn open_first() -> Result<(Self, u16), String> {
        let api = HidApi::new().map_err(|e| format!("Falha ao iniciar HID: {e}"))?;
        let candidate = api
            .device_list()
            .find(|info| {
                info.vendor_id() == VID
                    && (info.product_id() == PID_E8F || info.product_id() == PID_E8)
                    && matches!(info.interface_number(), 0 | 2 | -1)
            })
            .ok_or_else(|| {
                "DeepRGB E8/E8 F (2023:1408 ou 2023:1407) não encontrada. \
                 Feche SignalRGB e DRGBmod antes de conectar."
                    .to_string()
            })?;

        let pid = candidate.product_id();
        let path = candidate.path();
        let device = api
            .open_path(path)
            .map_err(|e| format!("Falha ao abrir DeepRGB E8/E8 F ({pid:04X}): {e}"))?;
        Ok((Self { device }, pid))
    }
}

impl HidTransport for RealHidTransport {
    fn write_report(&mut self, data: &[u8; PACKET_SIZE]) -> Result<(), String> {
        self.device
            .write(data)
            .map(|_| ())
            .map_err(|e| format!("Erro de escrita HID na E8/E8 F: {e}"))
    }

    fn read_report(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.device
            .read_timeout(buf, 500)
            .map_err(|e| format!("Erro de leitura HID na E8/E8 F: {e}"))
    }
}

/// Transporte simulado para testes automatizados e execução com `--mock`.
#[derive(Default)]
pub struct MockHidTransport {
    pub written_packets: Vec<[u8; PACKET_SIZE]>,
    pub simulated_firmware: [u8; 6],
}

impl MockHidTransport {
    pub fn new(fw: [u8; 4]) -> Self {
        Self {
            written_packets: Vec::new(),
            simulated_firmware: [0x00, 0x02, fw[0], fw[1], fw[2], fw[3]],
        }
    }
}

impl HidTransport for MockHidTransport {
    fn write_report(&mut self, data: &[u8; PACKET_SIZE]) -> Result<(), String> {
        self.written_packets.push(*data);
        Ok(())
    }

    fn read_report(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        let n = buf.len().min(self.simulated_firmware.len());
        buf[..n].copy_from_slice(&self.simulated_firmware[..n]);
        Ok(n)
    }
}

/// Codifica os 8 canais nos pacotes HID de 65 bytes da DeepRGB E8/E8 F.
pub fn encode_frame(
    channels: &[Vec<Rgb>],
    mode: ColorMode,
) -> Result<Vec<[u8; PACKET_SIZE]>, String> {
    if channels.len() > MAX_CHANNELS {
        return Err(format!(
            "Número de canais inválido: {} (máximo {MAX_CHANNELS})",
            channels.len()
        ));
    }

    let mut header = [0u8; PACKET_SIZE];
    header[0] = 0x00;
    header[1] = CMD_FRAME_HEADER;
    header[2] = match mode {
        ColorMode::Rgb888 => MODE_RGB888,
        ColorMode::Compressed4Bit => MODE_COMPRESSED_4BIT,
    };

    let mut raw_rgb = Vec::new();
    let mut total_leds = 0usize;

    for ch_idx in 0..MAX_CHANNELS {
        let leds = channels.get(ch_idx).map(Vec::as_slice).unwrap_or(&[]);
        if leds.len() > MAX_LEDS_PER_CHANNEL {
            return Err(format!(
                "Canal {} excede limite: {} LEDs (máximo {MAX_LEDS_PER_CHANNEL})",
                ch_idx + 1,
                leds.len()
            ));
        }
        total_leds += leds.len();
        if total_leds > MAX_TOTAL_LEDS {
            return Err(format!(
                "Total de LEDs ({total_leds}) excede limite do dispositivo ({MAX_TOTAL_LEDS})"
            ));
        }
        let count = leds.len() as u16;
        header[3 + ch_idx * 2] = (count >> 8) as u8;
        header[3 + ch_idx * 2 + 1] = (count & 0xFF) as u8;

        for c in leds {
            raw_rgb.push(c.r);
            raw_rgb.push(c.g);
            raw_rgb.push(c.b);
        }
    }

    let payload = match mode {
        ColorMode::Rgb888 => raw_rgb,
        ColorMode::Compressed4Bit => compress_4bit(&raw_rgb),
    };

    let mut packets = Vec::with_capacity(1 + payload.len().div_ceil(MAX_PAYLOAD_BYTES));
    packets.push(header);

    let multiplier = match mode {
        ColorMode::Rgb888 => 1usize,
        ColorMode::Compressed4Bit => 2usize,
    };
    let data_packet_count = if total_leds == 0 {
        1
    } else {
        total_leds.div_ceil(MAX_LEDS_PER_PACKET_RGB888 * multiplier)
    };

    for i in 0..data_packet_count {
        let mut pkt = [0u8; PACKET_SIZE];
        pkt[0] = 0x00;
        let mut seq = DATA_SEQ_BASE.wrapping_add(i as u8);
        if i + 1 == data_packet_count {
            seq = seq.wrapping_add(DATA_SEQ_LAST_OFFSET);
        }
        pkt[1] = seq;

        let start = i * MAX_PAYLOAD_BYTES;
        if start < payload.len() {
            let end = (start + MAX_PAYLOAD_BYTES).min(payload.len());
            let slice = &payload[start..end];
            pkt[2..2 + slice.len()].copy_from_slice(slice);
        }
        packets.push(pkt);
    }

    Ok(packets)
}

/// Empacota 2 LEDs (6 bytes RGB) em 3 bytes com 4 bits por canal (`0xAA`).
fn compress_4bit(raw_rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw_rgb.len().div_ceil(2));
    for chunk in raw_rgb.chunks(6) {
        let b = |idx: usize| -> u8 { chunk.get(idx).copied().unwrap_or(0) >> 4 };
        out.push(b(0) | (b(1) << 4));
        out.push(b(2) | (b(3) << 4));
        out.push(b(4) | (b(5) << 4));
    }
    out
}

/// Driver de alto nível com cache `dirty-only`.
pub struct DeepRgbE8Driver<T: HidTransport> {
    transport: T,
    last_frame_bytes: Option<Vec<u8>>,
    pub packets_sent: u64,
    pub frames_skipped_dirty: u64,
    pub firmware: Option<String>,
}

impl<T: HidTransport> DeepRgbE8Driver<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            last_frame_bytes: None,
            packets_sent: 0,
            frames_skipped_dirty: 0,
            firmware: None,
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn query_firmware(&mut self) -> Result<String, String> {
        let mut req = [0u8; PACKET_SIZE];
        req[0] = 0x00;
        req[1] = CMD_QUERY_FIRMWARE;
        self.transport.write_report(&req)?;
        self.packets_sent += 1;

        let mut resp = [0u8; 6];
        let n = self.transport.read_report(&mut resp)?;
        if n < 5 {
            return Err(format!("Resposta de firmware curta ({n} bytes)"));
        }
        // hidapi no Windows costuma omitir o Report ID (0x00), ou deslocar o buffer em 1 byte.
        let ver = if resp[0] == CMD_QUERY_FIRMWARE
            || n < 6
            || (resp[0] == 0x00 && resp[1] == 0x00 && resp[2] > 0 && resp[5] == 0x00)
        {
            format!("{}.{}.{}.{}", resp[1], resp[2], resp[3], resp[4])
        } else {
            format!("{}.{}.{}.{}", resp[2], resp[3], resp[4], resp[5])
        };
        self.firmware = Some(ver.clone());
        Ok(ver)
    }

    /// Mantém a controladora fora do efeito salvo em memória durante modos estáticos (<= 500 ms).
    pub fn send_keepalive(&mut self) -> Result<(), String> {
        let mut pkt = [0u8; PACKET_SIZE];
        pkt[0] = 0x00;
        pkt[1] = CMD_KEEPALIVE;
        self.transport.write_report(&pkt)?;
        self.packets_sent += 1;
        Ok(())
    }

    /// Envia o quadro somente se mudou em relação ao último enviado (`dirty-only`).
    /// Retorna `Ok(true)` quando enviou ou `Ok(false)` quando pulou por estar igual.
    pub fn send_frame(&mut self, channels: &[Vec<Rgb>], mode: ColorMode) -> Result<bool, String> {
        let mut fingerprint = Vec::with_capacity(1 + 106 * 3);
        fingerprint.push(match mode {
            ColorMode::Rgb888 => MODE_RGB888,
            ColorMode::Compressed4Bit => MODE_COMPRESSED_4BIT,
        });
        for ch in channels.iter().take(MAX_CHANNELS) {
            let len = ch.len() as u16;
            fingerprint.push((len >> 8) as u8);
            fingerprint.push((len & 0xFF) as u8);
            for c in ch {
                fingerprint.push(c.r);
                fingerprint.push(c.g);
                fingerprint.push(c.b);
            }
        }

        if self.last_frame_bytes.as_deref() == Some(fingerprint.as_slice()) {
            self.frames_skipped_dirty += 1;
            return Ok(false);
        }

        let packets = encode_frame(channels, mode)?;
        for pkt in &packets {
            self.transport.write_report(pkt)?;
            self.packets_sent += 1;
        }
        self.last_frame_bytes = Some(fingerprint);
        Ok(true)
    }

    pub fn invalidate_cache(&mut self) {
        self.last_frame_bytes = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase0_channels() -> Vec<Vec<Rgb>> {
        let counts = [22, 12, 24, 0, 24, 24, 0, 0];
        counts
            .iter()
            .map(|&n| vec![Rgb::new(0x10, 0x20, 0x30); n])
            .collect()
    }

    #[test]
    fn encode_106_leds_rgb888_packet_count_and_last_seq() {
        let ch = phase0_channels();
        let pkts = encode_frame(&ch, ColorMode::Rgb888).unwrap();
        // 1 header + ceil(106 / 21) = 1 + 6 = 7 pacotes
        assert_eq!(pkts.len(), 7);
        assert_eq!(pkts[0][0], 0x00);
        assert_eq!(pkts[0][1], CMD_FRAME_HEADER);
        assert_eq!(pkts[0][2], MODE_RGB888);
        // Canal 1 = 22 LEDs (big-endian)
        assert_eq!(pkts[0][3], 0x00);
        assert_eq!(pkts[0][4], 22);
        // Canal 2 = 12 LEDs
        assert_eq!(pkts[0][5], 0x00);
        assert_eq!(pkts[0][6], 12);
        // Último pacote: 0x47 + 5 + 0x5C = 0xA8
        assert_eq!(pkts[1][1], 0x47);
        assert_eq!(pkts[6][1], 0x47 + 5 + 0x5C);
    }

    #[test]
    fn encode_compressed_4bit_packing() {
        let ch = vec![vec![Rgb::new(0xAB, 0xCD, 0xEF), Rgb::new(0x12, 0x34, 0x56)]];
        let pkts = encode_frame(&ch, ColorMode::Compressed4Bit).unwrap();
        assert_eq!(pkts.len(), 2);
        assert_eq!(pkts[0][2], MODE_COMPRESSED_4BIT);
        // byte0 = (A) | (C << 4) = 0xCA
        // byte1 = (E) | (1 << 4) = 0x1E
        // byte2 = (3) | (5 << 4) = 0x53
        assert_eq!(pkts[1][2], 0xCA);
        assert_eq!(pkts[1][3], 0x1E);
        assert_eq!(pkts[1][4], 0x53);
        assert_eq!(pkts[1][1], 0x47 + 0x5C);
    }

    #[test]
    fn dirty_only_skips_identical_frame() {
        let mock = MockHidTransport::new([0, 9, 212, 42]);
        let mut drv = DeepRgbE8Driver::new(mock);
        let ver = drv.query_firmware().unwrap();
        assert_eq!(ver, "0.9.212.42");
        let after_fw = drv.transport().written_packets.len();
        assert_eq!(after_fw, 1);

        let ch = phase0_channels();
        assert!(drv.send_frame(&ch, ColorMode::Rgb888).unwrap());
        let after_first = drv.transport().written_packets.len();
        assert_eq!(after_first, 1 + 7);

        // Segundo envio idêntico deve ser pulado!
        assert!(!drv.send_frame(&ch, ColorMode::Rgb888).unwrap());
        assert_eq!(drv.transport().written_packets.len(), after_first);
        assert_eq!(drv.frames_skipped_dirty, 1);

        // Keepalive 0x65 mantém a controladora fora do efeito em memória.
        drv.send_keepalive().unwrap();
        let last_pkt = drv.transport().written_packets.last().unwrap();
        assert_eq!(last_pkt[0], 0x00);
        assert_eq!(last_pkt[1], CMD_KEEPALIVE);
    }

    #[test]
    fn firmware_handles_omitted_report_id() {
        let mock = MockHidTransport {
            simulated_firmware: [0x02, 0, 9, 212, 42, 0],
            ..Default::default()
        };
        let mut drv = DeepRgbE8Driver::new(mock);
        assert_eq!(drv.query_firmware().unwrap(), "0.9.212.42");
    }

    #[test]
    fn rejects_excessive_led_counts() {
        let too_many_per_ch = vec![vec![Rgb::BLACK; MAX_LEDS_PER_CHANNEL + 1]];
        assert!(encode_frame(&too_many_per_ch, ColorMode::Rgb888).is_err());

        let too_many_total = vec![vec![Rgb::BLACK; 130]; 8]; // 1040 > 1024
        assert!(encode_frame(&too_many_total, ColorMode::Rgb888).is_err());
    }
}
