//! How a building falls down. What is left always rests on something: roofs on the walls under their eaves,
//! rafters on those walls too, and a tower breaks off as a whole.

use super::form::{Block, SIDES};
use super::{House, Kind, Slab};
use crate::noise::{hash, noise, unit};
use content::RoofForm;

impl House<'_> {
    fn gone(&self) -> f32 {
        f32::from(self.b.ruin) / 100.0
    }

    /// Noise over the ground, 0 to 1. `size` is in tiles.
    fn grain(&self, x: f32, y: f32, size: f32, seed: u32) -> f32 {
        let (u, v) = (x / self.px, y / self.px);
        noise(u, v, size, [64.0; 2], self.b.seed ^ seed)
    }

    /// Whether a tower still has its top. They stand or fall one by one.
    pub fn whole(&self, block: usize) -> bool {
        let k = &self.blocks[block];
        !k.tower || self.gone() * 1.3 < 0.2 + unit(hash(block as i32, 5, self.b.seed), 0)
    }

    /// Share of a ruin's wall left standing at a place, 0 to 1.
    pub fn stands(&self, block: usize, x: f32, y: f32) -> f32 {
        if self.b.ruin == 0 {
            return 1.0;
        }
        let k = &self.blocks[block];
        // As it is on the wall's outer face, so that its broken top is level across its thickness.
        let (side, d) = k.nearest(x, y);
        let (dx, dy) = SIDES[side];
        let (x, y) = (x + dx * d, y + dy * d);
        if k.tower {
            if self.whole(block) {
                return 1.0;
            }
            return (1.0 - self.lost(block, x, y)).max(0.1);
        }
        let n = 1.2 * self.grain(x, y, 1.4, 1) + 0.25 * self.grain(x, y, 0.3, 2);
        (1.62 - self.gone() * (0.5 + n)).clamp(0.12, 1.0)
    }

    /// Share of a broken tower's height that is gone at a place on its walls. It broke along a slant, high on one
    /// side and low on the other, by whole stones.
    fn lost(&self, block: usize, x: f32, y: f32) -> f32 {
        let k = &self.blocks[block];
        let [n, e, s, w] = [0, 2, 4, 6].map(|i| k.sides[i]);
        let half = (e + w) / 2.0;
        let (x, y) = ((x - (e - w) / 2.0) / half, (y - (s - n) / 2.0) / half);
        // Down to one side or the other: a slant toward the viewer would not be seen.
        let id = hash(block as i32, 6, self.b.seed);
        let way = if unit(id, 0) < 0.5 { 1.0 } else { -1.0 };
        let slant = (x * way + 0.35 * y) / 1.35;
        let stone = |v: f32| (v * 4.0).floor() as i32;
        let jag = unit(hash(stone(x), stone(y), id), 1);
        (self.gone() * (0.36 + 0.26 * slant) + 0.11 * jag).clamp(0.0, 0.9)
    }

    /// How high rubble fills a broken tower: a little below the lowest part of its rim.
    fn filled(&self, block: usize) -> f32 {
        let least = 1.0 - (self.gone() * 0.62 + 0.11);
        (self.blocks[block].walls * least - 0.2 * self.px).max(0.0)
    }

    /// Whether the roof of a block still lies over a point.
    fn lies(&self, block: usize, x: f32, y: f32) -> bool {
        let gone = self.gone();
        if !self.whole(block) {
            return false;
        }
        let k = &self.blocks[block];
        let ragged = self.grain(x, y, 0.25, 4);
        if k.tower {
            return self.grain(x, y, 0.7, 3) * 0.8 + ragged * 0.2 > gone * 0.7;
        }
        if matches!(k.roof, RoofForm::Flat { .. }) {
            // The middle of a level roof falls first.
            let (_, d) = k.nearest(x, y);
            let deep = (d / (2.5 * self.px)).min(1.0);
            let n = self.grain(x, y, 1.3, 3) * 0.8 + ragged * 0.2;
            return self.stands(block, x, y) >= 1.0 && n > gone * (0.6 + 0.5 * deep);
        }
        let (side, d, _) = k.slope(x, y);
        let (fx, fy) = foot(side, d, x, y);
        // Broken edges are not straight.
        let (dx, dy) = SIDES[side];
        let off = (self.grain(x, y, 0.4, 6) - 0.5) * 1.6 * d.max(0.0);
        // And at an upright end that end must stand too.
        let (end, verge) = k.verge(x, y);
        let (ex, ey) = foot(end, verge, x, y);
        if self.stands(block, fx - dy * off, fy + dx * off) < 1.0
            || (verge < 0.6 * self.px && self.stands(block, ex, ey) < 1.0)
        {
            return false;
        }
        // It lies up from the eaves as far as its rafters held, and has holes besides.
        let far = 1.45 - gone * (0.6 + 1.3 * self.grain(fx, fy, 0.9, 5)) - 0.12 * ragged;
        d < far * ridge(k) && self.grain(x, y, 0.8, 3) * 0.8 + ragged * 0.2 > (gone * 0.55).min(0.4)
    }

    /// A rafter over a point where the roof is gone. It rests on the wall below it, and goes on to the ridge only
    /// where one from the other side holds against it.
    fn rafter(&self, block: usize, x: i32, y: i32) -> bool {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let k = &self.blocks[block];
        let (side, d, _) = k.slope(fx, fy);
        let along = if side % 4 == 2 { y } else { x };
        let every = (self.px * 0.5) as i32;
        if d < 0.0 || side % 2 == 1 || along.rem_euclid(every) >= (self.px as i32 / 12).max(1) {
            return false;
        }
        let id = hash(along.div_euclid(every), 0, self.b.seed);
        if unit(id, 1) < self.gone() * 0.6 {
            return false;
        }
        let holds = |side: usize| {
            let (fx, fy) = foot(side, k.depth(side, fx, fy), fx, fy);
            self.stands(block, fx, fy) >= 1.0
        };
        let other = (side + 4) % 8;
        let far = if holds(other) {
            1.0
        } else {
            0.15 + 0.35 * unit(id, 2 + side as u32)
        };
        d < far * ridge(k) + 1.0 && holds(side)
    }

    /// What shows of the inside, for a point within the walls of a block.
    pub fn inside(&self, block: usize) -> Slab {
        Slab {
            kind: Kind::Floor,
            block: block as u8,
            low: -1,
            high: if self.whole(block) {
                0
            } else {
                self.filled(block) as i32
            },
        }
    }
}

