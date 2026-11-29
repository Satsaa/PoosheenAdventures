//! Port of `demo/src/gen/spatial.ts`: the land shape, what lies outside it, islands.

use indexmap::IndexSet;
use super::neighbours;
use canon::{Canon, I16a, I8a, U8a};
use jsnum::math;
use pcore::rng::{value_noise, Rng};
use pcore::types::Sea;

// ---------------------------------------------------------------- land shape

/// `Side`: `'n' | 'e' | 's' | 'w'`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    N,
    E,
    S,
    W,
}
const SIDES: [Side; 4] = [Side::N, Side::E, Side::S, Side::W];

/// `sea[k]`
pub fn sea_at(sea: &Sea, k: Side) -> bool {
    match k {
        Side::N => sea.n,
        Side::E => sea.e,
        Side::S => sea.s,
        Side::W => sea.w,
    }
}

/// `WorldShape` (how the world meets the edge of the map) is `pcore::types::WorldShape`.
pub use pcore::types::WorldShape;

/// The part of the grid the land may use; everything outside it on a sea side is open water.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

/// `{ n, e, s, w }` distances to the sides of `rect`
fn side_dist(rect: &Rect, x: usize, y: usize, k: Side) -> f64 {
    (match k {
        Side::N => y as i64 - rect.y0 as i64,
        Side::E => rect.x1 as i64 - x as i64,
        Side::S => rect.y1 as i64 - y as i64,
        Side::W => x as i64 - rect.x0 as i64,
    }) as f64
}

pub fn land_mask(seed: u32, gw: usize, gh: usize, count: usize, sea: &Sea, rect: &Rect) -> U8a {
    let total = gw * gh;
    let mut mask = U8a::new(total);
    let rw = rect.x1 - rect.x0 + 1;
    let rh = rect.y1 - rect.y0 + 1;
    let allowed = |s: usize| {
        let (x, y) = (s % gw, s / gw);
        x >= rect.x0 && x <= rect.x1 && y >= rect.y0 && y <= rect.y1
    };
    if count >= rw * rh {
        for s in 0..total {
            if allowed(s) {
                mask[s] = 1;
            }
        }
        return mask;
    }
    let span = |k: Side| (if k == Side::N || k == Side::S { rh } else { rw }) as f64;
    let score = |s: usize| {
        let x = (((s % gw) as f64 - rect.x0 as f64) + 0.5) / rw as f64 - 0.5;
        let y = (((s / gw) as f64 - rect.y0 as f64) + 0.5) / rh as f64 - 0.5;
        let mut v = math::hypot(&[x, y]) * 2.0 + (value_noise(seed, (s % gw) as f64 * 0.37, (s / gw) as f64 * 0.37) - 0.5) * 0.9;
        // where the world goes on beyond the map, the land is drawn toward that edge and reaches it
        for k in SIDES {
            if !sea_at(sea, k) {
                v -= 0.5 * math::max(0.0, 1.0 - side_dist(rect, s % gw, s / gw, k) / (span(k) * 0.5));
            }
        }
        v
    };
    let mut start: i64 = -1;
    let mut start_score = f64::INFINITY;
    for s in 0..total {
        if !allowed(s) {
            continue;
        }
        let v = score(s);
        if v < start_score {
            start_score = v;
            start = s as i64;
        }
    }
    if start < 0 {
        return mask;
    }
    let start = start as usize;
    mask[start] = 1;
    let mut frontier: IndexSet<usize> = neighbours(gw, gh, start).into_iter().filter(|&t| allowed(t)).collect();
    let mut n = 1;
    while n < count && !frontier.is_empty() {
        let mut best: i64 = -1;
        let mut best_score = f64::INFINITY;
        for &s in frontier.iter() {
            let v = score(s);
            if v < best_score {
                best_score = v;
                best = s as i64;
            }
        }
        // (a score is never NaN, so `best` is a screen of the frontier)
        let best = best as usize;
        frontier.shift_remove(&best);
        mask[best] = 1;
        for t in neighbours(gw, gh, best) {
            if mask[t] == 0 && allowed(t) {
                frontier.insert(t);
            }
        }
        n += 1;
    }
    mask
}

