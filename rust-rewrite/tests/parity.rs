use prost::Message;
use rwr_x_core::{
    engine::{Engine, Event, Settings, Terrain, Tone},
    telemetry::{
        self, Annunciator as A, Boost, Flight, FlightState, Frame, Instruments, Mode, Panel, Pod,
        Power, Shields, State, Vehicle, Weapons, WireFrame,
    },
    voice::{pack, Cue, Pack, VoiceAction},
};
fn frame() -> Frame {
    Frame {
        ship: "AEGS_Gladius".into(),
        maker: "Aegis Dynamics".into(),
        radar: A::Nominal,
        missile: A::Nominal,
        powered: true,
        ammo: [Some(8), Some(3)],
        shield: Some(1.0),
        boost: Some(1.0),
        airborne: true,
        vsi: Some(0.0),
        agl: Some(3000.0),
    }
}
fn feed(e: &mut Engine, f: &Frame, s: Settings, t: u64) -> Vec<Event> {
    e.ingest(f.clone(), s, t);
    e.tick(s, t, false, |_, _| true)
}
fn play(c: Cue) -> Event {
    Event::Voice(VoiceAction::Play(Pack::Aegis, c))
}
#[test]
fn projection_presence_pod_sums_and_sentinels() {
    let mut wire = WireFrame {
        vehicle: Some(Vehicle {
            state: Some(State {
                class_name: "AEGS_Gladius".into(),
                annunciators: Some(Panel {
                    pwr: 1,
                    radr: 4,
                    misl: 5,
                }),
                shields: Some(Shields { level: 0.0 }),
                flight: Some(Flight {
                    state: Some(FlightState {
                        gear: 1,
                        is_landed: false,
                    }),
                    instruments: Some(Instruments {
                        boost: Some(Boost { reserves: 0.0 }),
                        radar_altitude: f32::MAX,
                        vertical_speed_indicator: f32::NAN,
                    }),
                }),
                ..Default::default()
            }),
        }),
        weapons: Some(Weapons {
            countermeasures: vec![
                Pod {
                    r#type: 1,
                    amount: 2,
                },
                Pod {
                    r#type: 1,
                    amount: 3,
                },
                Pod {
                    r#type: 2,
                    amount: 0,
                },
                Pod {
                    r#type: 0,
                    amount: 20,
                },
            ],
        }),
    };
    let f = telemetry::decode(&wire.encode_to_vec()).unwrap();
    assert_eq!(f.ammo, [Some(5), Some(0)]);
    assert_eq!(
        (f.shield, f.boost, f.agl, f.vsi),
        (Some(0.0), Some(0.0), None, None)
    );
    assert_eq!((f.radar, f.missile), (A::MinorOn, A::MajorFlashing));
    assert!(f.powered && f.airborne);
    let state = wire.vehicle.as_mut().unwrap().state.as_mut().unwrap();
    state.power = Some(Power { powerplants: false });
    state.master_mode = Some(Mode { mode: 1 });
    let f = telemetry::decode(&wire.encode_to_vec()).unwrap();
    assert!(!f.powered);
    assert_eq!(f.shield, None);
    assert_eq!(telemetry::decode(&[]).unwrap().ammo, [None, None]);
    assert!(telemetry::decode(&[0xff]).is_err());
}
#[test]
fn radar_edges_and_missile_priority() {
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings::default();
    feed(&mut e, &f, s, 0);
    f.radar = A::MinorOn;
    assert!(feed(&mut e, &f, s, 10).contains(&Event::RadarChirp));
    f.radar = A::MajorOn;
    assert!(!feed(&mut e, &f, s, 20).contains(&Event::RadarChirp));
    f.missile = A::MajorOn;
    let out = feed(&mut e, &f, s, 30);
    assert!(out.contains(&Event::Missile(Tone::Lock)));
    assert!(out.contains(&Event::StopRadar));
    f.missile = A::MajorFlashing;
    let out = feed(&mut e, &f, s, 40);
    assert!(out.contains(&Event::Missile(Tone::Inbound)));
    assert!(out.contains(&Event::MissileHud(true)));
    f.missile = A::Nominal;
    let out = feed(&mut e, &f, s, 50);
    assert!(out.contains(&Event::Missile(Tone::Silent)));
    assert!(out.contains(&Event::MissileHud(false)));
    f.radar = A::Off;
    feed(&mut e, &f, s, 60);
    f.radar = A::MajorOn;
    assert!(feed(&mut e, &f, s, 70).contains(&Event::RadarChirp));
}
#[test]
fn radar_bursts_and_disabled_setting() {
    let mut e = Engine::default();
    let mut f = frame();
    let mut s = Settings::default();
    f.radar = A::MinorOn;
    e.ingest(f.clone(), s, 0);
    f.radar = A::MajorOn;
    e.ingest(f.clone(), s, 10);
    assert!(e
        .tick(s, 20, false, |_, _| true)
        .contains(&Event::RadarChirp));
    f.radar = A::Nominal;
    feed(&mut e, &f, s, 30);
    s.radar_chirp = false;
    f.radar = A::MinorOn;
    assert!(!feed(&mut e, &f, s, 40).contains(&Event::RadarChirp));
    s.radar_chirp = true;
    assert!(!feed(&mut e, &f, s, 50).contains(&Event::RadarChirp));
}
#[test]
fn hud_inventory_and_audio_independent() {
    let mut e = Engine::default();
    let mut f = frame();
    let mut s = Settings::default();
    feed(&mut e, &f, s, 0);
    f.ammo = [Some(5), Some(1)];
    let out = feed(&mut e, &f, s, 100);
    assert!(out.contains(&Event::ShowAmmo(Cue::FlareLow)));
    assert!(out.contains(&Event::ShowAmmo(Cue::NoiseLow)));
    assert!(out.contains(&play(Cue::FlareLow)));
    assert!(feed(&mut e, &f, s, 200).contains(&play(Cue::NoiseLow)));
    assert!(!feed(&mut e, &f, s, 300).contains(&Event::ShowAmmo(Cue::FlareLow)));
    s.hud = false;
    f.ammo = [Some(0), Some(0)];
    let out = feed(&mut e, &f, s, 400);
    assert!(out.contains(&Event::ClearAmmo));
    assert!(out.contains(&play(Cue::FlareOut)));
    assert!(!out.contains(&Event::ShowAmmo(Cue::FlareOut)));
    f.powered = false;
    assert!(!feed(&mut e, &f, s, 500).contains(&play(Cue::NoiseOut)));
}
#[test]
fn shield_and_boost_recovery_and_priority() {
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings::default();
    feed(&mut e, &f, s, 0);
    f.shield = Some(0.25);
    f.boost = Some(0.25);
    assert!(feed(&mut e, &f, s, 100).contains(&play(Cue::ShieldCritical)));
    f.shield = Some(0.0);
    e.ingest(f.clone(), s, 200);
    assert!(e
        .tick(s, 200, true, |_, _| true)
        .contains(&play(Cue::ShieldDown)));
    assert!(feed(&mut e, &f, s, 300).contains(&play(Cue::BoostLow)));
    for (t, v) in [(400, 0.39), (500, 0.25)] {
        f.boost = Some(v);
        assert!(!feed(&mut e, &f, s, t).contains(&play(Cue::BoostLow)));
    }
    f.boost = Some(0.4);
    feed(&mut e, &f, s, 600);
    f.boost = Some(0.25);
    assert!(feed(&mut e, &f, s, 700).contains(&play(Cue::BoostLow)));
    f.shield = Some(0.3);
    feed(&mut e, &f, s, 800);
    f.shield = Some(0.25);
    assert!(!feed(&mut e, &f, s, 900).contains(&play(Cue::ShieldCritical)));
}
#[test]
fn altitude_and_pull_up_gear_and_stale() {
    let mut e = Engine::default();
    let mut f = frame();
    let mut s = Settings::default();
    s.altitude_m = 2500;
    s.impact_seconds = 10;
    feed(&mut e, &f, s, 0);
    f.agl = Some(2400.0);
    assert!(feed(&mut e, &f, s, 100).contains(&Event::Terrain(Terrain::Altitude)));
    f.agl = Some(200.0);
    f.vsi = Some(-20.0);
    let out = feed(&mut e, &f, s, 200);
    assert!(out.contains(&Event::StopTerrain));
    assert!(out.contains(&Event::Terrain(Terrain::PullUp)));
    assert!(!feed(&mut e, &f, s, 1000).contains(&Event::Terrain(Terrain::PullUp)));
    assert!(!feed(&mut e, &f, s, 2200).contains(&Event::Terrain(Terrain::PullUp)));
    f.airborne = false;
    assert!(feed(&mut e, &f, s, 2300).contains(&Event::StopTerrain));
    f.airborne = true;
    f.vsi = Some(-19.0);
    assert!(!feed(&mut e, &f, s, 2400).contains(&Event::Terrain(Terrain::PullUp)));
    f.vsi = Some(-20.0);
    f.missile = A::MajorFlashing;
    feed(&mut e, &f, s, 2500);
    let out = e.tick(s, 3501, false, |_, _| true);
    assert!(out.contains(&Event::StopTerrain));
    assert!(out.contains(&Event::Missile(Tone::Silent)));
    assert!(e.current().is_none());
}
#[test]
fn manufacturer_pack_paths_and_grey_market() {
    for (ship, maker, p) in [
        ("AEGS_Gladius", "Anvil Aerospace", Pack::Aegis),
        ("ANVL_Arrow", "", Pack::Anvil),
        ("KRIG_L21_Wolf", "", Pack::Kruger),
        ("ORIG_600i", "Drake Interplanetary", Pack::Origin),
        ("DRAK_Cutlass_Black", "", Pack::Drake),
        ("GLSN_Shiv", "", Pack::Drake),
        ("Basher", "Grey’s Market", Pack::Drake),
        ("Basher", "GREY'S Market", Pack::Drake),
        ("aegs_Gladius", "", Pack::Aegis),
        ("Unmapped", "drake Interplanetary", Pack::Drake),
    ] {
        assert_eq!(pack(ship, maker), Some(p));
        for cue in Cue::PRIORITY {
            assert!(
                std::path::Path::new("..").join(cue.asset(p)).is_file(),
                "{}",
                cue.asset(p)
            );
        }
    }
    assert_eq!(pack("MISC_Freelancer", "MISC"), None);
}
#[test]
fn ship_switch_drops_pending_voice_and_unsupported_is_silent() {
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings::default();
    feed(&mut e, &f, s, 0);
    f.shield = Some(0.1);
    assert!(feed(&mut e, &f, s, 100).contains(&play(Cue::ShieldCritical)));
    f.ship = "GLSN_Shiv".into();
    e.ingest(f.clone(), s, 200);
    assert!(e
        .tick(s, 200, true, |_, _| true)
        .contains(&Event::Voice(VoiceAction::Stop)));
    f.shield = Some(0.0);
    assert!(
        feed(&mut e, &f, s, 300).contains(&Event::Voice(VoiceAction::Play(
            Pack::Drake,
            Cue::ShieldDown
        )))
    );
    f.ship = "MISC_Freelancer".into();
    f.maker = "MISC".into();
    f.shield = Some(1.0);
    feed(&mut e, &f, s, 400);
    f.shield = Some(0.0);
    assert!(!feed(&mut e, &f, s, 500)
        .iter()
        .any(|o| matches!(o, Event::Voice(VoiceAction::Play(_, _)))));
}

