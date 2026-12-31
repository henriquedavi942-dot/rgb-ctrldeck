//! Driver puro-Rust (clean-room) para módulos de RAM RGB com controlador **ENE SMBus**
//! (ex.: Asgard Valkyrie DDR5 em `0x71`/`0x73`).
//!
//! Crédito de protocolo: **OpenRGB `ENESMBusController`** (Adam Honse / CalcProgrammer1,
//! `SPDX-License-Identifier: GPL-2.0-or-later`).
//!
//! Invariantes de segurança:
//! - Bloqueia explicitamente a faixa SPD `0x50..=0x57` (nunca acessada).
//! - Restringe operações à faixa RGB de DIMMs `0x70..=0x77`.
//! - Rejeita módulos cuja identificação em `0x1030..0x1035` contenha `"Micron"`.
//! - **Somente escrita volátil** (`0x80A0 = 0x01`); nunca grava `0xAA` (flash/EEPROM).

use rgb_ctrldeck_core::Rgb;
use serde::{Deserialize, Serialize};

pub const ENE_REG_DEVICE_NAME: u16 = 0x1000;
pub const ENE_REG_MICRON_CHECK: u16 = 0x1030;
pub const ENE_REG_CONFIG_TABLE: u16 = 0x1C00;
pub const ENE_REG_COLORS_DIRECT: u16 = 0x8000;
pub const ENE_REG_COLORS_DIRECT_V2: u16 = 0x8100;
pub const ENE_REG_DIRECT: u16 = 0x8020;
pub const ENE_REG_MODE: u16 = 0x8021;
pub const ENE_MODE_OFF: u8 = 0x00;
pub const ENE_REG_APPLY: u16 = 0x80A0;
pub const ENE_APPLY_VAL: u8 = 0x01;
pub const ENE_CONFIG_LED_COUNT_OFFSET: u16 = 0x02;
pub const ENE_CMD_WRITE_BLOCK: u8 = 0x03;
pub const ENE_MAX_BLOCK_LEN: usize = 15;

/// Endereços proibidos de SPD EEPROM DDR4/DDR5.
pub fn validate_ene_dram_addr(addr: u8) -> Result<(), String> {
    if (0x50..=0x57).contains(&addr) {
        return Err(format!(
            "Bloqueado por segurança: endereço SPD 0x{addr:02X}"
        ));
    }
    if !(0x70..=0x77).contains(&addr) {
        return Err(format!(
            "Endereço 0x{addr:02X} fora da faixa ENE DRAM (0x70..=0x77)"
        ));
    }
    Ok(())
}

