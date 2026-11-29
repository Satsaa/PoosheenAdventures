//! The per-dimension render.* stages of `parity/ts/render.ts` (`renderWorld`), built the same way.

use bake::parity::{cursor_cv, frames_cv};
use bake::sheet::{AssetSheet, Frame, TILE_PX};
use bake::walls::WallBaker;
use canon::{Canon, F32a, CV, U8a};
use content::GROUND_IDS;
use indexmap::IndexSet;
use jsnum::math;
use pcore::rng::{child_seed, hash_str, Rng};
use pcore::types::{DimKind, Dimension, World};
use render::compose::{build_static, layout, object_key, static_features, wall_style, FrameSet, TileRect};
use render::lights::{mood_for, object_lights, static_lights, LightGrid, ObjLightIn};
use render::objects::{npc_color, pin_color, pin_rank};
use render::overview::{atlas_colors, build_overview, overview_px, OverviewColors, OverviewShape};
use render::particles::Particles;
use render::props::{build_prop_grid, for_props, prop_look};
use render::terrain::{build_dim_render, build_outline, compute_owner, compute_ve, set_wall_shape, surface_px, tile_fits, tile_kinds, wall_patterns, WallShape, KIND};
use render::water::compute_water;

pub(crate) fn num(x: f64) -> CV {
    CV::Num(x)
}
pub(crate) fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn nums(xs: impl IntoIterator<Item = f64>) -> CV {
    CV::Arr(xs.into_iter().map(num).collect())
}
fn rgb(c: Option<[f64; 3]>) -> CV {
    c.map_or(CV::Null, nums)
}

/// `(h * 31 + code unit) | 0` over a key, made positive
fn key_hash(k: &str) -> f64 {
    let mut h: i32 = 0;
    for c in k.encode_utf16() {
        h = jsnum::to_i32(f64::from(h) * 31.0 + f64::from(c));
    }
    f64::from(h).abs()
}

/// a frame set made up from the keys (the same as `synthFrames` in render.ts)
struct Synth;
impl FrameSet for Synth {
    fn get(&self, k: &str) -> Option<Vec<Frame>> {
        let h = key_hash(k);
        if h % 5.0 == 0.0 {
            return None;
        }
        let n = 1 + (h % 3.0) as usize;
        Some((0..n).map(|j| Frame { x: (h % 1000.0) + j as f64, y: j as f64 * 16.0, w: 16.0, h: 16.0 + h % 5.0, ox: h % 7.0, oy: h % 11.0, s: 1.0, ty: h % 4.0 }).collect())
    }
    fn has(&self, k: &str) -> bool {
        key_hash(k) % 5.0 != 0.0
    }
}

fn terrain_dim(world: &World, dim: &Dimension) -> CV {
    let seed = f64::from(hash_str(&format!("{}:{}", world.seed, dim.id)));
    let ve = compute_ve(dim);
    let dr = build_dim_render(dim, seed);
    let meta = obj(vec![
        ("S", num(dr.s)),
        ("H", num(dr.h)),
        ("hT", num(dr.h_t)),
        ("ve", dr.ve.to_cv()),
        ("voidElev", num(dr.void_elev)),
        ("maxVe", num(dr.max_ve)),
        ("top", num(dr.top)),
        ("seed", num(dr.seed)),
        ("H_px", num(dr.h_px)),
        ("owner", dr.owner.to_cv()),
        ("faceH", dr.face_h.to_cv()),
        ("y0", num(dr.y0)),
        ("y1", num(dr.y1)),
    ]);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    let kind = tile_kinds(dim, &lay.lift_px);
    let walls = wall_patterns(dim);
    let fits = tile_fits(dim, &lay.lift_px, &kind, walls);
    let mut surf = Vec::new();
    let pts = [[8.0, 8.0], [0.5, 0.5], [15.5, 15.5], [2.0, 13.0], [13.0, 2.0], [8.0, 0.25], [8.0, 15.75]];
    let w = dim.w;
    for i in 0..(dim.w * dim.h) {
        if kind[i] & KIND::SLOPED == 0 {
            continue;
        }
        let [px, py] = pts[i % pts.len()];
        surf.push(i as f64);
        surf.push(surface_px(dim, &lay.lift_px, &kind, &fits, walls, (i % w) as i32, (i / w) as i32, px, py));
    }
    let odd = WallShape { room: 20.0, south: 24.0, north: 8.0, side: 12.0, lip: 2.5 };
    let mut changed = vec![set_wall_shape(odd), set_wall_shape(odd)];
    let other = wall_patterns(dim);
    changed.push(set_wall_shape(WallShape { room: 32.0, south: 32.0, north: 16.0, side: 16.0, lip: 1.5 }));
    let outline = nums(build_outline(dim).into_iter().flatten());
    obj(vec![
        ("ve", obj(vec![("ve", ve.ve.to_cv()), ("voidElev", num(ve.void_elev)), ("maxVe", num(ve.max_ve))])),
        ("owner", compute_owner(dim).to_cv()),
        ("meta", meta),
        ("walls", walls.to_cv()),
        ("other", other.to_cv()),
        ("changed", CV::Arr(changed.into_iter().map(CV::Bool).collect())),
        ("kind", U8a(kind).to_cv()),
        ("fits", U8a(fits).to_cv()),
        ("surf", nums(surf)),
        ("outline", outline),
    ])
}

