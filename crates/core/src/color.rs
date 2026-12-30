use serde::{Deserialize, Serialize};

/// Cor RGB de 8 bits por canal (0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Faz parse de `#RRGGBB` ou `RRGGBB`.
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        if hex.len() != 6 {
            return Err(format!(
                "Cor hex inválida '{s}': esperado RRGGBB ou #RRGGBB"
            ));
        }
        let r = u8::from_str_radix(&hex[0..2], 16)
            .map_err(|_| format!("Componente R inválido em '{s}'"))?;
        let g = u8::from_str_radix(&hex[2..4], 16)
            .map_err(|_| format!("Componente G inválido em '{s}'"))?;
        let b = u8::from_str_radix(&hex[4..6], 16)
            .map_err(|_| format!("Componente B inválido em '{s}'"))?;
        Ok(Self { r, g, b })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Aplica escala de brilho (0..=100).
    pub fn scale_brightness(self, brightness_pct: u8) -> Self {
        let b = u16::from(brightness_pct.min(100));
        Self {
            r: ((u16::from(self.r) * b) / 100) as u8,
            g: ((u16::from(self.g) * b) / 100) as u8,
            b: ((u16::from(self.b) * b) / 100) as u8,
        }
    }

    /// Aplica fator flutuante (0.0..=1.0).
    pub fn scale_f32(self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 1.0);
        Self {
            r: (f32::from(self.r) * f).round() as u8,
            g: (f32::from(self.g) * f).round() as u8,
            b: (f32::from(self.b) * f).round() as u8,
        }
    }

    /// Interpolação linear entre duas cores (`t` em 0.0..=1.0).
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (f32::from(self.r) * inv + f32::from(other.r) * t).round() as u8,
            g: (f32::from(self.g) * inv + f32::from(other.g) * t).round() as u8,
            b: (f32::from(self.b) * inv + f32::from(other.b) * t).round() as u8,
        }
    }

    /// Converte HSV (`h` em graus 0..360, `s` e `v` em 0.0..=1.0) para RGB.
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = v - c;
        let (rp, gp, bp) = match h {
            h if h < 60.0 => (c, x, 0.0),
            h if h < 120.0 => (x, c, 0.0),
            h if h < 180.0 => (0.0, c, x),
            h if h < 240.0 => (0.0, x, c),
            h if h < 300.0 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Self {
            r: ((rp + m) * 255.0).round() as u8,
            g: ((gp + m) * 255.0).round() as u8,
            b: ((bp + m) * 255.0).round() as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_valid_and_invalid() {
        assert_eq!(
            Rgb::from_hex("#FFD400").unwrap(),
            Rgb::new(0xFF, 0xD4, 0x00)
        );
        assert_eq!(Rgb::from_hex("000080").unwrap(), Rgb::new(0x00, 0x00, 0x80));
        assert!(Rgb::from_hex("#123").is_err());
        assert!(Rgb::from_hex("GGGGGG").is_err());
    }

    #[test]
    fn brightness_scaling() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.scale_brightness(100), c);
        assert_eq!(c.scale_brightness(50), Rgb::new(100, 50, 25));
        assert_eq!(c.scale_brightness(0), Rgb::BLACK);
        assert_eq!(c.scale_brightness(150), c);
    }

    #[test]
    fn hsv_primaries() {
        assert_eq!(Rgb::from_hsv(0.0, 1.0, 1.0), Rgb::new(255, 0, 0));
        assert_eq!(Rgb::from_hsv(120.0, 1.0, 1.0), Rgb::new(0, 255, 0));
        assert_eq!(Rgb::from_hsv(240.0, 1.0, 1.0), Rgb::new(0, 0, 255));
    }

    #[test]
    fn lerp_endpoints() {
        let a = Rgb::new(0, 0, 0);
        let b = Rgb::new(200, 100, 50);
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 0.5), Rgb::new(100, 50, 25));
    }
}
