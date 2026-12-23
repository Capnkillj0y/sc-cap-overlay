use rwr_x_core::{
    audio::{Preview, ToneSource},
    engine::{Settings, Terrain, Tone},
    orbit::{dispatch, snapshot, Action},
    preferences::Preferences,
    telemetry::{Annunciator, Frame},
};
use serde_json::{json, Value};
#[test]
fn valid_existing_controls_and_strict_bounds() {
    let mut s = Settings::default();
    for (i, n) in [(0, 10), (1, 2), (2, 40), (3, 5000), (4, 10), (5, 50)] {
        assert_eq!(
            dispatch(&mut s, &json!({"action":"limit","value":[i,n]})),
            Some(Action::SettingsChanged)
        );
    }
    assert_eq!(s.ammo_low, [10, 2]);
    assert_eq!(
        (
            s.shield_critical_pct,
            s.altitude_m,
            s.impact_seconds,
            s.boost_low_pct
        ),
        (40, 5000, 10, 50)
    );
    let before = s;
    for value in [
        json!([0, 101]),
        json!([3, 4999]),
        json!([4, 11]),
        json!([5, 24]),
        json!([6, 0]),
        json!([true, 1]),
        json!([0, 0.5]),
    ] {
        assert_eq!(
            dispatch(&mut s, &json!({"action":"limit","value":value})),
            None
        );
    }
    assert_eq!(s, before);
    assert_eq!(
        dispatch(&mut s, &json!({"action":"tone","value":[1,2]})),
        Some(Action::SettingsChanged)
    );
    assert_eq!(s.inbound, Tone::Fast);
    assert_eq!(
        dispatch(&mut s, &json!({"action":"play","value":1})),
        Some(Action::Preview(Preview::Missile(Tone::Inbound)))
    );
    assert_eq!(
        dispatch(&mut s, &json!({"action":"pullUpPreview"})),
        Some(Action::Preview(Preview::Terrain(Terrain::PullUp)))
    );
    assert_eq!(
        dispatch(&mut s, &json!({"action":"volume","value":45})),
        Some(Action::SettingsChanged)
    );
    assert_eq!(
        dispatch(&mut s, &json!({"action":"hud","value":false})),
        Some(Action::SettingsChanged)
    );
    assert_eq!(
        dispatch(&mut s, &json!({"action":"radar","value":false})),
        Some(Action::SettingsChanged)
    );
    assert_eq!(s.volume, 45);
    assert!(!s.hud && !s.radar_chirp);
    assert_eq!(
        dispatch(&mut s, &json!({"action":"folder","value":"C:/arbitrary"})),
        None
    );
}
#[test]
fn legacy_settings_round_trip_preserves_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("rwr.json");
    let existing = json!({"Major steady":"Silent","Major flashing":"Advisory",
        "HUD":true,"Radar chirp":false,"Volume":30,"Flare low":"10","Noise low":"2",
        "Shield critical":"30","Altitude":"5000","Pull Up":"10","Boost low":"40",
        "future-key":{"a":2}});
    std::fs::write(&file, existing.to_string()).unwrap();
    let mut prefs = Preferences::load(&file).unwrap();
    let s = prefs.settings;
    assert_eq!((s.lock, s.inbound), (Tone::Silent, Tone::Fast));
    assert_eq!(s.ammo_low, [10, 2]);
    assert_eq!(s.altitude_m, 5000);
    assert_eq!(s.boost_low_pct, 40);
    assert!(!s.radar_chirp);
    prefs.settings.volume = 25;
    prefs.save(&file).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["future-key"], existing["future-key"]);
    assert_eq!(saved["Major flashing"], "Advisory");
    assert_eq!(saved["Volume"], 25);
    assert_eq!(Preferences::load(&file).unwrap().settings, prefs.settings);
}
#[test]
fn invalid_legacy_values_default_without_changing_disk() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("rwr.json");
    let text = r#"{"Major":"Silent","Altitude":"999999","Boost low":"24","Volume":-2,"Pull Up":"05","Flare low":10}"#;
    std::fs::write(&file, text).unwrap();
    let s = Preferences::load(&file).unwrap().settings;
    assert_eq!((s.lock, s.inbound), (Tone::Silent, Tone::Silent));
    assert_eq!(
        (s.altitude_m, s.boost_low_pct, s.volume, s.impact_seconds),
        (0, 25, 35, 0)
    );
    assert_eq!(s.ammo_low[0], 5);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}
