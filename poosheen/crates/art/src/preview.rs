//! A small shader on the processor: how a baked drawing is meant to look when lit. Pictures of models are
//! judged with it, and the renderer can copy its rules. Everything is decided per pixel from the texel, the
//! palette and the lights, so it translates line by line to a fragment shader.
//!
//! The rules: light moves a pixel along its ramp by whole steps, never by mixing. What lies in shade is
//! tinted purple. A thin cool light from behind picks out the far edges. Shine adds steps where the light
//! would mirror. Then the color of the light tints the result. Lines take their ink and barely react.

use crate::bake::STEP;
use crate::sheet::{Bitmap, Cover, Palette, Texel};
use crate::vec::{add, dot, len, mul, sub, unit};

pub type Rgb = [f32; 3];

/// Light that falls everywhere.
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Toward the sun or moon.
    pub toward: [f32; 3],
    pub sun: f32,
    /// What shade still gets.
    pub fill: f32,
    pub tint: Rgb,
    /// Multiplied into shade.
    pub shade: Rgb,
    /// The cool light from behind.
    pub rim: f32,
}

impl Sky {
    pub const DAY: Self = Self {
        toward: [-0.46, 0.56, 0.69],
        sun: 0.80,
        fill: 0.42,
        tint: [1.0, 1.0, 0.98],
        shade: [0.90, 0.84, 1.04],
        rim: 1.0,
    };
    pub const NIGHT: Self = Self {
        toward: [0.45, 0.25, 0.86],
        sun: 0.45,
        fill: 0.34,
        tint: [0.42, 0.48, 0.86],
        shade: [0.86, 0.80, 1.05],
        rim: 1.0,
    };
}

/// A lamp, in pixels: east, south on the ground, and up.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub at: [f32; 3],
    pub reach: f32,
    pub color: Rgb,
}

/// Steps along the ramp for an amount of light. 0 is flat ground in daylight.
fn band(light: f32) -> f32 {
    match light {
        l if l < 0.46 => -2.0,
        l if l < 0.70 => -1.0,
        l if l < 1.10 => 0.0,
        l if l < 1.19 => 1.0,
        _ => 2.0,
    }
}

/// `at` is where the pixel is in the world, in pixels: east, south on the ground, up.
pub fn lit(t: &Texel, at: [f32; 3], palette: &Palette, sky: &Sky, lamps: &[Lamp]) -> Rgb {
    let row = &palette.rows[usize::from(u16::from_le_bytes(t.ramp))];
    let rgb = |i: usize| -> Rgb { std::array::from_fn(|k| f32::from(row[i][k]) / 255.0) };
    let n = unit(t.normal.map(|v| (f32::from(v) - 128.0) / 127.0));
    let viewer = unit([0.0, 1.0, 1.0]);

    let facing = dot(n, unit(sky.toward)).max(0.0);
    let mut light = sky.fill + sky.sun * facing;
    let mut tint = sky.tint;
    let mirror = |toward: [f32; 3]| dot(n, unit(add(unit(toward), viewer))).max(0.0);
    let mut gleam = mirror(sky.toward) * sky.sun.min(1.0);
    for lamp in lamps {
        let way = sub(lamp.at, at);
        let near = (1.0 - len(way) / lamp.reach).max(0.0);
        // Rings of light, like the bands on the things it falls on.
        let near = (near * 5.0).ceil() / 5.0;
        let falls = near * (0.35 + 0.65 * dot(n, unit(way)).max(0.0));
        light += falls * 0.9;
        gleam = gleam.max(mirror(way) * near);
        tint = add(tint, mul(lamp.color, near * 0.9));
    }
    let tint = tint.map(|v| v.min(1.12));

    if t.cover == Cover::Line {
        let ink = rgb(Palette::STEPS);
        let soft = (light - 0.7).clamp(0.0, 0.5) * 0.35;
        let ink = add(mul(ink, 1.0 - soft), mul(rgb(1), soft));
        return std::array::from_fn(|k| ink[k] * (0.35 + 0.65 * tint[k]));
    }

    let mut step = band(light);
    let shaded = step < 0.0;
    let behind = dot(n, unit([0.62, -0.62, 0.35]));
    let rim = sky.rim > 0.0 && behind > 0.80;
    if rim {
        step = (step + 1.0).max(0.0);
    }
    let shine = f32::from(t.shine) / 255.0;
    let polish = f32::from(t.polish) / 255.0;
    if shine > 0.1 && gleam > 0.86 + 0.11 * polish {
        step += 1.0 + (shine * 2.0).round();
    }
    let last = (Palette::STEPS - 1) as f32;
    let own = f32::from(t.tone) / STEP;
    let i = (own + step).round().clamp(0.0, last) as usize;
    let mut out = rgb(i);
    if rim {
        out = [out[0] * 0.94, out[1] * 1.0, (out[2] * 1.08).min(1.0)];
    } else if shaded {
        out = std::array::from_fn(|k| out[k] * sky.shade[k]);
    }
    let out: Rgb = std::array::from_fn(|k| out[k] * tint[k]);
    let glow = f32::from(t.glow) / 255.0;
    let own = rgb((own + glow).round().clamp(0.0, last) as usize);
    std::array::from_fn(|k| (out[k] + (own[k] - out[k]) * glow).clamp(0.0, 1.0))
}

