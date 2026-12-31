//! Codecs puros do WLED UDP Realtime (porta `21324`) e DDP (porta `4048`).
//!
//! Nenhum socket real é aberto: o envio passa pela trait `UdpTransport`,
//! com `MockUdpTransport` em memória para testes determinísticos.

use rgb_ctrldeck_core::color::{ColorOrder, Rgb};

pub const WLED_UDP_PORT: u16 = 21324;
pub const DDP_PORT: u16 = 4048;

pub const MAX_WARLS_LEDS: usize = 255;
pub const MAX_DRGB_LEDS: usize = 490;
pub const MAX_DRGBW_LEDS: usize = 367;
pub const MAX_DNRGB_LEDS_PER_PACKET: usize = 489;
/// Offset DNRGB é `u16` BE: LEDs além deste limite não são endereçáveis.
pub const MAX_DNRGB_LEDS_TOTAL: usize = 65536;
/// Payload UDP/IPv4 máximo: 65507 bytes (65535 - 20 de IP - 8 de UDP).
pub const MAX_UDP_PAYLOAD_LEN: usize = 65507;
/// Campo `length` do DDP é `u16` BE e o pacote deve caber no payload UDP:
/// (65507 - 10 de cabeçalho) / 3 = 21832 LEDs RGB por pacote.
pub const MAX_DDP_LEDS_PER_PACKET: usize = (MAX_UDP_PAYLOAD_LEN - DDP_HEADER_LEN) / 3;
/// Teto absoluto do campo `length` do DDP (`u16` BE): `u16::MAX / 3` LEDs RGB por pacote.
/// Acima disso o comprimento do payload truncaria silenciosamente ao ser gravado em `u16`.
pub const DDP_MAX_LEDS_BY_U16_LEN: usize = u16::MAX as usize / 3;

const WLED_PROTO_WARLS: u8 = 1;
const WLED_PROTO_DRGB: u8 = 2;
const WLED_PROTO_DRGBW: u8 = 3;
const WLED_PROTO_DNRGB: u8 = 4;

const DDP_VERSION: u8 = 0x40;
const DDP_PUSH: u8 = 0x01;
const DDP_DATA_TYPE_RGB8: u8 = 0x01;
const DDP_DEST_DEFAULT: u8 = 1;
const DDP_HEADER_LEN: usize = 10;
const DDP_MAX_SEQ: u8 = 15;

/// Aplica a ordenação física de bytes do dispositivo (`RGB`/`GRB`/`BGR`/`BRG`/`RBG`/`GBR`).
pub fn apply_color_order(rgb: &Rgb, order: ColorOrder) -> [u8; 3] {
    rgb.to_ordered_bytes(order)
}

fn limit_err(proto: &str, max: usize, got: usize) -> String {
    format!("{proto} excede {max} LEDs (recebido {got})")
}

/// WARLS: `[1, timeout, (idx, r, g, b)...]` com até 255 LEDs por pacote.
pub fn encode_warls(
    updates: &[(u8, Rgb)],
    timeout_s: u8,
    order: ColorOrder,
) -> Result<Vec<u8>, String> {
    if updates.is_empty() {
        return Err("WARLS sem atualizações".to_string());
    }
    if updates.len() > MAX_WARLS_LEDS {
        return Err(limit_err("WARLS", MAX_WARLS_LEDS, updates.len()));
    }
    let mut out = Vec::with_capacity(2 + updates.len() * 4);
    out.push(WLED_PROTO_WARLS);
    out.push(timeout_s);
    for (idx, rgb) in updates.iter() {
        out.push(*idx);
        out.extend_from_slice(&apply_color_order(rgb, order));
    }
    Ok(out)
}

/// DRGB: `[2, timeout, (r, g, b)...]` sequencial a partir do índice 0.
pub fn encode_drgb(leds: &[Rgb], timeout_s: u8, order: ColorOrder) -> Result<Vec<u8>, String> {
    if leds.is_empty() {
        return Err("DRGB sem LEDs".to_string());
    }
    if leds.len() > MAX_DRGB_LEDS {
        return Err(limit_err("DRGB", MAX_DRGB_LEDS, leds.len()));
    }
    let mut out = Vec::with_capacity(2 + leds.len() * 3);
    out.push(WLED_PROTO_DRGB);
    out.push(timeout_s);
    for rgb in leds.iter() {
        out.extend_from_slice(&apply_color_order(rgb, order));
    }
    Ok(out)
}

