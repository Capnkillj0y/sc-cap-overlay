//! Tactical Clean lettering using the original bundled Orbitron font.
//! Supersampled masks, subtle highlight and dark outline; premultiplied BGRA for Win32.
use crate::hud::{Alert, Style};
use ab_glyph::{point, Font, FontRef, ScaleFont, VariableFont};

#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}
pub struct Renderer {
    font: FontRef<'static>,
}
impl Renderer {
    pub fn new() -> Self {
        let mut font = FontRef::try_from_slice(include_bytes!("../../assets/Orbitron.ttf"))
            .expect("bundled Orbitron");
        font.set_variation(b"wght", 800.0);
        Self { font }
    }
    pub fn render(&self, alert: Alert, style: Style) -> Bitmap {
        const SCALE: i32 = 3;
        const PAD: i32 = 15;
        let scale = self
            .font
            .pt_to_px_scale(alert.font_px(style) as f32 * SCALE as f32 * 72.0 / 96.0)
            .expect("valid font scale");
        let font = self.font.as_scaled(scale);
        let mut x = 0.0;
        let mut prev = None;
        let glyphs: Vec<_> = alert
            .text()
            .chars()
            .filter_map(|ch| {
                let id = font.glyph_id(ch);
                if let Some(p) = prev {
                    x += font.kern(p, id);
                }
                let g = id.with_scale_and_position(scale, point(x, 0.0));
                x += font.h_advance(id);
                prev = Some(id);
                self.font.outline_glyph(g)
            })
            .collect();
        let min_x = glyphs
            .iter()
            .map(|g| g.px_bounds().min.x as i32)
            .min()
            .unwrap_or(0);
        let min_y = glyphs
            .iter()
            .map(|g| g.px_bounds().min.y as i32)
            .min()
            .unwrap_or(0);
        let max_x = glyphs
            .iter()
            .map(|g| g.px_bounds().max.x as i32)
            .max()
            .unwrap_or(1);
        let max_y = glyphs
            .iter()
            .map(|g| g.px_bounds().max.y as i32)
            .max()
            .unwrap_or(1);
        let width = (max_x - min_x + 2 * PAD + SCALE - 1) / SCALE;
        let height = (max_y - min_y + 2 * PAD + SCALE - 1) / SCALE;
        let sw = (width * SCALE) as usize;
        let sh = (height * SCALE) as usize;
        let mut mask = vec![0u8; sw * sh];
        for g in glyphs {
            let b = g.px_bounds();
            let ox = (b.min.x as i32 - min_x + PAD) as usize;
            let oy = (b.min.y as i32 - min_y + PAD) as usize;
            g.draw(|x, y, v| {
                let i = (oy + y as usize) * sw + ox + x as usize;
                if let Some(pixel) = mask.get_mut(i) {
                    *pixel = (*pixel).max((v.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            });
        }
        // Separable 7-pixel maximum filter, matching the old dark edge width.
        let mut horizontal = vec![0; mask.len()];
        let mut edge = vec![0; mask.len()];
        for y in 0..sh {
            for x in 0..sw {
                horizontal[y * sw + x] = mask
                    [y * sw + x.saturating_sub(3)..=y * sw + (x + 3).min(sw - 1)]
                    .iter()
                    .copied()
                    .max()
                    .unwrap_or(0);
            }
        }
        for y in 0..sh {
            for x in 0..sw {
                edge[y * sw + x] = (y.saturating_sub(3)..=(y + 3).min(sh - 1))
                    .map(|row| horizontal[row * sw + x])
                    .max()
                    .unwrap_or(0);
            }
        }
        let rgb = alert.color(style);
        let mut packed = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let mut sum = [0.0f32; 4];
                for sy in y * 3..y * 3 + 3 {
                    let t = ((sy as f32 - PAD as f32) / ((sh as i32 - 2 * PAD).max(1) as f32))
                        .clamp(0.0, 1.0);
                    let highlight = 0.16 * (1.0 - t);
                    let shade = 1.0 - 0.10 * t;
                    let rgb =
                        rgb.map(|c| (f32::from(c) + (255.0 - f32::from(c)) * highlight) * shade);
                    for sx in x * 3..x * 3 + 3 {
                        let i = sy * sw + sx;
                        let a = f32::from(mask[i]) / 255.0;
                        let dark = f32::from(edge[i]) / 255.0 * (1.0 - a);
                        sum[0] += rgb[2] * a + 10.0 * dark;
                        sum[1] += rgb[1] * a + 7.0 * dark;
                        sum[2] += rgb[0] * a + 4.0 * dark;
                        sum[3] += 255.0 * (a + dark);
                    }
                }
                let i = (y * width as usize + x) * 4;
                for channel in 0..4 {
                    packed[i + channel] = (sum[channel] / 9.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Bitmap {
            width,
            height,
            bgra: packed,
        }
    }
}
impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}