#[test]
fn both_shield_warnings_require_sustained_recovery() {
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings { shield_critical_pct: 30, ..Settings::default() };
    let mut sample = |t, level, expected: Option<Cue>| {
        f.shield = level;
        let events = feed(&mut e, &f, s, t);
        for cue in [Cue::ShieldCritical, Cue::ShieldDown] {
            assert_eq!(events.contains(&Event::ShieldFlash(Some(cue))), expected == Some(cue), "HUD at {t}");
            assert_eq!(events.contains(&play(cue)), expected == Some(cue), "audio at {t}");
        }
    };
    sample(0, Some(1.0), None);
    sample(100, Some(0.30), Some(Cue::ShieldCritical));
    sample(200, Some(0.0), Some(Cue::ShieldDown));
    for (t, value) in [(300,0.15),(400,0.0),(500,0.45),(1500,0.45),(2500,0.45),
                       (3499,0.45),(3500,0.44),(3600,0.29),(3700,0.0)] {
        sample(t, Some(value), None);
    }
    for t in [4000,5000,6000,7000] {
        sample(t, Some(0.45), None);
    }
    sample(7100, Some(0.29), Some(Cue::ShieldCritical));
    sample(7200, Some(0.0), Some(Cue::ShieldDown));
}

#[test]
fn hud_toggle_only_mutes_visual_and_previews_use_flare_style() {
    use rwr_x_core::hud::{Alert, Hud, HOLD_MS};
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings { hud: false, ..Settings::default() };
    feed(&mut e, &f, s, 0);
    f.shield = Some(0.2);
    let events = feed(&mut e, &f, s, 100);
    assert!(events.contains(&play(Cue::ShieldCritical)));
    assert!(!events.iter().any(|e| matches!(e, Event::ShieldFlash(_))));
    let mut hud = Hud::default();
    for (i, alert, reference) in [(5, Alert::ShieldCritical, Alert::FlareLow), (6, Alert::ShieldsDown, Alert::FlareOut)] {
        assert!(hud.preview(i, 0));
        assert_eq!(hud.display(0).slots[3], Some(alert));
        assert_eq!(alert.font_px(hud.style), reference.font_px(hud.style));
        assert_eq!(alert.color(hud.style), reference.color(hud.style));
        assert_eq!(hud.display(400).slots[3], None);
        assert_eq!(hud.display(500).slots[3], Some(alert));
        assert_eq!(hud.display(HOLD_MS).slots[3], None);
    }
}

