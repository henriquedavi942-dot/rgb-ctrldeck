//! Codec puro do protocolo **Art-Net 4** (`ArtDmx`) do RGB CtrlDeck.
//!
//! Módulo 100% determinístico: usa apenas `std` e `rgb_ctrldeck_core::color`.
//! Nenhum socket real é aberto — a saída é sempre um `Vec<u8>` que pode ser
//! entregue a um transporte abstrato (ou descartado em testes unitários).
//!
//! Especificação (`docs/UNIVERSAL_HUB_ROADMAP.md`, seção 2.3):
//! * Porta UDP padrão: `6454`.
//! * Cabeçalho `ArtDmx` de 18 bytes:
//!   - `0..8`   assinatura `Art-Net` seguida de um byte nulo;
//!   - `8..10`  `OpCode` `0x5000` em **little-endian** (`[0x00, 0x50]`);
//!   - `10..12` `ProtVer` `14` em **big-endian** (`[0x00, 0x0E]`);
//!   - `12`     `Sequence` (`0` desabilitado, ou `1..=255`);
//!   - `13`     `Physical` (`0`);
//!   - `14..16` universo de 15 bits em **little-endian**;
//!   - `16..18` `Length` em **big-endian**, par entre `2` e `512`.
//! * Capacidade: 170 LEDs RGB por universo (510 bytes úteis).
//!
//! Licença: `GPL-3.0-or-later`.

use rgb_ctrldeck_core::color::{ColorOrder, Rgb};

/// Porta UDP padrão do Art-Net.
pub const ARTNET_PORT: u16 = 6454;

/// Tamanho fixo do cabeçalho `ArtDmx`.
pub const ARTNET_HEADER_LEN: usize = 18;

/// Máximo de LEDs RGB por universo (170 * 3 = 510 bytes úteis).
pub const MAX_LEDS_PER_UNIVERSE: usize = 170;

/// Maior universo válido (campo de 15 bits).
pub const MAX_UNIVERSE: u16 = 32767;

/// Maior `Length` permitido pelo protocolo.
pub const MAX_DMX_LENGTH: usize = 512;

/// Menor `Length` permitido pelo protocolo.
pub const MIN_DMX_LENGTH: usize = 2;

/// Assinatura fixa do cabeçalho Art-Net (8 bytes, último é nulo).
const ARTNET_SIGNATURE: [u8; 8] = [b'A', b'r', b't', b'-', b'N', b'e', b't', 0];

/// OpCode `ArtDmx` (saída DMX).
const OPCODE_DMX: u16 = 0x5000;

/// Versão de protocolo Art-Net usada.
const PROT_VER: u16 = 14;

/// Cabeçalho `ArtDmx` decodificado (somente campos de inspeção).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtDmxHeader {
    /// OpCode lido em little-endian (esperado `0x5000`).
    pub opcode: u16,
    /// Versão de protocolo lida em big-endian (esperado `14`).
    pub prot_ver: u16,
    /// Contador de sequência (`0` desabilitado).
    pub sequence: u8,
    /// Byte físico (normalmente `0`).
    pub physical: u8,
    /// Universo de 15 bits lido em little-endian.
    pub universe: u16,
    /// Tamanho do payload em bytes (par, `2..=512`).
    pub length: u16,
}

impl ArtDmxHeader {
    /// Tamanho total do quadro (cabeçalho + payload declarado).
    pub fn total_len(&self) -> usize {
        ARTNET_HEADER_LEN + self.length as usize
    }
}

/// Aplica a ordenação de bytes escolhida a um LED.
///
/// Retorna os 3 bytes na ordem exigida pelo dispositivo (`RGB`, `GRB`, ...).
pub fn color_order_bytes(order: ColorOrder, led: &Rgb) -> [u8; 3] {
    led.to_ordered_bytes(order)
}

/// Serializa uma lista de LEDs em bytes DMX crus, respeitando a ordenação.
pub fn encode_led_payload(leds: &[Rgb], order: ColorOrder) -> Vec<u8> {
    let mut out = Vec::with_capacity(leds.len().saturating_mul(3));
    for led in leds {
        out.extend_from_slice(&color_order_bytes(order, led));
    }
    out
}