/// DRGBW: `[3, timeout, (r, g, b, w)...]` com `w = min(r, g, b)`.
pub fn encode_drgbw(leds: &[Rgb], timeout_s: u8) -> Result<Vec<u8>, String> {
    if leds.is_empty() {
        return Err("DRGBW sem LEDs".to_string());
    }
    if leds.len() > MAX_DRGBW_LEDS {
        return Err(limit_err("DRGBW", MAX_DRGBW_LEDS, leds.len()));
    }
    let mut out = Vec::with_capacity(2 + leds.len() * 4);
    out.push(WLED_PROTO_DRGBW);
    out.push(timeout_s);
    for rgb in leds.iter() {
        out.push(rgb.r);
        out.push(rgb.g);
        out.push(rgb.b);
        out.push(rgb.r.min(rgb.g).min(rgb.b));
    }
    Ok(out)
}

/// DNRGB com verificação: erro se o offset (`u16` BE) não comporta o LED.
pub fn encode_dnrgb_packets_checked(
    leds: &[Rgb],
    timeout_s: u8,
    order: ColorOrder,
) -> Result<Vec<Vec<u8>>, String> {
    if leds.is_empty() {
        return Err("DNRGB sem LEDs".to_string());
    }
    if leds.len() > MAX_DNRGB_LEDS_TOTAL {
        return Err(limit_err("DNRGB", MAX_DNRGB_LEDS_TOTAL, leds.len()));
    }
    let mut packets = Vec::new();
    let mut offset = 0usize;
    while offset < leds.len() {
        let end = (offset + MAX_DNRGB_LEDS_PER_PACKET).min(leds.len());
        let chunk = &leds[offset..end];
        let off = u16::try_from(offset).map_err(|_| "offset DNRGB excede u16")?;
        let mut pkt = Vec::with_capacity(4 + chunk.len() * 3);
        pkt.push(WLED_PROTO_DNRGB);
        pkt.push(timeout_s);
        pkt.extend_from_slice(&off.to_be_bytes());
        for rgb in chunk.iter() {
            pkt.extend_from_slice(&apply_color_order(rgb, order));
        }
        packets.push(pkt);
        offset = end;
    }
    Ok(packets)
}

/// DNRGB: fragmenta em pacotes de até 489 LEDs com offset `u16` big-endian.
/// LEDs além de `MAX_DNRGB_LEDS_TOTAL` são descartados; use a versão `_checked`.
pub fn encode_dnrgb_packets(leds: &[Rgb], timeout_s: u8, order: ColorOrder) -> Vec<Vec<u8>> {
    let limited = &leds[..leds.len().min(MAX_DNRGB_LEDS_TOTAL)];
    encode_dnrgb_packets_checked(limited, timeout_s, order).unwrap_or_default()
}

/// DDP: cabeçalho de 10 bytes, `PUSH` (`0x01`) apenas no último pacote.
pub fn encode_ddp_packets(
    leds: &[Rgb],
    seq: u8,
    order: ColorOrder,
    max_leds_per_packet: usize,
) -> Result<Vec<Vec<u8>>, String> {
    if leds.is_empty() {
        return Err("DDP sem LEDs".to_string());
    }
    if max_leds_per_packet == 0 {
        return Err("DDP max_leds_per_packet deve ser > 0".to_string());
    }
    if max_leds_per_packet > DDP_MAX_LEDS_BY_U16_LEN {
        let payload = max_leds_per_packet.saturating_mul(3);
        return Err(format!(
            "DDP max_leds_per_packet excede {DDP_MAX_LEDS_BY_U16_LEN} LEDs: o campo `length` é u16 e {max_leds_per_packet} LEDs gerariam {payload} bytes (máximo {}), o que truncaria o comprimento do pacote",
            u16::MAX
        ));
    }
    if max_leds_per_packet > MAX_DDP_LEDS_PER_PACKET {
        return Err(format!(
            "DDP max_leds_per_packet excede {MAX_DDP_LEDS_PER_PACKET} LEDs: o payload UDP/IPv4 máximo é de {MAX_UDP_PAYLOAD_LEN} bytes (cabeçalho DDP de {DDP_HEADER_LEN} bytes + 3 bytes por LED)"
        ));
    }
    if seq != 0 && seq > DDP_MAX_SEQ {
        return Err(format!("DDP seq inválido: {seq} (0 ou 1..={DDP_MAX_SEQ})"));
    }
    let total = leds.len();
    let mut packets = Vec::new();
    let mut offset = 0usize;
    while offset < total {
        let end = (offset + max_leds_per_packet).min(total);
        let chunk = &leds[offset..end];
        let payload_len = chunk.len() * 3;
        let last = end >= total;
        let mut pkt = Vec::with_capacity(DDP_HEADER_LEN + payload_len);
        pkt.push(DDP_VERSION | if last { DDP_PUSH } else { 0 });
        pkt.push(seq);
        pkt.push(DDP_DATA_TYPE_RGB8);
        pkt.push(DDP_DEST_DEFAULT);
        let byte_off = u32::try_from(offset * 3).map_err(|_| "DDP offset excede u32")?;
        pkt.extend_from_slice(&byte_off.to_be_bytes());
        let len_u16 = u16::try_from(payload_len)
            .map_err(|_| format!("DDP payload de {payload_len} bytes excede u16::MAX"))?;
        pkt.extend_from_slice(&len_u16.to_be_bytes());
        for rgb in chunk.iter() {
            pkt.extend_from_slice(&apply_color_order(rgb, order));
        }
        packets.push(pkt);
        offset = end;
    }
    Ok(packets)
}

