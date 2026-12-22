//! Repeatable synthetic hot-path benchmark, no game, OS audio or WebView.
use rwr_x_core::{
    audio::ToneSource,
    engine::{Engine, Settings},
    hud::Hud,
    orbit,
    telemetry::{Annunciator, Frame},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Instant,
};
struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size() as u64, Relaxed);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size as u64, Relaxed);
        System.realloc(ptr, layout, size)
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;
fn measure(name: &str, n: u64, mut f: impl FnMut(u64) -> u64) -> serde_json::Value {
    for i in 0..500 {
        black_box(f(i));
    }
    let a = ALLOCS.load(Relaxed);
    let b = BYTES.load(Relaxed);
    let start = Instant::now();
    let mut result = 0u64;
    for i in 0..n {
        result = result.wrapping_add(black_box(f(i + 500)));
    }
    let elapsed = start.elapsed().as_nanos();
    let allocations = ALLOCS.load(Relaxed) - a;
    let allocated_bytes = BYTES.load(Relaxed) - b;
    serde_json::json!({"case":name,"iterations":n,"ns_per_iteration":elapsed as f64/n as f64,"allocations":allocations,"allocated_bytes":allocated_bytes,"checksum":result})
}
fn main() {
    let n = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000u64)
        .clamp(1000, 5_000_000);
    let s = Settings {
        altitude_m: 2500,
        impact_seconds: 10,
        ..Settings::default()
    };
    let mut engine = Engine::default();
    let mut hud = Hud::default();
    let stable = Frame {
        ship: "AEGS_Gladius".into(),
        maker: "Aegis Dynamics".into(),
        powered: true,
        airborne: true,
        ammo: [Some(48), Some(5)],
        shield: Some(1.0),
        boost: Some(1.0),
        agl: Some(3500.0),
        vsi: Some(-10.0),
        missile: Annunciator::Nominal,
        radar: Annunciator::Nominal,
    };
    let idle = measure("idle_tick", n, |i| {
        let events = engine.tick(s, i * 30, false, |_, _| true);
        hud.apply(&events, i * 30);
        black_box(hud.display(i * 30));
        events.len() as u64
    });
    engine = Engine::default();
    let steady = measure("stable_flight", n, |i| {
        engine.ingest(stable.clone(), s, i * 30);
        let events = engine.tick(s, i * 30, false, |_, _| true);
        hud.apply(&events, i * 30);
        black_box(hud.display(i * 30));
        events.len() as u64
    });
    engine = Engine::default();
    let combat = measure("combat", n, |i| {
        let mut frame = stable.clone();
        let phase = i % 100;
        if phase > 30 {
            frame.radar = Annunciator::MajorOn;
        }
        if phase > 50 {
            frame.missile = Annunciator::MajorFlashing;
        }
        if phase > 60 {
            frame.ammo = [Some(0), Some(1)];
            frame.shield = Some(0.15);
            frame.boost = Some(0.2);
            frame.agl = Some(900.0);
            frame.vsi = Some(-150.0);
        }
        engine.ingest(frame, s, i * 30);
        let events = engine.tick(s, i * 30, false, |_, _| true);
        hud.apply(&events, i * 30);
        black_box(hud.display(i * 30));
        events.len() as u64
    });
    let snapshot = measure("snapshot_json", n / 10, |_| {
        let v = orbit::snapshot(
            Some(&stable),
            s,
            true,
            ToneSource::Recorded,
            "aegs_gladius.webp",
            "Gladius",
        );
        black_box(v.to_string()).len() as u64
    });
    let mut cache = orbit::DashboardCache::default();
    let mut physics = stable.clone();
    let meta = orbit::DashboardMeta {
        settings: s,
        running: true,
        source: ToneSource::Recorded,
        note: "ready",
        feed: "Connected",
        key_status: "saved",
        position: "Center",
        hud_available: true,
    };
    let gated = measure("unchanged_dashboard_gate", n / 10, |i| {
        physics.agl = Some(1000.0 + (i % 1000) as f64);
        if cache.changed(Some(&physics), meta) {
            black_box(
                orbit::snapshot(
                    Some(&physics),
                    s,
                    true,
                    ToneSource::Recorded,
                    "aegs_gladius.webp",
                    "Gladius",
                )
                .to_string(),
            )
            .len() as u64
        } else {
            0
        }
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&[idle, steady, combat, snapshot, gated]).unwrap()
    );
}
