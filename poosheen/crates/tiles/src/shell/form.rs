//! The masses of a building: its footprint taken apart into blocks with eight sides at most, and how high
//! walls and roof stand over any point of it.

use content::{RoofForm, Shell};
use core_::{Building, Tri};

/// Ways a side can look, clockwise from north.
pub const SIDES: [(f32, f32); 8] = {
    const D: f32 = core::f32::consts::FRAC_1_SQRT_2;
    [
        (0.0, -1.0),
        (D, -D),
        (1.0, 0.0),
        (D, D),
        (0.0, 1.0),
        (-D, D),
        (-1.0, 0.0),
        (-D, -D),
    ]
};
pub const N: usize = 0;
pub const E: usize = 2;
pub const SE: usize = 3;
pub const S: usize = 4;
pub const SW: usize = 5;
pub const W: usize = 6;

/// A block: everything within its eight sides. All in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    /// How far each side is from the origin along the way it looks.
    pub sides: [f32; 8],
    /// Which of them are really there. A diagonal that cuts nothing off is not.
    pub real: [bool; 8],
    /// Height of its walls.
    pub walls: f32,
    /// Pixels from its walls in to where its slopes meet.
    pub reach: f32,
    pub roof: RoofForm,
    /// For a gable: whether the ridge runs east.
    pub lengthwise: bool,
    pub tower: bool,
}

impl Block {
    /// Pixels inward from a side, less than 0 outside.
    pub fn depth(&self, side: usize, x: f32, y: f32) -> f32 {
        let (dx, dy) = SIDES[side];
        self.sides[side] - x * dx - y * dy
    }

    /// The nearest side, and how far inward from it the point is.
    pub fn nearest(&self, x: f32, y: f32) -> (usize, f32) {
        self.least(x, y, |_| true)
    }

    fn least(&self, x: f32, y: f32, which: impl Fn(usize) -> bool) -> (usize, f32) {
        (0..8)
            .filter(|k| self.real[*k] && which(*k))
            .map(|k| (k, self.depth(k, x, y)))
            .fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a })
    }

    /// Whether a side of the roof slopes, rather than ending upright.
    pub fn slopes(&self, side: usize) -> bool {
        match self.roof {
            RoofForm::Hip => true,
            RoofForm::Gable => side % 2 == 1 || side.is_multiple_of(4) == self.lengthwise,
            RoofForm::Flat { .. } => false,
        }
    }

    /// The slope that covers a point: its side, how far inward from the wall below its edge, and how much
    /// farther the next slope is, which is little at a ridge.
    pub fn slope(&self, x: f32, y: f32) -> (usize, f32, f32) {
        let (side, d) = self.least(x, y, |k| self.slopes(k));
        let (_, next) = self.least(x, y, |k| self.slopes(k) && k != side);
        (side, d, next - d)
    }

    /// Works out [`Block::reach`].
    fn measured(mut self) -> Self {
        self.reach = (0..4)
            .filter(|k| [*k, k + 4].iter().all(|k| self.real[*k] && self.slopes(*k)))
            .map(|k| (self.sides[k] + self.sides[k + 4]) / 2.0)
            .fold(f32::MAX, f32::min);
        if self.reach == f32::MAX {
            self.reach = 1.0;
        }
        self
    }

    /// How far along its ridge a point is, 0 to 1.
    pub fn along(&self, x: f32, y: f32) -> f32 {
        let (a, b) = if self.lengthwise { (W, E) } else { (N, S) };
        let long = self.sides[a] + self.sides[b];
        (self.depth(a, x, y) / long.max(1.0)).clamp(0.0, 1.0)
    }

    /// Pixels inward from the nearest side the roof does not slope to.
    pub fn verge(&self, x: f32, y: f32) -> (usize, f32) {
        self.least(x, y, |k| !self.slopes(k))
    }

    /// From west to east where a side that looks south stands.
    pub fn run(&self, side: usize) -> (f32, f32) {
        let south = self.sides[S];
        let r2 = core::f32::consts::SQRT_2;
        let west = if self.real[SW] {
            south - self.sides[SW] * r2
        } else {
            -self.sides[W]
        };
        let east = if self.real[SE] {
            self.sides[SE] * r2 - south
        } else {
            self.sides[E]
        };
        match side {
            SE => (east, self.sides[E]),
            SW => (-self.sides[W], west),
            _ => (west, east),
        }
    }
}

