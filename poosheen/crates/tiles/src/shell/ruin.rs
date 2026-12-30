//! How a building falls down. What is left always rests on something: roofs on the walls under their eaves,
//! rafters on those walls too, and a tower breaks off as a whole.

use super::form::{Block, SIDES};
use super::{House, Kind, Slab};
use crate::noise::{hash, noise, unit};
use content::RoofForm;
use core_::Tri;

/// Tiles across a slab of a level roof.
const SLAB: f32 = 0.5;

/// Which slabs of the level roofs of a ruin have fallen in, those of its towers or those of all else. Whole ones do, so
/// a hole is as jagged as they are large.
struct Slabs {
    wide: i32,
    /// Slabs beyond each side that are known too, where a wall goes on there.
    more: i32,
    fell: Vec<bool>,
}

impl Slabs {
    fn of(house: &House, tower: bool) -> Self {
        let count = |tiles: u8| (f32::from(tiles) / SLAB).ceil() as i32;
        let more = if house.goes() { 2 } else { 0 };
        let (wide, high) = (count(house.b.w) + 2 * more, count(house.b.h) + 2 * more);
        let loose = |x: i32, y: i32| house.loose(tower, x, y);
        let fell = (0..high)
            .flat_map(|y| (0..wide).map(move |x| (x - more, y - more)))
            .map(|(x, y)| {
                // One between two that fell has nothing left to lie on.
                !house.rests(x, y)
                    && (loose(x, y)
                        || (loose(x - 1, y) && loose(x + 1, y))
                        || (!house.in_row(x, y) && loose(x, y - 1) && loose(x, y + 1)))
            })
            .collect();
        Self { wide, more, fell }
    }

    fn fell(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x + self.more, y + self.more);
        (0..self.wide).contains(&x)
            && y >= 0
            && self.fell.get((y * self.wide + x) as usize) == Some(&true)
    }
}

