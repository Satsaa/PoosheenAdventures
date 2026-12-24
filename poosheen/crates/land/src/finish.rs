//! What ground, walls and water are made of, and how deep the water is.

use crate::{
    country::Country,
    noise::{Field, Noise},
    par,
    relief::Relief,
    settings::Settings,
    water::Water,
};
use content::Content;
use core_::{Area, Form, Point, Rng};

/// Plain water, or any liquid.
fn plain(content: &Content) -> u16 {
    let any = || {
        content
            .materials
            .iter()
            .find(|(_, _, m)| m.liquid.is_some())
            .map(|(r, _, _)| r)
    };
    content
        .materials
        .find("water")
        .or_else(any)
        .map_or(0, |r| r.index)
}

/// Per tile corner, tiles to the nearest shore, in tenths.
fn from_shore(water: &Water) -> Vec<u16> {
    let (w, h) = (water.wet.w, water.wet.h);
    let inside = water.wet.interior();
    let mut d = vec![0u16; w * h];
    par::chunks(&mut d, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            // The sea goes on beyond the frame.
            let frame = y == 0 || x == 0 || y + 1 == h || x + 1 == w;
            *v = if frame || inside.has(x as i32, y as i32) {
                60_000
            } else {
                0
            };
        }
    });
    for back in [false, true] {
        for j in 0..h {
            for i in 0..w {
                let k = if back {
                    w * h - 1 - (j * w + i)
                } else {
                    j * w + i
                };
                if d[k] == 0 {
                    continue;
                }
                let at = |n: usize| if back { d[k + n] } else { d[k - n] };
                let mut best = d[k];
                if i > 0 {
                    best = best.min(at(1) + 10);
                }
                if j > 0 {
                    best = best.min(at(w) + 10);
                    if i > 0 {
                        best = best.min(at(w + 1) + 14);
                    }
                    if i + 1 < w {
                        best = best.min(at(w - 1) + 14);
                    }
                }
                d[k] = best.min(60_000);
            }
        }
    }
    d
}

/// How steeply the bed falls from the nearest shore: high ground behind it, quick depth before it.
fn steepness(s: &Settings, height: &Field, land: &Relief, country: &Country) -> Field {
    const PITCH: i32 = 4;
    let mut f = Field::new(s.w, s.h, PITCH, |_, x, y| {
        if !land.land.has(x as i32, y as i32) {
            return -1.0;
        }
        // The highest ground within some tiles.
        let near = [
            (0., 0.),
            (6., 0.),
            (-6., 0.),
            (0., 6.),
            (0., -6.),
            (10., 10.),
            (-10., 10.),
            (10., -10.),
            (-10., -10.),
        ];
        let top = near
            .iter()
            .map(|(dx, dy)| height.at(x + dx, y + dy))
            .fold(0f32, f32::max);
        (0.35 + 0.33 * top.min(6.0)) * country.depth.at(x, y)
    });
    let (w, h) = (f.w, f.h);
    // Carried out over the water by two sweeps, remembering how far.
    let mut far: Vec<f32> = f
        .data
        .iter()
        .map(|v| if *v < 0.0 { 1e9 } else { 0.0 })
        .collect();
    for back in [false, true] {
        for j in 0..h {
            for i in 0..w {
                let k = if back {
                    w * h - 1 - (j * w + i)
                } else {
                    j * w + i
                };
                let from = |n: usize| if back { k + n } else { k - n };
                let mut offer = |n: usize, cost: f32| {
                    if far[n] + cost < far[k] {
                        far[k] = far[n] + cost;
                        f.data[k] = f.data[n];
                    }
                };
                if i > 0 {
                    offer(from(1), 1.0);
                }
                if j > 0 {
                    offer(from(w), 1.0);
                    if i > 0 {
                        offer(from(w + 1), 1.41);
                    }
                    if i + 1 < w {
                        offer(from(w - 1), 1.41);
                    }
                }
            }
        }
    }
    for _ in 0..3 {
        let old = f.clone();
        par::chunks(&mut f.data, w, |j, row| {
            for (i, v) in row.iter_mut().enumerate() {
                let at = |i: usize, j: usize| old.data[j.min(h - 1) * w + i.min(w - 1)];
                *v = (2.0 * at(i, j)
                    + at(i + 1, j)
                    + at(i.saturating_sub(1), j)
                    + at(i, j + 1)
                    + at(i, j.saturating_sub(1)))
                    / 6.0;
            }
        });
    }
    f
}

/// Tiles by which the border between two waters strays from that of their regions, at most.
const BEND: f32 = 6.0;

