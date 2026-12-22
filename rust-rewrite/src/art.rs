//! Read one static ship render at a time from the existing manufacturer ZIPs.
//! No network, no archive extraction and no arbitrary filesystem paths.
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
#[derive(Clone, Debug)]
pub struct ShipArt {
    pub name: String,
    pub label: String,
    pub bytes: Arc<[u8]>,
}
pub fn key(raw: &str) -> Option<String> {
    let (maker, model) = raw.split_once('_')?;
    if !(1..=16).contains(&maker.len())
        || !(1..=100).contains(&model.len())
        || !maker.bytes().all(|b| b.is_ascii_alphanumeric())
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    Some(raw.to_ascii_lowercase())
}
pub struct ArtCache {
    root: PathBuf,
    current: Option<String>,
    art: Option<ShipArt>,
}
impl ArtCache {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.join("assets/ship-art"),
            current: None,
            art: None,
        }
    }
    pub fn select(&mut self, raw: &str) -> Option<ShipArt> {
        let key = key(raw);
        if key != self.current {
            self.current = key;
            self.art = self.current.as_deref().and_then(|key| self.load(key));
        }
        self.art.clone()
    }
    fn load(&self, key: &str) -> Option<ShipArt> {
        let maker = key.split_once('_')?.0;
        let mut zip =
            zip::ZipArchive::new(File::open(self.root.join(format!("{maker}.zip"))).ok()?).ok()?;
        let name = format!("{key}.webp");
        let entry = zip.by_name(&name).ok()?;
        if entry.compression() != zip::CompressionMethod::Stored
            || !(13..=524288).contains(&entry.size())
        {
            return None;
        }
        let label = std::str::from_utf8(entry.comment().as_bytes())
            .ok()
            .filter(|s| {
                !s.is_empty() && s.chars().count() <= 80 && !s.chars().any(char::is_control)
            })
            .unwrap_or("")
            .to_owned();
        let mut bytes = Vec::new();
        entry.take(524289).read_to_end(&mut bytes).ok()?;
        if bytes.len() < 13
            || bytes.len() > 524288
            || &bytes[..4] != b"RIFF"
            || &bytes[8..12] != b"WEBP"
        {
            return None;
        }
        Some(ShipArt {
            name,
            label,
            bytes: bytes.into(),
        })
    }
}
