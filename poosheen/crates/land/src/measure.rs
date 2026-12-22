//! Numbers to judge a land by. Not rules, which [`crate::check`] keeps: how likely its neighbours are,
//! what its rivers are like, and whether its names are its own.

use crate::{End, Land, bits::Bits};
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
    /// How straight lines run: rivers, coasts, borders of regions on dry land, and banks of lakes.
    pub ruled: [Ruled; 4],
    /// Of all steps along rivers, those with another river beside them that runs the same way.
    pub parallel: f32,
}

/// How much of some lines could have been drawn with a ruler.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ruled {
    /// Tiles of the longest stretch without any turn.
    pub exact: f32,
    /// Tiles of the longest stretch that stays within a tile of a straight line, of any slant.
    pub longest: f32,
    /// Share of all length in such stretches of 24 tiles and more.
    pub share: f32,
}

/// Judges chains of corners a step apart.
pub fn ruled(lines: &[Vec<Point>]) -> Ruled {
    const LONG: f32 = 24.0;
    let far = |a: Point, b: Point| {
        let (x, y) = ((a.x - b.x) as f32, (a.y - b.y) as f32);
        libm::sqrtf(x * x + y * y)
    };
    let straight = |l: &[Point]| {
        let (a, b) = (l[0], l[l.len() - 1]);
        let long = far(a, b).max(0.5);
        l.iter().all(|p| {
            let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
            cross.abs() as f32 <= long
        })
    };
    let mut out = Ruled::default();
    let (mut all, mut stiff) = (0.0, 0.0);
    for l in lines.iter().filter(|l| l.len() > 1) {
        let mut from = 0;
        for i in 1..l.len() {
            let step = |i: usize| (l[i].x - l[i - 1].x, l[i].y - l[i - 1].y);
            if i > 1 && step(i) != step(i - 1) {
                from = i - 1;
            }
            out.exact = out.exact.max(far(l[from], l[i]));
        }
        // From one end on, every stretch as long as it stays straight.
        let mut from = 0;
        while from + 1 < l.len() {
            let mut to = from + 1;
            while to + 1 < l.len() && straight(&l[from..=to + 1]) {
                to += 1;
            }
            let long = far(l[from], l[to]);
            all += long;
            out.longest = out.longest.max(long);
            stiff += if long >= LONG { long } else { 0.0 };
            from = to;
        }
    }
    out.share = stiff / f32::max(all, 1.0);
    out
}

/// Outlines of all triangles that `inside` says yes to.
fn outlines(area: &Area, inside: impl Fn(Point, Tri) -> bool) -> Vec<Vec<Point>> {
    let mut on = Bits::new(area.w as usize + 1, area.h as usize + 1);
    for y in 0..area.h {
        for x in 0..area.w {
            let p = Point::new(x, y);
            for (t, [a, b]) in Tri::ALL.iter().zip([
                [(0, 0), (1, 0)],
                [(1, 0), (1, 1)],
                [(1, 1), (0, 1)],
                [(0, 1), (0, 0)],
            ]) {
                if inside(p, *t) {
                    on.set(x + a.0, y + a.1);
                    on.set(x + b.0, y + b.1);
                }
            }
        }
    }
    crate::contour::loops(&on)
}