/// The tile and the quarter of it that a quarter of a tile takes its water from.
fn bent(bend: &[Field; 2], wide: usize, [x, y, t]: [usize; 3]) -> Option<(usize, usize, usize)> {
    let (dx, dy) = [(0.0, -0.33), (0.33, 0.0), (0.0, 0.33), (-0.33, 0.0)][t];
    let (x, y) = (x as f32 + 0.5 + dx, y as f32 + 0.5 + dy);
    let [x, y] = [x + bend[0].at(x, y), y + bend[1].at(x, y)];
    if x < 0.0 || y < 0.0 || x as usize >= wide {
        return None;
    }
    let (u, v) = (x.fract() - 0.5, y.fract() - 0.5);
    let t = if u.abs() > v.abs() {
        if u > 0.0 { 1 } else { 3 }
    } else if v > 0.0 {
        2
    } else {
        0
    };
    Some((x as usize, y as usize, t))
}

pub fn make(
    rng: &Rng,
    s: &Settings,
    content: &Content,
    area: &mut Area,
    height: &Field,
    relief: &Relief,
    country: &Country,
    water: &Water,
) {
    let shore = from_shore(water);
    let steep = steepness(s, height, relief, country);
    let clear = plain(content);
    let filled: Vec<u16> = content
        .biomes
        .iter()
        .map(|(_, _, b)| b.water.map_or(clear, |m| m.index))
        .collect();
    let bed = Noise::new(rng.fork("bed"));
    let bed = Field::new(s.w, s.h, 4, |_, x, y| bed.fbm(x / 34.0, y / 34.0, 3));
    // Regions share out open water by whichever land is nearer, often along a straight line for many tiles. Two waters
    // mix, so where one turns into the other wanders to both sides of that.
    let bend = ["bend-x", "bend-y"].map(|name| {
        let n = Noise::new(rng.fork(name));
        Field::new(s.w, s.h, 2, move |_, x, y| {
            (n.fbm(x / 9.0, y / 9.0, 3) - 0.5) * 2.0 * BEND
        })
    });
    // The grounds of each biome: the first is all over, each other has patches of its own on it. From what value of its
    // noise on, so that it takes its share.
    let grounds: Vec<Vec<(f32, u16)>> = content
        .biomes
        .iter()
        .map(|(_, _, b)| {
            let total: f32 = b.ground.iter().map(|g| g.1).sum();
            b.ground
                .iter()
                .map(|(m, share)| (1.0 - share / total.max(1e-6), m.index))
                .collect()
        })
        .collect();
    let cliffs: Vec<u16> = content
        .biomes
        .iter()
        .map(|(_, _, b)| b.cliff.index)
        .collect();
    let cw = area.w as usize + 1;
    let (regions, owners, land) = (&area.regions, &area.owner, &relief.land);
    let deep = |x: i32, y: i32| {
        let d = f32::from(shore[y as usize * cw + x as usize]) / 10.0;
        if d <= 1.0 {
            return 1.0;
        }
        let (fx, fy) = (x as f32, y as f32);
        let n = bed.at(fx, fy);
        let slope = steep.at(fx, fy) * s.water_depth;
        let floor = (5.0 + 14.0 * n) * s.water_depth.max(0.05);
        let v = 1.0 + slope * (d - 1.0) * (0.35 + 0.5 * n);
        // Flattens out toward the floor of the sea.
        1.0 + (floor - 1.0).max(0.0) * (1.0 - libm::expf(-(v - 1.0) / floor.max(1.0)))
    };
    // The noise is mapped so that shares come out about right.
    let most = grounds.iter().map(Vec::len).max().unwrap_or(0);
    let patches: Vec<Noise> = (1..most)
        .map(|i| Noise::new(rng.fork("patch").nth(i as u64)))
        .collect();
    let ground = |patch: &Noise, x: i32, y: i32| {
        let n = patch.fbm(x as f32 / 13.0, y as f32 / 13.0, 2);
        (0.5 + (n - 0.5) * 2.1).clamp(0.0, 0.999)
    };
    let w = area.w as usize;
    par::chunks(&mut area.tiles, w, |y, row| {
        let yi = y as i32;
        // Corners of the row above and below, once each.
        let line = |f: &(dyn Fn(i32, i32) -> f32 + Sync), y: i32| {
            (0..cw as i32).map(|x| f(x, y)).collect::<Vec<f32>>()
        };
        let any_wet = row.iter().any(|t| {
            t.cells
                .iter()
                .any(|c| matches!(c.form, Form::Liquid { .. }))
        });
        let any_land = row
            .iter()
            .enumerate()
            .any(|(x, _)| land.tile(x as i32, yi) != 0);
        let deeps = any_wet.then(|| (line(&deep, yi), line(&deep, yi + 1)));
        let own = |patch| {
            (
                line(&|x, y| ground(patch, x, y), yi),
                line(&|x, y| ground(patch, x, y), yi + 1),
            )
        };
        let grounds_at: Vec<_> = patches.iter().filter(|_| any_land).map(own).collect();
        // The value a triangle gets when shapes are cut from corners: in it when both corners of its
        // side and one more are.
        let cut = |(a, b): &(Vec<f32>, Vec<f32>), x: usize, t: usize| {
            let c = [a[x], a[x + 1], b[x + 1], b[x]];
            c[t].min(c[(t + 1) % 4])
                .min(c[(t + 2) % 4].max(c[(t + 3) % 4]))
        };
        for (x, tile) in row.iter_mut().enumerate() {
            let own = owners.get(y * w + x).copied().unwrap_or([u16::MAX; 4]);
            for (t, c) in tile.cells.iter_mut().enumerate() {
                let biome = regions.get(own[t] as usize).map(|r| r.biome as usize);
                match &mut c.form {
                    Form::Liquid { depth } => {
                        let v = deeps.as_ref().map_or(1.0, |d| cut(d, x, t));
                        *depth = v.clamp(1.0, 250.0) as u8;
                        // From water only. The sea lies in no region, and what flows into it mixes with it too.
                        let of = bent(&bend, w, [x, y, t])
                            .filter(|&(x, y, t)| water.wet.tile(x as i32, y as i32) >> t & 1 == 1)
                            .and_then(|(x, y, t)| Some(owners.get(y * w + x)?[t]))
                            .map_or(biome, |o| regions.get(o as usize).map(|r| r.biome as usize));
                        c.material = of.and_then(|b| filled.get(b)).copied().unwrap_or(clear);
                    }
                    Form::Fall { .. } => c.material = clear,
                    Form::Wall { .. } => {
                        c.material = biome.and_then(|b| cliffs.get(b)).copied().unwrap_or(0)
                    }
                    Form::Floor => {
                        let set = biome.and_then(|b| grounds.get(b)).map_or(&[][..], |s| s);
                        let patch = set
                            .iter()
                            .skip(1)
                            .zip(&grounds_at)
                            .find(|((from, _), at)| cut(at, x, t) >= *from);
                        c.material = patch.map(|p| p.0).or(set.first()).map_or(0, |g| g.1);
                    }
                    Form::Void => {}
                }
            }
        }
    });
    streams(area, water, clear);
}

