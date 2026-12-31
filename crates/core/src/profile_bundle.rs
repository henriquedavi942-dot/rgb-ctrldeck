use serde::{Deserialize, Serialize};

use crate::config::Profile;
use crate::layout::CanvasLayout;
use crate::lcd_scene::LcdSceneConfig;

pub const BUNDLE_SCHEMA_VERSION: u32 = 1;
pub const MAX_BUNDLE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_NAME_LEN: usize = 120;
pub const MAX_DESCRIPTION_LEN: usize = 500;
pub const MAX_AUTHOR_LEN: usize = 80;
pub const MAX_BRIGHTNESS: u8 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileBundleV1 {
    pub schema_version: u32,
    pub name: String,
    pub description: String,
    pub author: String,
    pub profile: Profile,
    #[serde(default)]
    pub layout: Option<CanvasLayout>,
    #[serde(default)]
    pub lcd_scene: Option<LcdSceneConfig>,
}

impl ProfileBundleV1 {
    pub fn new(name: &str, profile: Profile) -> Self {
        let mut bundle = Self {
            schema_version: BUNDLE_SCHEMA_VERSION,
            name: String::new(),
            description: String::new(),
            author: String::new(),
            profile,
            layout: None,
            lcd_scene: None,
        };
        bundle.name = truncate(name, MAX_NAME_LEN);
        bundle.sanitize();
        bundle
    }

