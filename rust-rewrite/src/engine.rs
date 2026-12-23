//! Deterministic, device-independent warning engine. All times are monotonic milliseconds.
use crate::{
    telemetry::{Annunciator, Frame},
    voice::{Cue, Pack, Voice, VoiceAction},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Silent,
    Lock,
    Fast,
    Inbound,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Altitude,
    PullUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub lock: Tone,
    pub inbound: Tone,
    pub radar_chirp: bool,
    pub hud: bool,
    pub volume: u8,
    pub ammo_low: [u64; 2],
    pub shield_critical_pct: u8,
    pub boost_low_pct: u8,
    pub altitude_m: u32,
    pub impact_seconds: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            lock: Tone::Lock,
            inbound: Tone::Inbound,
            radar_chirp: true,
            hud: true,
            volume: 35,
            ammo_low: [5, 1],
            shield_critical_pct: 25,
            boost_low_pct: 25,
            altitude_m: 0,
            impact_seconds: 0,
        }
    }
}
impl Settings {
    /// Apply UI bounds at the boundary; stored time and altitude values are never trusted blindly.
    pub fn normalized(mut self) -> Self {
        self.volume = self.volume.min(100);
        self.ammo_low = self.ammo_low.map(|v| v.min(100));
        self.shield_critical_pct = self.shield_critical_pct.min(99);
        self.boost_low_pct = self.boost_low_pct.clamp(25, 50);
        self.altitude_m = ((self.altitude_m.min(5000) + 12) / 25) * 25;
        self.impact_seconds = self.impact_seconds.min(10);
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Missile(Tone),
    MissileHud(bool),
    RadarChirp,
    StopRadar,
    ShowAmmo(Cue),
    ShieldFlash(Option<Cue>),
    HideAmmo(usize),
    ClearAmmo,
    Terrain(Terrain),
    StopTerrain,
    Voice(VoiceAction),
    Volume(u8),
}
#[derive(Default)]
struct Inventory {
    ship: String,
    counts: [Option<u64>; 2],
    expires: [Option<u64>; 2],
}

#[derive(Default)]
struct Altitude {
    context: Option<(String, u32)>,
    armed: bool,
    pending: bool,
}
fn terrain_height(f: &Frame) -> Option<f64> {
    if f.ship.is_empty() || !f.powered || !f.airborne {
        return None;
    }
    f.agl
        .filter(|v| v.is_finite() && *v > 0.0 && *v < f32::MAX as f64)
}
impl Altitude {
    fn update(&mut self, f: &Frame, limit: u32) {
        let Some(height) = terrain_height(f).filter(|_| limit > 0) else {
            *self = Self::default();
            return;
        };
        let h = limit as f64;
        if !self
            .context
            .as_ref()
            .is_some_and(|(ship, old)| ship == &f.ship && *old == limit)
        {
            self.context = Some((f.ship.clone(), limit));
            self.armed = height > h;
            self.pending = false;
        } else if height > h {
            self.pending = false;
            if height >= h + (0.1 * h).max(10.0) {
                self.armed = true;
            }
        } else if self.armed {
            self.armed = false;
            self.pending = true;
        }
    }
}
#[derive(Default)]
pub struct Engine {
    current: Option<Frame>,
    last: Option<u64>,
    inventory: Inventory,
    altitude: Altitude,
    terrain_playing: Option<(String, Terrain, u32)>,
    pull_up_next: Option<u64>,
    radar_ship: String,
    radar_locked: bool,
    radar_pending: bool,
    stop_radar: bool,
    radar_suppressed: bool,
    tone: Tone,
    tone_ship: String,
    missile_hud: bool,
    shield_ship: String,
    volume: Option<u8>,
    voice: Voice,
}
impl Engine {
    pub fn current(&self) -> Option<&Frame> {
        self.current.as_ref()
    }
    /// Feed every fresh telemetry sample, even if several arrive between UI updates.
    pub fn ingest(&mut self, frame: Frame, settings: Settings, ms: u64) {
        let s = settings.normalized();
        if self.last.is_some_and(|last| ms.saturating_sub(last) > 1000) {
            self.voice.interrupt_recovery();
        }
        self.altitude.update(&frame, s.altitude_m);
        let ship = if frame.powered {
            frame.ship.as_str()
        } else {
            ""
        };
        if ship != self.radar_ship {
            self.stop_radar = true;
            self.radar_ship = ship.to_owned();
            self.radar_locked = false;
            self.radar_pending = false;
        }
        if !ship.is_empty() {
            match frame.radar {
                Annunciator::Nominal | Annunciator::Off => {
                    self.stop_radar |= frame.radar == Annunciator::Off && self.radar_locked;
                    self.radar_locked = false;
                    self.radar_pending = false;
                }
                Annunciator::MinorOn | Annunciator::MajorOn if !self.radar_locked => {
                    self.radar_locked = true;
                    self.radar_pending = s.radar_chirp && !frame.missile.missile_threat();
                }
                _ => {}
            }
        }
        if frame.missile.missile_threat() || !self.radar_locked {
            self.radar_pending = false;
        }
        self.voice.update(
            &frame,
            s.ammo_low,
            s.shield_critical_pct as f64 / 100.0,
            s.boost_low_pct as f64 / 100.0,
            ms,
        );
        self.current = Some(frame);
        self.last = Some(ms);
    }