/// Constrói um único pacote `ArtDmx` (um universo) pronto para envio.
///
/// # Erros
/// * universo acima de `MAX_UNIVERSE` (campo de 15 bits);
/// * payload maior que `MAX_DMX_LENGTH` bytes (mais de 170 LEDs RGB).
///
/// O `Length` é sempre par: payloads ímpares recebem um byte de padding zero e
/// payloads vazios resultam em `Length = 2` com dois bytes zero.
pub fn encode_artdmx_packet(
    universe: u16,
    sequence: u8,
    leds: &[Rgb],
    order: ColorOrder,
) -> Result<Vec<u8>, String> {
    if universe > MAX_UNIVERSE {
        return Err(format!(
            "universo {universe} excede o máximo de 15 bits ({MAX_UNIVERSE})"
        ));
    }

    let payload = encode_led_payload(leds, order);
    let mut length = payload.len();
    if length == 0 {
        length = MIN_DMX_LENGTH;
    }
    if length > MAX_DMX_LENGTH {
        return Err(format!(
            "payload de {length} bytes excede o máximo de {MAX_DMX_LENGTH} bytes por universo"
        ));
    }
    if length % 2 != 0 {
        length += 1;
    }

    let total = ARTNET_HEADER_LEN + length;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&ARTNET_SIGNATURE);
    out.extend_from_slice(&OPCODE_DMX.to_le_bytes());
    out.extend_from_slice(&PROT_VER.to_be_bytes());
    out.push(sequence);
    out.push(0);
    out.extend_from_slice(&universe.to_le_bytes());
    out.extend_from_slice(&(length as u16).to_be_bytes());
    out.extend_from_slice(&payload);
    out.resize(total, 0);
    Ok(out)
}

/// Fragmenta LEDs em múltiplos universos Art-Net (170 LEDs por universo).
///
/// Valida o overflow do campo de 15 bits: se `start_universe + n - 1` exceder
/// `MAX_UNIVERSE`, nenhum pacote é produzido. Lista vazia gera zero pacotes.
pub fn encode_artdmx_multi_universe(
    start_universe: u16,
    sequence: u8,
    leds: &[Rgb],
    order: ColorOrder,
) -> Result<Vec<Vec<u8>>, String> {
    if start_universe > MAX_UNIVERSE {
        return Err(format!(
            "universo inicial {start_universe} excede o máximo de 15 bits ({MAX_UNIVERSE})"
        ));
    }

    let chunks = leds.len().div_ceil(MAX_LEDS_PER_UNIVERSE);
    if chunks > 0 {
        let last = start_universe as u32 + chunks as u32 - 1;
        if last > MAX_UNIVERSE as u32 {
            return Err(format!(
                "fragmentação em {chunks} universos excede o máximo de 15 bits ({MAX_UNIVERSE})"
            ));
        }
    }

    let mut out = Vec::with_capacity(chunks);
    for (i, chunk) in leds.chunks(MAX_LEDS_PER_UNIVERSE).enumerate() {
        let universe = start_universe + i as u16;
        out.push(encode_artdmx_packet(universe, sequence, chunk, order)?);
    }
    Ok(out)
}