fn overview_dim(dim: &Dimension, sheet: &AssetSheet) -> CV {
    let ve = compute_ve(dim);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    let n = dim.w * dim.h;
    let lift: Vec<f32> = (0..n).map(|i| jsnum::fround(f64::from(lay.lift_px[i]) / TILE_PX) as f32).collect();
    let under = dim.kind == DimKind::Underworld || dim.kind == DimKind::Interior;
    let opx = overview_px(dim.w as f64, math::ceil(lay.h / TILE_PX), 4096.0);
    let mut col = atlas_colors(sheet, under);
    let walls = lay.walls.unwrap();
    let shape = OverviewShape { lift_px: &lay.lift_px, kind: lay.kind.as_ref().unwrap(), fits: lay.fits.as_ref().unwrap(), walls: &walls };
    let ov = build_overview(dim, &lift, lay.void_lift_px / TILE_PX, lay.top / TILE_PX, (lay.h - lay.top) / TILE_PX - dim.h as f64, opx, &mut col, true, Some(&shape));
    // (deco, ground) pairs, in the order first seen
    let pairs: IndexSet<(u8, u8)> = (0..n).filter(|&i| dim.deco[i] != 0).map(|i| (dim.deco[i], dim.ground[i])).collect();
    let deco = CV::Arr(pairs.iter().map(|&(d, g)| CV::Arr(vec![num(f64::from(u32::from(d) * 256 + u32::from(g))), rgb(col.deco(d, g))])).collect());
    obj(vec![
        ("ov", ov.to_cv()),
        ("ground", CV::Arr(GROUND_IDS.iter().map(|&g| rgb(Some(col.ground(g)))).collect())),
        ("face", CV::Arr(GROUND_IDS.iter().map(|&g| rgb(Some(col.face(g)))).collect())),
        ("deco", deco),
    ])
}

fn props_dim(world: &World, dim: &Dimension, sheet: &AssetSheet) -> CV {
    let seed = f64::from(hash_str(&world.seed));
    let g = build_prop_grid(dim);
    let mut looks = Vec::new();
    for_props(&g, dim, 0.0, 0.0, dim.w as f64 - 1.0, dim.h as f64 - 1.0, |i| {
        looks.push(num(i as f64));
        looks.push(prop_look(dim, &g, i, sheet, seed).to_cv());
        looks.push(prop_look(dim, &g, i, &Synth, seed + 1.0).to_cv());
    });
    let rects = [[-3.0, -3.0, 10.0, 7.0], [dim.w as f64 / 3.0, dim.h as f64 / 4.0, dim.w as f64 / 2.0 + 5.5, dim.h as f64 - 1.0], [40.0, 40.0, 39.0, 80.0]];
    let in_rects = CV::Arr(
        rects
            .iter()
            .map(|&[x0, y0, x1, y1]| {
                let mut l = Vec::new();
                for_props(&g, dim, x0, y0, x1, y1, |i| l.push(i as f64));
                nums(l)
            })
            .collect(),
    );
    obj(vec![("g", g.to_cv()), ("looks", CV::Arr(looks)), ("inRects", in_rects)])
}