/// Transporte UDP abstrato (implementações reais e simuladas).
pub trait UdpTransport {
    fn send(&mut self, port: u16, packet: &[u8]) -> Result<(), String>;
}

/// Transporte em memória: registra portas e pacotes sem abrir sockets.
#[derive(Debug, Default)]
pub struct MockUdpTransport {
    sent: Vec<(u16, Vec<u8>)>,
    fail_next: bool,
}

impl MockUdpTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sent(&self) -> &[(u16, Vec<u8>)] {
        &self.sent
    }

    pub fn sent_count(&self) -> usize {
        self.sent.len()
    }

    pub fn last_packet(&self) -> Option<&[u8]> {
        self.sent.last().map(|(_, p)| p.as_slice())
    }

    pub fn clear(&mut self) {
        self.sent.clear();
    }

    pub fn set_fail_next(&mut self, fail: bool) {
        self.fail_next = fail;
    }
}

impl UdpTransport for MockUdpTransport {
    fn send(&mut self, port: u16, packet: &[u8]) -> Result<(), String> {
        if packet.is_empty() {
            return Err("pacote UDP vazio".to_string());
        }
        if self.fail_next {
            self.fail_next = false;
            return Err("falha simulada de rede".to_string());
        }
        self.sent.push((port, packet.to_vec()));
        Ok(())
    }
}