    pub fn sanitize(&mut self) {
        self.schema_version = BUNDLE_SCHEMA_VERSION;
        self.name = truncate(&self.name, MAX_NAME_LEN);
        self.description = truncate(&self.description, MAX_DESCRIPTION_LEN);
        self.author = truncate(&self.author, MAX_AUTHOR_LEN);
        self.profile.name = truncate(&self.profile.name, MAX_NAME_LEN);
        self.profile.effect_name = truncate(&self.profile.effect_name, MAX_NAME_LEN);
        if let Some(tag) = self.profile.lcd_mode_tag.take() {
            self.profile.lcd_mode_tag = Some(truncate(&tag, MAX_NAME_LEN));
        }
        if let Some(exe) = self.profile.auto_exe.take() {
            self.profile.auto_exe = Some(truncate(&exe, MAX_NAME_LEN));
        }
        self.profile.brightness = self.profile.brightness.min(MAX_BRIGHTNESS);
        self.profile.lcd_brightness = self.profile.lcd_brightness.min(MAX_BRIGHTNESS);
        if let Some(layout) = &mut self.layout {
            layout.brightness = layout.brightness.min(MAX_BRIGHTNESS);
            for comp in &mut layout.components {
                comp.brightness = comp.brightness.min(MAX_BRIGHTNESS);
            }
        }
        if let Some(scene) = &mut self.lcd_scene {
            scene.sanitize();
            scene.sanitize_layers();
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        let json = serde_json::to_string(self)
            .map_err(|err| format!("Falha ao gerar o pacote .rgbdeck.json: {err}"))?;
        if json.len() > MAX_BUNDLE_BYTES {
            return Err(format!(
                "Pacote excede o limite de {} bytes (gerado: {} bytes).",
                MAX_BUNDLE_BYTES,
                json.len()
            ));
        }
        Ok(json)
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        if raw.trim().is_empty() {
            return Err("Pacote .rgbdeck.json vazio ou apenas espacos.".to_string());
        }
        if raw.len() > MAX_BUNDLE_BYTES {
            return Err(format!(
                "Pacote excede o limite de {} bytes (recebido: {} bytes).",
                MAX_BUNDLE_BYTES,
                raw.len()
            ));
        }
        let mut bundle: Self = serde_json::from_str(raw)
            .map_err(|err| format!("JSON invalido no pacote .rgbdeck.json: {err}"))?;
        if bundle.schema_version != BUNDLE_SCHEMA_VERSION {
            return Err(format!(
                "Versao de schema incompativel: esperado {BUNDLE_SCHEMA_VERSION}, encontrado {}.",
                bundle.schema_version
            ));
        }
        bundle.sanitize();
        if let Some(layout) = &bundle.layout {
            layout.validate()?;
        }
        if bundle.name.trim().is_empty() {
            return Err("Nome do pacote é obrigatório.".to_string());
        }
        if bundle.profile.name.trim().is_empty() {
            return Err("Nome do perfil é obrigatório.".to_string());
        }
        Ok(bundle)
    }
}

fn truncate(value: &str, max: usize) -> String {
    let trimmed = value.trim();
    if trimmed.len() <= max {
        return trimmed.to_string();
    }
    let mut end = max;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile() -> Profile {
        Profile {
            name: String::from("Setup Mesa"),
            brightness: 80,
            lcd_brightness: 65,
            auto_exe: Some(String::from("C:\\apps\\game.exe")),
            effect_name: String::from("rainbow"),
            lcd_mode_tag: Some(String::from("clock")),
        }
    }

    #[test]
    fn round_trip_preserva_dados() {
        let bundle = ProfileBundleV1::new("Pacote Teste", sample_profile());
        let json = bundle.to_json().expect("json valido");
        let parsed = ProfileBundleV1::from_json(&json).expect("pacote valido");
        assert_eq!(parsed, bundle);
        assert_eq!(parsed.schema_version, BUNDLE_SCHEMA_VERSION);
        assert_eq!(parsed.profile.effect_name, "rainbow");
        assert!(parsed.layout.is_none());
        assert!(parsed.lcd_scene.is_none());
    }

    #[test]
    fn rejeita_entrada_vazia() {
        assert!(ProfileBundleV1::from_json("").is_err());
        assert!(ProfileBundleV1::from_json("   \n\t ").is_err());
    }

    #[test]
    fn rejeita_json_invalido() {
        let err = ProfileBundleV1::from_json("{nao é json").unwrap_err();
        assert!(err.contains("JSON invalido"));
    }

    #[test]
    fn rejeita_tamanho_acima_do_limite() {
        let raw = format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_BUNDLE_BYTES + 1));
        let err = ProfileBundleV1::from_json(&raw).unwrap_err();
        assert!(err.contains("excede o limite"));
    }

    #[test]
    fn rejeita_versao_incompativel() {
        let bundle = ProfileBundleV1::new("X", sample_profile());
        let mut value = serde_json::to_value(&bundle).expect("valor");
        value["schema_version"] = serde_json::json!(2);
        let raw = serde_json::to_string(&value).expect("json");
        let err = ProfileBundleV1::from_json(&raw).unwrap_err();
        assert!(err.contains("Versao de schema incompativel"));
    }

    #[test]
    fn sanitize_trunca_strings_e_limita_brilho() {
        let mut bundle = ProfileBundleV1::new("P", sample_profile());
        bundle.name = "n".repeat(MAX_NAME_LEN + 40);
        bundle.description = "d".repeat(MAX_DESCRIPTION_LEN + 40);
        bundle.author = "a".repeat(MAX_AUTHOR_LEN + 40);
        bundle.profile.brightness = 255;
        bundle.profile.lcd_brightness = 200;
        bundle.schema_version = 9;
        bundle.sanitize();
        assert_eq!(bundle.name.len(), MAX_NAME_LEN);
        assert_eq!(bundle.description.len(), MAX_DESCRIPTION_LEN);
        assert_eq!(bundle.author.len(), MAX_AUTHOR_LEN);
        assert_eq!(bundle.profile.brightness, MAX_BRIGHTNESS);
        assert_eq!(bundle.profile.lcd_brightness, MAX_BRIGHTNESS);
        assert_eq!(bundle.schema_version, BUNDLE_SCHEMA_VERSION);
    }

    #[test]
    fn from_json_aplica_sanitizacao() {
        let mut bundle = ProfileBundleV1::new("P", sample_profile());
        bundle.profile.brightness = 255;
        let json = bundle.to_json().expect("json");
        let parsed = ProfileBundleV1::from_json(&json).expect("pacote");
        assert_eq!(parsed.profile.brightness, MAX_BRIGHTNESS);
    }

    #[test]
    fn from_json_rejeita_nome_do_pacote_vazio() {
        let bundle = ProfileBundleV1::new("Pacote", sample_profile());
        for raw_name in ["", "   "] {
            let mut value = serde_json::to_value(&bundle).expect("valor");
            value["name"] = serde_json::json!(raw_name);
            let raw = serde_json::to_string(&value).expect("json");
            let err = ProfileBundleV1::from_json(&raw).unwrap_err();
            assert!(err.contains("Nome do pacote é obrigatório."));
        }
    }

    #[test]
    fn from_json_rejeita_nome_do_perfil_vazio() {
        let bundle = ProfileBundleV1::new("Pacote", sample_profile());
        for raw_name in ["", "   "] {
            let mut value = serde_json::to_value(&bundle).expect("valor");
            value["profile"]["name"] = serde_json::json!(raw_name);
            let raw = serde_json::to_string(&value).expect("json");
            let err = ProfileBundleV1::from_json(&raw).unwrap_err();
            assert!(err.contains("Nome do perfil é obrigatório."));
        }
    }

    #[test]
    fn from_json_aceita_nomes_preenchidos() {
        let bundle = ProfileBundleV1::new("Pacote", sample_profile());
        let mut value = serde_json::to_value(&bundle).expect("valor");
        value["name"] = serde_json::json!("  Pacote Ajustado  ");
        value["profile"]["name"] = serde_json::json!("  Setup Mesa  ");
        let raw = serde_json::to_string(&value).expect("json");
        let parsed = ProfileBundleV1::from_json(&raw).expect("pacote valido");
        assert_eq!(parsed.name, "Pacote Ajustado");
        assert_eq!(parsed.profile.name, "Setup Mesa");
    }

    #[test]
    fn sanitize_respeita_limites_de_char_boundary() {
        let value = truncate(&"çã".repeat(200), 5);
        assert!(value.len() <= 5);
        assert_eq!(truncate("  ok  ", 10), "ok");
    }
}