    pub fn disconnect(&mut self) {
        self.inventory.counts = [None; 2];
        self.last = None;
        self.current = None;
        self.voice = Voice::default();
        self.altitude = Altitude::default();
        self.stop_radar = true;
        self.radar_ship.clear();
        self.radar_locked = false;
        self.radar_pending = false;
    }

    /// Use a monotonic clock and call even when frames stop arriving.
    /// The host implements audio, HUD and UI effects; no device is needed for tests.
    pub fn tick(
        &mut self,
        settings: Settings,
        ms: u64,
        voice_busy: bool,
        has_clip: impl FnMut(Pack, Cue) -> bool,
    ) -> Vec<Event> {
        if self.last.is_some_and(|last| ms.saturating_sub(last) > 1000) {
            self.disconnect();
        }
        let s = settings.normalized();
        let empty = Frame::default();
        let f = self.current.as_ref().unwrap_or(&empty);
        let mut out = Vec::new();
        let ship = if f.powered && s.hud {
            f.ship.as_str()
        } else {
            ""
        };
        if ship != self.inventory.ship {
            if !self.inventory.ship.is_empty() {
                out.push(Event::ClearAmmo);
            }
            self.inventory = Inventory {
                ship: ship.to_owned(),
                ..Default::default()
            };
        }
        let mut calls = [None; 2];
        if !ship.is_empty() {
            for i in 0..2 {
                if self.inventory.expires[i].is_some_and(|end| ms >= end) {
                    self.inventory.expires[i] = None;
                    out.push(Event::HideAmmo(i));
                }
                // A newly seated pilot can receive zero before the loaded count.
                // Only a decrease across known readings represents ammunition use.
                let previous = self.inventory.counts[i];
                self.inventory.counts[i] = f.ammo[i];
                let (Some(old), Some(n)) = (previous, f.ammo[i]) else {
                    if self.inventory.expires[i].take().is_some() {
                        out.push(Event::HideAmmo(i));
                    }
                    continue;
                };
                if n > old && self.inventory.expires[i].take().is_some() {
                    out.push(Event::HideAmmo(i));
                }
                if n < old && (n == 0 || (old > s.ammo_low[i] && n <= s.ammo_low[i])) {
                    let cue = if n == 0 {
                        [Cue::FlareOut, Cue::NoiseOut][i]
                    } else {
                        [Cue::FlareLow, Cue::NoiseLow][i]
                    };
                    calls[i] = Some(cue);
                    self.inventory.expires[i] = Some(ms.saturating_add(2200));
                }
            }
        }
        // At most two countermeasure cues; stable OUT-before-LOW order, no sort or heap.
        if let [Some(a), Some(b)] = calls {
            if matches!(a, Cue::FlareLow | Cue::NoiseLow)
                && matches!(b, Cue::FlareOut | Cue::NoiseOut)
            {
                calls.swap(0, 1);
            }
        }
        for cue in calls.into_iter().flatten() {
            out.push(Event::ShowAmmo(cue));
        }

        let tone = if f.ship.is_empty() {
            Tone::Silent
        } else {
            match f.missile {
                Annunciator::MajorOn => s.lock,
                Annunciator::MajorFlashing => s.inbound,
                _ => Tone::Silent,
            }
        };
        if tone != self.tone || f.ship != self.tone_ship {
            self.tone = tone;
            self.tone_ship.clone_from(&f.ship);
            out.push(Event::Missile(tone));
        }
        let hud = s.hud && f.powered && tone == Tone::Inbound;
        if self.missile_hud != hud {
            self.missile_hud = hud;
            out.push(Event::MissileHud(hud));
        }
        self.altitude.update(f, s.altitude_m);
        let urgent = s.impact_seconds > 0
            && terrain_height(f).zip(f.vsi).is_some_and(|(h, v)| {
                v.is_finite() && v <= -20.0 && h / -v <= s.impact_seconds as f64
            });
        let context = if urgent {
            Some((f.ship.as_str(), Terrain::PullUp, 0))
        } else {
            self.altitude
                .context
                .as_ref()
                .map(|(ship, limit)| (ship.as_str(), Terrain::Altitude, *limit))
        };
        if self.terrain_playing.is_some()
            && self
                .terrain_playing
                .as_ref()
                .map(|(ship, terrain, limit)| (ship.as_str(), *terrain, *limit))
                != context
        {
            out.push(Event::StopTerrain);
            self.terrain_playing = None;
            self.pull_up_next = None;
        }
        if urgent {
            self.altitude.pending = false;
            if self.pull_up_next.is_none_or(|next| ms >= next) {
                if s.volume > 0 {
                    out.push(Event::Terrain(Terrain::PullUp));
                    self.terrain_playing =
                        context.map(|(ship, terrain, limit)| (ship.to_owned(), terrain, limit));
                }
                self.pull_up_next = Some(ms.saturating_add(2000));
            }
        } else {
            self.pull_up_next = None;
            if self.altitude.pending {
                self.altitude.pending = false;
                if s.volume > 0 {
                    out.push(Event::Terrain(Terrain::Altitude));
                    self.terrain_playing =
                        context.map(|(ship, terrain, limit)| (ship.to_owned(), terrain, limit));
                }
            }
        }
        let suppressed = tone != Tone::Silent || f.missile.missile_threat() || !s.radar_chirp;
        if self.stop_radar || (suppressed && !self.radar_suppressed) {
            out.push(Event::StopRadar);
            self.stop_radar = false;
        }
        self.radar_suppressed = suppressed;
        if self.radar_pending
            && s.radar_chirp
            && s.volume > 0
            && tone == Tone::Silent
            && !f.missile.missile_threat()
        {
            out.push(Event::RadarChirp);
        }
        self.radar_pending = false;
        if self.volume != Some(s.volume) {
            self.volume = Some(s.volume);
            out.push(Event::Volume(s.volume));
        }
        self.voice.update(
            f,
            s.ammo_low,
            s.shield_critical_pct as f64 / 100.0,
            s.boost_low_pct as f64 / 100.0,
            self.last.unwrap_or(ms),
        );
        let flash = self.voice.shield_flash.take();
        let allowed = s.hud && f.powered && !f.ship.is_empty() && f.shield.is_some();
        if !self.shield_ship.is_empty() && (!allowed || self.shield_ship != f.ship) {
            self.shield_ship.clear();
            out.push(Event::ShieldFlash(None));
        }
        if allowed && flash.is_some() {
            self.shield_ship.clone_from(&f.ship);
            out.push(Event::ShieldFlash(flash));
        }
        out.extend(
            self.voice
                .pump(voice_busy, s.volume, ms, has_clip)
                .into_iter()
                .map(Event::Voice),
        );
        out
    }
}
