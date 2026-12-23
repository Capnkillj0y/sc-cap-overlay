//! Manufacturer routing and priority queue for the existing recorded voice packs.
use crate::telemetry::Frame;

const EPS: f64 = 1e-7;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    Aegis,
    Anvil,
    Kruger,
    Origin,
    Drake,
}
impl Pack {
    pub fn folder(self) -> &'static str {
        match self {
            Self::Aegis => "aegis",
            Self::Anvil => "anvil",
            Self::Kruger => "kruger",
            Self::Origin => "origin",
            Self::Drake => "drake",
        }
    }
}
pub fn pack(ship: &str, maker: &str) -> Option<Pack> {
    // The common telemetry codes are ASCII; avoid allocating on every sample.
    if let Some((prefix, _)) = ship.split_once('_') {
        for (code, pack) in [
            ("AEGS", Pack::Aegis),
            ("ANVL", Pack::Anvil),
            ("KRIG", Pack::Kruger),
            ("ORIG", Pack::Origin),
            ("DRAK", Pack::Drake),
            ("GLSN", Pack::Drake),
        ] {
            if prefix.eq_ignore_ascii_case(code) {
                return Some(pack);
            }
        }
    }
    if maker.is_ascii() {
        let letters = || {
            maker
                .bytes()
                .filter(u8::is_ascii_alphabetic)
                .map(|b| b.to_ascii_lowercase())
        };
        if letters().eq(b"greysmarket".iter().copied())
            || letters().eq(b"greymarket".iter().copied())
        {
            return Some(Pack::Drake);
        }
        let first = maker.split_whitespace().next()?;
        return [
            ("aegis", Pack::Aegis),
            ("anvil", Pack::Anvil),
            ("kruger", Pack::Kruger),
            ("origin", Pack::Origin),
            ("drake", Pack::Drake),
        ]
        .into_iter()
        .find_map(|(name, pack)| first.eq_ignore_ascii_case(name).then_some(pack));
    }
    let name = maker.to_lowercase();
    let letters: String = name.chars().filter(|c| c.is_alphabetic()).collect();
    if matches!(letters.as_str(), "greysmarket" | "greymarket") {
        return Some(Pack::Drake);
    }
    match name.split_whitespace().next()? {
        "aegis" => Some(Pack::Aegis),
        "anvil" => Some(Pack::Anvil),
        "kruger" => Some(Pack::Kruger),
        "origin" => Some(Pack::Origin),
        "drake" => Some(Pack::Drake),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    ShieldDown,
    ShieldCritical,
    FlareOut,
    NoiseOut,
    FlareLow,
    NoiseLow,
    BoostLow,
}
impl Cue {
    pub const PRIORITY: [Self; 7] = [
        Self::ShieldDown,
        Self::ShieldCritical,
        Self::FlareOut,
        Self::NoiseOut,
        Self::FlareLow,
        Self::NoiseLow,
        Self::BoostLow,
    ];
    pub fn slot(self) -> usize {
        match self {
            Self::ShieldDown | Self::ShieldCritical => 0,
            Self::FlareOut | Self::FlareLow => 1,
            Self::NoiseOut | Self::NoiseLow => 2,
            Self::BoostLow => 3,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::ShieldDown => "SHIELD DOWN",
            Self::ShieldCritical => "SHIELD CRITICAL",
            Self::FlareOut => "FLARE OUT",
            Self::NoiseOut => "NOISE OUT",
            Self::FlareLow => "FLARE LOW",
            Self::NoiseLow => "NOISE LOW",
            Self::BoostLow => "BOOST LOW",
        }
    }
    pub fn asset(self, pack: Pack) -> String {
        let base = match self {
            Self::ShieldDown => "shield_down",
            Self::ShieldCritical => "shield_critical",
            Self::FlareOut => "flare_out",
            Self::NoiseOut => "noise_out",
            Self::FlareLow => "flare_low",
            Self::NoiseLow => "noise_low",
            Self::BoostLow => "boost_low",
        };
        let ext = if matches!(pack, Pack::Origin | Pack::Drake) || matches!(self.slot(), 1 | 2) {
            "wav"
        } else {
            "mp3"
        };
        format!("assets/{}/{base}.{ext}", pack.folder())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceAction {
    Stop,
    Play(Pack, Cue),
}

#[derive(Default)]
pub struct Voice {
    ship: String,
    pack: Option<Pack>,
    boost_limit: Option<f64>,
    boost_armed: bool,
    threshold: Option<f64>,
    shield: Option<f64>,
    critical: bool,
    down: bool,
    recovery: Option<u64>,
    pub(crate) shield_flash: Option<Cue>,
    ammo: [Option<u64>; 2],
    pending: [Option<(Cue, u64)>; 4],
    playing: Option<Cue>,
}
impl Voice {
    pub(crate) fn interrupt_recovery(&mut self) {
        self.recovery = None;
    }

    pub fn update(
        &mut self,
        frame: &Frame,
        limits: [u64; 2],
        threshold: f64,
        boost_limit: f64,
        ms: u64,
    ) {
        let p = if frame.powered && !frame.ship.is_empty() {
            pack(&frame.ship, &frame.maker)
        } else {
            None
        };
        let ship = if frame.powered { frame.ship.as_str() } else { "" };
        if self.ship != ship || p != self.pack {
            *self = Self::default();
            self.ship = ship.to_owned();
            self.pack = p;
        }
        if ship.is_empty() {
            return;
        }
        match frame.boost {
            None => {
                self.boost_limit = None;
                self.boost_armed = false;
                self.pending[3] = None;
                if self.playing == Some(Cue::BoostLow) {
                    self.playing = None;
                }
            }
            Some(reserves) => {
                let low = reserves <= boost_limit + EPS;
                if self.boost_limit != Some(boost_limit) {
                    self.boost_limit = Some(boost_limit);
                    self.boost_armed = !low;
                    self.pending[3] = None;
                } else if low && self.boost_armed {
                    self.pending[3] = Some((Cue::BoostLow, ms));
                    self.boost_armed = false;
                } else if !low {
                    self.pending[3] = None;
                    if reserves + EPS >= boost_limit + 0.15 {
                        self.boost_armed = true;
                    }
                }
            }
        }
        let changed = self.threshold != Some(threshold);
        self.threshold = Some(threshold);
        if changed || frame.shield.is_none() {
            self.pending[0] = None;
            self.shield_flash = None;
            self.recovery = None;
        }
        match frame.shield {
            None => {
                if self.playing.is_some_and(|c| c.slot() == 0) { self.playing = None; }
            }
            Some(s) => {
                // First readings establish a baseline. Missing data cannot rearm a warning.
                let baseline = changed || self.shield.is_none();
                if baseline {
                    self.critical |= s <= threshold + EPS;
                    self.down |= s == 0.0;
                }
                if s + EPS >= (threshold + 0.15).min(1.0) {
                    let start = *self.recovery.get_or_insert(ms);
                    if ms.saturating_sub(start) >= 3000 {
                        self.critical = false;
                        self.down = false;
                    }
                } else {
                    self.recovery = None;
                }
                if s > threshold + EPS || (s > 0.0 && matches!(self.pending[0], Some((Cue::ShieldDown, _)))) {
                    self.pending[0] = None;
                }
                let cue = if !baseline && s == 0.0 && !self.down {
                    self.down = true;
                    self.critical = true;
                    Some(Cue::ShieldDown)
                } else if !baseline && threshold > 0.0 && s > 0.0 && s <= threshold + EPS && !self.critical {
                    self.critical = true;
                    Some(Cue::ShieldCritical)
                } else { None };
                if let Some(c) = cue {
                    self.shield_flash = Some(c);
                    self.pending[0] = Some((c, ms));
                }
            }
        }
        self.shield = frame.shield;
        if p.is_none() { return; }
        for i in 0..2 {
            let old = self.ammo[i];
            self.ammo[i] = frame.ammo[i];
            match (old, frame.ammo[i]) {
                (Some(old), Some(n)) if n < old => {
                    let cue = if n == 0 {
                        Some([Cue::FlareOut, Cue::NoiseOut][i])
                    } else if n <= limits[i] && old > limits[i] {
                        Some([Cue::FlareLow, Cue::NoiseLow][i])
                    } else {
                        None
                    };
                    if let Some(c) = cue {
                        self.pending[i + 1] = Some((c, ms));
                    }
                }
                (Some(old), Some(n)) if n == old => {}
                _ => self.pending[i + 1] = None,
            }
        }
    }
    /// The playback adapter supplies the actual busy flag and supported clips.
    pub fn pump(
        &mut self,
        mut busy: bool,
        volume: u8,
        ms: u64,
        mut has_clip: impl FnMut(Pack, Cue) -> bool,
    ) -> Vec<VoiceAction> {
        let mut out = Vec::new();
        if self.pack.is_none() || volume == 0 {
            self.pending = [None; 4];
            self.playing = None;
        }
        if busy && self.playing.is_none() {
            out.push(VoiceAction::Stop);
            busy = false;
        }
        if !busy {
            self.playing = None;
        }
        let Some(pack) = self.pack else {
            return out;
        };
        for cue in Cue::PRIORITY {
            let slot = cue.slot();
            let Some((pending, then)) = self.pending[slot] else {
                continue;
            };
            if cue != pending {
                continue;
            }
            if ms.saturating_sub(then) > 5000 {
                self.pending[slot] = None;
                continue;
            }
            let preempts = cue == Cue::ShieldDown
                || matches!(
                    (self.playing, cue),
                    (Some(Cue::FlareLow), Cue::FlareOut) | (Some(Cue::NoiseLow), Cue::NoiseOut)
                );
            if busy && !preempts {
                break;
            }
            self.pending[slot] = None;
            if has_clip(pack, cue) {
                out.push(VoiceAction::Play(pack, cue));
                self.playing = Some(cue);
                break;
            }
        }
        out
    }
}
