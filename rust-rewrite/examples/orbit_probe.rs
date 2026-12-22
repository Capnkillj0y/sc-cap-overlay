//! Synthetic Rust snapshots for the browser smoke check. No live telemetry.
use rwr_x_core::{
    audio::ToneSource,
    engine::Settings,
    orbit::snapshot,
    telemetry::{Annunciator, Frame},
};
fn main() {
    let settings = Settings {
        ammo_low: [10, 2],
        boost_low_pct: 40,
        altitude_m: 5000,
        impact_seconds: 5,
        ..Default::default()
    };
    let f = Frame {
        ship: "AEGS_Gladius".into(),
        maker: "Aegis Dynamics".into(),
        powered: true,
        radar: Annunciator::MajorOn,
        missile: Annunciator::MajorFlashing,
        ammo: [Some(48), Some(1)],
        ..Default::default()
    };
    let live = snapshot(
        Some(&f),
        settings,
        true,
        ToneSource::Recorded,
        "",
        "Gladius",
    );
    let offline = snapshot(None, settings, false, ToneSource::Recorded, "", "");
    println!("{}", serde_json::json!([live, offline]));
}
