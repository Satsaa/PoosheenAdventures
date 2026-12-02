//! Height-first terrain experiment. Run with `cargo run -p gen --release --example height_field -- 42 land.ppm`.
//! The picture uses the same cliff surface and cut directions as the game.
use content::T;
use gen::tile_util::new_dim;
use pcore::rng::{child_seed, value_noise, Rng};
use pcore::types::{DimKind, Dimension};
use shape::shape::{face_depth, frozen_field, lift_of, lows_of, over_info, LIFT_PX};
use std::io::{BufWriter, Write};

fn geography(x: f64, y: f64) -> (f64, f64) {
    (1.0 - y, (2.0 * x - 1.0).abs().max((2.0 * y - 1.0).abs()))
}

struct Landscape {
    dim: Dimension,
    sites: Vec<usize>,
}

fn blank(kind: DimKind, w: usize, h: usize) -> Dimension {
    let mut dim = new_dim("height-field", "Height field", kind, w, h, w, h, None);
    dim.ground.fill(if kind == DimKind::Underworld { T::CAVE } else { T::GRASS });
    // Inspect the full slope before assigning walkability, regions or structures.
    dim.solid.fill(1);
    dim.cut = Some(canon::U8a::new(w * h));
    dim
}

struct Terrace {
    level: i8,
    bevel: usize,
    rx: usize,
    ry: usize,
}

impl Terrace {
    fn new(dim: &Dimension, base: i8, level: i8, bevel: usize) -> Self {
        let drop = lift_of(level.into()) - lift_of(base.into());
        let run = |dx, dy| face_depth(dim, dx, dy, drop) as usize;
        // Room for opposing faces, the cut corner, and a flat interior in both axes.
        let rx = run(1, 0) + bevel + 2;
        let ry = run(0, 1).max(run(0, -1)) + bevel + 2;
        Self { level, bevel, rx, ry }
    }

    fn place(&self, dim: &mut Dimension, cx: usize, cy: usize) {
        for y in cy.saturating_sub(self.ry)..=(cy + self.ry).min(dim.h - 1) {
            for x in cx.saturating_sub(self.rx)..=(cx + self.rx).min(dim.w - 1) {
                let from_corner = self.rx - x.abs_diff(cx) + self.ry - y.abs_diff(cy);
                if from_corner >= self.bevel {
                    let i = y * dim.w + x;
                    dim.elev[i] = self.level;
                    dim.cut.as_mut().unwrap()[i] = u8::from(from_corner == self.bevel);
                }
            }
        }
    }
}

struct Uplands {
    terraces: Vec<(usize, usize, Terrace)>,
    sites: Vec<usize>,
    height: usize,
}

// Plan the complete footprint of each ridge first. Each band expands to fit its
// largest cliff and landing, including headlands carrying a second summit.
fn plan_uplands(seed: u32, dim: &Dimension, w: usize) -> Uplands {
    let noise = child_seed(seed, "uplands");
    let mut shape = Rng::new(child_seed(seed, "terraces"));
    let mut plan = Uplands {
        terraces: Vec::new(),
        sites: Vec::new(),
        height: 0,
    };
    for band in 0..4 {
        let mut patches = Vec::new();
        let mut stations = Vec::new();
        for (boundary, outer, inner) in [(0, 4, 43), (w - 1, 211, 173)] {
            let outer = (outer + shape.range(-4, 4)) as usize;
            let inner = (inner + shape.range(-4, 4)) as usize;
            let offset = shape.range(0, 6) as usize;
            let y = band * 46 + 19 + offset;
            let level_at = |x: usize| {
                let (n, e) = geography(x as f64 / (w - 1) as f64, y as f64 / 183.0);
                let relief = value_noise(noise, x as f64 * 0.034, y as f64 * 0.029);
                2 + (3.8 * (relief + 0.38 * n + 0.30 * e - 0.30)).round().max(0.0) as i8
            };
            let (edge_level, inland_level) = (level_at(outer), level_at(inner));
            let joined = edge_level >= inland_level && inland_level > 2 && shape.chance(0.85);
            if joined {
                // Both stations lie on one broad headland. A higher outer summit
                // sits wholly inside it, with room for both drops and a landing.
                let mut headland = Terrace::new(dim, 2, inland_level, shape.range(3, 5) as usize);
                headland.rx += boundary.abs_diff(inner);
                let summit = Terrace::new(dim, inland_level, edge_level, 3);
                if edge_level > inland_level {
                    headland.ry += summit.ry;
                }
                patches.push((boundary, offset, headland));
                if edge_level > inland_level {
                    patches.push((outer, offset, summit));
                }
            } else {
                for (x, level) in [(outer, edge_level), (inner, inland_level)] {
                    if level > 2 {
                        let mut t = Terrace::new(dim, 2, level, shape.range(2, 5) as usize);
                        t.rx += shape.range(0, 4) as usize;
                        patches.push((x, offset, t));
                    }
                }
            }
            stations.extend([(outer, offset), (inner, offset)]);
        }
        let margin = patches.iter().map(|(_, _, t)| t.ry).max().unwrap_or(0) + 2;
        let center = plan.height + margin;
        for (x, offset, t) in patches {
            plan.terraces.push((x, center + offset, t));
        }
        stations.sort_by_key(|&(x, _)| x);
        plan.sites.extend(stations.into_iter().map(|(x, offset)| (center + offset) * w + x));
        plan.height += 2 * margin + 7;
    }
    plan
}

