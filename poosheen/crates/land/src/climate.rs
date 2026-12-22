//! Warmth and wetness, laid over the rough land. Masses of air many regions wide: north tends
//! colder, counted along the land and not the map, and the sea tends to dampen its shores.

use crate::{
    noise::{Field, Noise},
    rough::Rough,
    settings::Settings,
};
use core_::Rng;

/// What a place is like, each from -1 to 1: what the likes of biomes and parts are held against.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub warm: f32,
    pub wet: f32,
    pub high: f32,
    pub rough: f32,
    pub shore: f32,
}

impl Place {
    /// How much more (or less) readily something is found here than elsewhere: the closer the place comes
    /// to what it likes, the more. What likes extremes is rare in between, what has no likes always 1.
    pub fn suits(&self, likes: &content::Climate) -> f64 {
        libm::exp(f64::from(self.liking(likes)))
    }

    /// The same as a power of e.
    pub fn liking(&self, likes: &content::Climate) -> f32 {
        let sum = self.warm * likes.warm
            + self.wet * likes.wet
            + self.high * likes.high
            + self.rough * likes.rough
            + self.shore * likes.shore;
        let far = [likes.warm, likes.wet, likes.high, likes.rough, likes.shore]
            .iter()
            .map(|v| v * v)
            .sum::<f32>();
        3.8 * (sum - 0.5 * far)
    }
}

/// Climate of the finished land, for any tile.
#[derive(Clone)]
pub struct Climate {
    /// 0 to 1 at sea level.
    pub(crate) warm: Field,
    /// 0 to 1.
    pub(crate) wet: Field,
}

impl Climate {
    /// Warmth and wetness from 0 to 1 at a tile standing on `level`.
    pub fn at(&self, p: core_::Point, level: i8) -> (f32, f32) {
        let (x, y) = (p.x as f32 + 0.5, p.y as f32 + 0.5);
        let warm = self.warm.at(x, y) - 0.045 * f32::from(level);
        (warm.clamp(0.0, 1.0), self.wet.at(x, y).clamp(0.0, 1.0))
    }

    pub(crate) fn place(&self, x: f32, y: f32, level: f32, rough: f32, inland: f32) -> Place {
        let unit = |v: f32| (2.0 * v - 1.0).clamp(-1.0, 1.0);
        Place {
            warm: unit(self.warm.at(x, y) - 0.045 * level),
            wet: unit(self.wet.at(x, y)),
            high: (level / 2.5 - 0.8).clamp(-1.0, 1.0),
            rough: unit(rough),
            shore: 1.0 - 2.0 * (inland / 28.0).min(1.0),
        }
    }
}

pub fn make(rng: &Rng, s: &Settings, land: &Rough) -> Climate {
    const PITCH: i32 = 8;
    let shore = &land.shore;
    // Share of the land lying further north, by row.
    let mut north = vec![0f64; shore.h + 1];
    for j in 0..shore.h {
        let row = &shore.data[j * shore.w..(j + 1) * shore.w];
        north[j + 1] = north[j] + row.iter().filter(|v| **v > 0.0).count() as f64;
    }
    let all = north[shore.h].max(1.0);
    let n = |name: &str| Noise::new(rng.fork(name));
    let (air, rain, bx, by) = (n("air"), n("rain"), n("bend x"), n("bend y"));
    // Masses of air as wide as the land has room for, with smaller and weaker ones inside them, so
    // that the climate never leaps. A wide land holds more climates, a small one leans to its own.
    let span = s.w.min(s.h) as f32;
    let mass = (0.4 * span).max(48.0);
    let sizes = (libm::log2f(mass / 110.0).ceil() as i32).clamp(1, 6) as u32;
    let wide = (span / 360.0).clamp(0.3, 20.0);
    let range = (0.86 * libm::powf(wide, 0.2)).min(1.35);
    let own = 0.09 * libm::powf(wide, -0.7).min(1.4);
    let mut lean = rng.fork("lean");
    let (warmer, wetter) = (own * lean.normal() as f32, own * lean.normal() as f32);
    let bent = |x: f32, y: f32| {
        let (u, v) = (x / mass, y / mass);
        (
            u + 0.8 * (bx.fbm(u, v, 2) - 0.5),
            v + 0.8 * (by.fbm(u, v, 2) - 0.5),
        )
    };
    let warm = Field::new(s.w, s.h, PITCH, |_, x, y| {
        let row = ((y / shore.pitch as f32) as usize).min(shore.h);
        let position = 0.4 * (y / s.h as f32) + 0.6 * (north[row] / all) as f32;
        let south = 1.0 / (1.0 + libm::expf(6.0 * (0.5 - position)));
        let (u, v) = bent(x, y);
        0.53 + warmer + range * (0.62 * (south - 0.5) + 1.3 * (air.fbm(u, v, sizes) - 0.5))
    });
    let wet = Field::new(s.w, s.h, PITCH, |_, x, y| {
        let (u, v) = bent(x + 900.0, y);
        let sea = libm::expf(-land.inland.at(x, y) / 22.0);
        0.47 + wetter + range * 1.7 * (rain.fbm(1.15 * u, 1.15 * v, sizes) - 0.5) + 0.09 * sea
    });
    Climate { warm, wet }
}
