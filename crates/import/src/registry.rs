//! Leitura estritamente somente leitura (`KEY_READ`) de `HKCU\Software\WhirlwindFX\SignalRgb`.
//!
//! Nunca grava nem altera nenhuma chave do registro do Windows.
//! Não expõe caminhos com nome de usuário nem números de série no resumo exportado.

use std::collections::HashMap;

use rgb_ctrldeck_core::{
    CanvasLayout, ChannelConfig, FiveRowsStrimerParams, LayoutComponent, Rgb, RowSubEffect,
};
use serde::Deserialize;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::qvariant::{parse_bool_str, parse_qvariant_color, parse_qvariant_json_utf16};

const SIGNALRGB_ROOT: &str = r"Software\WhirlwindFX\SignalRgb";

/// RAII guard para garantir `RegCloseKey` em todos os caminhos.
struct OwnedHkey(HKEY);

impl OwnedHkey {
    fn open_read(subkey: &str) -> Result<Self, String> {
        let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey = HKEY::default();
        // SAFETY: abre chave do registro exclusivamente com KEY_READ (somente leitura).
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if status.is_err() {
            return Err(format!("Chave não encontrada ou inacessível: {subkey}"));
        }
        Ok(Self(hkey))
    }

    fn enum_subkeys(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            // SAFETY: `name_buf` e `name_len` são buffers locais válidos para RegEnumKeyExW.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                )
            };
            if status.is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
            idx += 1;
        }
        out
    }

    fn read_value(&self, name: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut vtype = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        // SAFETY: chamada com buffer nulo apenas consulta tipo e tamanho do valor.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                PCWSTR(wide.as_ptr()),
                None,
                Some(&mut vtype),
                None,
                Some(&mut size),
            )
        };
        if status.is_err() || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        // SAFETY: `buf` tem `size` bytes alocados para receber o valor do registro.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                PCWSTR(wide.as_ptr()),
                None,
                Some(&mut vtype),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if status.is_err() {
            return None;
        }
        buf.truncate(size as usize);
        Some((vtype, buf))
    }

    fn read_string(&self, name: &str) -> Option<String> {
        let (vtype, buf) = self.read_value(name)?;
        if vtype != REG_SZ || !buf.len().is_multiple_of(2) {
            return None;
        }
        let units: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let s = String::from_utf16_lossy(&units);
        Some(s.trim_end_matches('\0').to_string())
    }

    fn read_dword(&self, name: &str) -> Option<u32> {
        let (vtype, buf) = self.read_value(name)?;
        if vtype != REG_DWORD || buf.len() < 4 {
            return None;
        }
        Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
    }

    fn read_color(&self, name: &str) -> Option<Rgb> {
        let (_vtype, buf) = self.read_value(name)?;
        parse_qvariant_color(&buf)
    }
}

impl Drop for OwnedHkey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: handle aberto por RegOpenKeyExW em OwnedHkey::open_read.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawComponent {
    #[serde(rename = "ComponentId")]
    component_id: String,
    #[serde(rename = "DisplayName")]
    display_name: String,
    #[serde(rename = "Width")]
    width: Option<f32>,
    #[serde(rename = "Height")]
    height: Option<f32>,
    #[serde(rename = "LedCount")]
    led_count: u16,
    #[serde(rename = "LedCoordinates")]
    led_coordinates: Vec<[f32; 2]>,
    #[serde(rename = "LedMapping")]
    led_mapping: Option<Vec<usize>>,
}

#[derive(Debug, Deserialize)]
struct RawLayoutScale {
    x: f32,
    y: f32,
}

#[derive(Debug, Deserialize)]
struct RawLayoutTransform {
    brightness: Option<u8>,
    flipped: Option<bool>,
    #[serde(rename = "flippedV")]
    flipped_v: Option<bool>,
    rotation: Option<f32>,
    scale: Option<RawLayoutScale>,
    x: f32,
    y: f32,
}

pub struct RegistryImportData {
    pub channels: Vec<ChannelConfig>,
    pub layout: CanvasLayout,
    pub brightness: u8,
    pub active_effect_id: Option<String>,
    pub active_effect_name: Option<String>,
    pub active_preset: Option<String>,
    pub strimer_params: Option<FiveRowsStrimerParams>,
}

