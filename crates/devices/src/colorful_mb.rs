//! Driver clean-room para controladora ARGB onboard de placa-mãe Colorful (`2F4C:1000` / `2F4C:1018`).
//!
//! Referência de protocolo (GPL-2.0): https://github.com/czw63/colorful-2f4c-openrgb
//! Documentação local: `docs/protocolos/colorful-2f4c.md`.
//! Apenas streaming direto volátil (`0x88` + `0xAA`); zero comandos de hardware não validados
//! e zero escrita em flash/firmware.

use hidapi::{HidApi, HidDevice};
use rgb_ctrldeck_core::Rgb;

use crate::deeprgb_e8::{HidTransport, PACKET_SIZE};

pub const VID: u16 = 0x2F4C;
pub const SUPPORTED_PIDS: &[u16] = &[0x1000, 0x1018];
pub const TARGET_INTERFACE: i32 = 2;
pub const TARGET_USAGE_PAGE: u16 = 0xFF01;

pub const CMD_DIRECT_DATA: u8 = 0x88;
pub const CMD_END_TRANSFER: u8 = 0xFF;
pub const CMD_COMMIT: u8 = 0xAA;

pub const MAX_LEDS: usize = 200;
pub const LEDS_PER_PACKET: usize = 20;
pub const DATA_PACKETS: usize = MAX_LEDS / LEDS_PER_PACKET; // 10

/// Verifica se uma interface HID corresponde estritamente à interface de iluminação Colorful `0xFF01`.
pub fn matches_colorful_interface(
    vid: u16,
    pid: u16,
    interface_number: i32,
    usage_page: u16,
) -> bool {
    vid == VID
        && SUPPORTED_PIDS.contains(&pid)
        && interface_number == TARGET_INTERFACE
        && usage_page == TARGET_USAGE_PAGE
}

/// Transporte HID real para placa-mãe Colorful (`2F4C:1000` / `1018`, interface 2, usage page `0xFF01`).
pub struct RealColorfulTransport {
    device: HidDevice,
}

impl RealColorfulTransport {
    pub fn open_first() -> Result<(Self, u16), String> {
        let api = HidApi::new().map_err(|e| format!("Falha ao iniciar HID: {e}"))?;
        let candidate = api
            .device_list()
            .find(|info| {
                matches_colorful_interface(
                    info.vendor_id(),
                    info.product_id(),
                    info.interface_number(),
                    info.usage_page(),
                )
            })
            .ok_or_else(|| {
                "Placa-mãe Colorful (2F4C:1000/1018, interface 2, usage page 0xFF01) não encontrada."
                    .to_string()
            })?;

        let pid = candidate.product_id();
        let path = candidate.path();
        let device = api
            .open_path(path)
            .map_err(|e| format!("Falha ao abrir Colorful ({pid:04X}): {e}"))?;
        Ok((Self { device }, pid))
    }
}

impl HidTransport for RealColorfulTransport {
    fn write_report(&mut self, data: &[u8; PACKET_SIZE]) -> Result<(), String> {
        self.device
            .write(data)
            .map(|_| ())
            .map_err(|e| format!("Erro de escrita HID na Colorful: {e}"))
    }

    fn read_report(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.device
            .read_timeout(buf, 200)
            .map_err(|e| format!("Erro de leitura HID na Colorful: {e}"))
    }
}

/// Constrói os 12 pacotes de 65 bytes (`10` de dados `0x88`, `1` fim `0x88 0xFF`, `1` commit `0xAA`).
pub fn encode_direct_frame(leds: &[Rgb]) -> Vec<[u8; PACKET_SIZE]> {
    let mut packets = Vec::with_capacity(DATA_PACKETS + 2);

    for n in 0..DATA_PACKETS {
        let mut pkt = [0u8; PACKET_SIZE];
        pkt[0] = 0x00; // Report ID
        pkt[1] = 0x01;
        pkt[2] = 0x00;
        pkt[3] = CMD_DIRECT_DATA;
        pkt[4] = n as u8;

        let base = n * LEDS_PER_PACKET;
        for i in 0..LEDS_PER_PACKET {
            let color = leds.get(base + i).copied().unwrap_or(Rgb::BLACK);
            let off = 5 + i * 3;
            pkt[off] = color.r;
            pkt[off + 1] = color.g;
            pkt[off + 2] = color.b;
        }
        packets.push(pkt);
    }

    let mut end_pkt = [0u8; PACKET_SIZE];
    end_pkt[0] = 0x00;
    end_pkt[1] = 0x01;
    end_pkt[2] = 0x00;
    end_pkt[3] = CMD_DIRECT_DATA;
    end_pkt[4] = CMD_END_TRANSFER;
    packets.push(end_pkt);

    let mut commit_pkt = [0u8; PACKET_SIZE];
    commit_pkt[0] = 0x00;
    commit_pkt[1] = 0x01;
    commit_pkt[2] = 0x00;
    commit_pkt[3] = CMD_COMMIT;
    commit_pkt[4] = 0x00;
    packets.push(commit_pkt);

    packets
}