fn objects_dim(dim: &Dimension, sheet: &AssetSheet) -> CV {
    let s = |k: Option<String>| k.map_or(CV::Null, CV::Str);
    CV::Arr(
        dim.objects
            .iter()
            .map(|o| {
                let keys = [object_key(o, false, sheet, Some(dim)), object_key(o, true, sheet, Some(dim)), object_key(o, false, &Synth, Some(dim)), object_key(o, true, &Synth, Some(dim)), object_key(o, true, &Synth, None)];
                let styles = CV::Arr(keys.iter().map(|k| k.as_ref().map_or(CV::Null, |k| CV::Bool(wall_style(o, k)))).collect());
                CV::Arr(vec![CV::Str(pin_color(o).into()), num(pin_rank(o)), CV::Str(npc_color(o).into()), CV::Arr(keys.into_iter().map(s).collect()), styles])
            })
            .collect(),
    )
}

fn lights_dim(world: &World, dim: &Dimension, sheet: &AssetSheet) -> CV {
    let ve = compute_ve(dim);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    let feats = static_features(dim, &lay);
    let lights = static_lights(dim, &lay, &feats, sheet, f64::from(hash_str(&world.seed)));
    let objs: Vec<ObjLightIn> = dim
        .objects
        .iter()
        .enumerate()
        .map(|(k, o)| {
            let i = o.y * dim.w as f64 + o.x;
            let z = if i >= 0.0 { lay.lift_px.get(i as usize).map_or(f64::NAN, |&l| f64::from(l) / TILE_PX) } else { f64::NAN };
            ObjLightIn { o, done: k % 3 == 1, z, alpha: (k % 4 == 2).then(|| 0.25 + (k % 7) as f64 / 10.0), at: (k % 5 == 3).then_some((o.x + 0.3, o.y - 0.6)) }
        })
        .collect();
    let grid = LightGrid::new(lights.clone(), 16.0);
    let rects = [[0.0, 0.0, dim.w as f64, dim.h as f64], [-20.0, -20.0, 5.0, 5.0], [dim.w as f64 / 2.0, dim.h as f64 / 3.0, dim.w as f64 / 2.0 + 12.0, dim.h as f64 / 3.0 + 9.0]];
    let queries = CV::Arr(
        rects
            .iter()
            .map(|&[x0, y0, x1, y1]| {
                let mut ids = Vec::new();
                grid.query(x0, y0, x1, y1, |l| ids.push(CV::Str(l.id.clone().unwrap())));
                CV::Arr(ids)
            })
            .collect(),
    );
    obj(vec![
        ("mood", mood_for(Some(world), dim).to_cv()),
        ("moodAlone", mood_for(None, dim).to_cv()),
        ("feats", feats.to_cv()),
        ("lights", lights.to_cv()),
        ("obj", object_lights(&objs, 0.0).to_cv()),
        ("objNight", object_lights(&objs, 0.7).to_cv()),
        ("queries", queries),
    ])
}

fn particles_dim(world: &World, dim: &Dimension) -> CV {
    let dr = build_dim_render(dim, f64::from(hash_str(&format!("{}:{}", world.seed, dim.id))));
    let mut rng = Rng::new(child_seed(hash_str(&world.seed), &format!("particles:{}", dim.id)));
    pcore::env::install(pcore::env::Env { random: Box::new(move || rng.next()), ..Default::default() });
    let mut out = Vec::new();
    let views = [[0.0, 0.0, dim.w as f64 * 0.5, dim.h as f64 * 0.5, 1.0], [-5.0, -5.0, 20.0, 15.0, 1.6], [dim.w as f64 - 30.0, dim.h as f64 - 20.0, dim.w as f64 + 4.0, dim.h as f64 + 3.0, 0.5]];
    for [vx0, vy0, vx1, vy1, density] in views {
        let mut p = Particles::new();
        p.density = density;
        let mut counts = Vec::new();
        let mut t = 0.0;
        for step in 0..90 {
            let dt = if step % 9 == 4 { 0.1 } else { 1.0 / 30.0 };
            p.emit(&dr, vx0, vy0, vx1, vy1, dt);
            t += dt;
            p.update(dt, t);
            counts.push(p.list.len() as f64);
        }
        out.push(nums(counts));
        out.push(p.list.to_cv());
    }
    pcore::env::install(pcore::env::Env::default());
    CV::Arr(out)
}

