use rwr_x_core::{
    engine::{Engine, Event, Settings},
    hud::{position, Alert, Anchor, Display, Hud, Layout, Rect, Style},
    hud_render::Renderer,
    telemetry::{Annunciator, Frame},
    voice::Cue,
};
#[test]
fn manual_tests_expire_without_cancelling_live_alerts() {
    let mut hud = Hud::default();
    assert!(hud.preview(0, 0));
    assert!(hud.preview(1, 0));
    assert!(hud.preview(4, 0));
    assert_eq!(
        hud.display(2199).slots,
        [
            Some(Alert::Flare),
            Some(Alert::FlareLow),
            Some(Alert::NoiseOut),
            None
        ]
    );
    assert_eq!(hud.display(2200).slots, [None; 4]);
    hud.apply(
        &[Event::MissileHud(true), Event::ShowAmmo(Cue::FlareOut)],
        2300,
    );
    hud.preview(1, 2500);
    hud.preview(3, 2500);
    assert_eq!(
        hud.display(2500).slots,
        [
            Some(Alert::Flare),
            Some(Alert::FlareOut),
            Some(Alert::NoiseLow),
            None
        ]
    );
    hud.clear_previews();
    assert_eq!(
        hud.display(2600).slots,
        [Some(Alert::Flare), Some(Alert::FlareOut), None, None]
    );
    hud.apply(&[Event::ClearAmmo, Event::MissileHud(false)], 2700);
    assert_eq!(hud.display(2700).slots, [None; 4]);
}
#[test]
fn latest_ammo_warning_replaces_previous_and_expires() {
    let mut hud = Hud::default();
    hud.apply(&[Event::ShowAmmo(Cue::FlareLow)], 0);
    hud.apply(&[Event::ShowAmmo(Cue::FlareOut)], 2000);
    assert_eq!(hud.display(2200).slots[1], Some(Alert::FlareOut));
    assert_eq!(hud.display(4200).slots[1], None);
    // Non-countermeasure voice cues are never HUD warnings.
    hud.apply(
        &[
            Event::ShowAmmo(Cue::ShieldCritical),
            Event::ShowAmmo(Cue::BoostLow),
        ],
        4300,
    );
    assert_eq!(hud.display(4300).slots, [None; 4]);
}
#[test]
fn real_engine_power_hud_switch_and_feed_loss() {
    let mut hud = Hud::default();
    let mut engine = Engine::default();
    let mut s = Settings::default();
    let mut f = Frame {
        ship: "AEGS_Gladius".into(),
        powered: true,
        ammo: [Some(48), Some(5)],
        missile: Annunciator::MajorFlashing,
        ..Default::default()
    };
    engine.ingest(f.clone(), s, 0);
    hud.apply(&engine.tick(s, 0, false, |_, _| true), 0);
    f.ammo = [Some(0), Some(1)];
    engine.ingest(f.clone(), s, 10);
    hud.apply(&engine.tick(s, 10, false, |_, _| true), 10);
    assert_eq!(
        hud.display(10).slots,
        [
            Some(Alert::Flare),
            Some(Alert::FlareOut),
            Some(Alert::NoiseLow),
            None
        ]
    );
    s.hud = false;
    hud.apply(&engine.tick(s, 100, false, |_, _| true), 100);
    assert_eq!(hud.display(100).slots, [None; 4]);
    s.hud = true;
    f.powered = false;
    // Keep the inbound signal active to exercise power gating.
    engine.ingest(f.clone(), s, 200);
    hud.apply(&engine.tick(s, 200, false, |_, _| true), 200);
    assert_eq!(hud.display(200).slots, [None; 4]);
    f.powered = true;
    f.missile = Annunciator::MajorFlashing;
    engine.ingest(f, s, 300);
    hud.apply(&engine.tick(s, 300, false, |_, _| true), 300);
    assert!(hud.display(300).slots[0].is_some());
    hud.apply(&engine.tick(s, 1301, false, |_, _| true), 1301);
    assert_eq!(hud.display(1301).slots, [None; 4]);
}
#[test]
fn capacitor_layout_preview_and_preservation() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.json");
    std::fs::write(&cfg,r#"{"overlay_anchor":"center-high","overlay_text_size":"large","overlay_opacity":65,"low_threshold_value":30,"region":{"left":101}}"#).unwrap();
    let mut layout = Layout::load(&cfg);
    assert_eq!(layout.style.anchor, Anchor::High);
    assert_eq!(layout.style.font_px, 35);
    assert_eq!(layout.style.opacity, 65);
    layout.save_anchor(&cfg, Anchor::Right).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg).unwrap()).unwrap();
    assert_eq!(saved["overlay_anchor"], "center-right");
    assert_eq!(saved["region"]["left"], 101);
    let mut hud = Hud::default();
    hud.style = layout.style;
    hud.position_preview(layout.preview_value, 10);
    assert_eq!(hud.display(10).slots[3], Some(Alert::CapacitorLow(30)));
    assert_eq!(hud.display(2210).slots[3], None);
    hud.capacitor(Some(Alert::CapacitorEmpty(0)));
    hud.clear_live();
    assert_eq!(hud.display(2300).slots[3], Some(Alert::CapacitorEmpty(0)));
}
#[test]
fn geometry_matches_legacy_centers_on_ultrawide() {
    let screen = Rect {
        x: 0,
        y: 0,
        w: 3440,
        h: 1440,
    };
    let mut style = Style::default();
    let size = (300, 60);
    for (alert, center_y) in [
        (Alert::Flare, 489),
        (Alert::FlareOut, 589),
        (Alert::NoiseLow, 659),
    ] {
        let (x, y) = position(screen, alert, size, style);
        assert_eq!(x + 150, 1720);
        assert_eq!(y + 30, center_y);
    }
    for (anchor, center_y) in [
        (Anchor::High, 316),
        (Anchor::Center, 720),
        (Anchor::Low, 1036),
    ] {
        style.anchor = anchor;
        let (_, y) = position(screen, Alert::CapacitorLow(25), size, style);
        assert_eq!(y + 30, center_y);
    }
    let small = Rect {
        x: -800,
        y: 0,
        w: 800,
        h: 600,
    };
    style.anchor = Anchor::Custom(-99999, 99999);
    let (x, y) = position(small, Alert::CapacitorLow(25), size, style);
    assert_eq!((x, y), (-800, 540));
}
#[test]
fn renderer_produces_premultiplied_transparent_original_font_alerts() {
    let renderer = Renderer::new();
    for alert in [
        Alert::Flare,
        Alert::FlareLow,
        Alert::FlareOut,
        Alert::NoiseLow,
        Alert::NoiseOut,
        Alert::CapacitorLow(25),
        Alert::CapacitorEmpty(99999),
    ] {
        let bitmap = renderer.render(alert, Style::default());
        assert!(bitmap.width > 50 && bitmap.height > 15);
        assert_eq!(
            bitmap.bgra.len(),
            (bitmap.width * bitmap.height * 4) as usize
        );
        assert!(bitmap.bgra.chunks_exact(4).any(|p| p[3] == 0));
        assert!(bitmap.bgra.chunks_exact(4).any(|p| p[3] == 255));
        assert!(bitmap
            .bgra
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|c| *c <= p[3])));
        assert!(bitmap
            .bgra
            .chunks_exact(4)
            .any(|p| p[2] > 200 && p[3] == 255));
    }
    assert_eq!(Display::default().slots, [None; 4]);
}
