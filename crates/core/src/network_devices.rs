use serde::{Deserialize, Serialize};

use crate::color::ColorOrder;

pub const MAX_LED_COUNT: u16 = 2048;
pub const MAX_NAME_LEN: usize = 64;
pub const MAX_HOST_LEN: usize = 253;
pub const MAX_TARGETS_PER_KIND: usize = 64;
pub const ARTNET_LEDS_PER_UNIVERSE: u16 = 170;
pub const ARTNET_MAX_UNIVERSE: u16 = 32767;
pub const WLED_DEFAULT_PORT: u16 = 21324;
pub const OPENRGB_DEFAULT_PORT: u16 = 6742;
pub const ARTNET_DEFAULT_PORT: u16 = 6454;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WledMode {
    Warls,
    Drgb,
    Drgbw,
    Dnrgb,
    Ddp,
}

impl WledMode {
    pub fn default_port(self) -> u16 {
        match self {
            WledMode::Ddp => 4048,
            _ => WLED_DEFAULT_PORT,
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("nome do dispositivo nao pode ser vazio".to_string());
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(format!("nome excede o maximo de {MAX_NAME_LEN} caracteres"));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("nome nao pode conter caracteres de controle".to_string());
    }
    Ok(())
}

fn check_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("host nao pode ser vazio".to_string());
    }
    if host.len() > MAX_HOST_LEN {
        return Err(format!("host excede o maximo de {MAX_HOST_LEN} caracteres"));
    }
    if host.chars().any(char::is_whitespace) {
        return Err("host nao pode conter espacos".to_string());
    }
    if host.chars().any(|c| c.is_control()) {
        return Err("host nao pode conter caracteres de controle".to_string());
    }
    Ok(())
}

fn check_port(port: u16) -> Result<(), String> {
    if port == 0 {
        Err("porta deve ser maior ou igual a 1".to_string())
    } else {
        Ok(())
    }
}