/// chunk rects of 48 tiles, then one that hangs over the map's corner
fn rects_of(dim: &Dimension) -> Vec<TileRect> {
    let mut out = Vec::new();
    let mut y = 0.0;
    while y < dim.h as f64 {
        let mut x = 0.0;
        while x < dim.w as f64 {
            out.push(TileRect { x0: x, y0: y, x1: x + 48.0, y1: y + 48.0 });
            x += 48.0;
        }
        y += 48.0;
    }
    out.push(TileRect { x0: -5.0, y0: -3.0, x1: 7.0, y1: 9.0 });
    out
}

fn compose_dim(world: &World, dim: &Dimension, base: &AssetSheet, baker: &mut WallBaker) -> CV {
    let ve = compute_ve(dim);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    let mut sheet = base.clone();
    let seed = f64::from(hash_str(&world.seed));
    let chunks: Vec<CV> = rects_of(dim)
        .into_iter()
        .map(|r| {
            let s = build_static(dim, &lay, &mut sheet, baker, seed, Some(r), None);
            obj(vec![("n", num(s.inst.n as f64)), ("f", F32a(s.inst.f[..s.inst.n * 16].to_vec()).to_cv()), ("torches", s.torches.to_cv()), ("windows", s.windows.to_cv())])
        })
        .collect();
    // the wall sprites baked into the sheet, and their texels
    let wl: Vec<(&String, &Vec<Frame>)> = sheet.frames.iter().filter(|(k, _)| k.starts_with("wl:")).collect();
    let texels = |layer: &[u8], per: usize| {
        let mut parts = Vec::new();
        for (_, l) in &wl {
            for f in l.iter() {
                let (fw, fh) = ((f.w * f.s) as usize, (f.h * f.s) as usize);
                for y in 0..fh {
                    for x in 0..fw {
                        let o = ((f.y as usize + y) * sheet.w + f.x as usize + x) * per;
                        parts.extend_from_slice(&layer[o..o + per]);
                    }
                }
            }
        }
        U8a(parts).to_cv()
    };
    let wl_cv = CV::Map(wl.iter().map(|(k, l)| (CV::Str((*k).clone()), frames_cv(l.iter()))).collect());
    obj(vec![
        ("lay", lay.to_cv()),
        ("feats", static_features(dim, &lay).to_cv()),
        ("chunks", CV::Arr(chunks)),
        ("wl", wl_cv),
        ("cursor", sheet.cursor.as_ref().map_or(CV::Null, cursor_cv)),
        ("alb", texels(&sheet.albedo, 4)),
        ("nrm", texels(&sheet.normal, 4)),
        ("emi", texels(&sheet.emissive, 4)),
        ("top", texels(&sheet.top, 2)),
    ])
}

/// every render.* stage of one world, one dump per stage per dimension (`render.<stage>#<dim index>`)
pub fn render_dims(world: &World, sheet: &AssetSheet, emit: &mut dyn FnMut(&str, CV)) {
    let mut baker = WallBaker::default();
    for (k, dim) in world.dims.iter().enumerate() {
        let mut s = |name: &str, v: CV| emit(&format!("render.{name}#{k}"), v);
        s("terrain", terrain_dim(world, dim));
        s("water", compute_water(dim, &compute_ve(dim).ve).to_cv());
        s("overview", overview_dim(dim, sheet));
        s("props", props_dim(world, dim, sheet));
        s("objects", objects_dim(dim, sheet));
        s("lights", lights_dim(world, dim, sheet));
        s("particles", particles_dim(world, dim));
        s("compose", compose_dim(world, dim, sheet, &mut baker));
    }
}