fn hash_leds(leds: &[Rgb]) -> u64 {
    // FNV-1a simples e barato para dirty-only
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in leds {
        for b in [c.r, c.g, c.b] {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h ^= leds.len() as u64;
    h
}

pub struct ColorfulMBoardDriver<T: HidTransport> {
    transport: T,
    last_hash: Option<u64>,
    pub packets_sent: u64,
    pub frames_skipped_dirty: u64,
}

impl<T: HidTransport> ColorfulMBoardDriver<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            last_hash: None,
            packets_sent: 0,
            frames_skipped_dirty: 0,
        }
    }

    /// Envia um frame direto (`dirty-only`), retornando `Ok(true)` quando enviado.
    pub fn send_frame(&mut self, leds: &[Rgb]) -> Result<bool, String> {
        let clamped = if leds.len() > MAX_LEDS {
            &leds[..MAX_LEDS]
        } else {
            leds
        };
        let hash = hash_leds(clamped);
        if self.last_hash == Some(hash) {
            self.frames_skipped_dirty += 1;
            return Ok(false);
        }
        for pkt in encode_direct_frame(clamped) {
            self.transport.write_report(&pkt)?;
            self.packets_sent += 1;
        }
        self.last_hash = Some(hash);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deeprgb_e8::MockHidTransport;

    #[test]
    fn matches_only_ff01_interface2() {
        assert!(matches_colorful_interface(0x2F4C, 0x1000, 2, 0xFF01));
        assert!(matches_colorful_interface(0x2F4C, 0x1018, 2, 0xFF01));
        assert!(!matches_colorful_interface(0x2F4C, 0x1000, 1, 0xFF00));
        assert!(!matches_colorful_interface(0x2F4C, 0x1000, 2, 0xFF00));
        assert!(!matches_colorful_interface(0x2023, 0x1408, 2, 0xFF01));
    }

    #[test]
    fn encode_200_leds_packets_and_commit() {
        let mut leds = vec![Rgb::BLACK; MAX_LEDS];
        leds[0] = Rgb::new(10, 20, 30);
        leds[20] = Rgb::new(40, 50, 60);
        leds[199] = Rgb::new(70, 80, 90);

        let pkts = encode_direct_frame(&leds);
        assert_eq!(pkts.len(), 12);
        assert_eq!(&pkts[0][0..8], &[0x00, 0x01, 0x00, 0x88, 0, 10, 20, 30]);
        assert_eq!(&pkts[1][0..8], &[0x00, 0x01, 0x00, 0x88, 1, 40, 50, 60]);
        assert_eq!(&pkts[9][0..5], &[0x00, 0x01, 0x00, 0x88, 9]);
        assert_eq!(&pkts[9][62..65], &[70, 80, 90]);
        assert_eq!(&pkts[10][0..5], &[0x00, 0x01, 0x00, 0x88, 0xFF]);
        assert_eq!(&pkts[11][0..5], &[0x00, 0x01, 0x00, 0xAA, 0x00]);
    }

    #[test]
    fn dirty_only_skips_identical() {
        let mock = MockHidTransport::new([0, 0, 0, 0]);
        let mut drv = ColorfulMBoardDriver::new(mock);
        let leds = vec![Rgb::new(255, 0, 0); 20];
        assert!(drv.send_frame(&leds).unwrap());
        assert_eq!(drv.packets_sent, 12);
        assert!(!drv.send_frame(&leds).unwrap());
        assert_eq!(drv.frames_skipped_dirty, 1);
        assert_eq!(drv.packets_sent, 12);
    }
}