impl House<'_> {
    fn gone(&self) -> f32 {
        f32::from(self.b.ruin) / 100.0
    }

    /// Noise over the ground, 0 to 1. `size` is in tiles.
    fn grain(&self, x: f32, y: f32, size: f32, seed: u32) -> f32 {
        let (u, v) = (x / self.px, y / self.px);
        let own = if self.goes() {
            self.b.family
        } else {
            self.b.seed
        };
        noise(u, v, size, [64.0; 2], own ^ seed)
    }

    /// Whether it is a wall that goes on from piece to piece, which falls down as one.
    fn goes(&self) -> bool {
        !self.b.stands.is_empty() && self.runs()
    }

    /// Whether a slab lies where such a wall climbs a cliff. See [`Self::held`].
    fn rests(&self, sx: i32, sy: i32) -> bool {
        let at = |v: i32| (v as f32 + 0.5) * SLAB * self.px;
        self.held(at(sx), at(sy)) >= 1.0
    }

    /// Share of such a wall that stands at least. Where it climbs a cliff it is filled up with rock below its stair, so
    /// it does not break there. Beside that it falls off by and by.
    fn held(&self, x: f32, y: f32) -> f32 {
        if !self.goes() {
            return 0.0;
        }
        let (s, (tx, ty), beyond) = self.stand_at(x, y);
        let climbs = s.jog != 0 || s.ground[0] != s.ground[1] || s.walk[0] != s.walk[1];
        let (lx, ly) = (x / self.px - tx as f32, y / self.px - ty as f32);
        // How far off that is, in tiles.
        let near = |t: Tri| {
            let (end, off) = match t {
                Tri::N => (0, ly),
                Tri::W => (0, lx),
                Tri::S => (1, 1.0 - ly),
                Tri::E => (1, 1.0 - lx),
            };
            let next = s.next[t as usize][0] != s.walk[end];
            (s.joins & (1 << t as u8) != 0 && next).then_some(off.max(0.0))
        };
        let far = match beyond {
            Some(t) if near(t).is_some() => Some(0.0),
            Some(t) if climbs => Some(match t {
                Tri::N => -ly,
                Tri::W => -lx,
                Tri::S => ly - 1.0,
                Tri::E => lx - 1.0,
            }),
            Some(_) => None,
            None if climbs => Some(0.0),
            None if self.lengthwise(&s) => near(Tri::W)
                .into_iter()
                .chain(near(Tri::E))
                .reduce(f32::min),
            None => near(Tri::N)
                .into_iter()
                .chain(near(Tri::S))
                .reduce(f32::min),
        };
        far.map_or(0.0, |d| (1.02 - 0.9 * d).clamp(0.0, 1.0))
    }

    /// Whether a slab lies on such a wall where that runs along a row, so that those behind and before it are another's.
    fn in_row(&self, sx: i32, sy: i32) -> bool {
        let at = |v: i32| (v as f32 + 0.5) * SLAB * self.px;
        self.goes() && self.lengthwise(&self.stand_at(at(sx), at(sy)).0)
    }

    /// How far a point is from where the noise has it. All pieces of a wall that goes on share theirs, and so do both
    /// tiles of a bit of it that is in two rows.
    fn drift(&self, x: f32, y: f32) -> (f32, f32) {
        if !self.goes() {
            return (0.0, 0.0);
        }
        let (s, ..) = self.stand_at(x, y);
        let up = if self.lengthwise(&s) {
            f32::from(s.up) * self.px
        } else {
            self.ground(x, y) as f32
        };
        let from = (self.b.at.y + i32::from(self.b.level)) as f32;
        (self.b.at.x as f32 * self.px, from * self.px + up)
    }

    /// What the dice of a slab are thrown with.
    fn slab(&self, sx: i32, sy: i32) -> (i32, i32, u32) {
        if !self.goes() {
            return (sx, sy, self.b.seed);
        }
        let each = (1.0 / SLAB) as i32;
        let y = if self.in_row(sx, sy) {
            sy.rem_euclid(each)
        } else {
            sy + self.b.at.y * each
        };
        (sx + self.b.at.x * each, y, self.b.family)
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
        let held = if k.tower { 0.0 } else { self.held(x, y) };
        if held >= 1.0 {
            return 1.0;
        }
        // As it is on the wall's outer face, so that its broken top is level across its thickness.
        let (side, d) = k.nearest(x, y);
        let (dx, dy) = SIDES[side];
        let (off, down) = self.drift(x, y);
        let (x, y) = (x + dx * d, y + dy * d);
        if k.tower {
            if self.whole(block) {
                return 1.0;
            }
            return (1.0 - self.lost(block, x, y)).max(0.1);
        }
        let (x, y) = (x + off, y + down);
        let n = 1.2 * self.grain(x, y, 1.4, 1) + 0.25 * self.grain(x, y, 0.3, 2);
        // What is held up breaks by whole stones too.
        let held = held - 0.3 * self.grain(x, y, 0.3, 2) * f32::from(u8::from(held > 0.0));
        (1.62 - self.gone() * (0.5 + n)).clamp(0.12, 1.0).max(held)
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

    /// Whether a slab of a level roof comes down by itself.
    fn loose(&self, tower: bool, sx: i32, sy: i32) -> bool {
        let s = SLAB * self.px;
        let (x, y) = ((sx as f32 + 0.5) * s, (sy as f32 + 0.5) * s);
        let (block, d) = self.deepest(x, y, tower);
        // Beside the building there is none.
        if d < -0.7 * s {
            return false;
        }
        let holds = |dx: f32, dy: f32| self.stands(block, x + dx * s, y + dy * s) >= 1.0;
        // Those on the wall need all of it below them.
        let corners = [(-0.4, -0.4), (0.4, -0.4), (-0.4, 0.4), (0.4, 0.4)];
        if d < s && !corners.iter().all(|(dx, dy)| holds(*dx, *dy)) {
            return true;
        }
        // Where the wall is broken those next to them follow easily, but not all the way in. Else the middle of a roof
        // falls first.
        let pull = if holds(0.0, 0.0) {
            0.0
        } else {
            (0.75 - 0.3 * d / s).max(0.0)
        };
        let deep = (d / (2.5 * self.px)).clamp(0.0, 1.0);
        let (off, down) = self.drift(x, y);
        let (x, y) = (x + off, y + down);
        let n = self.grain(x, y, 1.3, 3) * 0.8 + self.grain(x, y, 0.25, 4) * 0.2;
        n < self.gone() * (0.6 + 0.5 * deep) + pull
    }

    /// Whether a level roof still lies over a point: its slab has not fallen, and has not broken off there beside one
    /// that has.
    fn level_lies(&self, slabs: &Slabs, tower: bool, x: f32, y: f32) -> bool {
        let s = SLAB * self.px;
        let (sx, sy) = ((x / s).floor(), (y / s).floor());
        let (u, v) = (x / s - sx, y / s - sy);
        let (sx, sy) = (sx as i32, sy as i32);
        if slabs.fell(sx, sy) {
            return false;
        }
        let (block, d) = self.deepest(x, y, tower);
        if d < 0.2 * self.px && self.stands(block, x, y) < 1.0 {
            return false;
        }
        // The nearer neighbour to each side, and how far it is from there, in slabs.
        let (beside, across) = if u < 0.5 { (-1, u) } else { (1, 1.0 - u) };
        let (behind, down) = if v < 0.5 { (-1, v) } else { (1, 1.0 - v) };
        let open = [
            slabs.fell(sx + beside, sy),
            slabs.fell(sx, sy + behind) && !self.in_row(sx, sy),
        ];
        // Each side broke off by some of its own, in teeth.
        let (ix, iy, seed) = self.slab(sx, sy);
        let broke = |way: i32, along: f32| {
            let id = hash(ix, iy, seed ^ (0x51ab + way as u32));
            let back = unit(id, 0);
            0.3 * back * back + 0.13 * unit(id, 1 + (along * 5.0) as u32)
        };
        let corner = hash(2 * ix + beside, 2 * iy + behind, seed ^ 0xc0);
        !(open[0] && across < broke(1 + beside, v)
            || open[1] && down < broke(6 + behind, u)
            || open[0] && open[1] && across + down < 0.25 + 0.45 * unit(corner, 0))
    }

    /// Share of what is over a spot inside that is still roofed, 0 to 1. Light falls into a ruin from above.
    pub fn gloom(&self, tower: bool, x: i32, y: i32) -> f32 {
        if self.b.ruin == 0 {
            return 0.0;
        }
        let far = (0.4 * self.px) as i32;
        let (mut all, mut under) = (0.0, 0.0);
        for (dx, dy) in [(0, 0), (far, 0), (-far, 0), (0, far), (0, -far)] {
            let (x, y) = (x + dx, y + dy);
            if self.deepest(x as f32 + 0.5, y as f32 + 0.5, tower).1 > 0.0 {
                all += 1.0;
                under += f32::from(u8::from(self.roofed(tower, x, y)));
            }
        }
        under / f32::max(all, 1.0)
    }

    /// Whether a point is on the broken edge of a level roof, and not on the one over its walls.
    pub fn broken_rim(&self, tower: bool, edge: bool, x: f32, y: f32) -> bool {
        self.b.ruin > 0 && edge && self.deepest(x, y, tower).1 >= (0.2 * self.px).round()
    }

    /// Whether the roof of a block still lies over a point.
    fn lies(&self, slabs: &Slabs, block: usize, x: f32, y: f32) -> bool {
        let gone = self.gone();
        if !self.whole(block) {
            return false;
        }
        let k = &self.blocks[block];
        if matches!(k.roof, RoofForm::Flat { .. }) {
            return self.level_lies(slabs, k.tower, x, y);
        }
        let ragged = self.grain(x, y, 0.25, 4);
        if k.tower {
            return self.grain(x, y, 0.7, 3) * 0.8 + ragged * 0.2 > gone * 0.7;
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
        // And over what the next pieces draw, which hides some of this one.
        let more = if house.goes() { px } else { 0 };
        let edge = house.over as i32 + px / 8 + 2 + more;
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
        let slabs = Slabs::of(house, tower);
        // Of a wall that goes on no piece sees all of a hole or of what lies there, so each spot has to tell by itself.
        let goes = house.goes();
        let mut there = vec![0u8; self.over.len()];
        // Where it rests on a wall that still has its full height.
        let mut held: Vec<usize> = Vec::new();
        for (i, t) in there.iter_mut().enumerate() {
            let (x, y) = ((i % w) as i32 + self.x0, (i / w) as i32 + self.y0);
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let Some((block, _)) = house.roof(fx, fy, tower) else {
                continue;
            };
            if house.lies(&slabs, block, fx, fy) {
                *t = Self::ROOF;
            } else if !matches!(house.blocks[block].roof, RoofForm::Flat { .. })
                && house.whole(block)
                && house.rafter(block, x, y)
            {
                *t = Self::RAFTER;
            } else {
                continue;
            }
            if goes {
                self.over[i] |= Self::ROOF;
                continue;
            }
            let (_, d) = house.blocks[block].nearest(fx, fy);
            if (0.0..2.0).contains(&d) && house.stands(block, fx, fy) >= 1.0 {
                held.push(i);
            }
        }
        if goes {
            return;
        }
        // Scraps are not worth a look, even where they hold.
        let least = (house.px * house.px * 0.3) as usize;
        // Nor are such holes: they look like something small that lies on the roof.
        close(&mut there, w, least);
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

/// Roofs over all holes of fewer pixels than `least`, in rows of `w`.
fn close(there: &mut [u8], w: usize, least: usize) {
    let mut seen: Vec<bool> = there.iter().map(|t| *t == Left::ROOF).collect();
    for start in 0..there.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut hole = vec![start];
        let mut next = 0;
        while let Some(i) = hole.get(next).copied() {
            next += 1;
            for o in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if seen.get(o) == Some(&false) {
                    seen[o] = true;
                    hole.push(o);
                }
            }
        }
        if hole.len() < least {
            for i in hole {
                there[i] = Left::ROOF;
            }
        }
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

#[cfg(test)]
mod tests {
    use super::super::{Frame, Plan, raster};
    use super::*;
    use content::Content;
    use core_::{Building, Point};

    const PX: i32 = 32;

    /// Castles without towers that lost about a third, and what is left of their roofs.
    fn castles(look: impl Fn(&crate::Tileset, &House, &Left)) {
        let c = Content::embedded().unwrap();
        let mut set = crate::Tileset::new(&c, PX as u16);
        let shell = c.shells.find("castle").unwrap().index;
        set.stock.shells[usize::from(shell)].towers = None;
        for seed in 1..7 {
            let b = Building {
                shell,
                at: Point::default(),
                w: 11,
                h: 7,
                cells: vec![15; 77],
                floors: 1,
                doors: vec![(5, 6)],
                level: 0,
                family: 1,
                seed,
                ruin: 35,
                stands: Vec::new(),
            };
            let blocks = House::masses(&set.stock, &b);
            let left = Left::of(&House::new(&set.stock, &b, blocks.clone()));
            let mut house = House::new(&set.stock, &b, blocks);
            house.left = Some(&left);
            look(&set, &house, &left);
        }
    }

    /// Whole slabs fall out of a level roof: no slit, spike or dot is open, only what is near the middle of a wide hole.
    #[test]
    fn holes_in_level_roofs_are_wide() {
        castles(|_, house, left| {
            let open = |x: i32, y: i32| !left.roof(false, x, y);
            let half = PX * 3 / 16;
            let wide = |x: i32, y: i32| {
                (-half..=half).all(|dy| (-half..=half).all(|dx| open(x + dx, y + dy)))
            };
            let near = PX * 7 / 16;
            let ring = PX / 5 + 1;
            let mut holes = 0;
            for y in ring..7 * PX - ring {
                for x in ring..11 * PX - ring {
                    if !open(x, y) {
                        continue;
                    }
                    holes += 1;
                    assert!(
                        (-near..=near).any(|dy| (-near..=near).any(|dx| wide(x + dx, y + dy))),
                        "a slit at {x}, {y} of {}",
                        house.b.seed
                    );
                }
            }
            assert!(holes > 0, "{} is whole", house.b.seed);
        });
    }

    /// Through a hole one sees how thick the roof is, and the floor under what is left of it lies in the dark.
    #[test]
    fn holes_in_level_roofs_are_deep() {
        castles(|set, house, _| {
            let (mut dark, mut light) = (Vec::new(), Vec::new());
            let mut thick = 0;
            for part in 0..Plan::parts(house.b) {
                let frame = Frame::of(house, i32::from(part));
                for h in raster(house, &frame).iter().flatten() {
                    let (x, y) = (i32::from(h.x), i32::from(h.y));
                    if h.kind == Kind::Roof
                        && house.broken_rim(false, h.edge, x as f32 + 0.5, y as f32 + 0.5)
                    {
                        thick = thick.max(h.under + 1);
                    }
                    if h.kind == Kind::Floor {
                        let step = house.look(&set.stock, h, None, None).0.step;
                        match house.gloom(false, x, y) {
                            g if g >= 1.0 => dark.push(step),
                            g if g <= 0.0 => light.push(step),
                            _ => {}
                        }
                    }
                }
            }
            let seed = house.b.seed;
            assert!(i32::from(thick) >= PX / 6, "{seed}: {thick} thick");
            assert!(!dark.is_empty(), "{seed}: nothing is seen under the roof");
            let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len() as f32;
            assert!(
                light.is_empty() || mean(&dark) + 1.0 < mean(&light),
                "{seed}: {} under the roof, {} under the sky",
                mean(&dark),
                mean(&light)
            );
        });
    }
}
