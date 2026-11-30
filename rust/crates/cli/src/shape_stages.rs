//! The shape parity stages: the Rust side of `parity/ts/shape.ts`, building the same values the
//! same way (read that file for what they cover).

use canon::{Canon, F64a, I16a, I32a, I8a, U8a, CV};
use pcore::types::{DimKind, Dimension, ObjKind, World};
use shape::shape::*;
use shape::tileset::*;

fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn num(x: f64) -> CV {
    CV::Num(x)
}
fn nums(xs: impl IntoIterator<Item = f64>) -> CV {
    CV::Arr(xs.into_iter().map(CV::Num).collect())
}
fn b(x: bool) -> f64 {
    if x {
        1.0
    } else {
        0.0
    }
}

const KINDS: [DimKind; 4] = [DimKind::Overworld, DimKind::Underworld, DimKind::Sky, DimKind::Interior];
const NEED_IDS: [NeedId; 3] = [NeedId::Level, NeedId::View, NeedId::Footing];
const OBJ_KINDS: [ObjKind; 10] =
    [ObjKind::Gate, ObjKind::Chest, ObjKind::Entrance, ObjKind::Npc, ObjKind::Source, ObjKind::Ledge, ObjKind::Stairs, ObjKind::Boss, ObjKind::Start, ObjKind::Enemy];
const DIRS: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];
/// texel grids: every tile with lower ground near it, and (on every 23rd tile) a finer one
const GRID3: [f64; 3] = [1.5, 8.0, 14.5];
const GRID7: [f64; 7] = [0.0, 0.5, 3.25, 8.0, 12.75, 15.5, 16.0];

pub fn shape_global() -> CV {
    let made = |what: &str, lacks: &str, x: f64| TileIssue {
        dim: String::from("d") + &(x % 3.0).to_string(),
        x,
        y: x * 2.0 + 0.5,
        what: what.into(),
        lacks: lacks.into(),
    };
    let whats = ["Chest (Sword)", "Chest (a (b) c)", "Chest(x)", "Chest (x) ", "Chest (x\n)", "Chest (x)\n", "A (b) (c)", "A (b", " (x)", "Ground 99", "Prop 15", "Tree"];
    let mut issues = Vec::new();
    for (k, w) in whats.iter().enumerate() {
        for m in 0..(k * 7) % 5 + 1 {
            issues.push(made(w, if m % 2 == 1 { "level ground" } else { "stairs" }, (k * 10 + m) as f64));
        }
    }
    let shape1 = WallShape { room: 20.0, south: 28.0, north: 12.0, side: 9.0, lip: 2.5 };
    let shape2 = WallShape { room: 60.0, south: 80.0, north: 50.0, side: 70.0, lip: 0.0 };
    let strs = |v: Vec<String>| v.to_cv();
    obj(vec![
        (
            "consts",
            obj(vec![
                ("WALL_BOOST", num(WALL_BOOST)),
                ("BANK_RUN", num(BANK_RUN)),
                ("BANK_STEP", num(BANK_STEP)),
                ("LIFT_PX", num(LIFT_PX)),
                ("MIN_TOP", num(MIN_TOP)),
                ("MAX_REACH", num(f64::from(MAX_REACH))),
                ("CORNERS", CV::Arr(CORNERS.iter().map(|&(x, y)| nums([f64::from(x), f64::from(y)])).collect())),
                ("KIND", CV::Arr(KIND::ENTRIES.iter().map(|&(k, v)| CV::Arr(vec![CV::Str(k.into()), num(f64::from(v))])).collect())),
            ]),
        ),
        ("WALL_MODE", CV::Arr(KINDS.iter().map(|&k| wall_mode(k).to_cv()).collect())),
        ("WALL_STYLES", WALL_STYLES.to_cv()),
        ("DEFAULT_WALLS", DEFAULT_WALLS.to_cv()),
        ("patterns", CV::Arr(KINDS.iter().map(|&k| CV::Arr(vec![patterns_for(k, &DEFAULT_WALLS, 0.0).to_cv(), patterns_for(k, &shape1, 6.0).to_cv(), patterns_for(k, &shape2, 13.0).to_cv()])).collect())),
        ("wallStyle", CV::Arr(KINDS.iter().map(|&k| CV::Arr((0..20u8).map(|g| wall_style(k, g).to_cv()).collect())).collect())),
        ("isWallG", CV::Arr((0..=255u8).map(|g| CV::Bool(is_wall_g(g))).collect())),
        ("isLiquidG", CV::Arr((0..=255u8).map(|g| CV::Bool(is_liquid_g(g))).collect())),
        ("liftOf", nums([-3.0, -1.6, -0.078125, -0.07, 0.0, 0.078125, 0.3, 0.6, 1.0, 1.6, 2.5, 7.6, 1e-9, -1e-9].map(lift_of))),
        ("NEEDS", CV::Arr(NEED_IDS.iter().map(|&n| CV::Str(need(n).wants.into())).collect())),
        ("OBJECTS", CV::Arr(OBJ_KINDS.iter().map(|&k| object(k).copied().to_cv()).collect())),
        ("summarise", CV::Arr(vec![strs(summarise_issues(&issues, 4)), strs(summarise_issues(&issues, 0)), strs(summarise_issues(&issues, 100)), strs(summarise_issues(&[], 4))])),
    ])
}

