//! Abstracao universal de dispositivos RGB do hub (fase basica).
//!
//! Define os tipos compartilhados de dispositivo (categoria, zonas, capacidades)
//! e a trait `UniversalDevice`, alem de um mock em memoria para testes e modo
//! simulado. Nenhum socket real e aberto aqui.

use serde::{Deserialize, Serialize};

use crate::color::{ColorOrder, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeviceKind {
    ArgbController,
    Motherboard,
    Ram,
    Gpu,
    LcdScreen,
    WledNetwork,
    OpenRgbNetwork,
    ArtNetDmx,
    Peripheral,
    #[default]
    Virtual,
}

impl DeviceKind {
    pub fn label(&self) -> &'static str {
        match self {
            DeviceKind::ArgbController => "controlador ARGB",
            DeviceKind::Motherboard => "placa-mae",
            DeviceKind::Ram => "memoria RAM",
            DeviceKind::Gpu => "placa de video",
            DeviceKind::LcdScreen => "tela LCD",
            DeviceKind::WledNetwork => "rede WLED",
            DeviceKind::OpenRgbNetwork => "rede OpenRGB",
            DeviceKind::ArtNetDmx => "rede Art-Net",
            DeviceKind::Peripheral => "periferico",
            DeviceKind::Virtual => "virtual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceZone {
    pub name: String,
    pub led_count: usize,
    pub matrix_width: Option<u16>,
    pub matrix_height: Option<u16>,
}

impl DeviceZone {
    pub fn new(name: impl Into<String>, led_count: usize) -> Self {
        Self {
            name: name.into(),
            led_count,
            matrix_width: None,
            matrix_height: None,
        }
    }

    /// Define a geometria de matriz da zona.
    ///
    /// Dimensoes nulas nao formam uma matriz valida: se `width` ou `height` for
    /// `0`, a geometria e normalizada para `None` (zona linear), evitando divisao
    /// por zero no mapeamento de posicao.
    pub fn with_matrix(mut self, width: u16, height: u16) -> Self {
        if width == 0 || height == 0 {
            self.matrix_width = None;
            self.matrix_height = None;
        } else {
            self.matrix_width = Some(width);
            self.matrix_height = Some(height);
        }
        self
    }

    /// Retorna `true` apenas quando existe geometria de matriz com area nao nula
    /// (largura e altura ambas maiores que zero).
    pub fn is_matrix(&self) -> bool {
        match (self.matrix_width, self.matrix_height) {
            (Some(w), Some(h)) => w > 0 && h > 0,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub supports_brightness: bool,
    pub supports_per_led: bool,
    pub supports_gamma: bool,
    pub max_leds: usize,
    pub color_order: ColorOrder,
}

impl Default for DeviceCapabilities {
    fn default() -> Self {
        Self {
            supports_brightness: true,
            supports_per_led: true,
            supports_gamma: false,
            max_leds: 1024,
            color_order: ColorOrder::Rgb,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceDescriptor {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub zones: Vec<DeviceZone>,
    pub capabilities: DeviceCapabilities,
}

impl DeviceDescriptor {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: DeviceKind,
        zones: Vec<DeviceZone>,
        capabilities: DeviceCapabilities,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            zones,
            capabilities,
        }
    }

    pub fn total_leds(&self) -> usize {
        self.zones.iter().map(|z| z.led_count).sum()
    }

    pub fn zone(&self, idx: usize) -> Option<&DeviceZone> {
        self.zones.get(idx)
    }
}

pub trait UniversalDevice {
    fn descriptor(&self) -> &DeviceDescriptor;

    fn apply_frame(&mut self, zone_idx: usize, leds: &[Rgb]) -> Result<(), String>;

    fn set_brightness(&mut self, pct: u8) -> Result<(), String>;

    fn shutdown(&mut self) -> Result<(), String>;
}

#[derive(Debug, Clone)]
pub struct MockUniversalDevice {
    descriptor: DeviceDescriptor,
    frames: Vec<Vec<Rgb>>,
    brightness: u8,
    applied_frames: usize,
    shutdown: bool,
}

impl MockUniversalDevice {
    pub fn new(descriptor: DeviceDescriptor) -> Self {
        let frames = descriptor
            .zones
            .iter()
            .map(|z| vec![Rgb { r: 0, g: 0, b: 0 }; z.led_count])
            .collect();
        Self {
            descriptor,
            frames,
            brightness: 100,
            applied_frames: 0,
            shutdown: false,
        }
    }

    pub fn brightness(&self) -> u8 {
        self.brightness
    }

    pub fn applied_frames(&self) -> usize {
        self.applied_frames
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown
    }

    pub fn last_frame(&self, zone_idx: usize) -> Option<&[Rgb]> {
        self.frames.get(zone_idx).map(|f| f.as_slice())
    }
}

impl UniversalDevice for MockUniversalDevice {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn apply_frame(&mut self, zone_idx: usize, leds: &[Rgb]) -> Result<(), String> {
        if self.shutdown {
            return Err("dispositivo desligado: nenhum quadro pode ser aplicado".to_string());
        }
        let zone = self.descriptor.zones.get(zone_idx).ok_or_else(|| {
            format!(
                "indice de zona invalido: {} (dispositivo possui {} zonas)",
                zone_idx,
                self.descriptor.zones.len()
            )
        })?;
        let max_leds = self.descriptor.capabilities.max_leds;
        if leds.len() > max_leds {
            return Err(format!(
                "quadro com {} LEDs excede o limite do dispositivo ({} LEDs) na zona '{}'",
                leds.len(),
                max_leds,
                zone.name
            ));
        }
        if leds.len() != zone.led_count {
            let relacao = if leds.len() > zone.led_count {
                "excede a zona"
            } else {
                "nao corresponde a zona"
            };
            return Err(format!(
                "quadro com {} LEDs {} '{}' ({} LEDs esperados)",
                leds.len(),
                relacao,
                zone.name,
                zone.led_count
            ));
        }
        match self.frames.get_mut(zone_idx) {
            Some(frame) => {
                frame.clear();
                frame.extend_from_slice(leds);
            }
            None => return Err("zona sem buffer de quadro alocado".to_string()),
        }
        self.applied_frames += 1;
        Ok(())
    }

    fn set_brightness(&mut self, pct: u8) -> Result<(), String> {
        if !self.descriptor.capabilities.supports_brightness {
            return Err(format!(
                "dispositivo '{}' nao suporta controle de brilho",
                self.descriptor.name
            ));
        }
        self.brightness = pct.min(100);
        Ok(())
    }

    fn shutdown(&mut self) -> Result<(), String> {
        self.shutdown = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    fn mock() -> MockUniversalDevice {
        let zones = vec![
            DeviceZone::new("ventoinha", 12),
            DeviceZone::new("fita", 30).with_matrix(8, 4),
        ];
        let caps = DeviceCapabilities {
            supports_brightness: true,
            supports_per_led: true,
            supports_gamma: true,
            max_leds: 16,
            color_order: ColorOrder::Grb,
        };
        MockUniversalDevice::new(DeviceDescriptor::new(
            "mock-0",
            "Deck Simulado",
            DeviceKind::ArgbController,
            zones,
            caps,
        ))
    }

    #[test]
    fn kind_padrao_e_virtual() {
        assert_eq!(DeviceKind::default(), DeviceKind::Virtual);
        assert_eq!(DeviceKind::default().label(), "virtual");
    }

    #[test]
    fn descritor_soma_leds_e_localiza_zona() {
        let dev = mock();
        assert_eq!(dev.descriptor().total_leds(), 42);
        assert!(dev.descriptor().zone(1).is_some());
        assert!(dev.descriptor().zone(2).is_none());
        assert!(dev.descriptor().zone(1).expect("zona").is_matrix());
    }

    #[test]
    fn matriz_rejeita_dimensao_nula() {
        let zero_width = DeviceZone::new("a", 32).with_matrix(0, 4);
        assert!(!zero_width.is_matrix());
        assert_eq!(zero_width.matrix_width, None);
        assert_eq!(zero_width.matrix_height, None);

        let zero_height = DeviceZone::new("b", 32).with_matrix(8, 0);
        assert!(!zero_height.is_matrix());
        assert_eq!(zero_height.matrix_width, None);
        assert_eq!(zero_height.matrix_height, None);

        let valida = DeviceZone::new("c", 32).with_matrix(8, 4);
        assert!(valida.is_matrix());
        assert_eq!(valida.matrix_width, Some(8));
        assert_eq!(valida.matrix_height, Some(4));

        let linear = DeviceZone::new("d", 12);
        assert!(!linear.is_matrix());
    }

    #[test]
    fn quadro_valido_e_registrado() {
        let mut dev = mock();
        let leds = vec![px(255, 0, 0); 12];
        assert!(dev.apply_frame(0, &leds).is_ok());
        let frame = dev.last_frame(0).expect("quadro");
        assert_eq!(frame.len(), 12);
        assert_eq!(frame[0], px(255, 0, 0));
        assert_eq!(dev.applied_frames(), 1);
    }

    #[test]
    fn quadro_curto_e_rejeitado_sem_alterar_ultimo_quadro() {
        let mut dev = mock();
        let cheio = vec![px(10, 20, 30); 12];
        assert!(dev.apply_frame(0, &cheio).is_ok());
        let antes = dev.last_frame(0).expect("quadro").to_vec();
        let curto = vec![px(200, 0, 0); 5];
        let err = dev
            .apply_frame(0, &curto)
            .expect_err("quadro curto deve ser rejeitado");
        assert!(err.contains("ventoinha"), "mensagem cita a zona: {}", err);
        assert!(
            err.contains("5"),
            "mensagem cita a contagem recebida: {}",
            err
        );
        assert!(
            err.contains("12"),
            "mensagem cita a contagem esperada: {}",
            err
        );
        assert_eq!(dev.last_frame(0).expect("quadro"), antes.as_slice());
        assert_eq!(dev.applied_frames(), 1);
    }

    #[test]
    fn quadro_de_comprimento_exato_continua_ok() {
        let mut dev = mock();
        let cheio = vec![px(1, 2, 3); 12];
        assert!(dev.apply_frame(0, &cheio).is_ok());
        assert_eq!(dev.last_frame(0).expect("quadro"), cheio.as_slice());
        assert_eq!(dev.applied_frames(), 1);
    }

    #[test]
    fn quadro_curto_falha_sem_alterar_ultimo_quadro() {
        let mut dev = mock();
        let cheio = vec![px(9, 9, 9); 12];
        assert!(dev.apply_frame(0, &cheio).is_ok());
        let antes = dev.applied_frames();
        let curto = vec![px(0, 255, 0); 5];
        let err = match dev.apply_frame(0, &curto) {
            Ok(()) => panic!("quadro curto deveria ser rejeitado"),
            Err(msg) => msg,
        };
        assert!(err.contains("ventoinha"), "mensagem cita a zona: {}", err);
        assert!(
            err.contains("5 LEDs"),
            "mensagem cita a contagem recebida: {}",
            err
        );
        assert!(
            err.contains("12 LEDs"),
            "mensagem cita a contagem esperada: {}",
            err
        );
        assert_eq!(dev.applied_frames(), antes);
        let frame = dev.last_frame(0).expect("quadro");
        assert_eq!(frame.len(), 12);
        assert!(frame.iter().all(|p| *p == px(9, 9, 9)));
    }

    #[test]
    fn quadro_curto_em_zona_valida_e_rejeitado() {
        let mut dev = mock();
        let curto = vec![px(0, 255, 0); 5];
        let err = dev
            .apply_frame(0, &curto)
            .expect_err("quadro curto deve ser rejeitado");
        assert!(
            err.contains("ventoinha"),
            "mensagem deve citar a zona: {}",
            err
        );
        assert!(
            err.contains("5"),
            "mensagem deve citar a contagem recebida: {}",
            err
        );
        assert!(
            err.contains("12"),
            "mensagem deve citar a contagem esperada: {}",
            err
        );
        let frame = dev.last_frame(0).expect("quadro");
        assert_eq!(frame.len(), 12);
        assert!(
            frame.iter().all(|p| *p == px(0, 0, 0)),
            "last_frame nao deve ser alterado pela rejeicao"
        );
        assert_eq!(dev.applied_frames(), 0);
    }

    #[test]
    fn quadro_longo_em_zona_valida_e_rejeitado() {
        let mut dev = mock();
        let longo = vec![px(0, 0, 255); 13];
        assert!(dev.apply_frame(0, &longo).is_err());
        assert_eq!(dev.applied_frames(), 0);
        assert_eq!(dev.last_frame(0).expect("quadro").len(), 12);
    }

    #[test]
    fn quadro_vazio_e_rejeitado_sem_alterar_estado() {
        let mut dev = mock();
        let cheio = vec![px(7, 8, 9); 12];
        assert!(dev.apply_frame(0, &cheio).is_ok());
        let antes = dev.last_frame(0).expect("quadro").to_vec();
        let aplicados = dev.applied_frames();
        let err = dev
            .apply_frame(0, &[])
            .expect_err("quadro vazio deve ser rejeitado");
        assert!(err.contains("ventoinha"), "mensagem cita a zona: {}", err);
        assert!(
            err.contains("0 LEDs"),
            "mensagem cita a contagem recebida: {}",
            err
        );
        assert!(
            err.contains("12 LEDs"),
            "mensagem cita a contagem esperada: {}",
            err
        );
        assert_eq!(dev.last_frame(0).expect("quadro"), antes.as_slice());
        assert_eq!(dev.applied_frames(), aplicados);
    }

    #[test]
    fn quadro_vazio_em_zona_de_outra_dimensao_e_rejeitado() {
        let mut dev = mock();
        let antes_z1 = dev.last_frame(1).map(|f| f.to_vec());
        let aplicados = dev.applied_frames();
        let err = dev
            .apply_frame(1, &[])
            .expect_err("quadro vazio deve ser rejeitado em qualquer zona");
        assert!(
            err.contains("0 LEDs"),
            "mensagem cita a contagem recebida: {}",
            err
        );
        assert_eq!(dev.applied_frames(), aplicados);
        assert_eq!(dev.last_frame(1).map(|f| f.to_vec()), antes_z1);
    }

    #[test]
    fn zona_invalida_retorna_erro() {
        let mut dev = mock();
        let err = dev.apply_frame(9, &[px(1, 2, 3)]).expect_err("deve falhar");
        assert!(err.contains("indice de zona invalido"));
        assert_eq!(dev.applied_frames(), 0);
    }

    #[test]
    fn excesso_de_leds_retorna_erro() {
        let mut dev = mock();
        let leds = vec![px(9, 9, 9); 17];
        let err = dev.apply_frame(1, &leds).expect_err("deve falhar");
        assert!(err.contains("excede o limite"));
        let leds = vec![px(9, 9, 9); 13];
        let err = dev.apply_frame(0, &leds).expect_err("deve falhar");
        assert!(err.contains("excede a zona"));
    }

    #[test]
    fn brilho_e_limitado_a_cem() {
        let mut dev = mock();
        assert!(dev.set_brightness(255).is_ok());
        assert_eq!(dev.brightness(), 100);
        assert!(dev.set_brightness(40).is_ok());
        assert_eq!(dev.brightness(), 40);
    }

    #[test]
    fn brilho_sem_suporte_retorna_erro() {
        let caps = DeviceCapabilities {
            supports_brightness: false,
            ..Default::default()
        };
        let mut dev = MockUniversalDevice::new(DeviceDescriptor::new(
            "mock-1",
            "Fita Passiva",
            DeviceKind::Peripheral,
            vec![DeviceZone::new("fita", 4)],
            caps,
        ));
        let err = dev.set_brightness(50).expect_err("deve falhar");
        assert!(err.contains("nao suporta controle de brilho"));
        assert_eq!(dev.brightness(), 100);
    }

    #[test]
    fn shutdown_bloca_quadros_posteriores() {
        let mut dev = mock();
        assert!(dev.apply_frame(0, &[px(1, 1, 1); 12]).is_ok());
        assert!(dev.shutdown().is_ok());
        assert!(dev.is_shutdown());
        let err = dev.apply_frame(0, &[px(2, 2, 2)]).expect_err("deve falhar");
        assert!(err.contains("desligado"));
        assert_eq!(dev.applied_frames(), 1);
    }
}
