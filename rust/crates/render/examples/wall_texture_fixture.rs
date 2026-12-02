//! Native composer inputs for parity/ts/wall-texture-check.mjs.
use bake::{index::bake_atlas, sheet::AssetSheet};
use canon::serde_json::{json, Value};
use content::T;
use gen::tile_util::{lay_flight, new_dim};
use pcore::types::{DimKind, Dimension};
use render::{
    compose::{build_static, layout},
    terrain::compute_ve,
};
use std::{fs, path::Path};

fn blank(name: &str, kind: DimKind, w: usize, h: usize, ground: u8) -> Dimension {
    let mut dim = new_dim(name, name, kind, w, h, w, h, None);
    dim.ground.fill(ground);
    dim.solid.fill(0);
    dim.cut = Some(canon::U8a::new(w * h));
    dim
}

fn block(dim: &mut Dimension, x: usize, y: usize, ground: u8, elev: i8) {
    let i = y * dim.w + x;
    dim.ground[i] = ground;
    dim.solid[i] = 1;
    dim.elev[i] = elev;
}

// Six consecutive cut tiles per diagonal, joined to straight faces on either side.
fn plateau(d: &mut Dimension, left: usize, level: i8, right: usize, bottom: usize) {
    for y in 2..=bottom {
        for x in 0..=right {
            let from_corner = x.min(right - x) + (y - 2).min(bottom - y);
            if from_corner >= 5 {
                block(d, left + x, y, T::STONE, level);
                if from_corner == 5 {
                    d.cut.as_mut().unwrap()[y * d.w + left + x] = 1;
                }
            }
        }
    }
}

fn stacked() -> Dimension {
    let mut d = blank("stacked", DimKind::Overworld, 30, 28, T::GRASS);
    plateau(&mut d, 2, 3, 25, 24);
    d
}

fn cliffs() -> Dimension {
    let mut d = blank("cliffs", DimKind::Overworld, 40, 20, T::GRASS);
    for y in 2..16 {
        for x in 2..16 {
            if x < 10 || y < 9 {
                block(&mut d, x, y, T::STONE, 2);
            }
        }
    }
    plateau(&mut d, 19, 1, 17, 16);
    let foot = 15 * d.w + 6;
    let flight = lay_flight(&mut d, foot, (0, -1), 2.0, 2.0);
    assert_eq!(flight.len(), 4);
    d
}

fn mixed_wall() -> Dimension {
    let mut d = blank("mixed", DimKind::Overworld, 47, 17, T::GRASS);
    for y in 2usize..=13 {
        for x in 2usize..=17 {
            let from_corner = (x-2).min(17-x)+(y-2).min(13-y);
            if from_corner < 4 { continue; }
            // The outermost row intentionally disagrees with the inner row of the south panel.
            let icy = (x == 5 || (9..=12).contains(&x)) != (y == 13);
            block(&mut d,x,y,if icy { T::SNOW } else { T::STONE },1);
            if from_corner == 4 { d.cut.as_mut().unwrap()[y*d.w+x]=1; }
        }
    }
    // A built corner beside a seam exercises the perpendicular planes of the corner atlas.
    for y in 4..=12 {
        for x in 22..=32 {
            if x<28 || y<8 {
                block(&mut d,x,y,if (x+y)%3==0 { T::SNOW } else { T::STONE },1);
            }
        }
    }

    // Both straight wings of the snow cut touch a stone crest. The entire double join
    // must use the cut's snow atlas; the stone can enter only at its material blend.
    for y in 4..=13 {
        for x in 37..=44 {
            block(&mut d, x, y, T::STONE, 2);
        }
    }
    // At full height this two-storey southeast cut reaches (42,9) from its toe (44,13).
    block(&mut d, 42, 9, T::SNOW, 2);
    d.cut.as_mut().unwrap()[13*d.w+44] = 1;
    d
}