/// Abstração de transporte SMBus para permitir modo simulado (`MockEneTransport`) sem hardware.
pub trait EneSmbusTransport {
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<(), String>;
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8, String>;
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<(), String>;
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EneStickInfo {
    pub addr: u8,
    pub version: String,
    pub led_count: u8,
    pub direct_reg: u16,
}

/// Lê um registro interno de 16 bits do chip ENE (big-endian via `word_data` em `cmd=0x00`, leitura em `cmd=0x81`).
pub fn ene_reg_read<T: EneSmbusTransport>(
    transport: &mut T,
    addr: u8,
    reg: u16,
) -> Result<u8, String> {
    validate_ene_dram_addr(addr)?;
    transport.write_word_data(addr, 0x00, reg.swap_bytes())?;
    transport.read_byte_data(addr, 0x81)
}

/// Escreve 1 byte volátil em um registro interno de 16 bits do chip ENE (`cmd=0x00` + `cmd=0x01`).
pub fn ene_reg_write<T: EneSmbusTransport>(
    transport: &mut T,
    addr: u8,
    reg: u16,
    val: u8,
) -> Result<(), String> {
    validate_ene_dram_addr(addr)?;
    // Proteção extra: nunca permite gravar 0xAA (Save Mode) no registro Apply (0x80A0).
    if reg == ENE_REG_APPLY && val == 0xAA {
        return Err("Bloqueado por segurança: escrita flash 0xAA não permitida".to_string());
    }
    transport.write_word_data(addr, 0x00, reg.swap_bytes())?;
    transport.write_byte_data(addr, 0x01, val)
}

/// Escreve até 15 bytes em bloco (`cmd = 0x03`), conforme suporte ENE V1/V2.
/// Cai automaticamente em escrita byte-a-byte se o bloco falhar no controlador SMBus.
pub fn ene_reg_write_block<T: EneSmbusTransport>(
    transport: &mut T,
    addr: u8,
    reg: u16,
    data: &[u8],
) -> Result<(), String> {
    validate_ene_dram_addr(addr)?;
    if data.is_empty() || data.len() > ENE_MAX_BLOCK_LEN {
        return Err(format!(
            "Tamanho de bloco ENE inválido: {} (esperado 1..={ENE_MAX_BLOCK_LEN})",
            data.len()
        ));
    }
    let end_reg = reg
        .checked_add(data.len() as u16)
        .ok_or_else(|| "Overflow de endereço de registro ENE".to_string())?;
    if reg <= ENE_REG_APPLY && ENE_REG_APPLY < end_reg {
        return Err("Bloqueado por segurança: escrita em bloco sobre 0x80A0 (APPLY)".to_string());
    }
    transport.write_word_data(addr, 0x00, reg.swap_bytes())?;
    if transport
        .write_block_data(addr, ENE_CMD_WRITE_BLOCK, data)
        .is_ok()
    {
        return Ok(());
    }
    for (offset, byte) in data.iter().copied().enumerate() {
        ene_reg_write(transport, addr, reg + offset as u16, byte)?;
    }
    Ok(())
}

/// Seleciona `direct_reg` (`0x8100` v2 ou `0x8000` v1) conforme string de versão do firmware ENE.
pub fn select_direct_reg(version: &str) -> u16 {
    if version.starts_with("AUDA0-E6K5") || version.starts_with("AUMA0-E6K5") {
        ENE_REG_COLORS_DIRECT_V2
    } else {
        ENE_REG_COLORS_DIRECT
    }
}

/// Sonda um endereço `0x70..=0x77` em modo somente leitura para confirmar controlador ENE não-Micron.
pub fn probe_ene_stick<T: EneSmbusTransport>(
    transport: &mut T,
    addr: u8,
) -> Result<Option<EneStickInfo>, String> {
    validate_ene_dram_addr(addr)?;

    let mut name_bytes = [0u8; 16];
    for (i, slot) in name_bytes.iter_mut().enumerate() {
        let Ok(b) = ene_reg_read(transport, addr, ENE_REG_DEVICE_NAME + i as u16) else {
            return Ok(None);
        };
        *slot = b;
    }
    let nul_pos = name_bytes.iter().position(|&b| b == 0).unwrap_or(15);
    let version = String::from_utf8_lossy(&name_bytes[..nul_pos])
        .trim()
        .to_string();

    // Exige assinatura ASCII legível compatível com controladores ENE conhecidos.
    let looks_ene = version.starts_with("AUDA")
        || version.starts_with("AUMA")
        || version.starts_with("DIMM_LED")
        || version.starts_with("LED-");
    if !looks_ene {
        return Ok(None);
    }

    // Verificação de segurança do OpenRGB: ignora chips com "Micron" em 0x1030..0x1035.
    let mut micron_bytes = [0u8; 6];
    for (i, slot) in micron_bytes.iter_mut().enumerate() {
        let Ok(b) = ene_reg_read(transport, addr, ENE_REG_MICRON_CHECK + i as u16) else {
            return Ok(None);
        };
        *slot = b;
    }
    if &micron_bytes == b"Micron" {
        return Ok(None);
    }

    let raw_count = ene_reg_read(
        transport,
        addr,
        ENE_REG_CONFIG_TABLE + ENE_CONFIG_LED_COUNT_OFFSET,
    )
    .unwrap_or(8);
    let led_count = if (1..=16).contains(&raw_count) {
        raw_count
    } else {
        8
    };

    Ok(Some(EneStickInfo {
        addr,
        direct_reg: select_direct_reg(&version),
        version,
        led_count,
    }))
}

/// Controlador ENE DRAM com cache `dirty-only` para evitar tráfego SMBus desnecessário.
pub struct EneDramController {
    pub info: EneStickInfo,
    last_frame: Vec<Rgb>,
    direct_enabled: bool,
    pub packets_sent: u64,
}

impl EneDramController {
    pub fn new(info: EneStickInfo) -> Self {
        Self {
            info,
            last_frame: Vec::new(),
            direct_enabled: false,
            packets_sent: 0,
        }
    }