/// The blocks of a building, in the order in which they were found: the largest first.
pub fn blocks(b: &Building, shell: &Shell, px: f32, roof: RoofForm, tall: f32) -> Vec<Block> {
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    let mut covered = vec![0u8; (w * h) as usize];
    let mut out = Vec::new();
    let mut all: Vec<[i32; 4]> = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            for y1 in y0 + 1..=h {
                all.extend((x0 + 1..=w).map(|x1| [x0, y0, x1, y1]));
            }
        }
    }
    // First all rectangles whose part of the footprint is itself one block with cut corners, the largest first.
    // Whole rectangles are most of them, and known by counting.
    let mut sums = vec![0u32; ((w + 1) * (h + 1)) as usize];
    let sum = |sums: &[u32], x: i32, y: i32| sums[(y * (w + 1) + x) as usize];
    for (x, y) in tiles([0, 0, w, h]) {
        sums[((y + 1) * (w + 1) + x + 1) as usize] =
            b.cell(x, y).count_ones() + sum(&sums, x, y + 1) + sum(&sums, x + 1, y)
                - sum(&sums, x, y);
    }
    let whole = |[x0, y0, x1, y1]: [i32; 4]| {
        let n = sum(&sums, x1, y1) + sum(&sums, x0, y0) - sum(&sums, x0, y1) - sum(&sums, x1, y0);
        n as i32 == 4 * (x1 - x0) * (y1 - y0)
    };
    let mut found: Vec<_> = all
        .iter()
        .filter_map(|r| {
            if whole(*r) {
                let n = (4 * (r[2] - r[0]) * (r[3] - r[1])) as usize;
                return Some(Found {
                    n,
                    r: *r,
                    sides: square(*r),
                });
            }
            hull(b, *r)
        })
        .collect();
    found.sort_by_key(|f| (core::cmp::Reverse(f.n), f.r));
    // What two cuts leave between them is in none of these: there blocks lie within the footprint, and those
    // come first that lose least by it.
    let mut filled = vec![0u8; (w * h) as usize];
    for f in &found {
        for (x, y, t) in triangles(f.r).filter(|t| f.whole() || inside(&f.sides, *t)) {
            filled[(y * w + x) as usize] |= 1 << t as u8;
        }
    }
    if tiles([0, 0, w, h]).any(|(x, y)| b.cell(x, y) & !filled[(y * w + x) as usize] != 0) {
        let mut rest: Vec<_> = all.iter().filter_map(|r| within(b, *r)).collect();
        rest.sort_by_key(|(lost, f)| (*lost, core::cmp::Reverse(f.n), f.r));
        found.extend(rest.into_iter().map(|(_, f)| f));
    }
    for Found { r, sides, .. } in found {
        let mut new = false;
        for (x, y, t) in triangles(r).filter(|t| inside(&sides, *t)) {
            new |= covered[(y * w + x) as usize] & (1 << t as u8) == 0;
        }
        if !new {
            continue;
        }
        for (x, y, t) in triangles(r).filter(|t| inside(&sides, *t)) {
            covered[(y * w + x) as usize] |= 1 << t as u8;
        }
        let (long, deep) = (r[2] - r[0], r[3] - r[1]);
        let real = real(&sides);
        // With its corners cut a gable would have ends of no use.
        let cut = [1, 3, 5, 7].iter().any(|k| real[*k]);
        let roof = if cut && roof == RoofForm::Gable {
            RoofForm::Hip
        } else {
            roof
        };
        let block = Block {
            reach: 0.0,
            // `sides` counts diagonals in tiles along the axes.
            sides: core::array::from_fn(|k| {
                let d = sides[k] as f32 * px;
                if k % 2 == 1 {
                    // It runs through the middles of pixels. Those are all on the same side of it, whatever is lost in
                    // reckoning: to the north of a block they are its own, to the south they are not.
                    d * core::f32::consts::FRAC_1_SQRT_2 - 0.01 * SIDES[k].1.signum()
                } else {
                    d
                }
            }),
            real,
            walls: tall,
            roof,
            lengthwise: long > deep || (long == deep && b.seed.is_multiple_of(2)),
            tower: false,
        };
        out.push(block.measured());
    }
    if let Some(t) = &shell.towers {
        towers(b, t, px, tall, &mut out);
    }
    out
}