/// Lê e valida o cabeçalho `ArtDmx` de 18 bytes (inspeção/testes).
///
/// # Erros
/// * quadro curto (< 18 bytes);
/// * assinatura inválida;
/// * `OpCode`/`ProtVer` inesperados;
/// * universo fora de 15 bits ou `Length` inválido (ímpar, `< 2` ou `> 512`).
pub fn decode_artdmx_header(bytes: &[u8]) -> Result<ArtDmxHeader, String> {
    if bytes.len() < ARTNET_HEADER_LEN {
        return Err(format!(
            "quadro Art-Net muito curto: {} bytes (mínimo {ARTNET_HEADER_LEN})",
            bytes.len()
        ));
    }
    if bytes[..8] != ARTNET_SIGNATURE {
        return Err("assinatura Art-Net inválida".to_string());
    }

    let opcode = u16::from_le_bytes([bytes[8], bytes[9]]);
    let prot_ver = u16::from_be_bytes([bytes[10], bytes[11]]);
    let sequence = bytes[12];
    let physical = bytes[13];
    let universe = u16::from_le_bytes([bytes[14], bytes[15]]);
    let length = u16::from_be_bytes([bytes[16], bytes[17]]);

    if opcode != OPCODE_DMX {
        return Err(format!(
            "OpCode inesperado: {opcode:#06x} (esperado {OPCODE_DMX:#06x})"
        ));
    }
    if prot_ver != PROT_VER {
        return Err(format!(
            "ProtVer inesperado: {prot_ver} (esperado {PROT_VER})"
        ));
    }
    if universe > MAX_UNIVERSE {
        return Err(format!(
            "universo {universe} excede o máximo de 15 bits ({MAX_UNIVERSE})"
        ));
    }
    if length < MIN_DMX_LENGTH as u16 || length > MAX_DMX_LENGTH as u16 {
        return Err(format!(
            "Length {length} fora do intervalo {MIN_DMX_LENGTH}..={MAX_DMX_LENGTH}"
        ));
    }
    if length % 2 != 0 {
        return Err(format!("Length {length} não é par"));
    }

    Ok(ArtDmxHeader {
        opcode,
        prot_ver,
        sequence,
        physical,
        universe,
        length,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_leds(n: usize) -> Vec<Rgb> {
        (0..n)
            .map(|i| Rgb {
                r: (i % 256) as u8,
                g: ((i * 2) % 256) as u8,
                b: ((i * 3) % 256) as u8,
            })
            .collect()
    }

    #[test]
    fn pacote_um_universo_bytes_exatos() {
        let leds = [Rgb {
            r: 255,
            g: 128,
            b: 64,
        }];
        let pkt = encode_artdmx_packet(0, 1, &leds, ColorOrder::Rgb).expect("pacote válido");
        let esperado: Vec<u8> = vec![
            0x41, 0x72, 0x74, 0x2D, 0x4E, 0x65, 0x74, 0x00, // assinatura + nulo
            0x00, 0x50, // OpCode 0x5000 little-endian
            0x00, 0x0E, // ProtVer 14 big-endian
            0x01, // Sequence
            0x00, // Physical
            0x00, 0x00, // Universe 0 little-endian
            0x00, 0x04, // Length 4 (3 bytes + 1 de padding)
            255, 128, 64, 0, // payload RGB + padding
        ];
        assert_eq!(pkt, esperado);
        assert_eq!(pkt.len(), ARTNET_HEADER_LEN + 4);
        assert_eq!(ARTNET_PORT, 6454);
    }

    #[test]
    fn ordenacao_de_bytes_por_color_order() {
        let led = Rgb {
            r: 255,
            g: 128,
            b: 64,
        };
        let grb = encode_artdmx_packet(0, 0, &[led], ColorOrder::Grb).expect("ok");
        assert_eq!(&grb[18..21], &[128, 255, 64]);
        let bgr = encode_artdmx_packet(0, 0, &[led], ColorOrder::Bgr).expect("ok");
        assert_eq!(&bgr[18..21], &[64, 128, 255]);
        let brg = encode_artdmx_packet(0, 0, &[led], ColorOrder::Brg).expect("ok");
        assert_eq!(&brg[18..21], &[64, 255, 128]);
        let rbg = encode_artdmx_packet(0, 0, &[led], ColorOrder::Rbg).expect("ok");
        assert_eq!(&rbg[18..21], &[255, 64, 128]);
        let gbr = encode_artdmx_packet(0, 0, &[led], ColorOrder::Gbr).expect("ok");
        assert_eq!(&gbr[18..21], &[128, 64, 255]);
    }

    #[test]
    fn fragmentacao_340_leds_gera_dois_universos_de_510_bytes() {
        let leds = make_leds(340);
        let pacotes = encode_artdmx_multi_universe(10, 3, &leds, ColorOrder::Rgb)
            .expect("fragmentação válida");
        assert_eq!(pacotes.len(), 2);
        for (i, pkt) in pacotes.iter().enumerate() {
            let hdr = decode_artdmx_header(pkt).expect("cabeçalho válido");
            assert_eq!(hdr.universe, 10 + i as u16);
            assert_eq!(hdr.length, 510);
            assert_eq!(hdr.opcode, OPCODE_DMX);
            assert_eq!(hdr.prot_ver, PROT_VER);
            assert_eq!(hdr.sequence, 3);
            assert_eq!(hdr.physical, 0);
            assert_eq!(pkt.len(), ARTNET_HEADER_LEN + 510);
            assert_eq!(pkt.len(), hdr.total_len());
            let esperado = encode_led_payload(&leds[i * 170..(i + 1) * 170], ColorOrder::Rgb);
            assert_eq!(&pkt[ARTNET_HEADER_LEN..], &esperado[..]);
        }
    }

    #[test]
    fn um_led_impar_resulta_em_length_quatro_com_padding_zero() {
        let pkt = encode_artdmx_packet(0, 0, &[Rgb { r: 1, g: 2, b: 3 }], ColorOrder::Rgb)
            .expect("pacote válido");
        let hdr = decode_artdmx_header(&pkt).expect("cabeçalho válido");
        assert_eq!(hdr.universe, 0);
        assert_eq!(hdr.length, 4);
        assert_eq!(pkt.len(), ARTNET_HEADER_LEN + 4);
        assert_eq!(pkt.len(), hdr.total_len());
        assert_eq!(&pkt[18..21], &[1, 2, 3]);
        assert_eq!(pkt[21], 0);
    }

    #[test]
    fn cento_e_setenta_leds_em_pacote_unico_retorna_erro() {
        let leds = make_leds(171);
        let err = encode_artdmx_packet(0, 0, &leds, ColorOrder::Rgb)
            .expect_err("171 LEDs excedem o máximo de 512 bytes");
        assert!(err.contains("512"), "mensagem inesperada: {err}");
    }

    #[test]
    fn fragmentacao_no_universo_maximo_com_171_leds_retorna_erro() {
        let leds = make_leds(171);
        let err = encode_artdmx_multi_universe(MAX_UNIVERSE, 0, &leds, ColorOrder::Rgb)
            .expect_err("segundo universo excederia o campo de 15 bits");
        assert!(err.contains("32767"), "mensagem inesperada: {err}");
    }

    #[test]
    fn payload_vazio_usa_length_minimo() {
        let pkt = encode_artdmx_packet(7, 0, &[], ColorOrder::Rgb).expect("ok");
        assert_eq!(pkt.len(), ARTNET_HEADER_LEN + MIN_DMX_LENGTH);
        assert_eq!(&pkt[16..18], &[0x00, 0x02]);
        assert_eq!(&pkt[18..], &[0, 0]);
        let hdr = decode_artdmx_header(&pkt).expect("cabeçalho válido");
        assert_eq!(hdr.universe, 7);
        assert_eq!(hdr.length, 2);
        assert_eq!(hdr.total_len(), pkt.len());
        assert!(
            encode_artdmx_multi_universe(0, 0, &[], ColorOrder::Rgb)
                .expect("ok")
                .is_empty()
        );
    }

    #[test]
    fn multi_universo_350_leds_em_3_pacotes() {
        let leds = make_leds(350);
        let pacotes = encode_artdmx_multi_universe(0, 3, &leds, ColorOrder::Rgb).expect("ok");
        assert_eq!(pacotes.len(), 3);
        assert_eq!(pacotes[0].len(), ARTNET_HEADER_LEN + 510);
        assert_eq!(pacotes[1].len(), ARTNET_HEADER_LEN + 510);
        assert_eq!(pacotes[2].len(), ARTNET_HEADER_LEN + 30);
        assert_eq!(&pacotes[0][16..18], &[0x01, 0xFE]);
        assert_eq!(&pacotes[2][16..18], &[0x00, 0x1E]);
        for (i, pkt) in pacotes.iter().enumerate() {
            let hdr = decode_artdmx_header(pkt).expect("cabeçalho válido");
            assert_eq!(hdr.universe, i as u16);
            assert_eq!(hdr.sequence, 3);
            assert_eq!(hdr.physical, 0);
            assert_eq!(hdr.opcode, 0x5000);
            assert_eq!(hdr.prot_ver, 14);
            assert_eq!(hdr.total_len(), pkt.len());
        }
        let terceiro = leds[340];
        assert_eq!(&pacotes[2][18..21], &[terceiro.r, terceiro.g, terceiro.b]);
    }

    #[test]
    fn overflow_de_universo_e_limite_exato() {
        let leds = make_leds(350);
        assert!(encode_artdmx_multi_universe(32766, 0, &leds, ColorOrder::Rgb).is_err());
        assert!(encode_artdmx_packet(32768, 0, &leds, ColorOrder::Rgb).is_err());
        assert!(encode_artdmx_multi_universe(MAX_UNIVERSE, 0, &leds, ColorOrder::Rgb).is_err());
        let um = make_leds(MAX_LEDS_PER_UNIVERSE);
        let ok = encode_artdmx_multi_universe(MAX_UNIVERSE, 0, &um, ColorOrder::Rgb).expect("ok");
        assert_eq!(ok.len(), 1);
        assert_eq!(
            decode_artdmx_header(&ok[0]).expect("ok").universe,
            MAX_UNIVERSE
        );
    }

    #[test]
    fn mais_de_170_leds_em_pacote_unico_falha() {
        let leds = make_leds(MAX_LEDS_PER_UNIVERSE + 1);
        let err = encode_artdmx_packet(0, 0, &leds, ColorOrder::Rgb).expect_err("deve falhar");
        assert!(err.contains("excede"));
    }

    #[test]
    fn magic_invalido_curto_e_campos_inesperados() {
        let mut pkt = encode_artdmx_packet(0, 0, &make_leds(2), ColorOrder::Rgb).expect("ok");
        assert_eq!(&pkt[..8], b"Art-Net\0", "assinatura Art-Net ausente");
        let n8 = pkt[8];
        let n10 = pkt[10];
        let n11 = pkt[11];
        pkt[0] = b'X';
        assert!(
            decode_artdmx_header(&pkt).is_err(),
            "magic invalido deve falhar"
        );
        pkt[0] = b'A';
        pkt[8] = 0xFF;
        assert!(
            decode_artdmx_header(&pkt).is_err(),
            "opcode invalido deve falhar"
        );
        pkt[8] = n8;
        pkt[10] = 0x00;
        pkt[11] = 0x09;
        assert!(
            decode_artdmx_header(&pkt).is_err(),
            "prot_ver invalido deve falhar"
        );
        pkt[10] = n10;
        pkt[11] = n11;
        assert!(
            decode_artdmx_header(&pkt).is_ok(),
            "pacote integro deve decodificar"
        );
        assert!(
            decode_artdmx_header(&pkt[..8]).is_err(),
            "cabecalho truncado em 8 bytes deve falhar"
        );
        assert!(
            decode_artdmx_header(&pkt[..10]).is_err(),
            "cabecalho truncado em 10 bytes deve falhar"
        );
        assert!(
            decode_artdmx_header(&[]).is_err(),
            "buffer vazio deve falhar"
        );
    }

    #[test]
    fn cabecalho_round_trip_com_universo_grande() {
        let pkt = encode_artdmx_packet(300, 255, &make_leds(10), ColorOrder::Rgb).expect("ok");
        let hdr = decode_artdmx_header(&pkt).expect("ok");
        assert_eq!(hdr.universe, 300);
        assert_eq!(hdr.sequence, 255);
        assert_eq!(hdr.length, 30);
        assert_eq!(hdr.total_len(), pkt.len());
        assert_eq!(&pkt[14..16], &300u16.to_le_bytes());
        assert_eq!(
            encode_led_payload(&make_leds(1), ColorOrder::Rgb),
            vec![0, 0, 0]
        );
    }
}
