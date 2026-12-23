//! Portable half of the existing Orbit Glass message bridge.
//! The Windows host will authorize the packaged page before forwarding JSON here.
use crate::{
    audio::{Preview, ToneSource},
    engine::{Settings, Terrain, Tone},
    telemetry::{Annunciator, Frame},
};
use serde_json::{json, Value};

fn tone(index: u64) -> Option<Tone> {
    Some(match index {
        0 => Tone::Lock,
        1 => Tone::Inbound,
        2 => Tone::Fast,
        3 => Tone::Silent,
        _ => return None,
    })
}
fn index(t: Tone) -> u8 {
    match t {
        Tone::Lock => 0,
        Tone::Inbound => 1,
        Tone::Fast => 2,
        Tone::Silent => 3,
    }
}

/// Deliberately limited commands. Connection credentials, filesystem dialogs,
/// updater, OCR and HUD placement belong to the Windows host, not this core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SettingsChanged,
    Preview(Preview),
    StopPreview,
    HudPreview(u8),
    Ready,
}
pub fn dispatch(settings: &mut Settings, message: &Value) -> Option<Action> {
    let action = message.get("action")?.as_str()?;
    let value = message.get("value").unwrap_or(&Value::Null);
    match action {
        "tone" | "limit" => {
            let pair = value.as_array()?;
            if pair.len() != 2 {
                return None;
            }
            let (i, n) = (pair[0].as_u64()?, pair[1].as_u64()?);
            if action == "tone" {
                let t = tone(n)?;
                match i {
                    0 => settings.lock = t,
                    1 => settings.inbound = t,
                    _ => return None,
                }
            } else {
                match i {
                    0 | 1 if n <= 100 => settings.ammo_low[i as usize] = n,
                    2 if n <= 99 => settings.shield_critical_pct = n as u8,
                    3 if n <= 5000 && n % 25 == 0 => settings.altitude_m = n as u32,
                    4 if n <= 10 => settings.impact_seconds = n as u8,
                    5 if (25..=50).contains(&n) => settings.boost_low_pct = n as u8,
                    _ => return None,
                }
            }
            Some(Action::SettingsChanged)
        }
        "volume" => {
            let n = value.as_u64()?;
            if n > 100 {
                return None;
            }
            settings.volume = n as u8;
            Some(Action::SettingsChanged)
        }
        "shieldHud" => { settings.shield_hud = value.as_bool()?; Some(Action::SettingsChanged) }
        "hud" => {
            settings.hud = value.as_bool()?;
            Some(Action::SettingsChanged)
        }
        "radar" => {
            settings.radar_chirp = value.as_bool()?;
            Some(Action::SettingsChanged)
        }
        "play" => Some(Action::Preview(Preview::Missile(tone(value.as_u64()?)?))),
        "stop" => Some(Action::StopPreview),
        "chirp" => Some(Action::Preview(Preview::Radar)),
        "altitudePreview" => Some(Action::Preview(Preview::Terrain(Terrain::Altitude))),
        "pullUpPreview" => Some(Action::Preview(Preview::Terrain(Terrain::PullUp))),
        "preview" => {
            let n = value.as_u64()?;
            (n <= 6).then_some(Action::HudPreview(n as u8))
        }
        "ready" => Some(Action::Ready),
        _ => None,
    }
}
fn annunciator(v: Annunciator) -> &'static str {
    match v {
        Annunciator::Unspecified => "UNSPECIFIED",
        Annunciator::Nominal => "NOMINAL",
        Annunciator::Off => "OFF",
        Annunciator::MinorFlashing => "MINOR FLASHING",
        Annunciator::MinorOn => "MINOR ON",
        Annunciator::MajorFlashing => "MAJOR FLASHING",
        Annunciator::MajorOn => "MAJOR ON",
        Annunciator::Unknown(_) => "UNKNOWN",
    }
}
/// The same keys the existing Orbit HTML reads. Host-specific fields are explicit
/// placeholders until the Windows adapters supply them. Art is a local cached URL.
pub fn snapshot(
    frame: Option<&Frame>,
    settings: Settings,
    running: bool,
    source: ToneSource,
    ship_art: &str,
    ship_label: &str,
) -> Value {
    let s = settings.normalized();
    let empty = Frame::default();
    let f = frame.unwrap_or(&empty);
    let ship = if f.ship.is_empty() {
        "No ship".into()
    } else {
        f.ship
            .split_once('_')
            .map(|(_, v)| v)
            .unwrap_or(&f.ship)
            .replace('_', " ")
    };
    let power = if f.ship.is_empty() {
        "Power unknown"
    } else if f.powered {
        "Power on"
    } else {
        "Power off"
    };
    let counts = f.ammo.map(|n| {
        if f.ship.is_empty() {
            json!("—")
        } else {
            n.map_or(json!("—"), |v| json!(v))
        }
    });
    json!({
        "ship":ship,"maker":format!("{}   /   {power}",if f.maker.is_empty(){"Vehicle"}else{&f.maker}),
        "radar":if frame.is_some(){annunciator(f.radar)}else{"—"},"radarEnabled":s.radar_chirp,
        "misl":if frame.is_some(){annunciator(f.missile)}else{"OFFLINE"},
        "connected":running&&frame.is_some()&&!matches!(f.missile,Annunciator::Unknown(_)),
        "running":running,"counts":counts,"tones":[index(s.lock),index(s.inbound)],
        "low":[s.ammo_low[0],s.ammo_low[1],u64::from(s.shield_critical_pct),u64::from(s.altitude_m),u64::from(s.impact_seconds),u64::from(s.boost_low_pct)],
        "volume":s.volume,"enabled":s.hud,"shieldHud":s.shield_hud,"source":match source{ToneSource::Recorded=>"Recorded",ToneSource::BuiltIn=>"Built-in RWR"},
        "shipArt":if f.ship.is_empty(){""}else{ship_art},"shipLabel":if f.ship.is_empty(){""}else{ship_label},
        "note":"","keyStatus":"Not connected to Windows credential storage","feed":"","log":"",
        "status":"UNAVAILABLE","monitoring":false,"calibrated":false,"reading":"—","threshold":"—",
        "position":"Center","updates":"","version":format!("RWR-X · Advanced Combat Warning System   /   v{}",crate::update::VERSION)
    })
}

