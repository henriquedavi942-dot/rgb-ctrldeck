//! Sessão de mídia do Windows (GSMTC) — título, artista e capa em cache por faixa.

use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
use windows::Storage::Streams::{Buffer, InputStreamOptions};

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
        let title = props.Title().ok()?.to_string();
        let artist = props
            .Artist()
            .ok()
            .map(|s| s.to_string())
            .unwrap_or_default();

        if title.is_empty() && artist.is_empty() {
            return None;
        }

        let key = format!("{artist}::{title}");
        if key != self.last_track_key {
            self.last_track_key = key;
            self.last_cover = if fetch_cover {
                read_thumbnail(&props).filter(|b| b.len() <= 2 * 1024 * 1024)
            } else {
                None
            };
        }

        Some(MediaSnapshot {
            title,
            artist,
            cover_bytes: if fetch_cover {
                self.last_cover.clone()
            } else {
                None
            },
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
