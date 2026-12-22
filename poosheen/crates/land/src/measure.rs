//! Numbers to judge a land by. Not rules, which [`crate::check`] keeps: how likely its neighbours are,
//! what its rivers are like, and whether its names are its own.

use crate::{End, Land};
use content::{Climate, Content};
use core_::{Area, Form, Point, Tri};
use std::collections::BTreeMap;

/// How far apart the climates are that two biomes like: 0 the same, about 1 where one would wonder.
pub fn unlike(a: &Climate, b: &Climate) -> f32 {
    let (warm, wet) = (a.warm - b.warm, 0.6 * (a.wet - b.wet));
    libm::sqrtf(warm * warm + wet * wet)
}

/// From here on two biomes should have something between them.
pub const UNLIKELY: f32 = 0.77;
/// Snow beside desert.
pub const ABSURD: f32 = 1.1;

/// Where two biomes meet, in sides of triangles.
#[derive(Clone, Copy, Debug, Default)]
pub struct Meeting {
    /// Over level ground.
    pub open: u32,
    /// Over a wall or water.
    pub parted: u32,
    /// One such place on level ground.
    pub at: Point,
}

/// Which biomes meet, by pair, lower number first.
pub fn meetings(area: &Area) -> BTreeMap<(u16, u16), Meeting> {
    let mut out: BTreeMap<(u16, u16), Meeting> = BTreeMap::new();
    let biome = |p: Point, t: Tri| {
        let o = area.owner.get(area.index(p))?[t as usize];
        area.regions.get(o as usize).map(|r| r.biome)
    };
    for y in 0..area.h {
        for x in 0..area.w {
            let p = Point::new(x, y);
            for t in Tri::ALL {
                let Some(a) = biome(p, t) else { continue };
                for (q, u) in t.neighbours(p) {
                    let Some(b) = area.has(q).then(|| biome(q, u)).flatten() else {
                        continue;
                    };
                    if a >= b {
                        continue;
                    }
                    let (Some(c), Some(d)) = (area.cell(p, t), area.cell(q, u)) else {
                        continue;
                    };
                    let m = out.entry((a, b)).or_default();
                    if c.form == Form::Floor && d.form == Form::Floor && c.level == d.level {
                        m.open += 1;
                        m.at = p;
                    } else {
                        m.parted += 1;
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Measure {
    /// Of all borders between biomes on level ground, the share between unlikely neighbours, and
    /// between absurd ones.
    pub unlikely: f32,
    pub absurd: f32,
    /// Tiles of land for each region of a biome of its own.
    pub region: f32,
    pub rivers: usize,
    /// Of the rivers that are no arms of others, those of fewer than 40 tiles.
    pub short: f32,
    /// The usual length, in tiles.
    pub length: f32,
    /// Tiles across at the mouth, on average, and the widest.
    pub mouth: f32,
    pub widest: f32,
    /// Rivers that begin high, in a lake or in another river.
    pub high: f32,
    /// Rivers that begin less than 15 tiles from the sea.
    pub coastal: f32,
    /// Rivers that begin just below a wall they could not climb.
    pub foot: f32,
    /// Rivers that end in another one, and rivers that part from one.
    pub joining: f32,
    pub parting: usize,
    /// Regions whose name ends in a number, and parts.
    pub numbered: usize,
    /// Tiles of the longest river.
    pub longest: f32,
}

pub fn measure(land: &Land, content: &Content) -> Measure {
    let area = &land.area;
    let likes: Vec<Climate> = content.biomes.iter().map(|(_, _, b)| b.likes).collect();
    let (mut all, mut odd, mut absurd) = (0, 0, 0);
    for ((a, b), m) in meetings(area) {
        let (Some(a), Some(b)) = (likes.get(a as usize), likes.get(b as usize)) else {
            continue;
        };
        let far = unlike(a, b);
        all += m.open;
        odd += if far > UNLIKELY { m.open } else { 0 };
        absurd += if far > ABSURD { m.open } else { 0 };
    }
    let owned = area.owner.iter().flatten().filter(|o| **o != u16::MAX);
    let tiles = owned.count() as f32 / 4.0;
    let regions = area.regions.iter().filter(|r| r.parent.is_none()).count();
    let n = land.rivers.len().max(1) as f32;
    let share =
        |f: &dyn Fn(&crate::River) -> bool| land.rivers.iter().filter(|r| f(r)).count() as f32 / n;
    let level = |p: Point| {
        area.tile(p)
            .and_then(|t| t.cells.iter().map(|c| c.level).max())
            .unwrap_or(0)
    };
    // A wall behind the spring, no more than a few tiles away.
    let below = |r: &crate::River| {
        let (p, back) = (r.line[0], r.heading(0).opposite());
        r.from == End::Spring
            && (0..6).any(|i| {
                let (dx, dy) = back.delta();
                area.tile(Point::new(p.x + dx * i, p.y + dy * i))
                    .is_some_and(|t| {
                        t.cells
                            .iter()
                            .any(|c| matches!(c.form, Form::Wall { .. }) && c.level >= level(p))
                    })
            })
    };
    let mut lengths: Vec<usize> = land.rivers.iter().map(|r| r.line.len()).collect();
    lengths.sort_unstable();
    let numbered = |r: &&core_::area::RegionInfo| r.name.ends_with(|c: char| c.is_ascii_digit());
    Measure {
        unlikely: odd as f32 / all.max(1) as f32,
        absurd: absurd as f32 / all.max(1) as f32,
        region: tiles / regions.max(1) as f32,
        rivers: land.rivers.len(),
        short: share(&|r| r.line.len() < 40 && !matches!(r.from, End::River(..))),
        length: lengths.get(lengths.len() / 2).copied().unwrap_or(0) as f32,
        mouth: land
            .rivers
            .iter()
            .map(|r| f32::from(r.width[r.width.len() - 1]))
            .sum::<f32>()
            / n,
        widest: land
            .rivers
            .iter()
            .flat_map(|r| r.width.last())
            .fold(0.0, |a, w| a.max(f32::from(*w))),
        high: share(&|r| r.from != End::Spring || level(r.line[0]) > 0),
        coastal: share(&|r| !matches!(r.from, End::River(..)) && land.inland(r.line[0]) < 15.0),
        foot: share(&below),
        joining: share(&|r| matches!(r.to, End::River(..))),
        parting: land
            .rivers
            .iter()
            .filter(|r| matches!(r.from, End::River(..)))
            .count(),
        numbered: area.regions.iter().filter(numbered).count(),
        longest: lengths.last().copied().unwrap_or(0) as f32,
    }
}