    pub fn enable_direct_mode<T: EneSmbusTransport>(
        &mut self,
        transport: &mut T,
    ) -> Result<(), String> {
        ene_reg_write(transport, self.info.addr, ENE_REG_DIRECT, 0x01)?;
        ene_reg_write(transport, self.info.addr, ENE_REG_APPLY, ENE_APPLY_VAL)?;
        self.direct_enabled = true;
        Ok(())
    }

    /// Apaga completamente os LEDs em modo volátil (`0x8020=0x00`, `0x8021=0x00`, `0x80A0=0x01`).
    /// Nunca grava `0xAA` (flash/EEPROM).
    pub fn set_off<T: EneSmbusTransport>(&mut self, transport: &mut T) -> Result<(), String> {
        let zeros = vec![0x00u8; usize::from(self.info.led_count) * 3];
        for (chunk_idx, chunk) in zeros.chunks(ENE_MAX_BLOCK_LEN).enumerate() {
            let offset = (chunk_idx * ENE_MAX_BLOCK_LEN) as u16;
            ene_reg_write_block(
                transport,
                self.info.addr,
                self.info.direct_reg + offset,
                chunk,
            )?;
        }
        ene_reg_write(transport, self.info.addr, ENE_REG_DIRECT, 0x00)?;
        ene_reg_write(transport, self.info.addr, ENE_REG_MODE, ENE_MODE_OFF)?;
        ene_reg_write(transport, self.info.addr, ENE_REG_APPLY, ENE_APPLY_VAL)?;
        self.direct_enabled = false;
        Ok(())
    }

    /// Envia cores em ordem **`R, B, G`** via block write de até 15 bytes (2 blocos `15 + 9` para 8 LEDs).
    /// Ignora quadros idênticos ao último enviado (`dirty-only`).
    pub fn set_colors_direct<T: EneSmbusTransport>(
        &mut self,
        transport: &mut T,
        colors: &[Rgb],
    ) -> Result<bool, String> {
        let count = usize::from(self.info.led_count);
        let mut frame = Vec::with_capacity(count);
        for i in 0..count {
            frame.push(
                colors
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| colors.last().copied().unwrap_or(Rgb::BLACK)),
            );
        }
        if frame == self.last_frame {
            return Ok(false);
        }
        if frame.iter().all(|c| *c == Rgb::BLACK) {
            self.set_off(transport)?;
            self.last_frame = frame;
            self.packets_sent += 1;
            return Ok(true);
        }
        if !self.direct_enabled {
            self.enable_direct_mode(transport)?;
        }
        let encoded = encode_ene_rbg(&frame);
        for (chunk_idx, chunk) in encoded.chunks(ENE_MAX_BLOCK_LEN).enumerate() {
            let offset = (chunk_idx * ENE_MAX_BLOCK_LEN) as u16;
            ene_reg_write_block(
                transport,
                self.info.addr,
                self.info.direct_reg + offset,
                chunk,
            )?;
        }
        ene_reg_write(transport, self.info.addr, ENE_REG_APPLY, ENE_APPLY_VAL)?;
        self.last_frame = frame;
        self.packets_sent += 1;
        Ok(true)
    }
}

/// Ordem de bytes do ENE SMBus: `{ R, B, G }` por LED.
pub fn encode_ene_rbg(colors: &[Rgb]) -> Vec<u8> {
    let mut out = Vec::with_capacity(colors.len() * 3);
    for c in colors {
        out.push(c.r);
        out.push(c.b);
        out.push(c.g);
    }
    out
}

/// Transporte simulado em memória para testes unitários sem hardware físico.
#[derive(Default)]
pub struct MockEneTransport {
    pub regs: std::collections::BTreeMap<(u8, u16), u8>,
    selected: Option<(u8, u16)>,
    pub writes: Vec<(u8, u16, u8)>,
    pub block_writes: Vec<(u8, u16, Vec<u8>)>,
    pub fail_block: bool,
}

