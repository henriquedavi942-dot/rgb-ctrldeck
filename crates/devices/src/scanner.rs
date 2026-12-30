//! Scanner somente leitura de interfaces USB/HID e seriais para diagnóstico da Fase 5.
//! Nunca envia comandos nem grava nada nos dispositivos encontrados.

use hidapi::HidApi;
use serde::{Deserialize, Serialize};
use serialport::SerialPortType;

const RELEVANT_VIDS: &[u16] = &[0x2023, 0x33C3, 0x2F4C, 0x3151, 0x1D57, 0x043E];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedDevice {
    pub kind: String,
    pub vid: String,
    pub pid: String,
    pub interface: i32,
    pub usage_page: String,
    pub usage: String,
    pub product: String,
    pub manufacturer: String,
    pub port_or_path: String,
    pub status_note: String,
}

fn classify(vid: u16, pid: u16) -> &'static str {
    match (vid, pid) {
        (0x2023, 0x1408) => "DeepRGB E8 F (suportado — Fases 1–4)",
        (0x33C3, 0x7788) | (0x33C3, 0x7792) => "Jungle Leopard LCD (suportado — Fases 1–4)",
        (0x2F4C, 0x1000) | (0x2F4C, 0x1018) => "Placa-mãe Colorful ARGB (driver colorful_mb)",
        (0x3151, 0x5029) => "Teclado ROYUAN (somente leitura — risco de flash)",
        (0x1D57, 0xFA65) => "Receptor mouse sem fio (HID sem doc pública)",
        (0x043E, 0x9A39) => "Monitor/Hub LG (não RGB)",
        _ => "Outro dispositivo USB",
    }
}

/// Enumera interfaces HID e portas seriais sem abrir nem escrever em nenhum aparelho.
pub fn scan_all_devices(include_all: bool) -> Vec<ScannedDevice> {
    let mut out = Vec::new();

    if let Ok(api) = HidApi::new() {
        for dev in api.device_list() {
            let vid = dev.vendor_id();
            let pid = dev.product_id();
            if !include_all && !RELEVANT_VIDS.contains(&vid) {
                continue;
            }
            out.push(ScannedDevice {
                kind: "HID".to_string(),
                vid: format!("{vid:04X}"),
                pid: format!("{pid:04X}"),
                interface: dev.interface_number(),
                usage_page: format!("0x{:04X}", dev.usage_page()),
                usage: format!("0x{:04X}", dev.usage()),
                product: dev.product_string().unwrap_or("").to_string(),
                manufacturer: dev.manufacturer_string().unwrap_or("").to_string(),
                port_or_path: String::new(), // caminho omitido para evitar vazar serial
                status_note: classify(vid, pid).to_string(),
            });
        }
    }

    if let Ok(ports) = serialport::available_ports() {
        for p in ports {
            if let SerialPortType::UsbPort(info) = p.port_type {
                if !include_all && !RELEVANT_VIDS.contains(&info.vid) {
                    continue;
                }
                out.push(ScannedDevice {
                    kind: "Serial".to_string(),
                    vid: format!("{:04X}", info.vid),
                    pid: format!("{:04X}", info.pid),
                    interface: -1,
                    usage_page: String::new(),
                    usage: String::new(),
                    product: info.product.unwrap_or_default(),
                    manufacturer: info.manufacturer.unwrap_or_default(),
                    port_or_path: p.port_name,
                    status_note: classify(info.vid, info.pid).to_string(),
                });
            }
        }
    }

    out.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.vid.cmp(&b.vid))
            .then_with(|| a.pid.cmp(&b.pid))
            .then_with(|| a.interface.cmp(&b.interface))
            .then_with(|| a.usage_page.cmp(&b.usage_page))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_known_ids() {
        assert!(classify(0x2023, 0x1408).contains("DeepRGB"));
        assert!(classify(0x2F4C, 0x1000).contains("Colorful"));
        assert!(classify(0x3151, 0x5029).contains("ROYUAN"));
    }
}