/// Borders between regions, as chains between the places where they fork or end.
fn borders(area: &Area) -> Vec<Vec<Point>> {
    let region = |p: Point, t: Tri| {
        let o = area.owner.get(area.index(p))?[t as usize];
        area.regions.get(o as usize).map(|r| r.parent.unwrap_or(o))
    };
    let dry = |p: Point, t: Tri| {
        area.cell(p, t)
            .is_some_and(|c| !matches!(c.form, Form::Liquid { .. }))
    };
    let mut next: BTreeMap<(i32, i32), Vec<Point>> = BTreeMap::new();
    let mut link = |a: Point, b: Point| {
        next.entry((a.x, a.y)).or_default().push(b);
        next.entry((b.x, b.y)).or_default().push(a);
    };
    for y in 1..area.h {
        for x in 1..area.w {
            let p = Point::new(x, y);
            let differ = |a: (Point, Tri), b: (Point, Tri)| {
                let (m, n) = (region(a.0, a.1), region(b.0, b.1));
                m.is_some() && n.is_some() && m != n && dry(a.0, a.1) && dry(b.0, b.1)
            };
            if differ((p, Tri::N), (Point::new(x, y - 1), Tri::S)) {
                link(p, Point::new(x + 1, y));
            }
            if differ((p, Tri::W), (Point::new(x - 1, y), Tri::E)) {
                link(p, Point::new(x, y + 1));
            }
            // Of a tile cut in two both quarters of a half are alike.
            if differ((p, Tri::N), (p, Tri::W)) && !differ((p, Tri::N), (p, Tri::E)) {
                link(p, Point::new(x + 1, y + 1));
            }
            if differ((p, Tri::N), (p, Tri::E)) && !differ((p, Tri::N), (p, Tri::W)) {
                link(Point::new(x + 1, y), Point::new(x, y + 1));
            }
        }
    }
    let mut out = Vec::new();
    let ends: Vec<(i32, i32)> = next
        .iter()
        .filter(|(_, n)| n.len() != 2)
        .map(|(k, _)| *k)
        .collect();
    let all: Vec<(i32, i32)> = next.keys().copied().collect();
    for start in ends.into_iter().chain(all) {
        while let Some(first) = next.get_mut(&start).and_then(Vec::pop) {
            let mut line = vec![Point::new(start.0, start.1), first];
            loop {
                let (a, b) = (line[line.len() - 2], line[line.len() - 1]);
                let Some(on) = next.get_mut(&(b.x, b.y)) else {
                    break;
                };
                let fork = on.len() != 2;
                if let Some(i) = on.iter().position(|p| *p == a) {
                    on.swap_remove(i);
                }
                match on.pop() {
                    Some(c) if !fork => line.push(c),
                    Some(c) => {
                        on.push(c);
                        break;
                    }
                    None => break,
                }
            }
            out.push(line);
        }
    }
    out
}

/// Of all steps along rivers the share that has another river beside it going the same way.
fn parallel(land: &Land) -> f32 {
    let mut on: std::collections::HashMap<Point, (usize, core_::Dir8)> = Default::default();
    for (n, r) in land.rivers.iter().enumerate() {
        for (i, p) in r.line.iter().enumerate() {
            on.insert(*p, (n, r.heading(i)));
        }
    }
    let (mut all, mut side) = (0, 0);
    for (n, r) in land.rivers.iter().enumerate() {
        for i in 0..r.line.len() {
            let (p, d) = (r.line[i], r.heading(i));
            all += 1;
            let beside = [2, 6].into_iter().any(|t| {
                let (dx, dy) = d.turn(t).delta();
                (4..=22).any(|k| {
                    on.get(&Point::new(p.x + dx * k, p.y + dy * k))
                        .is_some_and(|(m, e)| *m != n && e.apart(d) == 0)
                })
            });
            side += usize::from(beside);
        }
    }
    side as f32 / all.max(1) as f32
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
        ruled: [
            ruled(
                &land
                    .rivers
                    .iter()
                    .map(|r| r.line.clone())
                    .collect::<Vec<_>>(),
            ),
            ruled(&outlines(area, |p, t| {
                area.owner[area.index(p)][t as usize] != u16::MAX
            })),
            ruled(&borders(area)),
            ruled(&outlines(area, |p, t| {
                area.owner[area.index(p)][t as usize] != u16::MAX
                    && area.flow_at(p).is_none()
                    && matches!(area.cell(p, t).map(|c| c.form), Some(Form::Liquid { .. }))
            })),
        ],
        parallel: parallel(land),
    }
}