impl MockEneTransport {
    pub fn seed_stick(&mut self, addr: u8, version: &str, led_count: u8, micron: bool) {
        for (i, b) in version.bytes().take(15).enumerate() {
            self.regs.insert((addr, ENE_REG_DEVICE_NAME + i as u16), b);
        }
        self.regs.insert(
            (addr, ENE_REG_CONFIG_TABLE + ENE_CONFIG_LED_COUNT_OFFSET),
            led_count,
        );
        if micron {
            for (i, b) in b"Micron".iter().enumerate() {
                self.regs
                    .insert((addr, ENE_REG_MICRON_CHECK + i as u16), *b);
            }
        }
    }
}

impl EneSmbusTransport for MockEneTransport {
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        if command == 0x00 {
            self.selected = Some((addr, value.swap_bytes()));
        }
        Ok(())
    }

    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8, String> {
        validate_ene_dram_addr(addr)?;
        if command == 0x81
            && let Some((a, reg)) = self.selected
            && a == addr
        {
            return Ok(*self.regs.get(&(a, reg)).unwrap_or(&0));
        }
        Ok(0)
    }

    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        if command == 0x01
            && let Some((a, reg)) = self.selected
            && a == addr
        {
            self.regs.insert((a, reg), value);
            self.writes.push((a, reg, value));
        }
        Ok(())
    }

    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<(), String> {
        validate_ene_dram_addr(addr)?;
        if self.fail_block {
            return Err("Falha simulada em block write".to_string());
        }
        if command == ENE_CMD_WRITE_BLOCK
            && let Some((a, reg)) = self.selected
            && a == addr
        {
            for (i, b) in data.iter().copied().enumerate() {
                let r = reg + i as u16;
                self.regs.insert((a, r), b);
                self.writes.push((a, r, b));
            }
            self.block_writes.push((a, reg, data.to_vec()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_spd_and_flash_save() {
        for addr in 0x50u8..=0x57u8 {
            assert!(validate_ene_dram_addr(addr).is_err());
        }
        assert!(validate_ene_dram_addr(0x71).is_ok());
        assert!(validate_ene_dram_addr(0x73).is_ok());
        assert!(validate_ene_dram_addr(0x20).is_err());

        let mut mock = MockEneTransport::default();
        assert!(ene_reg_write(&mut mock, 0x71, ENE_REG_APPLY, 0xAA).is_err());
    }

    #[test]
    fn probe_selects_v2_and_skips_micron() {
        let mut mock = MockEneTransport::default();
        mock.seed_stick(0x71, "AUDA0-E6K5-0101", 8, false);
        mock.seed_stick(0x73, "AUDA0-E6K5-0101", 8, true);

        let s1 = probe_ene_stick(&mut mock, 0x71).unwrap().unwrap();
        assert_eq!(s1.direct_reg, ENE_REG_COLORS_DIRECT_V2);
        assert_eq!(s1.led_count, 8);
        assert!(probe_ene_stick(&mut mock, 0x73).unwrap().is_none());
    }

    #[test]
    fn encodes_rbg_and_skips_duplicate_and_never_writes_aa() {
        let mut mock = MockEneTransport::default();
        mock.seed_stick(0x71, "AUDA0-E6K5-0101", 2, false);
        let info = probe_ene_stick(&mut mock, 0x71).unwrap().unwrap();
        let mut ctrl = EneDramController::new(info);

        let frame = [Rgb::new(0x11, 0x22, 0x33), Rgb::new(0xAA, 0xBB, 0xCC)];
        assert!(ctrl.set_colors_direct(&mut mock, &frame).unwrap());
        assert!(!ctrl.set_colors_direct(&mut mock, &frame).unwrap());
        assert_eq!(
            encode_ene_rbg(&frame),
            vec![0x11, 0x33, 0x22, 0xAA, 0xCC, 0xBB]
        );
        assert!(
            mock.writes
                .iter()
                .all(|&(_, reg, val)| !(reg == ENE_REG_APPLY && val == 0xAA))
        );
    }

    #[test]
    fn off_frame_uses_ene_mode_off_and_never_flash_save() {
        let mut mock = MockEneTransport::default();
        mock.seed_stick(0x71, "AUDA0-E6K5-0101", 2, false);
        let info = probe_ene_stick(&mut mock, 0x71).unwrap().unwrap();
        let mut ctrl = EneDramController::new(info);

        assert!(
            ctrl.set_colors_direct(&mut mock, &[Rgb::new(255, 0, 0); 2])
                .unwrap()
        );
        mock.writes.clear();
        assert!(ctrl.set_colors_direct(&mut mock, &[Rgb::BLACK; 2]).unwrap());
        assert!(mock.writes.contains(&(0x71, ENE_REG_DIRECT, 0x00)));
        assert!(mock.writes.contains(&(0x71, ENE_REG_MODE, ENE_MODE_OFF)));
        assert!(mock.writes.contains(&(0x71, ENE_REG_APPLY, ENE_APPLY_VAL)));
        assert!(
            mock.writes
                .iter()
                .all(|&(_, reg, val)| !(reg == ENE_REG_APPLY && val == 0xAA))
        );
        assert!(
            mock.writes
                .iter()
                .all(|&(addr, _, _)| !(0x50..=0x57).contains(&addr))
        );
    }

    #[test]
    fn lit_frame_after_off_reenables_direct_mode() {
        let mut mock = MockEneTransport::default();
        mock.seed_stick(0x71, "AUDA0-E6K5-0101", 2, false);
        let info = probe_ene_stick(&mut mock, 0x71).unwrap().unwrap();
        let mut ctrl = EneDramController::new(info);

        assert!(ctrl.set_colors_direct(&mut mock, &[Rgb::BLACK; 2]).unwrap());
        mock.writes.clear();
        assert!(
            ctrl.set_colors_direct(&mut mock, &[Rgb::new(0, 128, 255); 2])
                .unwrap()
        );
        assert!(mock.writes.contains(&(0x71, ENE_REG_DIRECT, 0x01)));
    }

    #[test]
    fn block_write_validates_guards_and_falls_back_to_bytes() {
        let mut mock = MockEneTransport::default();
        assert!(
            ene_reg_write_block(&mut mock, 0x50, ENE_REG_COLORS_DIRECT_V2, &[1, 2, 3]).is_err()
        );
        assert!(ene_reg_write_block(&mut mock, 0x71, ENE_REG_COLORS_DIRECT_V2, &[]).is_err());
        let sixteen = [0u8; 16];
        assert!(ene_reg_write_block(&mut mock, 0x71, ENE_REG_COLORS_DIRECT_V2, &sixteen).is_err());
        // Bloqueia sobreposição com 0x80A0 (APPLY)
        assert!(ene_reg_write_block(&mut mock, 0x71, ENE_REG_APPLY, &[0x01]).is_err());
        assert!(ene_reg_write_block(&mut mock, 0x71, ENE_REG_APPLY - 1, &[0x00, 0xAA]).is_err());

        // 8 LEDs = 24 bytes -> 2 blocos (15 + 9)
        mock.seed_stick(0x71, "AUDA0-E6K5-0101", 8, false);
        let info = probe_ene_stick(&mut mock, 0x71).unwrap().unwrap();
        let mut ctrl = EneDramController::new(info);
        assert!(
            ctrl.set_colors_direct(&mut mock, &[Rgb::new(0x11, 0x22, 0x33); 8])
                .unwrap()
        );
        assert_eq!(mock.block_writes.len(), 2);
        assert_eq!(mock.block_writes[0].1, 0x8100);
        assert_eq!(mock.block_writes[0].2.len(), 15);
        assert_eq!(mock.block_writes[1].1, 0x810F);
        assert_eq!(mock.block_writes[1].2.len(), 9);

        // Fallback byte-a-byte quando o controlador rejeita block write
        mock.fail_block = true;
        mock.writes.clear();
        assert!(ene_reg_write_block(&mut mock, 0x71, 0x8103, &[0x44, 0x55, 0x66]).is_ok());
        assert_eq!(
            mock.writes,
            vec![
                (0x71, 0x8103, 0x44),
                (0x71, 0x8104, 0x55),
                (0x71, 0x8105, 0x66)
            ]
        );
    }
}