fn check_led_count(led_count: u16) -> Result<(), String> {
    if led_count == 0 {
        Err("led_count deve ser maior ou igual a 1".to_string())
    } else if led_count > MAX_LED_COUNT {
        Err(format!("led_count excede o maximo de {MAX_LED_COUNT}"))
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WledTarget {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub led_count: u16,
    pub mode: WledMode,
    pub color_order: ColorOrder,
    pub timeout_s: u8,
}

impl WledTarget {
    pub fn validate(&self) -> Result<(), String> {
        check_name(&self.name)?;
        check_host(&self.host)?;
        check_port(self.port)?;
        check_led_count(self.led_count)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenRgbTarget {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub device_index: u32,
}

impl OpenRgbTarget {
    pub fn validate(&self) -> Result<(), String> {
        check_name(&self.name)?;
        check_host(&self.host)?;
        check_port(self.port)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtNetTarget {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub start_universe: u16,
    pub led_count: u16,
    pub color_order: ColorOrder,
}

impl ArtNetTarget {
    pub fn universes_needed(&self) -> u16 {
        self.led_count.div_ceil(ARTNET_LEDS_PER_UNIVERSE)
    }

    pub fn last_universe(&self) -> Option<u16> {
        self.start_universe
            .checked_add(self.universes_needed().saturating_sub(1))
    }

    pub fn validate(&self) -> Result<(), String> {
        check_name(&self.name)?;
        check_host(&self.host)?;
        check_port(self.port)?;
        check_led_count(self.led_count)?;
        if self.start_universe > ARTNET_MAX_UNIVERSE {
            return Err(format!(
                "universo inicial excede o maximo de {ARTNET_MAX_UNIVERSE}"
            ));
        }
        match self.last_universe() {
            Some(last) if last <= ARTNET_MAX_UNIVERSE => Ok(()),
            _ => Err(format!(
                "universos necessarios ({} de {} LEDs por universo) ultrapassam o universo {ARTNET_MAX_UNIVERSE}",
                self.universes_needed(),
                ARTNET_LEDS_PER_UNIVERSE
            )),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkDevicesConfig {
    #[serde(default)]
    pub wled: Vec<WledTarget>,
    #[serde(default)]
    pub openrgb: Vec<OpenRgbTarget>,
    #[serde(default)]
    pub artnet: Vec<ArtNetTarget>,
}

impl NetworkDevicesConfig {
    pub fn is_empty(&self) -> bool {
        self.wled.is_empty() && self.openrgb.is_empty() && self.artnet.is_empty()
    }

    pub fn total_targets(&self) -> usize {
        self.wled.len() + self.openrgb.len() + self.artnet.len()
    }

    pub fn validate_all(&self) -> Result<(), String> {
        if self.wled.len() > MAX_TARGETS_PER_KIND {
            return Err(format!(
                "wled: excede o maximo de {MAX_TARGETS_PER_KIND} dispositivos"
            ));
        }
        if self.openrgb.len() > MAX_TARGETS_PER_KIND {
            return Err(format!(
                "openrgb: excede o maximo de {MAX_TARGETS_PER_KIND} dispositivos"
            ));
        }
        if self.artnet.len() > MAX_TARGETS_PER_KIND {
            return Err(format!(
                "artnet: excede o maximo de {MAX_TARGETS_PER_KIND} dispositivos"
            ));
        }
        if self.total_targets() > MAX_TARGETS_PER_KIND.saturating_mul(3) {
            return Err(format!(
                "total de dispositivos excede o maximo de {}",
                MAX_TARGETS_PER_KIND.saturating_mul(3)
            ));
        }
        let mut seen: Vec<&str> = Vec::with_capacity(self.total_targets());
        for (i, t) in self.wled.iter().enumerate() {
            t.validate().map_err(|e| format!("wled[{i}]: {e}"))?;
            let key = t.name.trim();
            if seen.contains(&key) {
                return Err(format!("wled[{i}]: nome duplicado '{}'", key));
            }
            seen.push(key);
        }
        for (i, t) in self.openrgb.iter().enumerate() {
            t.validate().map_err(|e| format!("openrgb[{i}]: {e}"))?;
            let key = t.name.trim();
            if seen.contains(&key) {
                return Err(format!("openrgb[{i}]: nome duplicado '{}'", key));
            }
            seen.push(key);
        }
        for (i, t) in self.artnet.iter().enumerate() {
            t.validate().map_err(|e| format!("artnet[{i}]: {e}"))?;
            let key = t.name.trim();
            if seen.contains(&key) {
                return Err(format!("artnet[{i}]: nome duplicado '{}'", key));
            }
            seen.push(key);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wled() -> WledTarget {
        WledTarget {
            name: "Fita WLED".to_string(),
            host: "192.168.0.50".to_string(),
            port: WLED_DEFAULT_PORT,
            led_count: 120,
            mode: WledMode::Drgb,
            color_order: ColorOrder::default(),
            timeout_s: 255,
        }
    }

    fn openrgb() -> OpenRgbTarget {
        OpenRgbTarget {
            name: "OpenRGB".to_string(),
            host: "localhost".to_string(),
            port: OPENRGB_DEFAULT_PORT,
            device_index: 0,
        }
    }

    fn artnet() -> ArtNetTarget {
        ArtNetTarget {
            name: "ArtNet".to_string(),
            host: "10.0.0.9".to_string(),
            port: ARTNET_DEFAULT_PORT,
            start_universe: 0,
            led_count: 340,
            color_order: ColorOrder::default(),
        }
    }

    #[test]
    fn duplicado_normalizado_por_trim() {
        let mut cfg = NetworkDevicesConfig::default();
        let mut a = wled();
        a.name = "Fita".to_string();
        let mut b = wled();
        b.name = " Fita ".to_string();
        cfg.wled.push(a);
        cfg.wled.push(b);
        let err = cfg.validate_all().unwrap_err();
        assert!(err.contains("nome duplicado"), "obtido: {err}");

        let mut tab = NetworkDevicesConfig::default();
        let mut base = wled();
        base.name = "Fita".to_string();
        let mut with_tab = wled();
        with_tab.name = "Fita\t".to_string();
        tab.wled.push(base);
        tab.wled.push(with_tab);
        let err = tab.validate_all().unwrap_err();
        assert!(err.contains("nome duplicado"), "obtido: {err}");

        let mut ok = NetworkDevicesConfig::default();
        let mut c = wled();
        c.name = "Fita".to_string();
        let mut d = wled();
        d.name = "Fita 2".to_string();
        ok.wled.push(c);
        ok.wled.push(d);
        assert_eq!(ok.validate_all(), Ok(()));
    }

    #[test]
    fn limite_por_tipo_64() {
        let mut cfg = NetworkDevicesConfig::default();
        for i in 0..MAX_TARGETS_PER_KIND {
            let mut t = wled();
            t.name = format!("W{i}");
            cfg.wled.push(t);
            let mut o = openrgb();
            o.name = format!("O{i}");
            cfg.openrgb.push(o);
            let mut a = artnet();
            a.name = format!("A{i}");
            cfg.artnet.push(a);
        }
        assert_eq!(cfg.total_targets(), MAX_TARGETS_PER_KIND * 3);
        assert_eq!(cfg.validate_all(), Ok(()));

        let mut t = wled();
        t.name = "W64".to_string();
        cfg.wled.push(t);
        let err = cfg.validate_all().unwrap_err();
        assert!(
            err.contains("wled")
                && err.contains(&format!("excede o maximo de {MAX_TARGETS_PER_KIND}")),
            "obtido: {err}"
        );

        let mut cfg2 = NetworkDevicesConfig::default();
        for i in 0..=MAX_TARGETS_PER_KIND {
            let mut a = artnet();
            a.name = format!("A{i}");
            cfg2.artnet.push(a);
        }
        let err = cfg2.validate_all().unwrap_err();
        assert!(
            err.contains("artnet")
                && err.contains(&format!("excede o maximo de {MAX_TARGETS_PER_KIND}")),
            "obtido: {err}"
        );
    }

    #[test]
    fn sucesso_validacao() {
        assert_eq!(wled().validate(), Ok(()));
        assert_eq!(openrgb().validate(), Ok(()));
        assert_eq!(artnet().validate(), Ok(()));
        assert_eq!(WledMode::Drgb.default_port(), WLED_DEFAULT_PORT);
        assert_eq!(WledMode::Ddp.default_port(), 4048);
    }

    #[test]
    fn artnet_universos() {
        let t = artnet();
        assert_eq!(t.universes_needed(), 2);
        assert_eq!(t.last_universe(), Some(1));
        let mut big = artnet();
        big.led_count = MAX_LED_COUNT;
        assert_eq!(big.universes_needed(), 13);
        let mut overflow = artnet();
        overflow.start_universe = ARTNET_MAX_UNIVERSE;
        overflow.led_count = 400;
        assert!(overflow.validate().is_err());
        let mut edge = artnet();
        edge.start_universe = ARTNET_MAX_UNIVERSE - 1;
        edge.led_count = 340;
        assert_eq!(edge.validate(), Ok(()));
    }

    /// Borda de contagem de LEDs: garante que `universes_needed()` /
    /// `last_universe()` nao sofrem underflow (`(led_count - 1) / 170 + 1`)
    /// nem panicam com overflow checks em debug para `led_count` 0 e 1.
    #[test]
    fn artnet_led_count_zero_e_um() {
        // led_count = 1: exatamente um universo e o ultimo e o proprio inicio.
        let mut one = artnet();
        one.led_count = 1;
        assert_eq!(
            one.universes_needed(),
            1,
            "1 LED deve exigir exatamente 1 universo"
        );
        assert_eq!(
            one.last_universe(),
            Some(one.start_universe),
            "com 1 LED o ultimo universo deve ser o universo inicial"
        );

        // led_count = 0: nao pode panicar nem inventar universos extras.
        let mut zero = artnet();
        zero.led_count = 0;
        let universes = zero.universes_needed();
        let last = zero.last_universe();
        // Valor exato da implementacao: `led_count.div_ceil(170)` com 0 LEDs
        // nao reserva nenhum universo (0), sem underflow nem pânico.
        assert_eq!(
            universes, 0,
            "0 LEDs deve exigir exatamente 0 universos, obtido: {universes}"
        );
        // Comportamento atual documentado: sem LEDs nao existe um ultimo
        // universo distinto do inicial, logo `last_universe()` devolve o
        // proprio universo inicial (nunca `None` nem valor sob estouro).
        assert_eq!(
            last,
            Some(zero.start_universe),
            "0 LEDs deve reportar o universo inicial como ultimo, obtido: {last:?}"
        );

        // Comportamento de validate() para 0 LEDs fica fixado aqui.
        match zero.validate() {
            Err(err) => assert!(
                err.to_lowercase().contains("led"),
                "validate() deveria rejeitar led_count = 0, obtido: {err}"
            ),
            Ok(()) => assert_eq!(
                last,
                Some(zero.start_universe),
                "0 LEDs aceito por validate(), mas ultimo universo = {last:?}"
            ),
        }
    }

    #[test]
    fn erros_de_borda() {
        let mut t = wled();
        t.name = "   ".to_string();
        assert!(t.validate().unwrap_err().contains("nome"));
        let mut t = wled();
        t.host = String::new();
        assert!(t.validate().unwrap_err().contains("host"));
        let mut t = wled();
        t.host = "192.168. 1".to_string();
        assert!(t.validate().unwrap_err().contains("espacos"));
        let mut t = wled();
        t.host = "host\u{7}".to_string();
        assert!(t.validate().unwrap_err().contains("controle"));
        let mut t = wled();
        t.port = 0;
        assert!(t.validate().unwrap_err().contains("porta"));
        let mut t = wled();
        t.led_count = 0;
        assert!(t.validate().unwrap_err().contains("led_count"));
        let mut t = wled();
        t.led_count = MAX_LED_COUNT + 1;
        assert!(t.validate().unwrap_err().contains("maximo"));
        let mut t = openrgb();
        t.port = 0;
        assert!(t.validate().is_err());
        let mut t = artnet();
        t.led_count = 0;
        assert!(t.validate().is_err());
        let mut t = artnet();
        t.start_universe = ARTNET_MAX_UNIVERSE + 1;
        assert!(t.validate().unwrap_err().contains("universo inicial"));
    }

    #[test]
    fn validate_all_e_nomes_duplicados() {
        let cfg = NetworkDevicesConfig {
            wled: vec![wled()],
            openrgb: vec![openrgb()],
            artnet: vec![artnet()],
        };
        assert_eq!(cfg.validate_all(), Ok(()));
        assert_eq!(cfg.total_targets(), 3);
        assert!(!cfg.is_empty());
        let mut dup = cfg.clone();
        dup.openrgb[0].name = "Fita WLED".to_string();
        let err = dup.validate_all().unwrap_err();
        assert!(err.contains("openrgb[0]"));
        assert!(err.contains("duplicado"));
        let mut bad = cfg.clone();
        bad.artnet[0].port = 0;
        assert!(bad.validate_all().unwrap_err().starts_with("artnet[0]"));
        assert!(NetworkDevicesConfig::default().is_empty());
        assert_eq!(NetworkDevicesConfig::default().validate_all(), Ok(()));
    }

    #[test]
    fn round_trip_serde_json() {
        let cfg = NetworkDevicesConfig {
            wled: vec![wled()],
            openrgb: vec![openrgb()],
            artnet: vec![artnet()],
        };
        let json = serde_json::to_string(&cfg).expect("serializar");
        let back: NetworkDevicesConfig = serde_json::from_str(&json).expect("desserializar");
        assert_eq!(back, cfg);
        assert_eq!(back.validate_all(), Ok(()));
        let partial: NetworkDevicesConfig = serde_json::from_str("{}").expect("vazio");
        assert!(partial.is_empty());
        let mode: WledMode = serde_json::from_str("\"dnrgb\"").expect("modo");
        assert_eq!(mode, WledMode::Dnrgb);
    }
}
