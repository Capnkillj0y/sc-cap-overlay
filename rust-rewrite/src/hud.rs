//! Pure HUD state and geometry. Native windows consume this state without reading game memory.
use crate::{engine::Event, voice::Cue};
use serde_json::{Map, Value};
use std::{io::Read, path::Path};
pub const HOLD_MS: u64 = 2200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    ShieldCritical,
    ShieldsDown,
    Flare,
    FlareLow,
    FlareOut,
    NoiseLow,
    NoiseOut,
    CapacitorLow(u32),
    CapacitorEmpty(u32),
}
impl Alert {
    pub fn text(self) -> String {
        match self {
            Self::ShieldCritical => "SHIELD CRITICAL".into(),
            Self::ShieldsDown => "SHIELDS DOWN".into(),
            Self::Flare => "FLARE".into(),
            Self::FlareLow => "FLARE LOW".into(),
            Self::FlareOut => "FLARE OUT".into(),
            Self::NoiseLow => "NOISE LOW".into(),
            Self::NoiseOut => "NOISE OUT".into(),
            Self::CapacitorLow(v) => format!("CAPACITOR LOW  -  {v}"),
            Self::CapacitorEmpty(v) => format!("CAPACITOR EMPTY  -  {v}"),
        }
    }
    pub fn slot(self) -> usize {
        match self {
            Self::Flare => 0,
            Self::FlareLow | Self::FlareOut => 1,
            Self::NoiseLow | Self::NoiseOut => 2,
            _ => 3,
        }
    }
    fn from_cue(cue: Cue) -> Option<Self> {
        Some(match cue {
            Cue::FlareLow => Self::FlareLow,
            Cue::FlareOut => Self::FlareOut,
            Cue::NoiseLow => Self::NoiseLow,
            Cue::NoiseOut => Self::NoiseOut,
            _ => return None,
        })
    }
    pub fn color(self, style: Style) -> [u8; 3] {
        match self {
            Self::ShieldsDown | Self::Flare | Self::FlareOut | Self::NoiseOut => [255, 48, 56],
            Self::ShieldCritical | Self::FlareLow | Self::NoiseLow => [255, 178, 56],
            Self::CapacitorLow(_) => style.low,
            Self::CapacitorEmpty(_) => style.empty,
        }
    }
    pub fn font_px(self, style: Style) -> u32 {
        if matches!(self, Self::ShieldCritical | Self::ShieldsDown) { return 42; }
        match self.slot() {
            0 => 72,
            1 | 2 => 42,
            _ => style.font_px,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    High,
    Left,
    Center,
    Right,
    #[default]
    Low,
    TopLeft,
    TopCenter,
    TopRight,
    Custom(i32, i32),
}
impl Anchor {
    pub fn from_index(index: u64) -> Option<Self> {
        Some(match index {
            0 => Self::High,
            1 => Self::Left,
            2 => Self::Center,
            3 => Self::Right,
            4 => Self::Low,
            _ => return None,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "Center High",
            Self::Left => "Center Left",
            Self::Center => "Center",
            Self::Right => "Center Right",
            Self::Low => "Center Low",
            Self::TopLeft => "Top Left",
            Self::TopCenter => "Top Center",
            Self::TopRight => "Top Right",
            Self::Custom(..) => "Custom",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::High => "center-high",
            Self::Left => "center-left",
            Self::Center => "center",
            Self::Right => "center-right",
            Self::Low => "center-low",
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::Custom(..) => "custom",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub anchor: Anchor,
    pub opacity: u8,
    pub font_px: u32,
    pub low: [u8; 3],
    pub empty: [u8; 3],
}
impl Default for Style {
    fn default() -> Self {
        Self {
            anchor: Anchor::Low,
            opacity: 100,
            font_px: 27,
            low: [255, 232, 61],
            empty: [247, 123, 22],
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub slots: [Option<Alert>; 4],
    pub style: Style,
}
#[derive(Default)]
pub struct Hud {
    missile: bool,
    ammo: [Option<(Alert, u64)>; 2],
    previews: [Option<(Alert, u64)>; 4],
    shield: Option<(Alert,u64)>,
    capacitor: Option<Alert>,
    pub style: Style,
}
impl Hud {
    pub fn apply(&mut self, events: &[Event], now: u64) {
        for e in events {
            match *e {
                Event::ShieldFlash(cue) => {
                    self.shield = match cue {
                        Some(Cue::ShieldCritical) => Some((Alert::ShieldCritical, now.saturating_add(HOLD_MS))),
                        Some(Cue::ShieldDown) => Some((Alert::ShieldsDown, now.saturating_add(HOLD_MS))),
                        _ => None,
                    };
                }
                Event::MissileHud(v) => self.missile = v,
                Event::ShowAmmo(c) => {
                    if let Some(a) = Alert::from_cue(c) {
                        self.ammo[a.slot() - 1] = Some((a, now.saturating_add(HOLD_MS)));
                    }
                }
                Event::HideAmmo(i) if i < 2 => self.ammo[i] = None,
                Event::ClearAmmo => self.ammo = [None, None],
                _ => {}
            }
        }
    }
    pub fn clear_live(&mut self) {
        self.shield = None;
        self.missile = false;
        self.ammo = [None, None];
    }
    pub fn clear_previews(&mut self) {
        self.previews = [None; 4];
    }
    pub fn preview(&mut self, index: u8, now: u64) -> bool {
        let a = match index {
            0 => Alert::Flare,
            1 => Alert::FlareLow,
            2 => Alert::FlareOut,
            3 => Alert::NoiseLow,
            4 => Alert::NoiseOut,
            5 => Alert::ShieldCritical,
            6 => Alert::ShieldsDown,
            _ => return false,
        };
        self.previews[a.slot()] = Some((a, now.saturating_add(HOLD_MS)));
        true
    }
    pub fn position_preview(&mut self, value: u32, now: u64) {
        self.previews[3] = Some((Alert::CapacitorLow(value), now.saturating_add(HOLD_MS)));
    }
    /// Reserved for the capacitor OCR adapter: it supplies the actual threshold/blink state.
    pub fn capacitor(&mut self, alert: Option<Alert>) {
        self.capacitor = alert.filter(|a| matches!(a, Alert::CapacitorLow(_) | Alert::CapacitorEmpty(_)));
    }
    pub fn display(&self, now: u64) -> Display {
        let mut slots = [
            self.missile.then_some(Alert::Flare),
            self.ammo[0].filter(|(_, end)| now < *end).map(|(a, _)| a),
            self.ammo[1].filter(|(_, end)| now < *end).map(|(a, _)| a),
            self.shield.filter(|(_,end)| now < *end).map(|(a,_)| a).or(self.capacitor),
        ];
        for (i, slot) in slots.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = self.previews[i]
                    .filter(|(_, end)| now < *end)
                    .map(|(a, _)| a);
            }
        }
        // Use the same row as FLARE LOW. Reserve the row through each blink.
        if matches!(slots[3], Some(Alert::ShieldCritical | Alert::ShieldsDown)) {
            let end = self.shield.filter(|(_,t)| now < *t).or(self.previews[3]).unwrap().1;
            if self.missile {
                slots[3] = None;
            } else {
                slots[1] = None;
                if HOLD_MS.saturating_sub(end - now) % 500 >= 350 { slots[3] = None; }
            }
        }
        Display {
            slots,
            style: self.style,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
/// Use primary-monitor physical pixels, matching the original Python layout.
pub fn position(screen: Rect, alert: Alert, bitmap: (i32, i32), style: Style) -> (i32, i32) {
    let (w, h) = bitmap;
    let cx = screen.x + (screen.w - w) / 2;
    let cy = screen.y + (screen.h - h) / 2;
    let clamp = |x: i32, y: i32| {
        (
            x.clamp(screen.x, screen.x + (screen.w - w).max(0)),
            y.clamp(screen.y, screen.y + (screen.h - h).max(0)),
        )
    };
    if matches!(alert, Alert::ShieldCritical | Alert::ShieldsDown) { return position(screen, Alert::FlareLow, bitmap, style); }
    if alert.slot() < 3 {
        let offset = [0, 100, 170][alert.slot()];
        return clamp(
            cx,
            screen.y + (screen.h as f64 * 0.34).floor() as i32 + offset - h / 2,
        );
    }
    // The legacy anchor refers to a 460 x 100 canvas, with text centered.
    let canvas_w = 460.max(w + 32);
    let canvas_h = 100.max(h);
    let top = screen.y + 24 + (canvas_h - h) / 2;
    let bottom = screen.y + screen.h - 24 - (canvas_h + h) / 2;
    let left = screen.x + 24 + (canvas_w - w) / 2;
    let right = screen.x + screen.w - 24 - (canvas_w + w) / 2;
    match style.anchor {
        Anchor::High => clamp(
            cx,
            (screen.y + (screen.h as f64 * 0.22) as i32 - h / 2).max(top),
        ),
        Anchor::Low => clamp(
            cx,
            (screen.y + (screen.h as f64 * 0.72) as i32 - h / 2).min(bottom),
        ),
        Anchor::Left => clamp(left, cy),
        Anchor::Center => clamp(cx, cy),
        Anchor::Right => clamp(right, cy),
        Anchor::TopLeft => clamp(left, top),
        Anchor::TopCenter => clamp(cx, top),
        Anchor::TopRight => clamp(right, top),
        Anchor::Custom(x, y) => clamp(x + (canvas_w - w) / 2, y + (canvas_h - h) / 2),
    }
}
pub struct Layout {
    original: Map<String, Value>,
    pub style: Style,
    pub preview_value: u32,
}
impl Default for Layout {
    fn default() -> Self {
        Self::from_map(Map::new())
    }
}
impl Layout {
    pub fn load(path: &Path) -> Self {
        let mut raw = Vec::new();
        if std::fs::File::open(path)
            .and_then(|f| f.take(128 * 1024 + 1).read_to_end(&mut raw))
            .is_ok()
            && raw.len() <= 128 * 1024
        {
            if let Ok(map) = serde_json::from_slice(&raw) {
                return Self::from_map(map);
            }
        }
        Self::default()
    }
    fn from_map(original: Map<String, Value>) -> Self {
        let mut style = Style::default();
        let coord = |key: &str| {
            original
                .get("overlay_pos")?
                .get(key)?
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .filter(|n| (-100000..=100000).contains(n))
        };
        let custom = coord("x")
            .zip(coord("y"))
            .map(|(x, y)| Anchor::Custom(x, y));
        let explicit = original.get("overlay_anchor").and_then(Value::as_str);
        let anchor = explicit.or_else(|| {
            if custom.is_some() {
                Some("custom")
            } else {
                original.get("overlay_corner").and_then(Value::as_str)
            }
        });
        style.anchor = match anchor {
            Some("center-high") => Anchor::High,
            Some("center-left") => Anchor::Left,
            Some("center") => Anchor::Center,
            Some("center-right") => Anchor::Right,
            Some("center-low") => Anchor::Low,
            Some("top-left") => Anchor::TopLeft,
            Some("top-center") => Anchor::TopCenter,
            Some("top-right") => Anchor::TopRight,
            Some("custom") | None => custom.unwrap_or_default(),
            _ => Anchor::Low,
        };
        style.opacity = original
            .get("overlay_opacity")
            .and_then(Value::as_u64)
            .unwrap_or(100)
            .clamp(10, 100) as u8;
        style.font_px = match original.get("overlay_text_size").and_then(Value::as_str) {
            Some("small") => 20,
            Some("large") => 35,
            _ => 27,
        };
        fn color(value: Option<&Value>, default: [u8; 3]) -> [u8; 3] {
            value
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
                .unwrap_or(default)
        }
        style.low = color(original.get("alert_color_low"), style.low);
        style.empty = color(original.get("alert_color_empty"), style.empty);
        let preview_value = original
            .get("low_threshold_value")
            .and_then(Value::as_u64)
            .unwrap_or(25)
            .min(99999) as u32;
        Self {
            original,
            style,
            preview_value,
        }
    }
    pub fn save_anchor(&mut self, path: &Path, anchor: Anchor) -> std::io::Result<()> {
        let mut next = self.original.clone();
        next.insert("overlay_anchor".into(), anchor.key().into());
        next.insert("overlay_corner".into(), anchor.key().into());
        next.insert(
            "overlay_pos".into(),
            match anchor {
                Anchor::Custom(x, y) => serde_json::json!({"x":x,"y":y}),
                _ => Value::Null,
            },
        );
        let folder = path.parent().unwrap_or(Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer_pretty(&mut temp, &next)?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        self.original = next;
        self.style.anchor = anchor;
        Ok(())
    }
}