/// Lê somente leitura as configurações da controladora `2023:1408`, layout ativo e efeito ativo.
pub fn read_signalrgb_registry() -> Result<RegistryImportData, String> {
    let devices_key = OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\devices"))?;
    let e8_subkey = devices_key
        .enum_subkeys()
        .into_iter()
        .find(|k| k.to_ascii_lowercase().starts_with("2023:1408"))
        .ok_or_else(|| {
            "Controladora DeepRGB E8 F (2023:1408) não encontrada no registro do SignalRGB"
                .to_string()
        })?;

    let dev_key = OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\devices\{e8_subkey}"))?;

    let mut channels = Vec::with_capacity(8);
    let mut raw_components: Vec<(u8, RawComponent)> = Vec::new();

    for ch_idx in 1..=8u8 {
        let ch_name = format!("Channel {ch_idx}");
        let raw_json = dev_key
            .read_string(&ch_name)
            .unwrap_or_else(|| "[]".to_string());
        let parsed: Vec<RawComponent> = serde_json::from_str(&raw_json).unwrap_or_default();
        let total_leds: u16 = parsed
            .iter()
            .fold(0u16, |acc, c| acc.saturating_add(c.led_count));
        let label = if parsed.is_empty() {
            format!("Canal {ch_idx} — Vazio")
        } else if parsed.len() == 1 {
            format!("Canal {ch_idx} — {}", parsed[0].display_name)
        } else {
            format!(
                "Canal {ch_idx} — {} ({}×)",
                parsed[0].display_name,
                parsed.len()
            )
        };
        channels.push(ChannelConfig {
            index: ch_idx,
            name: label,
            led_count: total_leds,
            reversed: false,
            brightness: 100,
            color_correction: [100, 100, 100],
        });
        for c in parsed {
            raw_components.push((ch_idx, c));
        }
    }

    // ── Layout ativo ──
    let layouts_root = OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\layouts"));
    let (layout_name, brightness) = match &layouts_root {
        Ok(k) => (
            k.read_string("currentLayout")
                .unwrap_or_else(|| "default".to_string()),
            k.read_dword("brightness").unwrap_or(100).min(100) as u8,
        ),
        Err(_) => ("default".to_string(), 100u8),
    };

    let mut transforms: HashMap<String, RawLayoutTransform> = HashMap::new();
    let mut layout_brightness = brightness;
    if let Ok(lk) = OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\layouts\{layout_name}")) {
        if let Some(b) = lk.read_dword("LayoutBrightness") {
            layout_brightness = b.min(100) as u8;
        }
        for (_ch, rc) in &raw_components {
            if let Some((_t, raw)) = lk.read_value(&rc.component_id)
                && let Some(json_str) = parse_qvariant_json_utf16(&raw)
                && let Ok(tr) = serde_json::from_str::<RawLayoutTransform>(&json_str)
            {
                transforms.insert(rc.component_id.clone(), tr);
            }
        }
    }

    let mut components = Vec::with_capacity(raw_components.len());
    for (ch_idx, rc) in raw_components {
        let tr = transforms.get(&rc.component_id);
        let (x, y, sx, sy, rot, fh, fv, cb) = match tr {
            Some(t) => (
                t.x,
                t.y,
                t.scale.as_ref().map(|s| s.x).unwrap_or(1.0),
                t.scale.as_ref().map(|s| s.y).unwrap_or(1.0),
                t.rotation.unwrap_or(0.0),
                t.flipped.unwrap_or(false),
                t.flipped_v.unwrap_or(false),
                t.brightness.unwrap_or(100).min(100),
            ),
            None => (0.0, 0.0, 1.0, 1.0, 0.0, false, false, 100),
        };
        let count = rc.led_coordinates.len();
        let mapping = rc.led_mapping.unwrap_or_else(|| (0..count).collect());
        components.push(LayoutComponent {
            name: rc.display_name,
            channel: ch_idx,
            width: rc.width.unwrap_or(count as f32).max(1.0),
            height: rc.height.unwrap_or(1.0).max(1.0),
            led_coordinates: rc.led_coordinates,
            led_mapping: mapping,
            x,
            y,
            scale_x: sx,
            scale_y: sy,
            rotation_deg: rot,
            flipped_h: fh,
            flipped_v: fv,
            brightness: cb,
        });
    }

    let layout = CanvasLayout {
        name: layout_name,
        brightness: layout_brightness,
        components,
    };

    // ── Efeito ativo e parâmetros ──
    let (active_effect_id, active_effect_name) =
        match OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\effects\selected")) {
            Ok(sel) => (sel.read_string("id"), sel.read_string("name")),
            Err(_) => (None, None),
        };

    let mut active_preset = None;
    let mut strimer_params = None;
    if let Some(ref eff_id) = active_effect_id
        && eff_id.to_ascii_lowercase().contains("5-fileiras-strimer")
        && let Ok(eff_key) = OwnedHkey::open_read(&format!(r"{SIGNALRGB_ROOT}\effects\{eff_id}"))
    {
        active_preset = eff_key.read_string("current_preset");
        let mut params = match active_preset.as_deref() {
            Some("laranja") => FiveRowsStrimerParams::preset_laranja(),
            _ => FiveRowsStrimerParams::preset_branco(),
        };

        if let Some(c) = eff_key.read_color("effectA") {
            params.effect_a = c;
        }
        if let Some(c) = eff_key.read_color("effectB") {
            params.effect_b = c;
        }
        if let Some(s) = eff_key.read_string("effectLeftBig") {
            params.effect_left_big = RowSubEffect::from_name(&s);
        }
        if let Some(v) = eff_key.read_dword("effectSpeed1") {
            params.effect_speed1 = v as f32;
        }
        if let Some(c) = eff_key.read_color("effectC") {
            params.effect_c = c;
        }
        if let Some(c) = eff_key.read_color("effectD") {
            params.effect_d = c;
        }
        if let Some(s) = eff_key.read_string("effectRightBig") {
            params.effect_right_big = RowSubEffect::from_name(&s);
        }
        if let Some(v) = eff_key.read_dword("effectSpeed2") {
            params.effect_speed2 = v as f32;
        }
        if let Some(c) = eff_key.read_color("backgroundColor") {
            params.background_color = c;
        }
        if let Some(c) = eff_key.read_color("blockColor") {
            params.block_color = c;
        }
        if let Some(v) = eff_key.read_dword("fallingSpeed") {
            params.falling_speed = v as f32;
        }
        if let Some(v) = eff_key.read_dword("blockSize") {
            params.block_size = v as f32;
        }
        if let Some(v) = eff_key.read_dword("secondsBeforeClearing") {
            params.seconds_before_clearing = v as f32;
        }
        if let Some(b) = eff_key
            .read_string("rainbowStack")
            .and_then(|s| parse_bool_str(&s))
        {
            params.rainbow_stack = b;
        }
        if let Some(v) = eff_key.read_dword("rainbowSpeed") {
            params.rainbow_speed = v as f32;
        }
        if let Some(b) = eff_key
            .read_string("colorCycleEnabled")
            .and_then(|s| parse_bool_str(&s))
        {
            params.color_cycle_enabled = b;
        }
        if let Some(v) = eff_key.read_dword("colorCycleSpeed") {
            params.color_cycle_speed = v as f32;
        }
        if let Some(c) = eff_key.read_color("color") {
            params.color = c;
        }
        if let Some(b) = eff_key
            .read_string("randomColors")
            .and_then(|s| parse_bool_str(&s))
        {
            params.random_colors = b;
        }
        if let Some(v) = eff_key.read_dword("speed") {
            params.speed = v as f32;
        }
        if let Some(v) = eff_key.read_dword("barWidth") {
            params.bar_width = v as f32;
        }
        if let Some(b) = eff_key
            .read_string("loopMode")
            .and_then(|s| parse_bool_str(&s))
        {
            params.loop_mode = b;
        }
        if let Some(c) = eff_key.read_color("bgColor") {
            params.bg_color = c;
        }
        for (i, slot) in params.colors.iter_mut().enumerate() {
            if let Some(c) = eff_key.read_color(&format!("color{}", i + 1)) {
                *slot = c;
            }
        }
        if let Some(c) = eff_key.read_color("bgColorBottom") {
            params.bg_color_bottom = c;
        }
        if let Some(v) = eff_key.read_dword("barThickness") {
            params.bar_thickness = v as f32;
        }
        if let Some(v) = eff_key.read_dword("barSpacing") {
            params.bar_spacing = v as f32;
        }
        if let Some(v) = eff_key.read_dword("speedCores") {
            params.speed_cores = v as f32;
        }
        strimer_params = Some(params);
    }

    Ok(RegistryImportData {
        channels,
        layout,
        brightness: layout_brightness,
        active_effect_id,
        active_effect_name,
        active_preset,
        strimer_params,
    })
}