// Independently move each riverbank by at most one tile per row, forming native diagonal cuts.
fn valley(seed: u32, kind: DimKind) -> Landscape {
    let w = 216;
    let plan = plan_uplands(seed, &blank(kind, 1, 1), w);
    let h = plan.height;
    let mut dim = blank(kind, w, h);
    dim.elev.fill(1);
    let mut water = Rng::new(child_seed(seed, "channel"));
    let mut left: i32 = 101;
    let mut right: i32 = 111;
    let mut targets = (left, right);
    let mut remaining = 0;
    let west_terrace = water.range(14, 18);
    let east_terrace = water.range(14, 18);
    let pause = face_depth(&dim, 0, 1, lift_of(1.0)) as i32 + face_depth(&dim, 0, -1, lift_of(1.0)) as i32 + 1;
    let mut bank_sites = Vec::new();
    for y in 0..h {
        if remaining == 0 {
            let center = water.range(98, 118);
            let half = water.range(3, if y + 32 >= h { 16 } else { 11 });
            targets = (center - half, center + half);
            // Leave a flat span between a bend and the next possible reversal.
            remaining = (targets.0 - left).abs().max((targets.1 - right).abs()) + pause + water.range(2, 10);
        }
        remaining -= 1;
        left += (targets.0 - left).signum();
        right += (targets.1 - right).signum();
        let west = (left - west_terrace) as usize;
        let east = (right + east_terrace) as usize;
        if (0..4).any(|band| y == (2 * band + 1) * h / 8) {
            bank_sites.push(y * w + (west + left as usize) / 2);
            bank_sites.push(y * w + (east + right as usize) / 2);
        }
        dim.elev[y * w..=y * w + west].fill(2);
        dim.elev[y * w + east..(y + 1) * w].fill(2);
        dim.cut.as_mut().unwrap()[y * w + west] = 1;
        dim.cut.as_mut().unwrap()[y * w + east] = 1;
        dim.elev[y * w + left as usize..=y * w + right as usize].fill(0);
        dim.cut.as_mut().unwrap()[y * w + left as usize - 1] = 1;
        dim.cut.as_mut().unwrap()[y * w + right as usize + 1] = 1;
    }

    for (x, y, t) in plan.terraces {
        t.place(&mut dim, x, y);
    }
    let mut sites = plan.sites;
    sites.extend(bank_sites);
    Landscape { dim, sites }
}

// A placement probe. A real destination would enter this lottery only after the solver
// has verified its approach with the items available at that point in the game.
fn late_site(map: &Landscape, seed: u32) -> usize {
    let mut rng = Rng::new(child_seed(seed, "late-site"));
    *rng.weighted(&map.sites, |&i| {
        let (n, e) = geography(
            (i % map.dim.w) as f64 / (map.dim.w - 1) as f64,
            (i / map.dim.w) as f64 / (map.dim.h - 1) as f64,
        );
        (0.65 + 1.6 * n + 1.4 * e).powi(3)
    })
}

fn preview(map: &Landscape, path: &str, site: usize) -> std::io::Result<()> {
    let d = &map.dim;
    let field = frozen_field(d);
    let px = 6;
    let mut file = BufWriter::new(std::fs::File::create(path)?);
    write!(file, "P6\n{} {}\n255\n", d.w * px, d.h * px)?;
    let mut row = vec![0; d.w * px * px * 3];
    for y in 0..d.h {
        for x in 0..d.w {
            let i = y * d.w + x;
            let top = field.lift(i);
            let lows = lows_of(&field, x as i32, y as i32);
            for v in 0..px {
                for u in 0..px {
                    let point = |s| (s as f64 + 0.5) * 16.0 / px as f64;
                    let info = over_info(top, &lows, point(u), point(v), 1.0, 1.0);
                    let z = info.h / LIFT_PX;
                    let color = if i == site {
                        [255, 202, 73]
                    } else if d.elev[i] == 0 {
                        [60, 130, 181]
                    } else if info.h < top - 0.001 {
                        let band = (z * 3.0).rem_euclid(1.0);
                        let light = if band < 0.20 { 0.64 } else { 0.93 };
                        let side = match info.dir {
                            1 | 7 => 0.88,
                            4 | 5 => 0.80,
                            _ => 1.0,
                        };
                        [160.0, 128.0, 82.0].map(|c| (c * light * side) as u8)
                    } else {
                        [65.0 + z * 13.0, 120.0 + z * 9.0, 82.0 + z * 5.0].map(|c| c as u8)
                    };
                    let pos = ((v * d.w + x) * px + u) * 3;
                    row[pos..pos + 3].copy_from_slice(&color);
                }
            }
        }
        file.write_all(&row)?;
    }
    file.flush()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args.next().unwrap_or_else(|| "42".into()).parse()?;
    let path = args.next().unwrap_or_else(|| "height-field.ppm".into());
    let map = valley(seed, DimKind::Overworld);
    let site = late_site(&map, seed);
    preview(&map, &path, site)?;
    println!(
        "seed {seed}, {}×{} tiles, late-site sample ({}, {}), {path}",
        map.dim.w,
        map.dim.h,
        site % map.dim.w,
        site / map.dim.w
    );
    Ok(())
}

#[cfg(test)]
#[path = "height_field/tests.rs"]
mod tests;
