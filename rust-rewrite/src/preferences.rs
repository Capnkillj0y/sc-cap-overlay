//! Read and write legacy rwr.json values without discarding unknown keys.
//! Callers choose a data folder. Development tests use temporary folders only.
use crate::engine::{Settings, Tone};
use serde_json::{Map, Value};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
pub type PrefResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
const MAX_BYTES: u64 = 128 * 1024;

pub fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Silent => "Silent",
        Tone::Lock => "Lock",
        Tone::Fast => "Advisory",
        Tone::Inbound => "Inbound",
    }
}
fn parse_tone(value: Option<&Value>) -> Option<Tone> {
    Some(match value?.as_str()? {
        "Silent" => Tone::Silent,
        "Lock" => Tone::Lock,
        "Advisory" => Tone::Fast,
        "Inbound" => Tone::Inbound,
        _ => return None,
    })
}
#[derive(Default)]
pub struct Preferences {
    original: Map<String, Value>,
    pub settings: Settings,
}
impl Preferences {
    pub fn load(path: &Path) -> PrefResult<Self> {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut raw = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut raw)?;
        if raw.len() as u64 > MAX_BYTES {
            return Err("Preferences exceed size limit".into());
        }
        let original: Map<String, Value> = serde_json::from_slice(&raw)?;
        Ok(Self::from_map(original))
    }
    pub fn from_map(original: Map<String, Value>) -> Self {
        let mut s = Settings::default();
        let old_silent = original.get("Major").and_then(Value::as_str) == Some("Silent");
        s.lock = parse_tone(original.get("Major steady")).unwrap_or(
            if old_silent && !original.contains_key("Major steady") {
                Tone::Silent
            } else {
                s.lock
            },
        );
        s.inbound = parse_tone(original.get("Major flashing")).unwrap_or(
            if old_silent && !original.contains_key("Major flashing") {
                Tone::Silent
            } else {
                s.inbound
            },
        );
        s.radar_chirp = original.get("Radar chirp").and_then(Value::as_bool) != Some(false);
        s.shield_hud = original.get("Shield HUD").and_then(Value::as_bool) != Some(false);
        s.hud = original.get("HUD").and_then(Value::as_bool) != Some(false);
        // Legacy threshold values are strings; an invalid value uses its field default.
        let n = |key: &str, min: u64, max: u64, step: u64, default: u64| {
            original
                .get(key)
                .and_then(Value::as_str)
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|n| *n >= min && *n <= max && *n % step == 0)
                .filter(|n| original.get(key).and_then(Value::as_str) == Some(&n.to_string()))
                .unwrap_or(default)
        };
        s.ammo_low = [n("Flare low", 0, 100, 1, 5), n("Noise low", 0, 100, 1, 1)];
        s.shield_critical_pct = n("Shield critical", 0, 99, 1, 25) as u8;
        s.boost_low_pct = n("Boost low", 25, 50, 1, 25) as u8;
        s.altitude_m = n("Altitude", 0, 5000, 25, 0) as u32;
        s.impact_seconds = n("Pull Up", 0, 10, 1, 0) as u8;
        s.volume = original
            .get("Volume")
            .and_then(Value::as_u64)
            .filter(|v| *v <= 100)
            .unwrap_or(35) as u8;
        Self {
            original,
            settings: s,
        }
    }
    pub fn save(&mut self, path: &Path) -> PrefResult<()> {
        let s = self.settings.normalized();
        let mut next = self.original.clone();
        next.insert("Major steady".into(), tone_name(s.lock).into());
        next.insert("Major flashing".into(), tone_name(s.inbound).into());
        next.insert("Radar chirp".into(), s.radar_chirp.into());
        next.insert("Shield HUD".into(), s.shield_hud.into());
        next.insert("HUD".into(), s.hud.into());
        next.insert("Volume".into(), s.volume.into());
        for (key, value) in [
            ("Flare low", s.ammo_low[0]),
            ("Noise low", s.ammo_low[1]),
            ("Shield critical", s.shield_critical_pct.into()),
            ("Boost low", s.boost_low_pct.into()),
            ("Altitude", s.altitude_m.into()),
            ("Pull Up", s.impact_seconds.into()),
        ] {
            next.insert(key.into(), value.to_string().into());
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut temp, &next)?;
        temp.write_all(b"\n")?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        self.original = next;
        self.settings = s;
        Ok(())
    }
}
