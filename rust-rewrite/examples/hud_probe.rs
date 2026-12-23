//! Device-independent preview of actual premultiplied layered-window bitmaps.
use rwr_x_core::{
    hud::{Alert, Style},
    hud_render::Renderer,
};
fn main() {
    let renderer = Renderer::new();
    let mut samples = Vec::new();
    for alert in [
        Alert::Flare,
        Alert::FlareLow,
        Alert::FlareOut,
        Alert::NoiseLow,
        Alert::NoiseOut,
        Alert::CapacitorLow(25),
    ] {
        let b = renderer.render(alert, Style::default());
        samples.push(serde_json::json!({"label":alert.text(),"width":b.width,"height":b.height,"bgra":b.bgra}));
    }
    println!("{}", serde_json::json!(samples));
}