/// What is left of the roofs of a ruin, by pixels of ground. Whatever hung in the air has fallen.
#[derive(Clone, Default)]
pub struct Left {
    x0: i32,
    y0: i32,
    w: i32,
    /// Bits of [`Left::ROOF`] and [`Left::RAFTER`], those of towers two bits higher.
    over: Vec<u8>,
}

impl Left {
    const ROOF: u8 = 1;
    const RAFTER: u8 = 2;

    pub fn of(house: &House) -> Self {
        if house.b.ruin == 0 {
            return Self::default();
        }
        let px = house.px as i32;
        let edge = house.over as i32 + px / 8 + 2;
        let w = i32::from(house.b.w) * px + 2 * edge;
        let h = i32::from(house.b.h) * px + 2 * edge;
        let mut left = Self {
            x0: -edge,
            y0: -edge,
            w,
            over: vec![0; (w * h) as usize],
        };
        for tower in [false, true] {
            left.layer(house, tower);
        }
        left
    }

    fn layer(&mut self, house: &House, tower: bool) {
        let w = self.w as usize;
        let mut there = vec![0u8; self.over.len()];
        // Where it rests on a wall that still has its full height.
        let mut held: Vec<usize> = Vec::new();
        for (i, t) in there.iter_mut().enumerate() {
            let (x, y) = ((i % w) as i32 + self.x0, (i / w) as i32 + self.y0);
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let Some((block, _)) = house.roof(fx, fy, tower) else {
                continue;
            };
            if house.lies(block, fx, fy) {
                *t = Self::ROOF;
            } else if !matches!(house.blocks[block].roof, RoofForm::Flat { .. })
                && house.whole(block)
                && house.rafter(block, x, y)
            {
                *t = Self::RAFTER;
            } else {
                continue;
            }
            let (_, d) = house.blocks[block].nearest(fx, fy);
            if (0.0..2.0).contains(&d) && house.stands(block, fx, fy) >= 1.0 {
                held.push(i);
            }
        }
        // Scraps are not worth a look, even where they hold.
        let least = (house.px * house.px * 0.3) as usize;
        let mut seen = vec![false; there.len()];
        for start in held {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut part = vec![start];
            let mut next = 0;
            while let Some(i) = part.get(next).copied() {
                next += 1;
                for o in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                    // A roof does not hang on a rafter.
                    let hangs = there[i] == Self::RAFTER && there.get(o) == Some(&Self::ROOF);
                    if there.get(o).is_some_and(|t| *t != 0) && !seen[o] && !hangs {
                        seen[o] = true;
                        part.push(o);
                    }
                }
            }
            let roof = part.iter().filter(|i| there[**i] == Self::ROOF).count();
            for i in part {
                if there[i] == Self::RAFTER || roof >= least {
                    self.over[i] |= there[i] << if tower { 2 } else { 0 };
                }
            }
        }
    }

    fn has(&self, what: u8, tower: bool, x: i32, y: i32) -> bool {
        let (x, y) = (x - self.x0, y - self.y0);
        (0..self.w).contains(&x)
            && y >= 0
            && self
                .over
                .get((y * self.w + x) as usize)
                .is_some_and(|o| o >> if tower { 2 } else { 0 } & what != 0)
    }

    pub fn roof(&self, tower: bool, x: i32, y: i32) -> bool {
        self.has(Self::ROOF, tower, x, y)
    }

    pub fn rafter(&self, tower: bool, x: i32, y: i32) -> bool {
        self.has(Self::RAFTER, tower, x, y)
    }
}

/// The point of a side's wall below a slope.
fn foot(side: usize, d: f32, x: f32, y: f32) -> (f32, f32) {
    let (dx, dy) = SIDES[side];
    (x + dx * d, y + dy * d)
}

/// Pixels from the walls in to the ridge.
fn ridge(k: &Block) -> f32 {
    let (long, deep) = (k.sides[2] + k.sides[6], k.sides[0] + k.sides[4]);
    let across = if k.roof == RoofForm::Gable {
        if k.lengthwise { deep } else { long }
    } else {
        long.min(deep)
    };
    across / 2.0
}