/// Envia pacotes já serializados para `port`, somando os bytes transmitidos.
pub fn send_packets<T: UdpTransport>(
    transport: &mut T,
    port: u16,
    packets: &[Vec<u8>],
) -> Result<usize, String> {
    if packets.is_empty() {
        return Err("nenhum pacote para enviar".to_string());
    }
    let mut total = 0usize;
    for pkt in packets.iter() {
        transport.send(port, pkt)?;
        total += pkt.len();
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[test]
    fn ddp_respeita_limite_de_bytes_udp() {
        assert_eq!(MAX_DDP_LEDS_PER_PACKET, 21832);
        let leds: Vec<Rgb> = (0..MAX_DDP_LEDS_PER_PACKET)
            .map(|i| rgb(i as u8, 0, 0))
            .collect();
        let packets = encode_ddp_packets(&leds, 0, ColorOrder::Rgb, MAX_DDP_LEDS_PER_PACKET)
            .expect("ddp no limite ok");
        assert_eq!(packets.len(), 1);
        let pkt = &packets[0];
        assert!(pkt.len() <= MAX_UDP_PAYLOAD_LEN);
        assert_eq!(pkt.len(), DDP_HEADER_LEN + MAX_DDP_LEDS_PER_PACKET * 3);
        let len_field = u16::from_be_bytes([pkt[8], pkt[9]]);
        assert_eq!(len_field as usize, MAX_DDP_LEDS_PER_PACKET * 3);
        let acima = encode_ddp_packets(&leds, 0, ColorOrder::Rgb, MAX_DDP_LEDS_PER_PACKET + 1);
        assert!(acima.is_err());
    }

    #[test]
    fn ddp_fragmentacao_sem_sobreposicao() {
        let leds: Vec<Rgb> = (0..5000).map(|i| rgb(i as u8, 1, 2)).collect();
        let packets = encode_ddp_packets(&leds, 3, ColorOrder::Rgb, 1000).expect("ddp ok");
        assert_eq!(packets.len(), 5);
        let mut offset_led = 0usize;
        for (i, pkt) in packets.iter().enumerate() {
            assert!(pkt.len() <= MAX_UDP_PAYLOAD_LEN);
            let off = u32::from_be_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]) as usize;
            assert_eq!(off, offset_led * 3);
            let len_field = u16::from_be_bytes([pkt[8], pkt[9]]) as usize;
            assert_eq!(len_field, 1000 * 3);
            assert_eq!(pkt.len(), DDP_HEADER_LEN + len_field);
            let push = pkt[0] & DDP_PUSH != 0;
            assert_eq!(push, i + 1 == packets.len());
            offset_led += 1000;
        }
        assert_eq!(offset_led, leds.len());
    }

    #[test]
    fn ddp_rejeita_comprimento_que_truncaria_u16() {
        assert_eq!(DDP_MAX_LEDS_BY_U16_LEN, 21845);
        let leds: Vec<Rgb> = (0..21846).map(|i| rgb(i as u8, 0, 0)).collect();
        // 21845 LEDs: 21845 * 3 == u16::MAX, cabe no campo `length` (falha só no limite UDP).
        let no_limite = encode_ddp_packets(&leds, 0, ColorOrder::Rgb, 21845)
            .expect_err("21845 excede o limite UDP");
        assert!(no_limite.contains(&MAX_DDP_LEDS_PER_PACKET.to_string()));
        // 21846 LEDs: 21846 * 3 > u16::MAX, truncaria o campo `length`.
        let acima =
            encode_ddp_packets(&leds, 0, ColorOrder::Rgb, 21846).expect_err("21846 truncaria u16");
        assert!(acima.contains("u16"));
        // Caso válido: o campo lido de volta é exatamente `chunk.len() * 3`.
        let validos: Vec<Rgb> = (0..1000).map(|i| rgb(i as u8, 3, 4)).collect();
        let packets = encode_ddp_packets(&validos, 0, ColorOrder::Rgb, 1000).expect("ddp ok");
        assert_eq!(packets.len(), 1);
        let pkt = &packets[0];
        let len_field = u16::from_be_bytes([pkt[8], pkt[9]]) as usize;
        assert_eq!(len_field, 1000 * 3);
        assert_eq!(pkt.len(), DDP_HEADER_LEN + len_field);
    }

    #[test]
    fn ordem_de_cores_mapeada() {
        let c = rgb(0x10, 0x20, 0x30);
        assert_eq!(apply_color_order(&c, ColorOrder::Rgb), [0x10, 0x20, 0x30]);
        assert_eq!(apply_color_order(&c, ColorOrder::Grb), [0x20, 0x10, 0x30]);
        assert_eq!(apply_color_order(&c, ColorOrder::Bgr), [0x30, 0x20, 0x10]);
        assert_eq!(apply_color_order(&c, ColorOrder::Brg), [0x30, 0x10, 0x20]);
        assert_eq!(apply_color_order(&c, ColorOrder::Rbg), [0x10, 0x30, 0x20]);
        assert_eq!(apply_color_order(&c, ColorOrder::Gbr), [0x20, 0x30, 0x10]);
    }

    #[test]
    fn warls_bytes_exatos() {
        let pkt = encode_warls(
            &[(0, rgb(255, 128, 32)), (5, rgb(1, 2, 3))],
            255,
            ColorOrder::Rgb,
        )
        .expect("warls ok");
        assert_eq!(pkt, vec![1, 255, 0, 255, 128, 32, 5, 1, 2, 3]);
    }

    #[test]
    fn warls_ordem_bgr() {
        let pkt =
            encode_warls(&[(7, rgb(0x11, 0x22, 0x33))], 10, ColorOrder::Bgr).expect("warls ok");
        assert_eq!(pkt, vec![1, 10, 7, 0x33, 0x22, 0x11]);
    }

    #[test]
    fn warls_valida_vazio_e_limite() {
        // O índice WARLS é `u8`, mas o limite do protocolo é `usize`: o vetor é
        // montado em `usize` e o índice é reduzido ao domínio `u8` por módulo,
        // sem cast truncante nem panic de range quando `MAX_WARLS_LEDS >= 256`.
        let idx = |i: usize| -> u8 { (i % usize::from(u8::MAX) + 1) as u8 };
        assert!(encode_warls(&[], 255, ColorOrder::Rgb).is_err());
        // Fronteira de sucesso: exatamente `MAX_WARLS_LEDS` entradas.
        let ok: Vec<(u8, Rgb)> = (0..MAX_WARLS_LEDS)
            .map(|i| (idx(i), rgb(1, 2, 3)))
            .collect();
        assert_eq!(ok.len(), MAX_WARLS_LEDS);
        assert!(encode_warls(&ok, 255, ColorOrder::Rgb).is_ok());
        // Fronteira de erro: um LED a mais que o limite (rejeição por tamanho).
        let mut bad = ok.clone();
        bad.push((idx(MAX_WARLS_LEDS), rgb(1, 2, 3)));
        assert_eq!(bad.len(), MAX_WARLS_LEDS + 1);
        assert!(encode_warls(&bad, 255, ColorOrder::Rgb).is_err());
    }

    #[test]
    fn drgb_bytes_exatos() {
        let pkt = encode_drgb(&[rgb(1, 2, 3), rgb(4, 5, 6)], 10, ColorOrder::Grb).expect("drgb ok");
        assert_eq!(pkt, vec![2, 10, 2, 1, 3, 5, 4, 6]);
    }

    #[test]
    fn drgb_valida_limite_490() {
        let ok = vec![rgb(9, 9, 9); MAX_DRGB_LEDS];
        assert!(encode_drgb(&ok, 255, ColorOrder::Rgb).is_ok());
        let bad = vec![rgb(9, 9, 9); MAX_DRGB_LEDS + 1];
        assert!(encode_drgb(&bad, 255, ColorOrder::Rgb).is_err());
        assert!(encode_drgb(&[], 255, ColorOrder::Rgb).is_err());
    }

    #[test]
    fn drgbw_canal_w_minimo() {
        let pkt = encode_drgbw(&[rgb(9, 3, 5), rgb(200, 200, 200)], 255).expect("drgbw ok");
        assert_eq!(pkt, vec![3, 255, 9, 3, 5, 3, 200, 200, 200, 200]);
        let bad = vec![rgb(1, 1, 1); MAX_DRGBW_LEDS + 1];
        assert!(encode_drgbw(&bad, 255).is_err());
    }

    #[test]
    fn dnrgb_fragmenta_com_offset_be() {
        let leds = vec![rgb(1, 2, 3); 1000];
        let pkts = encode_dnrgb_packets(&leds, 7, ColorOrder::Rgb);
        assert_eq!(pkts.len(), 3);
        assert_eq!(pkts[0][0], WLED_PROTO_DNRGB);
        assert_eq!(pkts[0][1], 7);
        assert_eq!(&pkts[0][2..4], &[0x00, 0x00]);
        assert_eq!(pkts[0].len(), 4 + MAX_DNRGB_LEDS_PER_PACKET * 3);
        assert_eq!(&pkts[1][2..4], &489u16.to_be_bytes());
        assert_eq!(&pkts[2][2..4], &978u16.to_be_bytes());
        assert_eq!(pkts[2].len(), 4 + 22 * 3);
        assert_eq!(&pkts[2][4..7], &[1, 2, 3]);
        assert!(encode_dnrgb_packets(&[], 7, ColorOrder::Rgb).is_empty());
    }

    #[test]
    fn ddp_header_e_push_apenas_ultimo() {
        let leds = vec![rgb(0xAA, 0xBB, 0xCC); 5];
        let pkts = encode_ddp_packets(&leds, 3, ColorOrder::Rgb, 2).expect("ddp ok");
        assert_eq!(pkts.len(), 3);
        assert_eq!(
            pkts[0],
            vec![
                0x40, 3, 1, 1, 0, 0, 0, 0, 0, 6, 0xAA, 0xBB, 0xCC, 0xAA, 0xBB, 0xCC
            ]
        );
        assert_eq!(pkts[1][0], 0x40);
        assert_eq!(&pkts[1][4..8], &[0, 0, 0, 6]);
        assert_eq!(&pkts[1][8..10], &[0, 6]);
        assert_eq!(pkts[2][0], 0x41);
        assert_eq!(&pkts[2][4..8], &[0, 0, 0, 12]);
        assert_eq!(&pkts[2][8..10], &[0, 3]);
        assert_eq!(pkts[2].len(), DDP_HEADER_LEN + 3);
    }

    #[test]
    fn ddp_valida_seq_e_limites() {
        let leds = vec![rgb(1, 2, 3); 4];
        assert!(encode_ddp_packets(&leds, 16, ColorOrder::Rgb, 4).is_err());
        assert!(encode_ddp_packets(&leds, 1, ColorOrder::Rgb, 0).is_err());
        assert!(
            encode_ddp_packets(&leds, 1, ColorOrder::Rgb, MAX_DDP_LEDS_PER_PACKET + 1).is_err()
        );
        assert!(encode_ddp_packets(&leds, 1, ColorOrder::Rgb, MAX_DDP_LEDS_PER_PACKET).is_ok());
        assert!(encode_ddp_packets(&[], 1, ColorOrder::Rgb, 4).is_err());
        let single = encode_ddp_packets(&leds, 15, ColorOrder::Rgb, 4).expect("ddp ok");
        assert_eq!(single.len(), 1);
        assert_eq!(single[0][0], 0x41);
        assert_eq!(&single[0][8..10], &[0, 12]);
    }

    #[test]
    fn dnrgb_checked_valida_limite_de_offset() {
        let ok = vec![rgb(1, 2, 3); MAX_DNRGB_LEDS_TOTAL];
        assert!(encode_dnrgb_packets_checked(&ok, 7, ColorOrder::Rgb).is_ok());
        let big = vec![rgb(1, 2, 3); MAX_DNRGB_LEDS_TOTAL + 1];
        assert!(encode_dnrgb_packets_checked(&big, 7, ColorOrder::Rgb).is_err());
        let pkts = encode_dnrgb_packets(&big, 7, ColorOrder::Rgb);
        assert_eq!(
            pkts.len(),
            MAX_DNRGB_LEDS_TOTAL / MAX_DNRGB_LEDS_PER_PACKET + 1
        );
    }

    #[test]
    fn mock_transport_registra_portas() {
        let mut t = MockUdpTransport::new();
        let pkts = vec![encode_drgb(&[rgb(1, 2, 3)], 255, ColorOrder::Rgb).expect("drgb ok")];
        let n = send_packets(&mut t, WLED_UDP_PORT, &pkts).expect("send ok");
        assert_eq!(n, 5);
        assert_eq!(t.sent_count(), 1);
        assert_eq!(t.sent()[0].0, WLED_UDP_PORT);
        assert_eq!(t.last_packet(), Some(&[2u8, 255, 1, 2, 3][..]));
        t.clear();
        assert_eq!(t.sent_count(), 0);
    }

    #[test]
    fn mock_transport_falha_simulada() {
        let mut t = MockUdpTransport::new();
        t.set_fail_next(true);
        let pkts = vec![encode_warls(&[(0, rgb(1, 2, 3))], 255, ColorOrder::Rgb).expect("ok")];
        assert!(send_packets(&mut t, WLED_UDP_PORT, &pkts).is_err());
        assert_eq!(t.sent_count(), 0);
        assert!(send_packets(&mut t, WLED_UDP_PORT, &pkts).is_ok());
        assert_eq!(t.sent_count(), 1);
    }

    #[test]
    fn ddp_multiuniverso_via_mock() {
        let mut t = MockUdpTransport::new();
        let leds = vec![rgb(7, 8, 9); 10];
        let pkts = encode_ddp_packets(&leds, 1, ColorOrder::Rgb, 4).expect("ddp ok");
        let total = send_packets(&mut t, DDP_PORT, &pkts).expect("send ok");
        assert_eq!(t.sent_count(), 3);
        assert!(t.sent().iter().all(|(p, _)| *p == DDP_PORT));
        assert_eq!(total, 22 + 22 + 16);
        assert_eq!(t.last_packet().map(|p| p[0]), Some(0x41));
    }

    #[test]
    fn dnrgb_via_mock_usa_porta_wled() {
        let mut t = MockUdpTransport::new();
        let leds = vec![rgb(4, 5, 6); 500];
        let pkts = encode_dnrgb_packets_checked(&leds, 255, ColorOrder::Rgb).expect("ok");
        let total = send_packets(&mut t, WLED_UDP_PORT, &pkts).expect("send ok");
        assert_eq!(t.sent_count(), 2);
        assert!(t.sent().iter().all(|(p, _)| *p == WLED_UDP_PORT));
        assert_eq!(total, (4 + 489 * 3) + (4 + 11 * 3));
        let empty = encode_dnrgb_packets(&[], 255, ColorOrder::Rgb);
        assert!(send_packets(&mut t, WLED_UDP_PORT, &empty).is_err());
    }
}