/// A picture in plain colors.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<Rgb>,
}

impl Canvas {
    pub fn new(w: usize, h: usize, fill: Rgb) -> Self {
        Self {
            w,
            h,
            pixels: vec![fill; w * h],
        }
    }

    fn spot(&mut self, x: i32, y: i32) -> Option<&mut Rgb> {
        let inside = x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h;
        inside.then(|| &mut self.pixels[y as usize * self.w + x as usize])
    }

    /// Lights bare ground the way things are lit.
    pub fn light(&mut self, sky: &Sky, lamps: &[Lamp]) {
        for y in 0..self.h {
            for x in 0..self.w {
                let mut tint = sky.tint;
                for lamp in lamps {
                    let way = sub(lamp.at, [x as f32, y as f32, 0.0]);
                    let near = (1.0 - len(way) / lamp.reach).max(0.0);
                    tint = add(tint, mul(lamp.color, (near * 5.0).ceil() / 5.0 * 0.9));
                }
                let p = &mut self.pixels[y * self.w + x];
                *p = std::array::from_fn(|k| (p[k] * tint[k]).min(1.0));
            }
        }
    }

    /// Puts a drawing's shadow and then the drawing with its pivot at `x`, `y`.
    pub fn put(
        &mut self,
        b: &Bitmap,
        x: i32,
        y: i32,
        palette: &Palette,
        sky: &Sky,
        lamps: &[Lamp],
    ) {
        let (left, up) = (x - b.pivot.x, y - b.pivot.y);
        let each = || {
            (0..i32::from(b.h))
                .flat_map(|j| (0..i32::from(b.w)).map(move |i| (i, j)))
                .filter_map(|(i, j)| Some((i, j, b.get(i, j).filter(|t| t.cover != Cover::None)?)))
        };
        let mut shadow: Vec<(i32, i32)> = each()
            .filter(|(.., t)| t.glow < 128)
            .map(|(i, j, t)| {
                let h = f32::from(t.height);
                (left + i + (h * 0.45) as i32, up + j + (h * 0.72) as i32)
            })
            .collect();
        shadow.sort_unstable();
        shadow.dedup();
        for (i, j) in shadow {
            if let Some(p) = self.spot(i, j) {
                *p = [p[0] * 0.62, p[1] * 0.56, p[2] * 0.80];
            }
        }
        for (i, j, t) in each() {
            let up_px = f32::from(t.height);
            let at = [(left + i) as f32, (up + j) as f32 + up_px, up_px];
            let color = lit(t, at, palette, sky, lamps);
            if let Some(p) = self.spot(left + i, up + j) {
                *p = color;
            }
        }
    }

    /// Enlarged by a whole number, as bytes.
    pub fn bytes(&self, times: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * times * times * 3);
        for y in 0..self.h * times {
            for x in 0..self.w * times {
                let p = self.pixels[y / times * self.w + x / times];
                out.extend(p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
        out
    }
}
