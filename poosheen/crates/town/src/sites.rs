//! Where settlements lie. Every piece of land draws whether one is founded there, the more readily the
//! better some kind of settlement likes it; then each keeps its distance from those founded before it.

use crate::{Settings, Site, ground::Ground, par};
use content::settle::{Sense, Settlement};
use content::{Content, Tag, Wanted};
use core_::{Form, Point, Rng};
use land::Land;
use std::collections::BTreeSet;

/// Tiles along a piece.
const PIECE: i32 = 4;
/// Pieces looked at around one.
const LOOK: i32 = 4;
/// Tiles of land for each settlement that is thought of.
const LAND: f64 = 5200.0;

/// A map of pieces.
struct Pieces {
    w: i32,
    h: i32,
    /// Share of dry floor, and its level.
    floor: Vec<f32>,
    level: Vec<i8>,
    cliff: Vec<f32>,
    /// Pieces to the nearest fresh water, sea and river.
    fresh: Vec<f32>,
    sea: Vec<f32>,
    river: Vec<f32>,
}

fn far(w: i32, h: i32, from: impl Fn(usize) -> bool) -> Vec<f32> {
    let mut d: Vec<f32> = (0..(w * h) as usize)
        .map(|i| if from(i) { 0.0 } else { 1e6 })
        .collect();
    for back in [false, true] {
        for k in 0..w * h {
            let i = if back { w * h - 1 - k } else { k };
            let (x, y) = (i % w, i / w);
            let s = if back { 1 } else { -1 };
            for (dx, dy, c) in [(s, 0, 1.0), (0, s, 1.0), (s, s, 1.41), (-s, s, 1.41)] {
                let (a, b) = (x + dx, y + dy);
                if a >= 0 && b >= 0 && a < w && b < h {
                    let v = d[(b * w + a) as usize] + c;
                    if v < d[i as usize] {
                        d[i as usize] = v;
                    }
                }
            }
        }
    }
    d
}

fn pieces(land: &Land) -> Pieces {
    let area = &land.area;
    let (w, h) = (area.w / PIECE, area.h / PIECE);
    let seen = par::map((w * h) as usize, |i| {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let (mut floor, mut cliff, mut wet, mut salt, mut runs) = (0, 0, 0, 0, false);
        let mut levels = [0u8; 256];
        for k in 0..PIECE * PIECE {
            let p = Point::new(x * PIECE + k % PIECE, y * PIECE + k / PIECE);
            let i = area.index(p);
            for (t, c) in area.tiles[i].cells.iter().enumerate() {
                match c.form {
                    Form::Floor => {
                        floor += 1;
                        levels[usize::from(c.level as u8)] += 1;
                    }
                    Form::Wall { .. } => cliff += 1,
                    Form::Liquid { .. } | Form::Fall { .. } => {
                        if area.owner[i][t] == u16::MAX {
                            salt += 1;
                        } else {
                            wet += 1;
                        }
                    }
                    Form::Void => {}
                }
            }
            runs |= area.flow_at(p).is_some();
        }
        let level = (0..256).max_by_key(|l| (levels[*l], 255 - l)).unwrap_or(0) as u8 as i8;
        let all = (4 * PIECE * PIECE) as f32;
        let share = |n: i32| n as f32 / all;
        (share(floor), level, share(cliff), wet > 4, salt > 4, runs)
    });
    Pieces {
        w,
        h,
        floor: seen.iter().map(|s| s.0).collect(),
        level: seen.iter().map(|s| s.1).collect(),
        cliff: seen.iter().map(|s| s.2).collect(),
        fresh: far(w, h, |i| seen[i].3),
        sea: far(w, h, |i| seen[i].4),
        river: far(w, h, |i| seen[i].5),
    }
}

/// What a piece of land is like, by [`Sense`].
struct Like {
    values: [f32; 12],
}