/// What lies outside the land (`FILL`).
#[allow(non_snake_case)]
pub mod FILL {
    pub const LAND: i8 = 0;
    pub const OCEAN: i8 = 1;
    pub const RANGE: i8 = 2;
    pub const THICKET: i8 = 3;
    pub const WASTES: i8 = 4;
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Filler {
    pub kind: i8,
    pub screens: Vec<usize>,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Fill {
    /** FILL.* per screen */
    pub kind: I8a,
    /** index into list per screen, -1 on land */
    pub of: I16a,
    pub list: Vec<Filler>,
    /** a name per filler, given once the world's content is known */
    pub names: Option<Vec<String>>,
}

/// Filler regions: every screen that is not land belongs to one. Toward a sea side it is ocean;
/// toward a side where the world continues it is a mountain range, an impenetrable thicket or
/// barren wastes. Connected screens of one kind form one named region.
pub fn fillers(seed: u32, gw: usize, gh: usize, land: &U8a, sea: &Sea, rect: &Rect) -> Fill {
    let total = gw * gh;
    let mut kind = I8a::new(total);
    let mut of = I16a(vec![-1; total]);
    for s in 0..total {
        if land[s] != 0 {
            continue;
        }
        let (x, y) = (s % gw, s / gw);
        // beyond the land's rectangle there is only the sea that was added on that side
        if x < rect.x0 || x > rect.x1 || y < rect.y0 || y > rect.y1 {
            kind[s] = FILL::OCEAN;
            continue;
        }
        let d = |k: Side| side_dist(rect, x, y, k);
        let mut near = Side::N;
        for k in SIDES {
            if d(k) < d(near) || (d(k) == d(near) && sea_at(sea, k) && !sea_at(sea, near)) {
                near = k;
            }
        }
        if sea_at(sea, near) {
            kind[s] = FILL::OCEAN;
        } else {
            let v = value_noise(seed, (s % gw) as f64 * 0.31, (s / gw) as f64 * 0.31);
            kind[s] = if v < 0.5 {
                FILL::RANGE
            } else if v < 0.78 {
                FILL::THICKET
            } else {
                FILL::WASTES
            };
        }
    }
    let mut list: Vec<Filler> = Vec::new();
    for s in 0..total {
        if kind[s] == 0 || of[s] >= 0 {
            continue;
        }
        let mut f = Filler { kind: kind[s], screens: Vec::new() };
        let mut stack = vec![s];
        of[s] = list.len() as i16;
        while let Some(u) = stack.pop() {
            f.screens.push(u);
            for v in neighbours(gw, gh, u) {
                if kind[v] == kind[s] && of[v] < 0 {
                    of[v] = list.len() as i16;
                    stack.push(v);
                }
            }
        }
        list.push(f);
    }
    Fill { kind, of, list, names: None }
}

/// Island regions: blobs of screens taken out of the open sea. An island never touches the
/// mainland, another island or the map edge, not even diagonally, so there is always water to
/// sail all the way round it. Returns the screens of each island that found room.
pub fn carve_islands(rng: &mut Rng, gw: usize, gh: usize, cell: &I16a, fill: &Fill, want: usize, size: usize) -> Vec<Vec<usize>> {
    let total = gw * gh;
    let mut taken = U8a::new(total); // screens of islands placed so far
    let around = |s: usize| -> Vec<i64> {
        let (x, y) = ((s % gw) as i64, (s / gw) as i64);
        let mut out = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                out.push(if nx < 0 || ny < 0 || nx >= gw as i64 || ny >= gh as i64 { -1 } else { ny * gw as i64 + nx });
            }
        }
        out
    };
    // open sea, with open sea (or this same island) on all eight sides
    let free = |taken: &U8a, s: usize, own: &IndexSet<usize>, sea: i16| {
        fill.kind[s] == FILL::OCEAN
            && fill.of[s] == sea
            && cell[s] < 0
            && taken[s] == 0
            && around(s).into_iter().all(|t| {
                t >= 0 && {
                    let t = t as usize;
                    own.contains(&t) || (fill.kind[t] == FILL::OCEAN && cell[t] < 0 && taken[t] == 0)
                }
            })
    };
    let mut islands: Vec<Vec<usize>> = Vec::new();
    let mut tries = 0;
    while tries < want * 30 && islands.len() < want {
        tries += 1;
        let start = rng.int(total);
        let mut own: IndexSet<usize> = IndexSet::new();
        if !free(&taken, start, &own, fill.of[start]) {
            continue;
        }
        let sea = fill.of[start];
        own.insert(start);
        let target = (size as i32 + rng.range(-1, 1)).max(2) as usize;
        let mut grow = 0;
        while grow < 40 && own.len() < target {
            grow += 1;
            let mut options: IndexSet<usize> = IndexSet::new();
            for &s in own.iter() {
                for t in neighbours(gw, gh, s) {
                    if !own.contains(&t) {
                        options.insert(t);
                    }
                }
            }
            let options: Vec<usize> = options.iter().copied().collect();
            if options.is_empty() {
                break;
            }
            // compact shapes: a screen that closes a block is far likelier than one that makes a tail
            let t = *rng.weighted(&options, |&o| math::pow(neighbours(gw, gh, o).into_iter().filter(|u| own.contains(u)).count() as f64, 3.0));
            own.insert(t);
            // every screen of the island must still have water all round after the island grew
            if !own.iter().all(|&s| free(&taken, s, &own, sea)) {
                own.shift_remove(&t);
            }
        }
        if own.len() < 2 {
            continue;
        }
        for &s in own.iter() {
            taken[s] = 1;
        }
        islands.push(own.iter().copied().collect());
    }
    islands
}