fn tiles([x0, y0, x1, y1]: [i32; 4]) -> impl Iterator<Item = (i32, i32)> {
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

type Triangle = (i32, i32, Tri);

fn triangles(r: [i32; 4]) -> impl Iterator<Item = Triangle> {
    tiles(r).flat_map(|(x, y)| Tri::ALL.map(|t| (x, y, t)))
}

/// A block in a rectangle: its sides in tiles, diagonals counted along the axes, and its number of triangles.
struct Found {
    n: usize,
    r: [i32; 4],
    sides: [i32; 8],
}

impl Found {
    const fn whole(&self) -> bool {
        let [x0, y0, x1, y1] = self.r;
        self.n == (4 * (x1 - x0) * (y1 - y0)) as usize
    }
}

/// The sides of a whole rectangle.
const fn square([x0, y0, x1, y1]: [i32; 4]) -> [i32; 8] {
    [-y0, x1 - y0, x1, x1 + y1, y1, y1 - x0, -x0, -x0 - y0]
}

/// How far a triangle reaches along one of the eight ways, in half tiles, as a middle lies at halves.
fn reach(k: usize, (x, y, t): Triangle) -> i32 {
    let c = |dx: i32, dy: i32| (2 * x + dx, 2 * y + dy);
    let corners = match t {
        Tri::N => [c(0, 0), c(2, 0), c(1, 1)],
        Tri::E => [c(2, 0), c(2, 2), c(1, 1)],
        Tri::S => [c(2, 2), c(0, 2), c(1, 1)],
        Tri::W => [c(0, 2), c(0, 0), c(1, 1)],
    };
    corners.map(|c| along(k, c)).into_iter().max().unwrap_or(0)
}

const fn along(k: usize, (x, y): (i32, i32)) -> i32 {
    match k {
        0 => -y,
        1 => x - y,
        2 => x,
        3 => x + y,
        4 => y,
        5 => y - x,
        6 => -x,
        _ => -x - y,
    }
}

/// Whether a triangle lies within sides given in tiles.
fn inside(sides: &[i32; 8], t: Triangle) -> bool {
    (0..8).all(|k| reach(k, t) <= 2 * sides[k])
}

fn is_there(b: &Building, (x, y, t): Triangle) -> bool {
    b.cell(x, y) & (1 << t as u8) != 0
}

/// The part of the footprint in a rectangle, if it reaches all sides of that and is a block.
fn hull(b: &Building, r: [i32; 4]) -> Option<Found> {
    let mut sides = [i32::MIN; 8];
    let mut n = 0;
    for t in triangles(r).filter(|t| is_there(b, *t)) {
        n += 1;
        for (k, s) in sides.iter_mut().enumerate() {
            *s = (*s).max(reach(k, t));
        }
    }
    let full = n > 0 && [-sides[6], -sides[0], sides[2], sides[4]] == r.map(|v| 2 * v);
    if !full || sides.iter().any(|s| s % 2 != 0) {
        return None;
    }
    let sides = sides.map(|s| s / 2);
    let all = triangles(r).filter(|t| inside(&sides, *t)).count();
    (all == n).then_some(Found { n, r, sides })
}

/// The largest block in a rectangle that lies within the footprint, cutting each corner no more than what is
/// missing near it asks for, and how many triangles of the footprint are lost by that.
fn within(b: &Building, r: [i32; 4]) -> Option<(usize, Found)> {
    let [x0, y0, x1, y1] = r;
    let square = square(r);
    let mut sides = square;
    for t in triangles(r).filter(|t| !is_there(b, *t)) {
        // A side in whole tiles leaves a triangle out when it is short of the farthest point of it.
        let cut = |k: usize| (reach(k, t) - 1).div_euclid(2);
        let k = [1, 3, 5, 7]
            .into_iter()
            .min_by_key(|k| square[*k] - cut(*k))?;
        sides[k] = sides[k].min(cut(k));
    }
    // Cuts that meet leave no side between them.
    let (w, h) = (x1 - x0, y1 - y0);
    let c = |k: usize| square[k] - sides[k];
    if c(7) + c(1) >= w || c(5) + c(3) >= w || c(1) + c(3) > h || c(5) + c(7) > h {
        return None;
    }
    let there = triangles(r).filter(|t| is_there(b, *t)).count();
    let n = triangles(r).filter(|t| inside(&sides, *t)).count();
    Some((there - n, Found { n, r, sides }))
}

/// A diagonal is a side when it cuts the corner of the two beside it.
fn real(s: &[i32; 8]) -> [bool; 8] {
    core::array::from_fn(|k| k % 2 == 0 || s[k] < s[k - 1] + s[(k + 1) % 8])
}

/// Stands towers on the corners where two outer sides meet squarely.
fn towers(b: &Building, t: &content::Towers, px: f32, tall: f32, out: &mut Vec<Block>) {
    let wide = i32::from(t.wide);
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    let mut at: Vec<(i32, i32)> = Vec::new();
    for y in 0..=h {
        for x in 0..=w {
            for (sx, sy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                // Tiles about the map corner: 0 on the side the tower goes to, -1 on the other.
                let step = |way: i32, a: i32| if way > 0 { a } else { -1 - a };
                let tile = |a: i32, c: i32| b.cell(x + step(sx, a), y + step(sy, c));
                let inner = tile(0, 0) == 15;
                let alone = tile(-1, 0) == 0 && tile(0, -1) == 0 && tile(-1, -1) == 0;
                let (x0, y0) = (x.min(x + sx * wide), y.min(y + sy * wide));
                let room = tiles([x0, y0, x0 + wide, y0 + wide]).all(|(x, y)| b.cell(x, y) == 15);
                let apart = at
                    .iter()
                    .all(|(a, c): &(i32, i32)| (a - x0).abs() >= wide || (c - y0).abs() >= wide);
                let id = crate::noise::hash(x, y, b.seed ^ 0x70);
                if inner && alone && room && apart && crate::noise::unit(id, 1) < t.share {
                    at.push((x0, y0));
                }
            }
        }
    }
    // They stand out from the walls a little.
    let out_by = (0.09 * px).round();
    for (x0, y0) in at {
        let (x0, y0) = (x0 as f32 * px - out_by, y0 as f32 * px - out_by);
        let size = wide as f32 * px + 2.0 * out_by;
        let mut sides = [f32::MAX; 8];
        sides[N] = -y0;
        sides[E] = x0 + size;
        sides[S] = y0 + size;
        sides[W] = -x0;
        let block = Block {
            reach: 0.0,
            sides,
            real: [true, false, true, false, true, false, true, false],
            walls: tall + (t.over * px).round(),
            roof: t.roof,
            lengthwise: false,
            tower: true,
        };
        out.push(block.measured());
    }
}