const ORDER: [Sense; 12] = [
    Sense::Water,
    Sense::Coast,
    Sense::Crossing,
    Sense::Shelter,
    Sense::Farmland,
    Sense::Room,
    Sense::View,
    Sense::High,
    Sense::Cliffs,
    Sense::Warm,
    Sense::Wet,
    Sense::Trade,
];

impl Like {
    fn of(land: &Land, m: &Pieces, x: i32, y: i32) -> Self {
        let i = (y * m.w + x) as usize;
        let level = m.level[i];
        let (mut same, mut up, mut down, mut cliff, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for dy in -LOOK..=LOOK {
            for dx in -LOOK..=LOOK {
                let (a, b) = (x + dx, y + dy);
                n += 1.0;
                if a < 0 || b < 0 || a >= m.w || b >= m.h {
                    continue;
                }
                let j = (b * m.w + a) as usize;
                cliff += m.cliff[j];
                let dry = m.floor[j];
                if m.level[j] == level {
                    same += dry;
                } else if m.level[j] > level {
                    up += dry;
                } else {
                    down += dry;
                }
                down += if dry < 0.2 && m.cliff[j] < 0.2 {
                    0.5
                } else {
                    0.0
                };
            }
        }
        let (same, up, down, cliff) = (same / n, up / n, down / n, cliff / n);
        let at = Point::new(x * PIECE + PIECE / 2, y * PIECE + PIECE / 2);
        let (warm, wet) = land.climate.at(at, level);
        let near = |d: f32, by: f32| libm::expf(-(d / by) * (d / by));
        let full = |v: f32| v.clamp(0.0, 1.0);
        Self {
            values: [
                near(m.fresh[i], 4.0),
                near(m.sea[i], 4.0),
                near(m.river[i], 2.5),
                full(2.2 * up),
                full(1.3 * same) * full(2.2 * wet) * full(2.4 * warm),
                full(1.3 * same),
                full(1.8 * down) * f32::from(level > 0),
                full(f32::from(level) / 4.0),
                full(5.0 * cliff),
                warm,
                wet,
                full(land.inland(at) / 40.0),
            ],
        }
    }

    fn sum(&self, likes: &[(Sense, f32)]) -> f32 {
        likes
            .iter()
            .map(|(s, by)| {
                ORDER
                    .iter()
                    .position(|o| o == s)
                    .map_or(0.0, |k| by * (self.values[k] - 0.5))
            })
            .sum()
    }
}

/// The product of the factors of all tags that are there.
pub fn factor<'a>(of: &[(Wanted, f32)], tags: impl Iterator<Item = &'a Tag> + Clone) -> f32 {
    of.iter()
        .filter(|(w, _)| tags.clone().any(|t| t.0 == w.0))
        .map(|f| f.1)
        .product()
}

