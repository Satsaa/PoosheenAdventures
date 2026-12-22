//! A first idea of which country lies where, drawn from climate and rough height alone. It bends the
//! land toward that country (mountains get mountainous), and the regions, which are cut from the
//! finished land much later, lean toward it.

use crate::{
    climate::Climate,
    noise::{Field, Noise},
    par,
    rough::Rough,
    settings::Settings,
};
use content::{Content, Shapes};
use core_::Rng;

pub struct Country {
    spacing: f32,
    columns: i32,
    /// Where each stretch has its middle, and its biome. Two more all around than the map needs.
    middles: Vec<(f32, f32, u16)>,
    bend: [Noise; 2],
    /// Blended factors, already weighed by the settings' influence.
    pub hilliness: Field,
    pub water: Field,
    pub rivers: Field,
    pub depth: Field,
}

/// Tiles a region covers on average at size 1.
pub const REGION: f32 = 1500.0;

impl Country {
    fn near(&self, x: f32, y: f32, mut f: impl FnMut(f32, u16)) {
        let (u, v) = (x / self.spacing, y / self.spacing);
        let (u, v) = (
            u + 0.8 * (self.bend[0].fbm(u, v, 2) - 0.5),
            v + 0.8 * (self.bend[1].fbm(u, v, 2) - 0.5),
        );
        let (i, j) = (u.floor() as i32, v.floor() as i32);
        for dj in -2..=2 {
            for di in -2..=2 {
                let k = (j + dj + 3) * self.columns + i + di + 3;
                if let Some((mx, my, b)) = self.middles.get(k.max(0) as usize) {
                    let (dx, dy) = (mx - u, my - v);
                    f(dx * dx + dy * dy, *b);
                }
            }
        }
    }

    /// The biome meant for a place.
    pub fn at(&self, x: f32, y: f32) -> u16 {
        let mut best = (f32::MAX, 0);
        self.near(x, y, |d, b| {
            if d < best.0 {
                best = (d, b);
            }
        });
        best.1
    }
}

pub fn make(rng: &Rng, s: &Settings, content: &Content, land: &Rough, air: &Climate) -> Country {
    let spacing = libm::sqrtf(REGION * s.region_size) * 1.15;
    let columns = (s.w as f32 / spacing) as i32 + 8;
    let rows = (s.h as f32 / spacing) as i32 + 8;
    let sites = rng.fork("middles");
    let middles = par::map((columns * rows) as usize, |k| {
        let (i, j) = (k as i32 % columns - 3, k as i32 / columns - 3);
        let mut r = sites.at(i, j);
        let u = i as f32 + 0.5 + 0.8 * (r.unit() as f32 - 0.5);
        let v = j as f32 + 0.5 + 0.8 * (r.unit() as f32 - 0.5);
        let (x, y) = (u * spacing, v * spacing);
        let place = air.place(
            x,
            y,
            land.height.at(x, y).max(0.0) * 0.62 * s.hilliness,
            land.rugged.at(x, y),
            land.inland.at(x, y),
        );
        let weights = content
            .biomes
            .iter()
            .map(|(_, _, b)| f64::from(b.weight) * place.suits(&b.likes))
            .collect::<Vec<f64>>();
        let b = r.weighted(weights.iter().copied()).unwrap_or(0);
        (u, v, b as u16)
    });
    let blank = Field::new(s.w, s.h, 8, |_, _, _| 1.0);
    let mut c = Country {
        spacing,
        columns,
        middles,
        bend: [Noise::new(rng.fork("x")), Noise::new(rng.fork("y"))],
        hilliness: blank.clone(),
        water: blank.clone(),
        rivers: blank.clone(),
        depth: blank.clone(),
    };
    if content.biomes.is_empty() {
        return c;
    }
    let shapes: Vec<Shapes> = content.biomes.iter().map(|(_, _, b)| b.shapes).collect();
    let width = blank.w;
    let p = blank.pitch as f32;
    let mixed = par::map(blank.data.len(), |k| {
        let (x, y) = ((k % width) as f32 * p, (k / width) as f32 * p);
        let mut nearest = f32::MAX;
        c.near(x, y, |d, _| nearest = nearest.min(d));
        let (mut total, mut sum) = (0.0, [0.0; 4]);
        c.near(x, y, |d, b| {
            let weight = libm::expf(-9.0 * (d - nearest));
            let f = &shapes[b as usize];
            for (a, v) in sum
                .iter_mut()
                .zip([f.hilliness, f.water, f.rivers, f.depth])
            {
                *a += weight * v;
            }
            total += weight;
        });
        sum.map(|v| 1.0 + s.influence * (v / total - 1.0))
    });
    let field = |n: usize| Field {
        data: mixed.iter().map(|m| m[n]).collect(),
        ..blank.clone()
    };
    (c.hilliness, c.water, c.rivers, c.depth) = (field(0), field(1), field(2), field(3));
    c
}

/// The height the land gets: hilliness as set, times what the country makes of it.
pub fn shaped(rng: &Rng, s: &Settings, land: &Rough, country: &Country) -> Field {
    let (crag, side) = (Noise::new(rng.fork("crag")), Noise::new(rng.fork("side")));
    land.height.like(|i, x, y| {
        let z = land.height.data[i];
        if z <= 0.0 || land.inland.data[i] == 0.0 {
            return z;
        }
        let f = country.hilliness.at(x, y);
        // Flat country keeps its low swells and only loses the heights.
        let mut out = z * f;
        if f > 1.0 {
            let ridge = 1.0 - (2.0 * crag.fbm(x / 58.0, y / 46.0, 3) - 1.0).abs() * 2.2;
            let steep = (land.inland.data[i] / 14.0).min(1.0);
            out +=
                (f - 1.0) * steep * (0.2 + 2.9 * ridge.max(0.0) * side.fbm(x / 30.0, y / 30.0, 2));
        }
        // Most land lies on the lowest tiers, broad enough to live on.
        out *= 0.62 * s.hilliness;
        // Heights are endless in principle, but each tier up is harder won than the one before.
        if out > 5.0 {
            5.0 + 6.0 * (1.0 - libm::expf((5.0 - out) / 9.0)) + 0.04 * (out - 5.0)
        } else {
            out
        }
    })
}
