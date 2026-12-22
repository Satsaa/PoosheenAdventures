//! Warmth and wetness, laid over the rough land. Masses of air a few regions wide: north tends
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
        let sum = self.warm * likes.warm
            + self.wet * likes.wet
            + self.high * likes.high
            + self.rough * likes.rough
            + self.shore * likes.shore;
        let far = [likes.warm, likes.wet, likes.high, likes.rough, likes.shore]
            .iter()
            .map(|v| v * v)
            .sum::<f32>();
        libm::exp(f64::from(3.8 * (sum - 0.5 * far)))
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
    let (belts, seasons) = (n("belts"), n("seasons"));
    let across = 0.36 * s.w.min(s.h) as f32;
    let mass = across.clamp(40.0, 210.0);
    // Masses keep their size, so a wide land would look alike all over. There whole countries lean to
    // one side: the wider the land, the more they decide and the less the masses do.
    let broad = 1.0 - mass / across.max(mass);
    let country = |noise: &Noise, x: f32, y: f32| {
        let (u, v) = (x / (0.75 * across), y / (0.75 * across));
        broad * (noise.fbm(u, v, 3) - 0.5)
    };
    let calm = 1.0 - 0.45 * broad;
    let bent = |x: f32, y: f32| {
        let (u, v) = (x / mass, y / mass);
        (
            u + 0.9 * (bx.fbm(u, v, 2) - 0.5),
            v + 0.9 * (by.fbm(u, v, 2) - 0.5),
        )
    };
    let warm = Field::new(s.w, s.h, PITCH, |_, x, y| {
        let row = ((y / shore.pitch as f32) as usize).min(shore.h);
        let position = 0.4 * (y / s.h as f32) + 0.6 * (north[row] / all) as f32;
        let south = 1.0 / (1.0 + libm::expf(6.0 * (0.5 - position)));
        let (u, v) = bent(x, y);
        0.54 + 0.62 * (south - 0.5)
            + calm * 1.25 * (air.fbm(u, v, 2) - 0.5)
            + 1.3 * country(&belts, x, y)
    });
    let wet = Field::new(s.w, s.h, PITCH, |_, x, y| {
        let (u, v) = bent(x + 900.0, y);
        let sea = libm::expf(-land.inland.at(x, y) / 22.0);
        0.47 + calm * 1.7 * (rain.fbm(1.15 * u, 1.15 * v, 3) - 0.5)
            + 1.9 * country(&seasons, x, y)
            + 0.09 * sea
    });
    Climate { warm, wet }
}
