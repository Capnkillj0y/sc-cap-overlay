//! Four independent mixer channels and a device-independent controller.
//! Decode assets off the playback thread. Switch cached voice bank only when the manufacturer changes.
mod clips;
#[cfg(windows)]
pub mod windows;
pub use clips::{
    fallback_tone, install_tone_pack, load_tone_pack, read_clip, read_tone_pack, AudioResult, Clip,
};

use crate::{
    engine::{Engine, Event, Settings, Terrain, Tone},
    telemetry::Frame,
    voice::{pack, Cue, Pack, VoiceAction},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Missile = 0,
    Voice = 1,
    Radar = 2,
    Terrain = 3,
}
impl Channel {
    pub const ALL: [Self; 4] = [Self::Missile, Self::Voice, Self::Radar, Self::Terrain];
}
pub trait Output {
    fn play(&mut self, channel: Channel, clip: Clip, repeat: bool, volume: f32) -> AudioResult<()>;
    fn stop(&mut self, channel: Channel);
    fn busy(&self, channel: Channel) -> bool;
    fn set_volume(&mut self, channel: Channel, volume: f32);
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneSource {
    Recorded,
    BuiltIn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    Missile(Tone),
    Radar,
    Terrain(Terrain),
}
pub struct Bank {
    root: PathBuf,
    data: PathBuf,
    tones: [Clip; 2],
    source: ToneSource,
    radar: Option<Clip>,
    terrain: [Option<Clip>; 2],
    active: Option<Pack>,
    voices: [Option<Clip>; 7],
}
impl Bank {
    pub fn new(root: &Path, data: &Path) -> Self {
        let (tones, source) = load_tone_pack(&data.join("RWR-Tones.zip"))
            .map(|v| (v, ToneSource::Recorded))
            .unwrap_or_else(|_| {
                (
                    [fallback_tone(false), fallback_tone(true)],
                    ToneSource::BuiltIn,
                )
            });
        Self {
            root: root.to_owned(),
            data: data.to_owned(),
            tones,
            source,
            radar: read_clip(&root.join("assets/Radar-Chirp.wav")).ok(),
            terrain: [
                read_clip(&root.join("assets/Altitude.wav")).ok(),
                read_clip(&root.join("assets/PullUp.wav")).ok(),
            ],
            active: None,
            voices: Default::default(),
        }
    }
    pub fn source(&self) -> ToneSource {
        self.source
    }
    pub fn active_pack(&self) -> Option<Pack> {
        self.active
    }
    pub fn prepare(&mut self, f: Option<&Frame>) {
        let active = f
            .filter(|f| f.powered && !f.ship.is_empty())
            .and_then(|f| pack(&f.ship, &f.maker));
        if self.active == active {
            return;
        }
        self.active = active;
        self.voices = std::array::from_fn(|i| {
            active.and_then(|p| read_clip(&self.root.join(Cue::PRIORITY[i].asset(p))).ok())
        });
    }
    fn voice(&self, p: Pack, cue: Cue) -> Option<Clip> {
        if self.active != Some(p) {
            return None;
        }
        let idx = Cue::PRIORITY.iter().position(|c| *c == cue)?;
        self.voices[idx].clone()
    }
    pub fn has_voice(&self, p: Pack, cue: Cue) -> bool {
        self.active == Some(p)
            && Cue::PRIORITY
                .iter()
                .position(|c| *c == cue)
                .is_some_and(|i| self.voices[i].is_some())
    }
    fn tone(&self, tone: Tone) -> Option<Clip> {
        match tone {
            Tone::Silent => None,
            Tone::Lock => Some(self.tones[0].clone()),
            Tone::Fast | Tone::Inbound => Some(self.tones[1].clone()),
        }
    }
    fn terrain(&self, terrain: Terrain) -> Option<Clip> {
        self.terrain[match terrain {
            Terrain::Altitude => 0,
            Terrain::PullUp => 1,
        }]
        .clone()
    }
    pub fn import(&mut self, path: &Path) -> AudioResult<()> {
        self.tones = install_tone_pack(path, &self.data)?;
        self.source = ToneSource::Recorded;
        Ok(())
    }
}
pub struct Controller<O: Output> {
    pub bank: Bank,
    output: O,
    volume: f32,
    live_tone: Tone,
    live_terrain: bool,
    live_radar: bool,
    missile_preview_until: Option<u64>,
    radar_preview: bool,
    terrain_preview: bool,
}
impl<O: Output> Controller<O> {
    pub fn new(bank: Bank, output: O) -> Self {
        Self {
            bank,
            output,
            volume: 0.35,
            live_tone: Tone::Silent,
            live_terrain: false,
            live_radar: false,
            missile_preview_until: None,
            radar_preview: false,
            terrain_preview: false,
        }
    }
    pub fn output(&self) -> &O {
        &self.output
    }
    pub fn output_mut(&mut self) -> &mut O {
        &mut self.output
    }
    pub fn voice_busy(&self) -> bool {
        self.output.busy(Channel::Voice)
    }
    fn play(&mut self, ch: Channel, clip: Option<Clip>, repeat: bool) -> AudioResult<()> {
        self.output.stop(ch);
        if let Some(clip) = clip {
            self.output.play(ch, clip, repeat, self.volume)
        } else {
            Err("Requested audio is unavailable".into())
        }
    }
    fn volume(&mut self, volume: u8) {
        self.volume = f32::from(volume.min(100)) / 100.0;
        for ch in Channel::ALL {
            self.output.set_volume(ch, self.volume);
        }
    }
    /// Offline previews still require the active warning cadence.
    pub fn preview_active(&self) -> bool {
        self.missile_preview_until.is_some() || self.radar_preview || self.terrain_preview
    }
    /// Update preview timers even while offline.
    pub fn maintain(&mut self, ms: u64) {
        if self.missile_preview_until.is_some_and(|until| ms >= until) {
            self.missile_preview_until = None;
            if self.live_tone == Tone::Silent {
                self.output.stop(Channel::Missile);
            }
        }
        if !self.output.busy(Channel::Terrain) {
            self.live_terrain = false;
            self.terrain_preview = false;
        }
        if !self.output.busy(Channel::Radar) {
            self.live_radar = false;
            self.radar_preview = false;
        }
    }
    /// Apply events in order, but apply the requested master volume before new playback.
    /// Non-audio HUD events stay with the caller.
    pub fn apply(&mut self, events: &[Event], ms: u64) -> Vec<String> {
        self.maintain(ms);
        if let Some(v) = events.iter().rev().find_map(|e| match e {
            Event::Volume(v) => Some(*v),
            _ => None,
        }) {
            self.volume(v);
        }
        let mut errors = Vec::new();
        for event in events {
            let result = match *event {
                Event::Missile(t) => {
                    self.live_tone = t;
                    if t != Tone::Silent {
                        self.missile_preview_until = None;
                        self.live_radar = false;
                        self.radar_preview = false;
                        self.output.stop(Channel::Radar);
                        self.play(Channel::Missile, self.bank.tone(t), true)
                    } else if self.missile_preview_until.is_none() {
                        self.output.stop(Channel::Missile);
                        Ok(())
                    } else {
                        Ok(())
                    }
                }
                Event::RadarChirp if self.live_tone == Tone::Silent && self.volume > 0.0 => {
                    self.radar_preview = false;
                    self.live_radar = true;
                    self.play(Channel::Radar, self.bank.radar.clone(), false)
                }
                Event::StopRadar => {
                    self.output.stop(Channel::Radar);
                    self.live_radar = false;
                    self.radar_preview = false;
                    Ok(())
                }
                Event::Terrain(t) => {
                    self.terrain_preview = false;
                    self.live_terrain = true;
                    self.play(Channel::Terrain, self.bank.terrain(t), false)
                }
                Event::StopTerrain => {
                    self.output.stop(Channel::Terrain);
                    self.live_terrain = false;
                    self.terrain_preview = false;
                    Ok(())
                }
                Event::Voice(VoiceAction::Stop) => {
                    self.output.stop(Channel::Voice);
                    Ok(())
                }
                Event::Voice(VoiceAction::Play(p, c)) => {
                    self.play(Channel::Voice, self.bank.voice(p, c), false)
                }
                _ => Ok(()),
            };
            if let Err(e) = result {
                errors.push(e.to_string());
            }
        }
        errors
    }
    /// The host passes all fresh samples to Engine::ingest; only tick on its regular timer.
    /// Selected ship voices are prepared ahead of the first device playback.
    pub fn tick(
        &mut self,
        engine: &mut Engine,
        settings: Settings,
        ms: u64,
    ) -> (Vec<Event>, Vec<String>) {
        self.bank.prepare(engine.current());
        engine.terrain_busy = self.live_terrain && self.output.busy(Channel::Terrain);
        let events = engine.tick(settings, ms, self.voice_busy(), |p, c| {
            self.bank.has_voice(p, c)
        });
        if engine.current().is_none() {
            self.bank.prepare(None);
        }
        let errors = self.apply(&events, ms);
        (events, errors)
    }
    pub fn preview(&mut self, preview: Preview, ms: u64) -> AudioResult<()> {
        self.maintain(ms);
        match preview {
            Preview::Missile(Tone::Silent) => {
                self.stop_preview();
                Ok(())
            }
            Preview::Missile(t) if self.live_tone == Tone::Silent => {
                self.play(Channel::Missile, self.bank.tone(t), true)?;
                self.missile_preview_until = Some(ms.saturating_add(4100));
                Ok(())
            }
            Preview::Radar
                if self.live_tone == Tone::Silent && !self.live_radar && self.volume > 0.0 =>
            {
                self.play(Channel::Radar, self.bank.radar.clone(), false)?;
                self.radar_preview = true;
                Ok(())
            }
            Preview::Terrain(t) if !self.live_terrain && self.volume > 0.0 => {
                self.play(Channel::Terrain, self.bank.terrain(t), false)?;
                self.terrain_preview = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }
    pub fn stop_preview(&mut self) {
        if self.missile_preview_until.take().is_some() && self.live_tone == Tone::Silent {
            self.output.stop(Channel::Missile);
        }
        if self.radar_preview {
            self.output.stop(Channel::Radar);
            self.radar_preview = false;
        }
        if self.terrain_preview {
            self.output.stop(Channel::Terrain);
            self.terrain_preview = false;
        }
    }
    pub fn import(&mut self, path: &Path) -> AudioResult<()> {
        self.bank.import(path)?;
        self.stop_preview();
        if self.live_tone != Tone::Silent {
            self.play(Channel::Missile, self.bank.tone(self.live_tone), true)?;
        }
        Ok(())
    }
    pub fn shutdown(&mut self) {
        for ch in Channel::ALL {
            self.output.stop(ch);
        }
        self.missile_preview_until = None;
        self.live_tone = Tone::Silent;
        self.live_terrain = false;
        self.live_radar = false;
        self.radar_preview = false;
        self.terrain_preview = false;
        self.bank.prepare(None);
    }
}