// A sandstone shelf over grass. The four corners have respectively six, one, four
// and seven cut tiles; the southwest run begins after two square rock steps.
fn sandstone() -> Dimension {
    let mut d = blank("sandstone", DimKind::Overworld, 29, 23, T::GRASS);
    for y in 2usize..=20 {
        for x in 2usize..=26 {
            let from_edges = [x-2+y-2, 26-x+y-2, 26-x+20-y, x-2+20-y];
            let radii = [5, 0, 3, 6];
            if from_edges.iter().zip(radii).any(|(&n,r)| n<r) { continue; }
            block(&mut d, x, y, T::SAND, 2);
            let clipped = from_edges.iter().zip(radii).enumerate()
                .any(|(corner, (&n,r))| n==r && (corner!=3 || x>=4));
            if clipped { d.cut.as_mut().unwrap()[y*d.w+x]=1; }
        }
    }
    d
}

fn dungeon() -> Dimension {
    let mut d = blank("dungeon", DimKind::Interior, 13, 11, T::FLOOR);
    for y in 2..9 {
        for x in 2..11 {
            block(&mut d, x, y, T::WALL, 1);
        }
    }
    let foot = 8 * d.w + 6;
    assert_eq!(lay_flight(&mut d, foot, (0, -1), 1.0, 1.0).len(), 1);
    d
}

// The reference comes from the game's terrain model, independent of the triangles and UVs.
fn reference_faces(d: &Dimension, lay: &render::compose::Layout, scale: usize) -> Vec<u8> {
    use shape::shape::{field_of, lows_of, over_info};
    let field = field_of(d);
    let fits = lay.fits.as_ref().unwrap();
    let size=16*scale;
    let mut reference = vec![0; d.w * d.h * size * size * 3];
    for y in 0..d.h {
        for x in 0..d.w {
            let i = y * d.w + x;
            let top = f64::from(lay.lift_px[i]);
            let lows = lows_of(&field, x as i32, y as i32);
            if lows.is_empty() {
                continue;
            }
            for py in 0..size {
                for px in 0..size {
                    let info = over_info(
                        top,
                        &lows,
                        (px as f64 + 0.5) / scale as f64,
                        (py as f64 + 0.5) / scale as f64,
                        f64::from(fits[2 * i]) / 255.0,
                        f64::from(fits[2 * i + 1]) / 255.0,
                    );
                    // Exclude the subpixel transitions at the toe and crown.
                    if info.h - info.low_l < 0.6 || top - info.h < 0.6 {
                        continue;
                    }
                    let j = ((y * size + py) * d.w * size + x * size + px) * 3;
                    reference[j] = info.dir;
                    reference[j + 1] = ((info.h / 16.0 + 1.0) * 40.0).round() as u8;
                    reference[j + 2] = 1 + ((top - info.low_l).atan2(info.run) / std::f64::consts::FRAC_PI_2 * 30.).round() as u8;
                }
            }
        }
    }
    reference
}

// The floor plan determines whether another cut continues the wall on either side of
// the toe. These expectations do not use the wall mesh, its frame picker or its UVs.
fn cut_runs(d: &Dimension) -> Vec<Value> {
    use shape::shape::{corner_direction, levels_in, lift_at};
    let mut out = Vec::new();
    let cuts = d.cut.as_ref().unwrap();
    for (i, &cut) in cuts.iter().enumerate() {
        if cut == 0 { continue; }
        let (sx, sy) = corner_direction(d, i).expect("fixture cut faces two adjacent sides");
        let (x, y) = ((i % d.w) as i32, (i / d.w) as i32);
        let at = |x: i32, y: i32| y as usize * d.w + x as usize;
        let continues = |x: i32, y: i32| {
            let j = at(x, y);
            cuts[j] != 0 && corner_direction(d, j) == Some((sx, sy)) && d.elev[j] == d.elev[i]
        };
        let left = !continues(x - sx, y + sy);
        let right = !continues(x + sx, y - sy);
        let low = lift_at(d, at(x + sx, y)).max(lift_at(d, at(x, y + sy)));
        let levels = levels_in(lift_at(d, i) - low) as u32;
        out.push(json!({"x": x, "y": y, "sx": sx, "sy": sy, "ends": u8::from(left) + 2 * u8::from(right), "levels": levels}));
    }
    out
}

