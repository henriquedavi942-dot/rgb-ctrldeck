//! Sessão de mídia do Windows (GSMTC) — título, artista e capa em cache por faixa.

use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
use windows::Storage::Streams::{Buffer, InputStreamOptions};

/// Tamanho máximo (em bytes) aceito para uma capa de faixa.
const MAX_COVER_BYTES: usize = 2 * 1024 * 1024;

/// Estado de cache de capa: chave da faixa e capa já baixada para essa chave.
#[derive(Debug, Clone, Default)]
struct CachedCover {
    key: String,
    cover: Option<Vec<u8>>,
}

/// Decide de forma pura qual capa devolver para `key` (sem tocar em APIs do Windows).
///
/// - `fetch_cover == false` → nunca devolve capa.
/// - `cached` ausente ou com chave diferente → `None` (capa da faixa anterior é descartada).
/// - chave igual → reaproveita a capa em cache, se existir.
fn cover_cache(key: &str, fetch_cover: bool, cached: Option<&CachedCover>) -> Option<Vec<u8>> {
    if !fetch_cover {
        return None;
    }
    match cached {
        Some(c) if c.key == key => c.cover.clone(),
        _ => None,
    }
}

/// Chave pura de identificação de faixa no formato `"{artist}::{title}"`.
///
/// Retorna `None` apenas quando título e artista estão ambos vazios (nada identificável).
fn track_key(title: &str, artist: &str) -> Option<String> {
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    Some(format!("{artist}::{title}"))
}

#[derive(Debug, Clone, Default)]
pub struct MediaSnapshot {
    pub title: String,
    pub artist: String,
    pub cover_bytes: Option<Vec<u8>>,
}

pub struct MediaMonitor {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
    last_track_key: String,
    last_cover: Option<Vec<u8>>,
}

impl Default for MediaMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaMonitor {
    pub fn new() -> Self {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()
            .and_then(|op| op.get().ok());
        Self {
            manager,
            last_track_key: String::new(),
            last_cover: None,
        }
    }

    pub fn current_track(&mut self, fetch_cover: bool) -> Option<MediaSnapshot> {
        let manager = self.manager.as_ref()?;
        let session = manager.GetCurrentSession().ok()?;
        let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        // Title é opcional: podcasts/rádio frequentemente não expõem título.
        let title = props
            .Title()
            .ok()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let artist = props
            .Artist()
            .ok()
            .map(|s| s.to_string())
            .unwrap_or_default();

        if title.is_empty() && artist.is_empty() {
            return None;
        }

        let key = track_key(&title, &artist)?;
        if key != self.last_track_key {
            // Troca de faixa: a capa em cache pertence à faixa anterior e é descartada,
            // inclusive quando `fetch_cover` é falso.
            self.last_track_key = key.clone();
            self.last_cover = None;
        }
        if fetch_cover && self.last_cover.is_none() {
            self.last_cover = read_thumbnail(&props).filter(|b| b.len() <= MAX_COVER_BYTES);
        }

        let cached = CachedCover {
            key: self.last_track_key.clone(),
            cover: self.last_cover.clone(),
        };

        Some(MediaSnapshot {
            title,
            artist,
            cover_bytes: cover_cache(&key, fetch_cover, Some(&cached)),
        })
    }
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let thumb = props.Thumbnail().ok()?;
    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 2 * 1024 * 1024 {
        return None;
    }
    let buf = Buffer::Create(size as u32).ok()?;
    let filled = stream
        .ReadAsync(&buf, size as u32, InputStreamOptions::None)
        .ok()?
        .get()
        .ok()?;
    let len = filled.Length().ok()? as usize;
    if len == 0 {
        return None;
    }
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&filled).ok()?;
    let mut out = vec![0u8; len];
    reader.ReadBytes(&mut out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{CachedCover, cover_cache, track_key};

    #[test]
    fn cache_descarta_capa_antiga_na_troca_de_faixa() {
        let a = CachedCover {
            key: "Artista::Faixa A".to_string(),
            cover: Some(vec![1, 2, 3]),
        };

        // A(true): devolve a capa da própria faixa.
        assert_eq!(
            cover_cache("Artista::Faixa A", true, Some(&a)),
            Some(vec![1, 2, 3])
        );

        // B(false): troca de faixa sem fetch — nada é devolvido e o cache é limpo.
        let b = CachedCover {
            key: "Artista::Faixa B".to_string(),
            cover: cover_cache("Artista::Faixa B", false, Some(&a)),
        };
        assert!(b.cover.is_none());
        assert_eq!(cover_cache("Artista::Faixa B", false, Some(&b)), None);

        // C(true): faixa nova ainda sem fetch bem-sucedido — não devolve capa anterior.
        let c = CachedCover {
            key: "Artista::Faixa C".to_string(),
            cover: cover_cache("Artista::Faixa C", true, Some(&b)),
        };
        assert!(c.cover.is_none());
        assert_eq!(cover_cache("Artista::Faixa C", true, Some(&c)), None);

        // Após um fetch bem-sucedido da faixa atual, a capa passa a ser reaproveitada.
        let c_ok = CachedCover {
            key: "Artista::Faixa C".to_string(),
            cover: Some(vec![9]),
        };
        assert_eq!(
            cover_cache("Artista::Faixa C", true, Some(&c_ok)),
            Some(vec![9])
        );
        assert_eq!(cover_cache("Artista::Faixa C", false, Some(&c_ok)), None);
    }

    #[test]
    fn cache_vazio_nao_devolve_capa() {
        assert_eq!(cover_cache("Artista::Faixa A", true, None), None);
        assert_eq!(cover_cache("Artista::Faixa A", false, None), None);
    }

    #[test]
    fn track_key_aceita_apenas_titulo() {
        assert_eq!(track_key("Faixa A", ""), Some("::Faixa A".to_string()));
    }

    #[test]
    fn track_key_aceita_apenas_artista() {
        assert_eq!(track_key("", "Artista"), Some("Artista::".to_string()));
    }

    #[test]
    fn track_key_rejeita_ambos_vazios() {
        assert_eq!(track_key("", ""), None);
    }

    #[test]
    fn track_key_com_ambos_presentes() {
        assert_eq!(
            track_key("Faixa A", "Artista"),
            Some("Artista::Faixa A".to_string())
        );
    }
}