/// A copy of the map with levels, grounds, props, solidity, cuts and lips changed on a fixed pattern of tiles.
pub fn perturb(d: &Dimension) -> Dimension {
    let n = d.ground.len();
    let mut e = d.clone();
    e.name = d.name.clone() + "*";
    let mut lip = d.lip.clone().unwrap_or_else(|| U8a::new(n));
    let mut cut = d.cut.clone().unwrap_or_else(|| U8a::new(n));
    for i in 0..n {
        if i % 17 == 3 {
            e.elev[i] = (f64::from(e.elev[i]) + 1.0) as i8;
        }
        if i % 23 == 5 {
            e.ground[i] = ((f64::from(e.ground[i]) + i as f64) % 19.0) as u8;
        }
        if i % 29 == 7 {
            e.deco[i] = ((i % 17) as f64) as u8;
        }
        if i % 31 == 11 {
            e.solid[i] ^= 1;
        }
        if i % 37 == 13 {
            cut[i] = 1;
        }
        if i % 41 == 2 {
            lip[i] = 1;
        }
    }
    e.lip = Some(lip);
    e.cut = Some(cut);
    e
}

fn dim_dump(dim: &Dimension) -> (CV, Vec<TileIssue>) {
    let (w, h) = (dim.w as i32, dim.h as i32);
    let n = (w * h) as usize;
    let (mut ve, mut lift, mut kind, mut lift_px) = (F64a::new(n), F64a::new(n), U8a::new(n), I16a::new(n));
    for i in 0..n {
        ve[i] = ve_at(dim, i);
        lift[i] = lift_at(dim, i);
        kind[i] = kind_at(dim, i);
        lift_px[i] = lift_at(dim, i) as i16;
    }
    let kinds = tile_kinds(dim, &lift_px[..]);
    let pat = patterns_for(dim.kind, &DEFAULT_WALLS, floor_of(dim));
    let fits = tile_fits(dim, &lift_px[..], &kinds, pat);
    let f = field_of(dim);
    let z = frozen_field(dim);
    let mut frozen = F64a::new(n * 2);
    for i in 0..n {
        frozen[i * 2] = z.lift(i);
        frozen[i * 2 + 1] = f64::from(z.kind(i));
    }
    // the rules, per tile
    const R: usize = 16;
    let mut rules = I32a::new(n * R);
    let mut memo = I8a::new(n);
    let mut thin = Vec::new();
    for i in 0..n {
        let r = i * R;
        let set = |x: f64| x as i32;
        rules[r] = set(b(level_at(dim, i)));
        rules[r + 1] = set(b(thin_at(dim, i, 0.0)));
        rules[r + 2] = set(b(thin_at(dim, i, 1.0)));
        rules[r + 3] = set(bare_edge(dim, i) as f64);
        for (k, &(dx, dy)) in DIRS.iter().enumerate() {
            rules[r + 4 + k] = set(short_face(dim, i, dx, dy) as f64);
        }
        rules[r + 8] = set(b(corner_at(dim, i)));
        rules[r + 9] = set(b(faced_at(dim, i)));
        rules[r + 10] = set(b(reaches_top(dim, i, None, None)));
        rules[r + 11] = set(b(reaches_top(dim, i, Some(&mut memo), Some(&z))));
        rules[r + 12] = set(b(can_hold(dim, i, ObjKind::Chest)));
        rules[r + 13] = set(b(can_hold(dim, i, ObjKind::Entrance)));
        rules[r + 14] = set(b(can_hold(dim, i, ObjKind::Gate)));
        rules[r + 15] = set(b(wall_style(dim.kind, dim.ground[i]).corners == Corners::Cut));
        for extra in [0.0, 1.0, 2.0] {
            for (bb, a, m) in thin_pairs(dim, i, extra) {
                thin.push(nums([i as f64, extra, bb as f64, a as f64, m]));
            }
        }
    }
    // the surface, per tile
    let mut top = F64a::new(n);
    let (mut low_idx, mut low_vals, mut cuts) = (Vec::<i32>::new(), Vec::<f64>::new(), Vec::<f64>::new());
    let (mut s3, mut s7, mut surf) = (Vec::<f64>::new(), Vec::<f64>::new(), Vec::<f64>::new());
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            top[i] = top_share(&f, x, y);
            let cs = cuts_of(&f, x, y);
            if !cs.is_empty() {
                cuts.extend([i as f64, cs.len() as f64]);
                for (sx, sy, lc, bank) in cs {
                    cuts.extend([f64::from(sx), f64::from(sy), lc, b(bank)]);
                }
            }
            let lows = lows_of(&f, x, y);
            if lows.is_empty() {
                continue;
            }
            low_idx.extend([i as i32, lows.len() as i32]);
            for q in &lows {
                low_vals.extend([q.ox, q.oy, q.lq, q.d_l, q.rx, q.ry, q.cx.unwrap_or(-9999.0), q.cy.unwrap_or(-9999.0)]);
            }
            let l = f.lift(i);
            let (fx, fy) = fit_of(&f, x, y, None);
            surf.extend([fx, fy]);
            for py in GRID3 {
                for px in GRID3 {
                    let o = over_info(l, &lows, px, py, 1.0, 1.0);
                    s3.extend([o.h, f64::from(o.dir), o.low_l, o.run]);
                    surf.extend([surface(&f, x, y, px, py), surface_px(dim, &lift_px[..], &kinds, &fits, pat, x, y, px, py)]);
                }
            }
            if !i.is_multiple_of(23) {
                continue;
            }
            for (sx, sy) in [(1.0, 1.0), (0.6, 0.3), (0.0, 0.01)] {
                for py in GRID7 {
                    for px in GRID7 {
                        let o = over_info(l, &lows, px, py, sx, sy);
                        s7.extend([o.h, f64::from(o.dir), o.low_l, o.run]);
                    }
                }
            }
        }
    }
    // the tile set's view of it
    let c = tile_ctx(dim);
    let mut ctx = U8a::new(n * 7);
    for i in 0..n {
        ctx[i * 7] = u8::from(c.land(i as isize));
        ctx[i * 7 + 1] = u8::from(c.edge(i));
        ctx[i * 7 + 2] = u8::from(c.level(i));
        ctx[i * 7 + 3] = u8::from(c.under_face(i));
        for (k, &nd) in NEED_IDS.iter().enumerate() {
            ctx[i * 7 + 4 + k] = u8::from((need(nd).holds)(&c, i));
        }
    }
    let (wi, ni) = (w as isize, n as isize);
    let issues = check_tiles(dim);
    let mut depth: Vec<f64> = DIRS.iter().map(|&(dx, dy)| face_depth(dim, dx, dy, LIFT_PX)).collect();
    depth.extend([face_depth(dim, 0, 1, 30.0), face_depth(dim, 0, -1, 17.0), face_depth(dim, 1, 0, 23.0), diag_depth(dim, 1.0, 6.4), diag_depth(dim, -1.0, 6.4), diag_depth(dim, 0.0, 0.0), diag_depth(dim, 1.0, 13.0)]);
    let v = obj(vec![
        ("name", CV::Str(dim.name.clone())),
        ("ve", ve.to_cv()),
        ("lift", lift.to_cv()),
        ("kind", kind.to_cv()),
        ("kinds", U8a(kinds).to_cv()),
        ("fits", U8a(fits).to_cv()),
        ("frozen", frozen.to_cv()),
        ("rules", rules.to_cv()),
        ("thin", CV::Arr(thin)),
        ("steps", CV::Arr([0, 1, 2, 5].iter().map(|&r| U8a(step_mask(dim, r)).to_cv()).collect())),
        ("depth", nums(depth)),
        ("top", top.to_cv()),
        ("cuts", F64a(cuts).to_cv()),
        ("lowIdx", I32a(low_idx).to_cv()),
        ("lows", F64a(low_vals).to_cv()),
        ("surf", F64a(surf).to_cv()),
        ("s3", F64a(s3).to_cv()),
        ("s7", F64a(s7).to_cv()),
        ("ctx", ctx.to_cv()),
        ("ctxMode", c.mode.to_cv()),
        ("ctxLand", CV::Arr([-1, -wi, ni, ni + 5].iter().map(|&j| CV::Bool(c.land(j))).collect())),
        ("joins", CV::Set(c.joins.iter().map(|&k| CV::Num(k as f64)).collect())),
        ("issues", issues.to_cv()),
    ]);
    (v, issues)
}

/// The per-world shape stages, one per dimension and variant (`shape.<k>` plain, `shape.<k>p` perturbed: a whole
/// world's dump outgrows a JS string on the bigger worlds), then `shape` with the issue summaries.
pub fn shape_dump(world: &World, out: &mut dyn FnMut(&str, &CV)) {
    let (mut issues, mut mixed) = (Vec::new(), Vec::new());
    for (k, d) in world.dims.iter().enumerate() {
        let (a, ia) = dim_dump(d);
        out(&format!("shape.{k}"), &a);
        issues.extend(ia);
        let (b, ib) = dim_dump(&perturb(d));
        out(&format!("shape.{k}p"), &b);
        mixed.extend(ib);
    }
    let summary = vec![summarise_issues(&issues, 4).to_cv(), summarise_issues(&mixed, 4).to_cv(), summarise_issues(&mixed, 1000).to_cv()];
    out("shape", &obj(vec![("summary", CV::Arr(summary))]));
}
