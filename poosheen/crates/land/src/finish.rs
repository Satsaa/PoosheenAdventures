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
use core_::{Area, Form, Rng};

/// The material of some water: a liquid with this tag, or any.
fn liquid(content: &Content, tag: &str) -> Option<u16> {
    let all = || content.materials.iter().filter(|(_, _, m)| m.liquid.is_some());
    all().find(|(_, _, m)| m.tags.iter().any(|t| t.0 == tag)).or_else(|| all().next()).map(|(r, _, _)| r.index)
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
            *v = if frame || inside.has(x as i32, y as i32) { 60_000 } else { 0 };
        }
    });
    for back in [false, true] {
        for j in 0..h {
            for i in 0..w {
                let k = if back { w * h - 1 - (j * w + i) } else { j * w + i };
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
        let near = [(0., 0.), (6., 0.), (-6., 0.), (0., 6.), (0., -6.), (10., 10.), (-10., 10.), (10., -10.), (-10., -10.)];
        let top = near.iter().map(|(dx, dy)| height.at(x + dx, y + dy)).fold(0f32, f32::max);
        (0.35 + 0.33 * top.min(6.0)) * country.depth.at(x, y)
    });
    let (w, h) = (f.w, f.h);
    // Carried out over the water by two sweeps, remembering how far.
    let mut far: Vec<f32> = f.data.iter().map(|v| if *v < 0.0 { 1e9 } else { 0.0 }).collect();
    for back in [false, true] {
        for j in 0..h {
            for i in 0..w {
                let k = if back { w * h - 1 - (j * w + i) } else { j * w + i };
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
                *v = (2.0 * at(i, j) + at(i + 1, j) + at(i.saturating_sub(1), j) + at(i, j + 1) + at(i, j.saturating_sub(1))) / 6.0;
            }
        });
    }
    f
}

pub fn make(rng: &Rng, s: &Settings, content: &Content, area: &mut Area, height: &Field, relief: &Relief, country: &Country, water: &Water) {
    let shore = from_shore(water);
    let steep = steepness(s, height, relief, country);
    let (sea, still, running) = (liquid(content, "sea"), liquid(content, "lake"), liquid(content, "river"));
    let (bed, patch) = (Noise::new(rng.fork("bed")), Noise::new(rng.fork("patch")));
    // Shares of the grounds of each biome, as steps from 0 to 1.
    let grounds: Vec<Vec<(f32, u16)>> = content
        .biomes
        .iter()
        .map(|(_, _, b)| {
            let total: f32 = b.ground.iter().map(|g| g.1).sum();
            let mut sum = 0.0;
            b.ground
                .iter()
                .map(|(m, share)| {
                    sum += share / total.max(1e-6);
                    (sum, m.index)
                })
                .collect()
        })
        .collect();
    let cliffs: Vec<u16> = content.biomes.iter().map(|(_, _, b)| b.cliff.index).collect();
    let cw = area.w as usize + 1;
    let (regions, owners, land) = (&area.regions, &area.owner, &relief.land);
    let deep = |x: i32, y: i32| {
        let d = f32::from(shore[y as usize * cw + x as usize]) / 10.0;
        if d <= 1.0 {
            return 1.0;
        }
        let (fx, fy) = (x as f32, y as f32);
        let n = bed.fbm(fx / 34.0, fy / 34.0, 3);
        let slope = steep.at(fx, fy) * s.water_depth;
        let floor = (5.0 + 14.0 * n) * s.water_depth.max(0.05);
        let v = 1.0 + slope * (d - 1.0) * (0.35 + 0.5 * n);
        // Flattens out toward the floor of the sea.
        1.0 + (floor - 1.0).max(0.0) * (1.0 - libm::expf(-(v - 1.0) / floor.max(1.0)))
    };
    // Grounds come in patches; the noise is mapped so that shares come out about right.
    let ground = |x: i32, y: i32| {
        let n = patch.fbm(x as f32 / 13.0, y as f32 / 13.0, 2);
        (0.5 + (n - 0.5) * 2.1).clamp(0.0, 0.999)
    };
    let w = area.w as usize;
    par::chunks(&mut area.tiles, w, |y, row| {
        let yi = y as i32;
        // Corners of the row above and below, once each.
        let line = |f: &(dyn Fn(i32, i32) -> f32 + Sync), y: i32| (0..cw as i32).map(|x| f(x, y)).collect::<Vec<f32>>();
        let any_wet = row.iter().any(|t| t.cells.iter().any(|c| matches!(c.form, Form::Liquid { .. })));
        let any_land = row.iter().enumerate().any(|(x, _)| land.tile(x as i32, yi) != 0);
        let deeps = any_wet.then(|| (line(&deep, yi), line(&deep, yi + 1)));
        let grounds_at = any_land.then(|| (line(&ground, yi), line(&ground, yi + 1)));
        // The value a triangle gets when shapes are cut from corners: in it when both corners of its
        // side and one more are.
        let cut = |(a, b): &(Vec<f32>, Vec<f32>), x: usize, t: usize| {
            let c = [a[x], a[x + 1], b[x + 1], b[x]];
            c[t].min(c[(t + 1) % 4]).min(c[(t + 2) % 4].max(c[(t + 3) % 4]))
        };
        for (x, tile) in row.iter_mut().enumerate() {
            let own = owners.get(y * w + x).copied().unwrap_or([u16::MAX; 4]);
            for (t, c) in tile.cells.iter_mut().enumerate() {
                let biome = regions.get(own[t] as usize).map(|r| r.biome as usize);
                match &mut c.form {
                    Form::Liquid { depth } => {
                        let v = deeps.as_ref().map_or(1.0, |d| cut(d, x, t));
                        *depth = v.clamp(1.0, 250.0) as u8;
                        let kind = if biome.is_none() { sea } else { still };
                        c.material = kind.unwrap_or(0);
                    }
                    Form::Fall { .. } => c.material = running.unwrap_or(0),
                    Form::Wall { .. } => c.material = biome.and_then(|b| cliffs.get(b)).copied().unwrap_or(0),
                    Form::Floor => {
                        let v = grounds_at.as_ref().map_or(0.0, |g| cut(g, x, t));
                        let set = biome.and_then(|b| grounds.get(b));
                        c.material = set.and_then(|s| s.iter().find(|(top, _)| v < *top).or(s.last())).map_or(0, |g| g.1);
                    }
                    Form::Void => {}
                }
            }
        }
    });
    // Rivers get their own water, up to where they meet lakes or the sea.
    if let Some(m) = running {
        for r in &water.rivers {
            for (p, width) in r.line.iter().zip(&r.width) {
                let far = i32::from(*width) / 2 + 1;
                for y in p.y - far..p.y + far {
                    for x in p.x - far..p.x + far {
                        let q = core_::Point::new(x, y);
                        if water.ponds.tile(x, y) != 0 {
                            continue;
                        }
                        if let Some(i) = area.has(q).then(|| area.index(q)) {
                            for t in 0..4 {
                                if area.owner.get(i).is_some_and(|o| o[t] != u16::MAX) && matches!(area.tiles[i].cells[t].form, Form::Liquid { .. }) {
                                    area.tiles[i].cells[t].material = m;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