fn capture(dir: &Path, sheet: &AssetSheet, d: Dimension, scale: usize) -> Value {
    let ve = compute_ve(&d);
    let lay = layout(&d, &ve.ve, ve.void_elev);
    let mut lift = vec![0u8; d.w * d.h * 4];
    for (i, dst) in lift.chunks_exact_mut(4).enumerate() {
        dst.copy_from_slice(&[lay.lift_px[i].clamp(0, 255) as u8, lay.kind.as_ref().unwrap()[i], 255, 255]);
    }
    fs::write(dir.join(format!("{}.lift", d.id)), lift).unwrap();
    fs::write(dir.join(format!("{}.ground", d.id)), &d.ground[..]).unwrap();
    fs::write(dir.join(format!("{}.fits", d.id)), &lay.fits.as_ref().unwrap()[..]).unwrap();
    let facets = build_static(&d, &lay, sheet, 23.0, None, None);
    if d.id == "cliffs" {
        // This strip crosses the toe, both ends of a triangle and the crown at a chunk boundary.
        let (x0,y0,x1,y1) = (22.,3.,24.,7.);
        let rect = render::compose::TileRect {x0,y0,x1,y1};
        let chunk = build_static(&d,&lay,sheet,23.,Some(rect),None);
        let reference: Vec<f32> = facets.inst.f[..facets.inst.n*16].chunks_exact(16).filter(|f| {
            let x = f64::from(f[0])/16.;
            let y = (f64::from(f[1])-lay.top)/16.;
            (x0..x1).contains(&x) && (y0..y1).contains(&y)
        }).flatten().copied().collect();
        assert!(chunk.inst.f[..chunk.inst.n*16] == reference,"Chunk changed an angled wall or ground contact");
    }
    fs::write(dir.join(format!("{}.reference", d.id)), reference_faces(&d, &lay,scale)).unwrap();
    let bytes: Vec<_> = facets.inst.f[..facets.inst.n * 16].iter().flat_map(|f| f.to_le_bytes()).collect();
    fs::write(dir.join(format!("{}.instances", d.id)), bytes).unwrap();
    json!({"id": d.id, "w": d.w, "h": d.h, "top": lay.top, "cuts": cut_runs(&d)})
}

fn main() {
    let out = std::env::args_os().nth(1).expect("fixture output directory");
    let dir = Path::new(&out);
    let scale = std::env::args().nth(2).map_or(2, |arg| arg.parse::<usize>().unwrap());
    assert!([1,2,4].contains(&scale));
    let sheet = bake_atlas(scale as f64);
    let scenes = [capture(dir, &sheet, cliffs(),scale), capture(dir, &sheet, stacked(),scale), capture(dir, &sheet, dungeon(),scale), capture(dir,&sheet,mixed_wall(),scale), capture(dir,&sheet,sandstone(),scale)];
    let mut frames = Vec::new();
    for (key, list) in &sheet.frames {
        if key.starts_with("wall:") || key.starts_with("cliff-contact:") || key.starts_with("wb:") || key.starts_with("wc:") {
            for (variant, f) in list.iter().enumerate() {
                frames.push(json!({"key":key, "variant":variant, "x":f.x, "y":f.y, "w":f.w*f.s, "h":f.h*f.s}));
            }
        }
    }
    for (name, data) in [
        ("albedo", &sheet.albedo),
        ("normal", &sheet.normal),
        ("emissive", &sheet.emissive),
        ("top", &sheet.top),
    ] {
        fs::write(dir.join(name), data).unwrap();
    }
    let manifest = json!({
        "scenes": scenes, "w": sheet.w, "h": sheet.h, "scale": scale, "frames": frames,
        "sand": format!("wall:{}", T::SAND), "stairs": format!("wall:{}", T::STAIRS), "stone": format!("wall:{}", T::STONE), "ice": format!("wall:{}", T::SNOW), "brick": format!("wall:{}", T::WALL),
    });
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}