pub fn find(rng: &Rng, land: &Land, content: &Content, settings: &Settings) -> Vec<Site> {
    let area = &land.area;
    let m = pieces(land);
    let kinds: Vec<_> = content.settlements.iter().map(|(r, _, k)| (r, k)).collect();
    let part = |x: i32, y: i32| {
        let i = area.index(Point::new(x * PIECE + PIECE / 2, y * PIECE + PIECE / 2));
        area.owner[i].iter().copied().find(|o| *o != u16::MAX)
    };
    // How readily each kind is founded on each piece.
    let suits = par::map((m.w * m.h) as usize, |i| {
        let (x, y) = (i as i32 % m.w, i as i32 / m.w);
        let Some(region) = part(x, y).filter(|_| m.floor[i] > 0.8) else {
            return Vec::new();
        };
        let biome = &content.biomes[content::Ref::new(area.regions[usize::from(region)].biome)];
        let like = Like::of(land, &m, x, y);
        // Nobody builds where there is no room at all.
        let room = like.values[5];
        kinds
            .iter()
            .map(|(_, k)| {
                let has = |w: &Wanted| biome.tags.iter().any(|t| t.0 == w.0);
                if !k.only.is_empty() && !k.only.iter().any(has) || room < 0.12 {
                    return 0.0;
                }
                let ruin = if k.ruin.is_some() {
                    settings.ruins
                } else {
                    1.0
                };
                f64::from(k.weight * ruin * factor(&k.country, biome.tags.iter()))
                    * f64::from(libm::expf(like.sum(&k.likes)))
            })
            .collect()
    });
    let mut dry = 0.0;
    let mut all = 0.0;
    for (i, s) in suits.iter().enumerate() {
        dry += f64::from(m.floor[i]);
        all += s.iter().sum::<f64>();
    }
    let founded = f64::from(settings.density) * dry * f64::from(PIECE * PIECE) / LAND;
    // Drawn with a haste: the better the place, the earlier it is taken.
    let mut found: Vec<(f64, i32, i32, usize)> = Vec::new();
    for (i, s) in suits.iter().enumerate() {
        let sum: f64 = s.iter().sum();
        if sum <= 0.0 {
            continue;
        }
        let (x, y) = (i as i32 % m.w, i as i32 / m.w);
        let mut r = rng.at(x, y);
        for _ in 0..r.poisson(founded * sum / all) {
            if let Some(k) = r.weighted(s.iter().copied()) {
                found.push((-libm::log(1.0 - r.unit()) / sum, x, y, k));
            }
        }
    }
    // Somebody lives in every country that has a place for it: when all of these fail, the best of the rest.
    let mut rest: Vec<(f64, i32, i32, usize)> = Vec::new();
    if settings.density > 0.0 {
        for (i, s) in suits.iter().enumerate() {
            let (x, y) = (i as i32 % m.w, i as i32 / m.w);
            let mut r = rng.fork("lone").at(x, y);
            if let Some(k) = r.weighted(s.iter().copied()) {
                let sum: f64 = s.iter().sum();
                rest.push((-libm::log(1.0 - r.unit()) / sum, x, y, k));
            }
        }
    }
    for list in [&mut found, &mut rest] {
        list.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then((a.2, a.1, a.3).cmp(&(b.2, b.1, b.3)))
        });
    }
    let sure = found.len();
    found.extend(rest);
    let mut names = BTreeSet::new();
    let mut out: Vec<Site> = Vec::new();
    for (n, (_, x, y, k)) in found.into_iter().enumerate() {
        if n >= sure && !out.is_empty() {
            break;
        }
        let (kind, k) = kinds[k];
        let mut r = rng.fork("found").at(x, y);
        let Some((at, level)) = middle(land, x, y) else {
            continue;
        };
        let crowded = out.iter().any(|s| {
            let (dx, dy) = (f64::from(s.at.x - at.x), f64::from(s.at.y - at.y));
            let apart = f64::from(content.settlements[s.kind].apart + k.apart) / 2.0;
            let d = libm::sqrt(dx * dx + dy * dy) / apart;
            // Two may grow into each other, but not out of each other.
            d < 0.5 || r.chance(libm::exp(-d * d * d * d))
        });
        if crowded {
            continue;
        }
        let homes = k.homes.0 * settings.size * libm::exp(f64::from(k.homes.1) * r.normal()) as f32;
        // Room for the largest of what its kind is never without: a castle town is no place for half a castle.
        let (mut wide, mut deep) = (9, 7);
        for u in k.has.iter().filter(|h| h.likely >= 1.0) {
            let u = &content.uses[u.what];
            wide = wide.max(i32::from(u.wide.0) + 2);
            deep = deep.max(i32::from(u.deep.0) + 3);
        }
        if !roomy(land, at, level, 120 + 10 * homes as usize, (wide, deep)) {
            continue;
        }
        let region = part(x, y);
        let words = region.map_or(&[][..], |o| {
            let biome = area.regions[usize::from(o)].biome;
            &content.biomes[content::Ref::new(biome)].words
        });
        // Tendencies of a region: those who live in one are about as rich and tidy as each other.
        let home = region.map_or(0, |o| area.regions[usize::from(o)].parent.unwrap_or(o));
        let mut there = rng.fork("country").nth(u64::from(home));
        let mut trait_of = || {
            let v = 0.6 * there.normal() + 0.8 * r.normal();
            (1.0 / (1.0 + libm::exp(-1.2 * v))) as f32
        };
        let (wealth, care) = (trait_of(), trait_of());
        out.push(Site {
            kind,
            name: name(&mut r, k, words, &mut names),
            at,
            level,
            homes: homes.max(1.0),
            region,
            ruin: k
                .ruin
                .map_or(0, |(a, b)| a + r.below(usize::from(b - a) + 1) as u8),
            wealth,
            care,
            seed: r.next_u64(),
        });
    }
    out
}