#[test]
fn hud_switch_clears_active_missile_and_shield_visuals() {
    let mut e = Engine::default();
    let mut f = frame();
    let mut s = Settings::default();
    feed(&mut e, &f, s, 0);
    f.missile = A::MajorFlashing;
    f.shield = Some(0.20);
    let on = feed(&mut e, &f, s, 100);
    assert!(on.contains(&Event::MissileHud(true)));
    assert!(on.contains(&Event::ShieldFlash(Some(Cue::ShieldCritical))));
    s.hud = false;
    let off = feed(&mut e, &f, s, 200);
    assert!(off.contains(&Event::MissileHud(false)));
    assert!(off.contains(&Event::ShieldFlash(None)));
    s.hud = true;
    f.powered = false;
    let unpowered = feed(&mut e, &f, s, 300);
    assert!(!unpowered.contains(&Event::MissileHud(true)));
    assert!(!unpowered.iter().any(|event| matches!(event, Event::ShieldFlash(Some(_)))));
}

#[test]
fn seat_entry_zero_then_full_is_silent_but_real_depletion_warns() {
    let mut e = Engine::default();
    let mut f = frame();
    let s = Settings::default();
    for (t, ammo) in [
        (0, [None, None]),
        (10, [Some(0), None]),
        (100, [Some(0), Some(0)]),
        (200, [Some(48), Some(5)]),
        (300, [None, None]),
        (400, [Some(0), Some(0)]),
        (500, [Some(48), Some(5)]),
    ] {
        f.ammo = ammo;
        let events = feed(&mut e, &f, s, t);
        assert!(!events.iter().any(|ev| matches!(ev, Event::ShowAmmo(_) | Event::Voice(VoiceAction::Play(_, _)))), "{events:?}");
    }
    f.ammo = [Some(0), Some(0)];
    let out = feed(&mut e, &f, s, 600);
    assert!(out.contains(&Event::ShowAmmo(Cue::FlareOut)));
    assert!(out.contains(&Event::ShowAmmo(Cue::NoiseOut)));
    f.ammo = [Some(48), Some(5)];
    let refill = feed(&mut e, &f, s, 700);
    assert!(refill.contains(&Event::HideAmmo(0)));
    assert!(refill.contains(&Event::HideAmmo(1)));
}