/// Rivers run: clear water with a direction, up to where they meet a lake or the sea.
fn streams(area: &mut Area, water: &Water, clear: u16) {
    area.flow = vec![None; area.tiles.len()];
    // Where two reach the same tile, the one whose line is nearer.
    let mut near = vec![u16::MAX; area.tiles.len()];
    for r in &water.rivers {
        for (i, (p, width)) in r.line.iter().zip(&r.width).enumerate() {
            let heading = r.heading(i);
            let far = i32::from(*width) / 2 + 2;
            for y in p.y - far..p.y + far {
                for x in p.x - far..p.x + far {
                    let q = Point::new(x, y);
                    if !area.has(q) || water.ponds.tile(x, y) != 0 {
                        continue;
                    }
                    let k = area.index(q);
                    let mut any = false;
                    for (t, c) in area.tiles[k].cells.iter_mut().enumerate() {
                        let owned = area.owner.get(k).is_some_and(|o| o[t] != u16::MAX);
                        if owned && matches!(c.form, Form::Liquid { .. } | Form::Fall { .. }) {
                            c.material = clear;
                            any = true;
                        }
                    }
                    // Doubled, from the middle of the tile to the middle of the river.
                    let odd = i32::from(*width) % 2;
                    let (dx, dy) = (2 * (x - p.x) + 1 - odd, 2 * (y - p.y) + 1 - odd);
                    let off = (dx * dx + dy * dy) as u16;
                    if any && off < near[k] {
                        near[k] = off;
                        area.flow[k] = Some(heading);
                    }
                }
            }
        }
        for f in &r.falls {
            for p in &r.line[f.from as usize..=f.to as usize] {
                let far = i32::from(r.width[f.from as usize]) / 2 + 2;
                for y in p.y - far..p.y + far {
                    for x in p.x - far..p.x + far {
                        let q = Point::new(x, y);
                        if let Some(Form::Fall { flow, .. }) = area.tile(q).and_then(|t| {
                            t.cells
                                .iter()
                                .map(|c| c.form)
                                .find(|c| matches!(c, Form::Fall { .. }))
                        }) {
                            let k = area.index(q);
                            area.flow[k] = Some(flow);
                        }
                    }
                }
            }
        }
    }
    // Two rivers can reach one bay from two sides. Where their currents meet, the water is still.
    let mut still = Vec::new();
    for r in &water.rivers {
        let mouth = r.line.len().saturating_sub(40);
        for p in &r.line[mouth..] {
            let far = i32::from(r.width[r.line.len() - 1]) / 2 + 2;
            for y in p.y - far..p.y + far {
                for x in p.x - far..p.x + far {
                    let q = Point::new(x, y);
                    if let Some(f) = area.flow_at(q)
                        && area.flow_at(q.step(f)) == Some(f.opposite())
                    {
                        still.extend([area.index(q), area.index(q.step(f))]);
                    }
                }
            }
        }
    }
    for k in still {
        area.flow[k] = None;
    }
}