/// Whether one can walk over so many tiles of level ground close by. A shelf or an islet has no room for people.
fn roomy(land: &Land, at: Point, level: i8, tiles: usize, plot: (i32, i32)) -> bool {
    const FAR: i32 = 16;
    let g = Ground::new(
        &land.area,
        Point::new(at.x - FAR, at.y - FAR),
        2 * FAR,
        2 * FAR,
    );
    let mut seen = vec![false; g.free.len()];
    let mut line: Vec<Point> = vec![at];
    let mut n = 0;
    while let Some(p) = line.pop() {
        let Some(i) = g.index(p) else { continue };
        if seen[i] || g.free[i] != 15 || g.level[i] != level {
            continue;
        }
        seen[i] = true;
        n += 1;
        line.extend(core_::Dir8::CARDINAL.map(|d| p.step(d)));
    }
    // And there must be plots for houses among it, not only strips along a slope.
    let block = |i: usize| {
        let p = g.point(i);
        seen[i]
            && (0..plot.1).all(|y| {
                (0..plot.0).all(|x| {
                    g.index(Point::new(p.x + x, p.y + y))
                        .is_some_and(|j| seen[j])
                })
            })
    };
    // The more a plot asks for, the fewer choices there have to be.
    let choices = 45 * 63 / (plot.0 * plot.1) as usize;
    n >= tiles.min(500) && (0..seen.len()).filter(|i| block(*i)).count() > choices
}

/// The corner in a piece with the most room about it.
fn middle(land: &Land, x: i32, y: i32) -> Option<(Point, i8)> {
    let far = crate::pen::WIDEST as i32 + 1;
    let at = Point::new(x * PIECE - far, y * PIECE - far);
    let g = Ground::new(&land.area, at, PIECE + 2 * far, PIECE + 2 * far);
    (2..=crate::pen::WIDEST as i32).rev().find_map(|wide| {
        (0..PIECE * PIECE).find_map(|k| {
            let p = Point::new(x * PIECE + k % PIECE, y * PIECE + k / PIECE);
            g.fits(p, wide).map(|l| (p, l))
        })
    })
}

fn name(r: &mut Rng, k: &Settlement, words: &[String], used: &mut BTreeSet<String>) -> String {
    let all: Vec<String> = k
        .names
        .iter()
        .flat_map(|n| {
            words.iter().filter_map(move |w| {
                // An ending is only put to a plain word: no "Shepherd'sford" nor "Driftingmouth".
                let grown = !n.ends_with("{}") && !n.contains("{} ");
                let plain = w.chars().all(char::is_alphabetic) && !w.ends_with("ing");
                (plain || !grown).then(|| n.replace("{}", w))
            })
        })
        .filter(|n| !used.contains(n))
        .collect();
    let name = r.pick(&all).cloned().unwrap_or_else(|| {
        (2..)
            .map(|i| format!("{} {i}", k.name))
            .find(|n| !used.contains(n))
            .unwrap_or_default()
    });
    used.insert(name.clone());
    name
}