/// Only the fields displayed on Orbit Glass (not high-frequency flight physics).
fn same_dashboard_frame(a: Option<&Frame>, b: Option<&Frame>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.ship == b.ship
                && a.maker == b.maker
                && a.missile == b.missile
                && a.radar == b.radar
                && a.ammo == b.ammo
                && a.powered == b.powered
        }
        _ => false,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DashboardMeta<'a> {
    pub settings: Settings,
    pub running: bool,
    pub source: ToneSource,
    pub note: &'a str,
    pub feed: &'a str,
    pub key_status: &'a str,
    pub position: &'a str,
    pub hud_available: bool,
}
#[derive(Default)]
pub struct DashboardCache {
    saved: Option<(
        Option<Frame>,
        Settings,
        bool,
        ToneSource,
        String,
        String,
        String,
        String,
        bool,
    )>,
}
impl DashboardCache {
    /// No allocation or JSON building if every visible input is unchanged.
    pub fn changed(&mut self, frame: Option<&Frame>, meta: DashboardMeta<'_>) -> bool {
        if self
            .saved
            .as_ref()
            .is_some_and(|(f, s, r, source, n, feed, key, pos, hud)| {
                same_dashboard_frame(f.as_ref(), frame)
                    && *s == meta.settings
                    && *r == meta.running
                    && *source == meta.source
                    && n == meta.note
                    && feed == meta.feed
                    && key == meta.key_status
                    && pos == meta.position
                    && *hud == meta.hud_available
            })
        {
            return false;
        }
        self.saved = Some((
            frame.cloned(),
            meta.settings,
            meta.running,
            meta.source,
            meta.note.to_owned(),
            meta.feed.to_owned(),
            meta.key_status.to_owned(),
            meta.position.to_owned(),
            meta.hud_available,
        ));
        true
    }
}