#[test]
fn snapshot_preserves_overview_counts_and_threshold_layout() {
    let f = Frame {
        ship: "GLSN_Basher".into(),
        maker: "Grey’s Market".into(),
        powered: true,
        ammo: [Some(48), Some(0)],
        missile: Annunciator::MajorFlashing,
        radar: Annunciator::MajorOn,
        ..Default::default()
    };
    let data = snapshot(
        Some(&f),
        Settings::default(),
        true,
        ToneSource::Recorded,
        "glsn_basher.webp",
        "Basher",
    );
    assert_eq!(data["ship"], "Basher");
    assert_eq!(data["counts"], json!([48, 0]));
    assert_eq!(data["misl"], "MAJOR FLASHING");
    assert_eq!(data["radar"], "MAJOR ON");
    assert_eq!(data["low"], json!([5, 1, 25, 0, 0, 25]));
    assert_eq!(data["shipArt"], "glsn_basher.webp");
    let data = snapshot(
        None,
        Settings::default(),
        false,
        ToneSource::BuiltIn,
        "old.webp",
        "Old",
    );
    assert_eq!(data["counts"], json!(["—", "—"]));
    assert_eq!(data["shipArt"], "");
    assert_eq!(data["connected"], false);
    assert_eq!(data["ship"], "No ship");
}

#[test]
fn dashboard_gate_ignores_physics_but_not_visible_state() {
    use rwr_x_core::{
        audio::ToneSource,
        orbit::{DashboardCache, DashboardMeta},
        telemetry::{Annunciator, Frame},
    };
    let mut cache = DashboardCache::default();
    let mut meta = DashboardMeta {
        settings: Settings::default(),
        running: true,
        source: ToneSource::Recorded,
        note: "ready",
        feed: "Connected",
        key_status: "saved",
        position: "Center",
        hud_available: true,
    };
    let mut frame = Frame {
        ship: "AEGS_Gladius".into(),
        maker: "Aegis Dynamics".into(),
        powered: true,
        missile: Annunciator::Nominal,
        radar: Annunciator::Nominal,
        ammo: [Some(48), Some(5)],
        ..Default::default()
    };
    assert!(cache.changed(Some(&frame), meta));
    assert!(!cache.changed(Some(&frame), meta));
    frame.agl = Some(850.0);
    frame.vsi = Some(-150.0);
    frame.boost = Some(0.1);
    frame.shield = Some(0.2);
    assert!(!cache.changed(Some(&frame), meta)); // warning engine still sees every frame
    frame.ammo = [Some(47), Some(5)];
    assert!(cache.changed(Some(&frame), meta));
    frame.radar = Annunciator::MajorOn;
    assert!(cache.changed(Some(&frame), meta));
    frame.missile = Annunciator::MajorFlashing;
    assert!(cache.changed(Some(&frame), meta));
    frame.powered = false;
    assert!(cache.changed(Some(&frame), meta));
    frame.maker = "Other".into();
    assert!(cache.changed(Some(&frame), meta));
    meta.settings.volume = 60;
    assert!(cache.changed(Some(&frame), meta));
    meta.note = "new note";
    assert!(cache.changed(Some(&frame), meta));
    meta.key_status = "forgotten";
    assert!(cache.changed(Some(&frame), meta));
    meta.hud_available = false;
    assert!(cache.changed(Some(&frame), meta));
    meta.position = "Low";
    assert!(cache.changed(Some(&frame), meta));
    meta.source = ToneSource::BuiltIn;
    assert!(cache.changed(Some(&frame), meta));
    meta.feed = "Offline";
    meta.running = false;
    assert!(cache.changed(None, meta));
    assert!(!cache.changed(None, meta));
}