#[test]
fn altitude_needs_two_hundred_metres_for_five_continuous_seconds() {
    let mut engine = Engine::default();
    let mut f = frame();
    let s = Settings { altitude_m: 500, ..Settings::default() };
    let mut sample = |t, h, expected| {
        f.agl = Some(h);
        let events = feed(&mut engine, &f, s, t);
        assert_eq!(events.contains(&Event::Terrain(Terrain::Altitude)), expected, "at {t}");
        assert!(!events.contains(&Event::StopTerrain));
    };
    sample(0, 501.0, false);
    sample(100, 499.0, true);
    sample(200, 501.0, false);
    sample(300, 499.0, false);
    for t in [400,1400,2400,3400,4400,5399] { sample(t, 700.0, false); }
    sample(5400, 699.0, false);
    sample(5500, 499.0, false);
    for t in [5600,6600,7600,8600,9600,10600] { sample(t, 700.0, false); }
    sample(10700, 500.0, true);
}

#[test]
fn impact_jitter_does_not_stop_or_restart_the_clip() {
    let mut engine = Engine::default();
    let mut f = frame();
    f.vsi = Some(-20.0);
    let s = Settings { impact_seconds: 10, ..Settings::default() };
    let mut sample = |t, h, expected| {
        f.agl = Some(h);
        let events = feed(&mut engine, &f, s, t);
        assert_eq!(events.contains(&Event::Terrain(Terrain::PullUp)), expected, "at {t}");
        assert!(!events.contains(&Event::StopTerrain));
    };
    sample(0, 200.0, true);
    for t in 1..=8 { sample(t * 500, if t % 2 == 1 { 201.0 } else { 199.0 }, false); }
    for t in [4100,5100,6100,7099] { sample(t, 300.0, false); }
    sample(7100, 199.0, false);
    for t in [7200,8200,9200,10200] { sample(t, 300.0, false); }
    sample(10300, 199.0, true);
}
