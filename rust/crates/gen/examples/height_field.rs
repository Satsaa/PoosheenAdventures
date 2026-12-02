//! Run with `cargo run -p gen --release --example height_field -- 42 land.ppm`.
use gen::pre_region::{generate, geography, Landscape};
use pcore::rng::{child_seed, Rng};
use pcore::types::DimKind;
use shape::shape::{frozen_field, lows_of, over_info, LIFT_PX};
use std::io::{BufWriter, Write};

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
                    } else if map.rim[i] {
                        [106, 215, 159]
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
    let kind = match args.next().as_deref() {
        None | Some("overworld") => DimKind::Overworld,
        Some("underworld") => DimKind::Underworld,
        Some(_) => return Err("expected overworld or underworld".into()),
    };
    let map = generate(seed, kind);
    let site = late_site(&map, seed);
    preview(&map, &path, site)?;
    let bank = (0..map.dim.w).filter(|&i| map.dim.elev[i] == 1).collect::<Vec<_>>();
    let bed = (0..map.dim.w).find(|&i| map.dim.elev[i] == 0).unwrap();
    println!(
        "bank shelves: west {}, east {}",
        bank.iter().any(|&i| i < bed),
        bank.iter().any(|&i| i > bed)
    );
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
