//! Parsers puros (zero `unsafe`) para valores Qt `QVariant` salvos no registro do Windows.

use rgb_ctrldeck_core::Rgb;

/// Extrai uma string JSON UTF-16LE de dentro de um blob `QVariant(QString)` do Qt.
pub fn parse_qvariant_json_utf16(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 4 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end < start {
        return None;
    }
    Some(text[start..=end].to_string())
}

/// Extrai uma cor `Rgb` de um blob `QVariant(QColor)` (tipo `0x43` / `67`, RGB16 big-endian)
/// ou texto UTF-16 `#RRGGBB`.
pub fn parse_qvariant_color(bytes: &[u8]) -> Option<Rgb> {
    // Formato QDataStream do QColor:
    //   u32 BE type (0x00000043 = QColor) + u8 is_null + i8 spec (1=RGB)
    //   + u16 BE alpha + u16 BE red + u16 BE green + u16 BE blue + u16 BE pad
    // No registro do Windows via Qt/INI, pode vir como "@Variant(...)" UTF-16LE ou binário puro.
    if bytes.len() >= 14 {
        // Procura marcador QColor ('C' = 0x43) seguido de spec RGB (0x01)
        for i in 0..bytes.len().saturating_sub(10) {
            if bytes[i] == 0x43 && bytes[i + 1] == 0x01 {
                let r16 = u16::from_be_bytes([bytes[i + 4], bytes[i + 5]]);
                let g16 = u16::from_be_bytes([bytes[i + 6], bytes[i + 7]]);
                let b16 = u16::from_be_bytes([bytes[i + 8], bytes[i + 9]]);
                return Some(Rgb::new(
                    (r16 >> 8) as u8,
                    (g16 >> 8) as u8,
                    (b16 >> 8) as u8,
                ));
            }
        }
    }
    // Fallback: string UTF-16LE contendo "#RRGGBB"
    if bytes.len().is_multiple_of(2) {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        if let Some(pos) = text.find('#')
            && let Some(hex) = text.get(pos..pos + 7)
        {
            return Rgb::from_hex(hex).ok();
        }
    }
    None
}

/// Tenta interpretar string booleana do registro do SignalRGB (`"true"`, `"1"`, `"false"`, `"0"`).
pub fn parse_bool_str(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_qvariant_utf16_json() {
        let raw = "header{\"x\":140,\"y\":80}tail";
        let bytes: Vec<u8> = raw.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            parse_qvariant_json_utf16(&bytes).as_deref(),
            Some("{\"x\":140,\"y\":80}")
        );
    }

    #[test]
    fn parses_qvariant_qcolor_rgb16() {
        // Simula sequência binária QColor (spec=1, A=FFFF, R=FAE1, G=E1E1, B=8C8C)
        let bytes = [
            0x00, 0x00, 0x00, 0x43, 0x01, 0xFF, 0xFF, 0xFA, 0xE1, 0xE1, 0xE1, 0x8C, 0x8C, 0x00,
        ];
        assert_eq!(
            parse_qvariant_color(&bytes),
            Some(Rgb::new(0xFA, 0xE1, 0x8C))
        );
    }

    #[test]
    fn parses_bool_variants() {
        assert_eq!(parse_bool_str("true"), Some(true));
        assert_eq!(parse_bool_str("1"), Some(true));
        assert_eq!(parse_bool_str("false"), Some(false));
        assert_eq!(parse_bool_str("0"), Some(false));
        assert_eq!(parse_bool_str("talvez"), None);
    }
}
