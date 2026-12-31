use serde::{Deserialize, Serialize};

/// Cor RGB de 8 bits por canal (0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Ordem física de bytes de cor exigida por drivers de hardware.
///
/// O padrão é `Rgb` (ordem natural), garantindo retrocompatibilidade total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColorOrder {
    /// RGB (ordem natural).
    #[default]
    Rgb,
    /// GRB (comum em fitas WS2812/SK6812).
    Grb,
    /// BGR.
    Bgr,
    /// BRG.
    Brg,
    /// RBG.
    Rbg,
    /// GBR.
    Gbr,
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

    /// Serializa os canais na ordem de bytes pedida pelo hardware.
    pub fn to_ordered_bytes(self, order: ColorOrder) -> [u8; 3] {
        match order {
            ColorOrder::Rgb => [self.r, self.g, self.b],
            ColorOrder::Grb => [self.g, self.r, self.b],
            ColorOrder::Bgr => [self.b, self.g, self.r],
            ColorOrder::Brg => [self.b, self.r, self.g],
            ColorOrder::Rbg => [self.r, self.b, self.g],
            ColorOrder::Gbr => [self.g, self.b, self.r],
        }
    }

    /// Aplica correção gama sobre os três canais.
    ///
    /// `gamma` é limitado ao intervalo `0.5..=3.5`; valores `NaN`/`Inf`
    /// caem no fallback `1.0` (identidade), sem panic.
    pub fn apply_gamma(self, gamma: f32) -> Self {
        let g = if gamma.is_finite() {
            gamma.clamp(0.5, 3.5)
        } else {
            1.0
        };
        let curve = |c: u8| -> u8 {
            let v = (f32::from(c) / 255.0).powf(g) * 255.0;
            v.clamp(0.0, 255.0).round() as u8
        };
        Self {
            r: curve(self.r),
            g: curve(self.g),
            b: curve(self.b),
        }
    }

    /// Faz parse de `#RRGGBB` ou `RRGGBB`.
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(format!(
                "Cor hex inválida '{s}': esperado RRGGBB ou #RRGGBB"
            ));
        }
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "Cor hex inválida '{s}': apenas dígitos hexadecimais [0-9a-fA-F] são permitidos"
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
    ///
    /// Valores `NaN`/`Inf` caem no fallback `1.0` (identidade), sem panic.
    pub fn scale_f32(self, factor: f32) -> Self {
        let f = if factor.is_finite() {
            factor.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Self {
            r: (f32::from(self.r) * f).round() as u8,
            g: (f32::from(self.g) * f).round() as u8,
            b: (f32::from(self.b) * f).round() as u8,
        }
    }

    /// Interpolação linear entre duas cores (`t` em 0.0..=1.0).
    ///
    /// `t` não finito (`NaN`/`Inf`) devolve `self`, sem panic.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        if !t.is_finite() {
            return self;
        }
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (f32::from(self.r) * inv + f32::from(other.r) * t).round() as u8,
            g: (f32::from(self.g) * inv + f32::from(other.g) * t).round() as u8,
            b: (f32::from(self.b) * inv + f32::from(other.b) * t).round() as u8,
        }
    }

    /// Converte HSV (`h` em graus 0..360, `s` e `v` em 0.0..=1.0) para RGB.
    ///
    /// Qualquer entrada não finita (`NaN`/`Inf`) é considerada inválida e
    /// devolve `BLACK`, sem panic e sem propagar NaN nos canais.
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        if !(h.is_finite() && s.is_finite() && v.is_finite()) {
            return Self::BLACK;
        }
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
        assert!(Rgb::from_hex("aébcd").is_err());
        assert!(Rgb::from_hex("#ébcd").is_err());
        assert!(Rgb::from_hex("abéc").is_err());
    }

    #[test]
    fn parse_hex_rejects_signs_and_non_hexdigits() {
        assert!(Rgb::from_hex("FF+D40").is_err());
        assert!(Rgb::from_hex("12-456").is_err());
        assert!(Rgb::from_hex("+FFFFF").is_err());
        assert_eq!(
            Rgb::from_hex("#FFD400").unwrap(),
            Rgb::new(0xFF, 0xD4, 0x00)
        );
        assert_eq!(Rgb::from_hex("ffd400").unwrap(), Rgb::new(0xFF, 0xD4, 0x00));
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
    fn from_hsv_non_finite_s_and_v_is_black() {
        assert_eq!(Rgb::from_hsv(120.0, f32::NAN, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, 1.0, f32::INFINITY), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(f32::NEG_INFINITY, 1.0, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, 1.0, 1.0), Rgb::new(0, 255, 0));
    }

    #[test]
    fn lerp_endpoints() {
        let a = Rgb::new(0, 0, 0);
        let b = Rgb::new(200, 100, 50);
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 0.5), Rgb::new(100, 50, 25));
    }

    #[test]
    fn color_order_default_is_rgb() {
        assert_eq!(ColorOrder::default(), ColorOrder::Rgb);
    }

    #[test]
    fn to_ordered_bytes_all_six_orders() {
        let c = Rgb::new(0x11, 0x22, 0x33);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Rgb), [0x11, 0x22, 0x33]);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Grb), [0x22, 0x11, 0x33]);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Bgr), [0x33, 0x22, 0x11]);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Brg), [0x33, 0x11, 0x22]);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Rbg), [0x11, 0x33, 0x22]);
        assert_eq!(c.to_ordered_bytes(ColorOrder::Gbr), [0x22, 0x33, 0x11]);
    }

    #[test]
    fn gamma_identity_and_typical() {
        let c = Rgb::new(255, 128, 64);
        assert_eq!(c.apply_gamma(1.0), c);
        assert_eq!(c.apply_gamma(2.2), Rgb::new(255, 56, 12));
    }

    #[test]
    fn gamma_non_finite_falls_back_to_one() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.apply_gamma(f32::NAN), c);
        assert_eq!(c.apply_gamma(f32::INFINITY), c);
        assert_eq!(c.apply_gamma(f32::NEG_INFINITY), c);
    }

    #[test]
    fn scale_f32_non_finite_is_identity() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.scale_f32(f32::NAN), c);
        assert_eq!(c.scale_f32(f32::INFINITY), c);
        assert_eq!(c.scale_f32(f32::NEG_INFINITY), c);
        assert_eq!(c.scale_f32(0.5), Rgb::new(100, 50, 25));
        assert_eq!(c.scale_f32(2.0), c);
        assert_eq!(c.scale_f32(-1.0), Rgb::BLACK);
    }

    #[test]
    fn lerp_non_finite_returns_self() {
        let a = Rgb::new(200, 100, 50);
        let b = Rgb::new(0, 0, 0);
        assert_eq!(a.lerp(b, f32::NAN), a);
        assert_eq!(a.lerp(b, f32::INFINITY), a);
        assert_eq!(a.lerp(b, f32::NEG_INFINITY), a);
        assert_eq!(a.lerp(b, 0.5), Rgb::new(100, 50, 25));
    }

    #[test]
    fn lerp_rounds_half_up_and_stays_within_u8_bounds() {
        // Regra de arredondamento documentada: `lerp` interpola em `f32` e
        // arredonda com `f32::round()` (round-half-away-from-zero, ou seja,
        // round-half-up para valores positivos) antes de clampar cada canal
        // em `0..=255`. Truncamento NÃO é usado.
        // 1 * 0.5 = 0.5 -> 1 (trunc daria 0)
        // 2 * 0.5 = 1.0 -> 1
        // 3 * 0.5 = 1.5 -> 2 (trunc daria 1)
        assert_eq!(
            Rgb::new(1, 2, 3).lerp(Rgb::new(0, 0, 0), 0.5),
            Rgb::new(1, 1, 2)
        );
        // 255 * 0.5 = 127.5 -> 128 (trunc daria 127)
        assert_eq!(
            Rgb::new(0, 0, 0).lerp(Rgb::new(255, 255, 255), 0.5),
            Rgb::new(128, 128, 128)
        );

        let black = Rgb::new(0, 0, 0);
        let white = Rgb::new(255, 255, 255);

        // Extremos de `t`: devolvem exatamente as pontas, sem overflow/underflow.
        assert_eq!(black.lerp(white, 0.0), black);
        assert_eq!(black.lerp(white, 1.0), white);
        assert_eq!(white.lerp(black, 0.0), white);
        assert_eq!(white.lerp(black, 1.0), black);

        // Frações intermediárias: round-half-up e resultado sempre em [0, 255].
        assert_eq!(black.lerp(white, 0.25), Rgb::new(64, 64, 64)); // 63.75 -> 64
        assert_eq!(black.lerp(white, 0.75), Rgb::new(191, 191, 191)); // 191.25 -> 191
        assert_eq!(white.lerp(black, 0.25), Rgb::new(191, 191, 191)); // 191.25 -> 191
        assert_eq!(white.lerp(black, 0.75), Rgb::new(64, 64, 64)); // 63.75 -> 64

        // Canais ímpares nas duas direções ao mesmo tempo.
        // r: 255 -> 0 = 127.5 -> 128 | g: 1 -> 2 = 1.5 -> 2 | b: 3 -> 1 = 2.0 -> 2
        assert_eq!(
            Rgb::new(255, 1, 3).lerp(Rgb::new(0, 2, 1), 0.5),
            Rgb::new(128, 2, 2)
        );
        // Descida de 255 para 0 em t=0.5: 127.5 -> 128 (nunca abaixo de 0).
        assert_eq!(white.lerp(black, 0.5), Rgb::new(128, 128, 128));
        // Subida de 0 para 255 em t=1.0 permanece exatamente no teto.
        assert_eq!(black.lerp(white, 1.0), Rgb::WHITE);
    }

    #[test]
    fn from_hsv_non_finite_is_black() {
        assert_eq!(Rgb::from_hsv(f32::NAN, 1.0, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, f32::NAN, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, 1.0, f32::NAN), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(f32::INFINITY, 1.0, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(f32::NEG_INFINITY, 1.0, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, f32::INFINITY, 1.0), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(120.0, 1.0, f32::NEG_INFINITY), Rgb::BLACK);
        assert_eq!(Rgb::from_hsv(0.0, 1.0, 1.0), Rgb::new(255, 0, 0));
    }

    #[test]
    fn gamma_clamps_range_and_edges() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.apply_gamma(0.1), c.apply_gamma(0.5));
        assert_eq!(c.apply_gamma(10.0), c.apply_gamma(3.5));
        assert_eq!(Rgb::BLACK.apply_gamma(3.5), Rgb::BLACK);
        assert_eq!(Rgb::WHITE.apply_gamma(0.5), Rgb::WHITE);
    }
}
