use rwr_x_core::{
    audio::{self, AudioResult, Bank, Channel, Clip, Controller, Output, Preview, ToneSource},
    engine::{Engine, Event, Settings, Terrain, Tone},
    telemetry::{Annunciator, Frame},
    voice::{Cue, Pack, VoiceAction},
};
use std::{
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}
#[derive(Clone, Debug)]
struct Playing {
    clip: Clip,
    looping: bool,
    volume: f32,
}
#[derive(Default)]
struct MockOutput {
    active: [Option<Playing>; 4],
    started: [usize; 4],
}
impl Output for MockOutput {
    fn play(&mut self, ch: Channel, clip: Clip, repeat: bool, volume: f32) -> AudioResult<()> {
        self.started[ch as usize] += 1;
        self.active[ch as usize] = Some(Playing {
            clip,
            looping: repeat,
            volume,
        });
        Ok(())
    }
    fn stop(&mut self, ch: Channel) {
        self.active[ch as usize] = None;
    }
    fn busy(&self, ch: Channel) -> bool {
        self.active[ch as usize].is_some()
    }
    fn set_volume(&mut self, ch: Channel, volume: f32) {
        if let Some(p) = &mut self.active[ch as usize] {
            p.volume = volume;
        }
    }
}
fn pcm(rate: u32, channels: u16, frames: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..frames * channels as u32 {
        w.write_sample((i % 1234) as i16).unwrap();
    }
    w.finalize().unwrap();
    bytes.into_inner()
}
fn pack(rate: u32, channels: u16) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for file in ["tones/Lock.wav", "tones/Inbound.wav"] {
        zip.start_file(file, options).unwrap();
        zip.write_all(&pcm(rate, channels, 6000)).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn powered(ship: &str) -> Frame {
    Frame {
        ship: ship.into(),
        powered: true,
        ammo: [Some(8), Some(3)],
        shield: Some(1.0),
        boost: Some(1.0),
        missile: Annunciator::Nominal,
        radar: Annunciator::Nominal,
        ..Default::default()
    }
}
#[test]
fn all_existing_assets_decode_at_original_rates() {
    for p in [
        Pack::Aegis,
        Pack::Anvil,
        Pack::Kruger,
        Pack::Origin,
        Pack::Drake,
    ] {
        for cue in Cue::PRIORITY {
            let path = root().join(cue.asset(p));
            let clip =
                audio::read_clip(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(
                clip.seconds() > 0.3 && clip.seconds() < 10.0,
                "{}",
                path.display()
            );
            assert!(clip.samples.iter().any(|v| v.abs() > 0.01));
        }
    }
    let radar = audio::read_clip(&root().join("assets/Radar-Chirp.wav")).unwrap();
    assert_eq!((radar.rate, radar.channels), (44100, 2));
    for name in ["Altitude", "PullUp"] {
        let clip = audio::read_clip(&root().join(format!("assets/{name}.wav"))).unwrap();
        assert_eq!((clip.rate, clip.channels), (48000, 1));
    }
}
#[test]
fn original_builtin_fallback_loop_lengths() {
    let slow = audio::fallback_tone(false);
    let fast = audio::fallback_tone(true);
    assert_eq!((slow.frames(), fast.frames()), (25600, 7900));
    assert_eq!((slow.rate, fast.rate), (48000, 48000));
    assert_eq!((slow.samples[0], fast.samples[0]), (0.0, 0.0));
    assert_eq!(slow.samples[slow.frames() - 1], 0.0);
}
#[test]
fn validated_pack_install_preserves_recording_and_rejects_bad_pack() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("test.zip");
    let original = pack(48000, 1);
    std::fs::write(&p, &original).unwrap();
    let tones = audio::install_tone_pack(&p, dir.path()).unwrap();
    assert_eq!(tones[0].samples[10], 10.0 / 32768.0);
    assert_eq!(tones[0].frames(), 6000);
    let stored = dir.path().join("RWR-Tones.zip");
    assert_eq!(std::fs::read(&stored).unwrap(), original);
    std::fs::write(&p, pack(44100, 2)).unwrap();
    assert!(audio::install_tone_pack(&p, dir.path()).is_err());
    assert_eq!(std::fs::read(&stored).unwrap(), original);
    assert!(audio::read_tone_pack(&[0; 8]).is_err());
    assert!(audio::read_tone_pack(&vec![0; 4_000_001]).is_err());
    assert_eq!(
        Bank::new(&root(), dir.path()).source(),
        ToneSource::Recorded
    );
}
#[test]
fn four_independent_channels_priority_and_volume() {
    let dir = tempfile::tempdir().unwrap();
    let mut bank = Bank::new(&root(), dir.path());
    bank.prepare(Some(&powered("AEGS_Gladius")));
    let mut audio = Controller::new(bank, MockOutput::default());
    assert!(audio.apply(&[Event::RadarChirp], 0).is_empty());
    let o = audio.output();
    assert!(o.busy(Channel::Radar));
    let out = audio.apply(
        &[
            Event::Missile(Tone::Inbound),
            Event::Terrain(Terrain::Altitude),
            Event::Voice(VoiceAction::Play(Pack::Aegis, Cue::ShieldCritical)),
            Event::Volume(12),
        ],
        10,
    );
    assert!(out.is_empty(), "{out:?}");
    let o = audio.output();
    assert!(!o.busy(Channel::Radar));
    let m = o.active[Channel::Missile as usize].as_ref().unwrap();
    assert!(m.looping);
    assert_eq!(m.clip.frames(), 7900);
    assert_eq!(m.volume, 0.12);
    assert!(o.busy(Channel::Voice));
    assert!(o.busy(Channel::Terrain));
    let previous = o.started[Channel::Terrain as usize];
    assert!(audio
        .apply(&[Event::Terrain(Terrain::PullUp)], 20)
        .is_empty());
    let o = audio.output();
    assert_eq!(o.started[Channel::Terrain as usize], previous + 1);
    assert!(o.busy(Channel::Missile) && o.busy(Channel::Voice));
    assert_eq!(
        o.active[Channel::Terrain as usize]
            .as_ref()
            .unwrap()
            .clip
            .frames(),
        audio::read_clip(&root().join("assets/PullUp.wav"))
            .unwrap()
            .frames()
    );
    audio.apply(&[Event::Volume(0)], 30);
    for ch in [Channel::Missile, Channel::Voice, Channel::Terrain] {
        assert_eq!(
            audio.output().active[ch as usize].as_ref().unwrap().volume,
            0.0
        );
    }
    audio.shutdown();
    assert!(Channel::ALL.iter().all(|c| !audio.output().busy(*c)));
}
#[test]
fn preview_times_out_and_never_replaces_live_missile() {
    let dir = tempfile::tempdir().unwrap();
    let mut audio = Controller::new(Bank::new(&root(), dir.path()), MockOutput::default());
    audio.preview(Preview::Missile(Tone::Lock), 0).unwrap();
    audio.maintain(4099);
    assert!(audio.output().busy(Channel::Missile));
    audio.maintain(4100);
    assert!(!audio.output().busy(Channel::Missile));
    audio.preview(Preview::Missile(Tone::Lock), 4200).unwrap();
    audio.apply(&[Event::Missile(Tone::Inbound)], 4300);
    audio.preview(Preview::Missile(Tone::Lock), 4400).unwrap();
    audio.stop_preview();
    audio.maintain(9000);
    assert_eq!(
        audio.output().active[Channel::Missile as usize]
            .as_ref()
            .unwrap()
            .clip
            .frames(),
        7900
    );
    audio.apply(&[Event::Missile(Tone::Silent)], 9010);
    assert!(!audio.output().busy(Channel::Missile));
}
#[test]
fn controller_ticks_real_engine_and_stops_stale_feed() {
    let dir = tempfile::tempdir().unwrap();
    let mut audio = Controller::new(Bank::new(&root(), dir.path()), MockOutput::default());
    let mut engine = Engine::default();
    let s = Settings::default();
    let mut f = powered("GLSN_Shiv");
    engine.ingest(f.clone(), s, 0);
    assert!(audio.tick(&mut engine, s, 0).1.is_empty());
    assert_eq!(audio.bank.active_pack(), Some(Pack::Drake));
    assert!(audio.bank.has_voice(Pack::Drake, Cue::ShieldDown));
    assert!(!audio.bank.has_voice(Pack::Aegis, Cue::ShieldDown));
    f.shield = Some(0.0);
    f.missile = Annunciator::MajorFlashing;
    engine.ingest(f, s, 100);
    let (events, errors) = audio.tick(&mut engine, s, 100);
    assert!(errors.is_empty());
    assert!(events.contains(&Event::Voice(VoiceAction::Play(
        Pack::Drake,
        Cue::ShieldDown
    ))));
    assert!(audio.output().busy(Channel::Missile));
    assert!(audio.output().busy(Channel::Voice));
    let (_, errors) = audio.tick(&mut engine, s, 1101);
    assert!(errors.is_empty());
    assert!(audio.bank.active_pack().is_none());
    assert!(Channel::ALL.iter().all(|c| !audio.output().busy(*c)));
}

#[test]
fn pull_up_waits_for_playback_and_two_seconds_of_silence() {
    let dir = tempfile::tempdir().unwrap();
    let mut audio = Controller::new(Bank::new(&root(), dir.path()), MockOutput::default());
    let mut engine = Engine::default();
    let mut f = powered("AEGS_Gladius");
    f.airborne = true;
    f.vsi = Some(-25.0);
    f.agl = Some(200.0);
    let s = Settings { impact_seconds: 10, ..Settings::default() };
    let ch = Channel::Terrain;
    for t in [0, 1000, 2000, 3000] {
        engine.ingest(f.clone(), s, t);
        audio.tick(&mut engine, s, t);
        assert!(audio.output().busy(ch));
        assert_eq!(audio.output().started[ch as usize], 1);
    }
    audio.output_mut().stop(ch);
    for t in [3100,4100,5099,5100] {
        engine.ingest(f.clone(), s, t);
        audio.tick(&mut engine, s, t);
        assert_eq!(audio.output().started[ch as usize], if t == 5100 { 2 } else { 1 });
    }
}
