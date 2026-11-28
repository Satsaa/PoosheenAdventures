//! Port of `demo/src/gen/stackFeatures.ts`.
//! Put the blueprint's features onto the stacked tile maps: stairs between worlds, buildings,
//! gated alcoves, loose objects; then footpaths and scenery that can never block anything.
//! (Split by size: mouths, alcoves and piers are in `stack_mouths.rs`; paths, scenery, lava pools
//! and outcrops in `stack_scenery.rs`.)

use std::collections::HashMap;

use content::{is_building, is_land, D};
use jsnum::{math, JsMap};
use pcore::types::{DimId, DimKind, DimPos, Dir, ObjKind, RegionInfo, Structure, Xy};
use shape::shape::level_at;
use shape::tileset::can_hold;

use crate::blueprint::{Ctx, Feature, RegionBP, RegionId};
use crate::stack_base::{map_obj, place, style_of, ST};
use crate::stack_mouths::{build_dock, cliff_mouth, rim_alcove, rim_mouth};
use crate::stack_scenery::{paths, scenery, stamp_lava, stamp_outcrops};

/// the level of the open sea, and of the lowest land (plains, beaches, marshes, sandbars): coasts are flush with the water
pub const SEA_LEVEL: f64 = 1.0;

/// A door on a map: where it is, and the object standing there (`sts[st].dim.objects[obj]`).
#[derive(Clone, Debug)]
pub struct Door {
    pub dim: DimId,
    pub x: usize,
    pub y: usize,
    pub st: usize,
    pub obj: usize,
}

pub type DoorMap = JsMap<String, Door>;

/// A tile, `{ x, y }` (may lie off the map: town lots are tried before they are checked).
pub type Pt = (i64, i64);

pub(crate) fn free_block(st: &ST, r: usize, x0: i64, y0: i64, x1: i64, y1: i64) -> bool {
    let (w, h) = (st.w as i64, st.h as i64);
    if x0 < 1 || y0 < 1 || x1 >= w - 1 || y1 >= h - 1 {
        return false;
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y * w + x) as usize;
            if st.owner[i] != r as i16 || st.border[i] != 0 || st.reserved[i] != 0 || st.dim.solid[i] != 0 {
                return false;
            }
        }
    }
    true
}

pub(crate) fn reserve(st: &mut ST, x0: i64, y0: i64, x1: i64, y1: i64) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            st.reserved[(y * st.w as i64 + x) as usize] = 1;
        }
    }
}

/// the distance from the nearest point already placed (1e9 with none)
pub(crate) fn far_from(pts: &[Pt], x: i64, y: i64) -> f64 {
    let mut d = 1e9;
    for p in pts {
        d = math::min(d, ((p.0 - x).abs() + (p.1 - y).abs()) as f64);
    }
    d
}

/// A spot in region r where the block fits, preferring spots far from what is already placed.
#[allow(clippy::too_many_arguments)]
fn find_block(st: &ST, r: usize, pts: &mut Vec<Pt>, dx0: i64, dy0: i64, dx1: i64, dy1: i64, extra: Option<&dyn Fn(i64, i64) -> bool>) -> Option<Pt> {
    let mut best: Option<Pt> = None;
    let mut best_d = -1.0;
    let mut found = 0;
    let w = st.w as i64;
    for &i in &st.interior[r] {
        let (x, y) = (i as i64 % w, i as i64 / w);
        if !free_block(st, r, x + dx0, y + dy0, x + dx1, y + dy1) || extra.is_some_and(|e| !e(x, y)) {
            continue;
        }
        let d = far_from(pts, x, y);
        if d > best_d {
            best_d = d;
            best = Some((x, y));
        }
        found += 1;
        if found >= 14 {
            break;
        }
    }
    if let Some(b) = best {
        pts.push(b);
    }
    best
}

fn order(f: &Feature) -> f64 {
    match f {
        Feature::Vertical { .. } => 0.0,
        Feature::Entrance { .. } => 1.0,
        Feature::Dock { .. } => 1.2,
        Feature::House => 1.5,
        Feature::Pocket { .. } => 2.0,
        Feature::Spot { .. } => 3.0,
    }
}

type Shape = Vec<(i64, i64)>;
fn rect(x0: i64, x1: i64, y0: i64, y1: i64) -> Shape {
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            out.push((x, y));
        }
    }
    out
}
fn cat(parts: &[Shape]) -> Shape {
    parts.concat()
}
/// Footprints as offsets from the tile in front of the door. Every one covers (0, -1), where the door is.
fn houses() -> Vec<Shape> {
    vec![
        rect(-1, 1, -2, -1),
        rect(0, 1, -2, -1),
        rect(-1, 2, -2, -1),
        rect(-1, 1, -3, -1),
        cat(&[rect(-1, 2, -2, -1), rect(-1, 0, -3, -3)]), // L
        cat(&[rect(-2, 1, -2, -1), rect(0, 1, -3, -3)]),  // L, mirrored
        cat(&[rect(-2, 2, -3, -2), rect(-1, 1, -1, -1)]), // T
    ]
}
/// Halls, largest first: a temple takes the largest that fits, and only then a smaller one.
fn halls(kind: &str) -> Option<Vec<Vec<Shape>>> {
    match kind {
        "dungeon" => Some(vec![
            vec![cat(&[rect(-4, 4, -4, -1), rect(-3, 3, -6, -5)]), cat(&[rect(-4, 4, -3, -1), rect(-2, 2, -6, -4)])],
            vec![cat(&[rect(-3, 3, -4, -1), rect(-2, 2, -5, -5)]), rect(-3, 3, -5, -1)],
            vec![rect(-2, 2, -3, -1), cat(&[rect(-2, 2, -2, -1), rect(-1, 1, -3, -3)])],
        ]),
        "sanctum" => Some(vec![
            vec![cat(&[rect(-4, 4, -4, -1), rect(-3, 3, -6, -5), rect(-1, 1, -7, -7)])],
            vec![cat(&[rect(-3, 3, -4, -1), rect(-2, 2, -5, -5), rect(-1, 1, -6, -6)])],
            vec![cat(&[rect(-2, 2, -3, -1), rect(-1, 1, -4, -4)])],
        ]),
        "shop" => Some(vec![vec![rect(-1, 2, -2, -1), rect(-1, 1, -2, -1)]]),
        _ => None,
    }
}
fn looks(kind: &str) -> &'static [&'static str] {
    match kind {
        "shop" => &["timber-gold"],
        "dungeon" => &["stone-moss", "stone-dark"],
        "sanctum" => &["marble"],
        _ => &["timber-red", "timber-blue", "thatch", "timber-green"],
    }
}

pub struct SeaOpts {
    pub boat: bool,
    pub ferries: f64,
    pub outcrops: f64,
}

/// `[x0, y0, x1]`: the block a footprint needs, one tile of room round it (its bottom is the door's row + 1).
fn bounds(s: &Shape) -> (i64, i64, i64) {
    let x0 = s.iter().map(|o| o.0).min().unwrap() - 1;
    let y0 = s.iter().map(|o| o.1).min().unwrap() - 1;
    let x1 = s.iter().map(|o| o.0).max().unwrap() + 1;
    (x0, y0, x1)
}

/// Two different stacks, both to change.
fn two_mut(sts: &mut [ST], a: usize, b: usize) -> (&mut ST, &mut ST) {
    assert_ne!(a, b);
    if a < b {
        let (l, r) = sts.split_at_mut(b);
        (&mut l[a], &mut r[0])
    } else {
        let (l, r) = sts.split_at_mut(a);
        (&mut r[0], &mut l[b])
    }
}

/// `{ ...obj }` made for a door: an entrance object.
fn entrance(id: String, x: i64, y: i64, label: &str, style: &str, req: &pcore::types::Req, edge_id: &str, dir: Option<Dir>) -> pcore::types::MapObject {
    let mut o = map_obj(id, ObjKind::Entrance, x as usize, y as usize, label);
    o.style = Some(style.into());
    o.req = Some(req.clone());
    o.edge_id = Some(edge_id.into());
    o.dir = dir;
    o
}

/// `sts`: one per stack, in the order of `ctx.stacks`.
pub fn place_features(ctx: &mut Ctx, sts: &mut [ST], drop: &mut dyn FnMut(&mut Ctx, &str), sea: &SeaOpts) -> DoorMap {
    let mut doors: DoorMap = JsMap::new();
    let mut pts: HashMap<RegionId, Vec<Pt>> = HashMap::new(); // (looked up only)
    let mut lot_cache: HashMap<RegionId, Vec<Pt>> = HashMap::new();

    // region anchors first: they name the zone and give the camera something to look at
    for st in sts.iter_mut() {
        let regions = &ctx.stacks[st.si].regions;
        for r in regions {
            let tiles = &st.interior[r.idx];
            let w = st.w;
            let len = math::max(1.0, tiles.len() as f64);
            let cx = tiles.iter().fold(0.0, |a, &i| a + (i % w) as f64) / len;
            let cy = tiles.iter().fold(0.0, |a, &i| a + (i / w) as f64) / len;
            let mut best: i64 = -1;
            let mut best_d = 1e9;
            for &i in tiles {
                let d = math::abs((i % w) as f64 - cx) + math::abs((i / w) as f64 - cy);
                if d < best_d && st.reserved[i] == 0 {
                    best_d = d;
                    best = i as i64;
                }
            }
            if best < 0 {
                st.problems.push(format!("{} has no walkable tile", r.name));
                continue;
            }
            let best = best as usize;
            st.anchors.set(best, r.id.clone());
            st.reserved[best] = 1;
            let info = RegionInfo { id: r.id.clone(), name: r.name.clone(), biome: r.biome.clone(), elev: r.elev, x: (best % w) as f64, y: (best / w) as f64, color: r.color.clone() };
            // (`dim.regions[r.idx] = ...`: the regions come in order, so this is the next one)
            assert_eq!(st.dim.regions.len(), r.idx, "a region with no walkable tile leaves a hole in dim.regions");
            st.dim.regions.push(info);
        }
    }

    for k in 0..sts.len() {
        let si = sts[k].si;
        for ri in 0..ctx.stacks[si].regions.len() {
            let r: RegionBP = ctx.stacks[si].regions[ri].clone();
            let rid = RegionId { stack: si, idx: ri };
            // a pier that carries the way to an island goes first: it has the fewest places it can be
            let rank = |f: &Feature| if matches!(f, Feature::Dock { edge_id: Some(_), .. }) { 0.5 } else { order(f) };
            let mut feats = r.feats.clone();
            feats.sort_by(|a, b| jsnum::ordering(rank(a) - rank(b)));
            for f in &feats {
                place_feature(ctx, sts, k, &r, rid, f, &mut pts, &mut lot_cache, &mut doors, drop, sea);
            }
        }
    }
    for st in sts.iter_mut() {
        stamp_outcrops(ctx, st, sea.outcrops);
        stamp_lava(ctx, st);
        paths(ctx, st);
        scenery(ctx, st);
    }
    doors
}

#[allow(clippy::too_many_arguments)]
fn place_feature(
    ctx: &mut Ctx,
    sts: &mut [ST],
    k: usize,
    r: &RegionBP,
    rid: RegionId,
    f: &Feature,
    pts: &mut HashMap<RegionId, Vec<Pt>>,
    lot_cache: &mut HashMap<RegionId, Vec<Pt>>,
    doors: &mut DoorMap,
    drop: &mut dyn FnMut(&mut Ctx, &str),
    sea: &SeaOpts,
) {
    let fail = |st: &mut ST, what: &str| st.problems.push(format!("no room for {what} in {}", r.name));
    let stack_kind = ctx.stacks[sts[k].si].kind;
    match f {
        Feature::Vertical { edge_id, style, label, req, other, optional } => {
            let optional = *optional == Some(true);
            let k2 = other.stack; // (sts are in the order of ctx.stacks)
            let (st, st2) = two_mut(sts, k, k2);
            let w = st.w as i64;
            // straight above or below where the two places overlap; where they have no free ground in
            // common, the way comes out at the nearest free spot of the other place instead
            let mut at = {
                let st2r: &ST = st2;
                let extra = |x: i64, y: i64| free_block(st2r, other.idx, x - 1, y - 1, x + 1, y + 1);
                find_block(st, r.idx, pts.entry(rid).or_default(), -1, -1, 1, 1, Some(&extra))
            };
            let mut to = at;
            if at.is_none() && !optional {
                let mut best_d = 1e9;
                let mine: Vec<usize> = st.interior[r.idx].iter().copied().filter(|&i| free_block(st, r.idx, i as i64 % w - 1, i as i64 / w - 1, i as i64 % w + 1, i as i64 / w + 1)).collect();
                if !mine.is_empty() {
                    let w2 = st2.w as i64;
                    for &j in &st2.interior[other.idx] {
                        let (x2, y2) = (j as i64 % w2, j as i64 / w2);
                        if !free_block(st2, other.idx, x2 - 1, y2 - 1, x2 + 1, y2 + 1) {
                            continue;
                        }
                        for &i in &mine {
                            let d = ((i as i64 % w) - x2).abs() as f64 + ((i as i64 / w) - y2).abs() as f64;
                            if d < best_d {
                                best_d = d;
                                at = Some((i as i64 % w, i as i64 / w));
                                to = Some((x2, y2));
                            }
                        }
                    }
                }
                if let Some(a) = at {
                    pts.entry(rid).or_default().push(a);
                }
            }
            let (Some(at), Some(to)) = (at, to) else {
                if optional {
                    drop(ctx, edge_id);
                } else {
                    fail(st, label);
                }
                return;
            };
            reserve(st, at.0 - 1, at.1 - 1, at.0 + 1, at.1 + 1);
            reserve(st2, to.0 - 1, to.1 - 1, to.0 + 1, to.1 + 1);
            pts.entry(*other).or_default().push(to);
            let mut here = entrance(format!("v.{edge_id}"), at.0, at.1, label, style, req, edge_id, None);
            here.to = Some(DimPos { dim: st2.dim.id.clone(), x: to.0 as f64, y: to.1 as f64 });
            let up = ctx.stacks[st2.si].stack < ctx.stacks[st.si].stack;
            let mut there = map_obj(format!("w.{edge_id}"), ObjKind::Entrance, to.0 as usize, to.1 as usize, format!("Back to {}", r.name));
            there.style = Some(if up { "stairs-up" } else { "stairs-down" }.into());
            there.edge_id = Some(edge_id.clone());
            there.to = Some(DimPos { dim: st.dim.id.clone(), x: at.0 as f64, y: at.1 as f64 });
            st.dim.objects.push(here);
            st2.dim.objects.push(there);
            st.mouths[r.idx].push((at.1 * w + at.0) as usize);
            st2.mouths[other.idx].push((to.1 * st2.w as i64 + to.0) as usize);
            doors.set(edge_id.clone(), Door { dim: st.dim.id.clone(), x: at.0 as usize, y: at.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
        }
        Feature::Entrance { .. } | Feature::House => place_building(ctx, &mut sts[k], k, r, rid, f, pts, lot_cache, doors, stack_kind),
        Feature::Dock { filler, edge_id, ferry } => {
            let st = &mut sts[k];
            if let Some(e) = edge_id {
                if !build_dock(ctx, st, r.idx, *filler, *ferry == Some(true), Some(e.clone())) {
                    fail(st, "a dock");
                }
                return;
            }
            // a dock nobody could use is not built: it needs the Boat in the world, or a ferryman
            let ferry = st.rng.chance(sea.ferries);
            if sea.boat || ferry {
                build_dock(ctx, st, r.idx, *filler, ferry, None);
            }
        }
        Feature::Pocket { edge_id, gate, req, label, loc, obj } => {
            let st = &mut sts[k];
            let w = st.w as i64;
            let Some(at) = find_block(st, r.idx, pts.entry(rid).or_default(), -2, -2, 2, 2, None) else {
                // no open ground left for a free-standing alcove: cut one into the region's own rim
                if !rim_alcove(st, r.idx, f) {
                    fail(st, label);
                }
                return;
            };
            reserve(st, at.0 - 2, at.1 - 2, at.0 + 2, at.1 + 2);
            let wall = match stack_kind {
                DimKind::Underworld => D::STALAG,
                DimKind::Sky => D::PILLAR,
                _ => style_of(&r.biome).rim.first().copied().unwrap_or(D::ROCK),
            };
            for y in at.1 - 1..=at.1 + 1 {
                for x in at.0 - 1..=at.0 + 1 {
                    if (x == at.0 && y == at.1) || (x == at.0 && y == at.1 + 1) {
                        continue;
                    }
                    let i = (y * w + x) as usize;
                    st.dim.solid[i] = 1;
                    st.dim.deco[i] = wall;
                }
            }
            let gt = ((at.1 + 1) * w + at.0) as usize;
            st.barriers.set(gt, edge_id.clone());
            st.anchors.set((at.1 * w + at.0) as usize, loc.clone());
            if *gate == pcore::types::GateKind::Water {
                st.dim.ground[gt] = content::T::WATER;
            }
            let mut g = map_obj(format!("g.{edge_id}"), ObjKind::Gate, at.0 as usize, (at.1 + 1) as usize, label.clone());
            g.gate = Some(*gate);
            g.req = Some(req.clone());
            g.edge_id = Some(edge_id.clone());
            g.dir = Some(Dir::N);
            st.dim.objects.push(g);
            st.dim.objects.push(place(obj, at.0 as usize, at.1 as usize));
            st.mouths[r.idx].push(((at.1 + 2) * w + at.0) as usize);
        }
        Feature::Spot { obj } => {
            let st = &mut sts[k];
            let w = st.w as i64;
            if obj.kind == ObjKind::Enemy {
                // creatures need one free tile; if the region is full they simply are not there
                let at = {
                    let dim = &st.dim;
                    let holds = |x: i64, y: i64| can_hold(dim, (y * w + x) as usize, ObjKind::Enemy);
                    find_block(st, r.idx, &mut vec![], 0, 0, 0, 0, Some(&holds))
                };
                let Some(at) = at else { return };
                st.reserved[(at.1 * w + at.0) as usize] = 1;
                st.dim.objects.push(place(obj, at.0 as usize, at.1 as usize));
            } else {
                let at = {
                    let dim = &st.dim;
                    let holds = |x: i64, y: i64| can_hold(dim, (y * w + x) as usize, obj.kind);
                    let p = pts.entry(rid).or_default();
                    find_block(st, r.idx, p, -1, -1, 1, 1, Some(&holds)).or_else(|| find_block(st, r.idx, p, 0, 0, 0, 0, Some(&holds)))
                };
                let Some(at) = at else {
                    fail(st, &obj.label);
                    return;
                };
                reserve(st, at.0 - 1, at.1 - 1, at.0 + 1, at.1 + 1);
                st.dim.objects.push(place(obj, at.0 as usize, at.1 as usize));
            }
        }
    }
}

/// An entrance (a building, a cave mouth) or a house nobody needs to enter.
#[allow(clippy::too_many_arguments)]
fn place_building(
    ctx: &Ctx,
    st: &mut ST,
    k: usize,
    r: &RegionBP,
    rid: RegionId,
    f: &Feature,
    pts: &mut HashMap<RegionId, Vec<Pt>>,
    lot_cache: &mut HashMap<RegionId, Vec<Pt>>,
    doors: &mut DoorMap,
    stack_kind: DimKind,
) {
    let (w, h) = (st.w as i64, st.h as i64);
    let is_house = matches!(f, Feature::House);
    let (edge_id, style, label, req) = match f {
        Feature::Entrance { edge_id, style, label, req, .. } => (edge_id.as_str(), style.as_str(), label.as_str(), Some(req)),
        _ => ("", "", "", None),
    };
    let kind = if is_house { "house" } else { style };
    // buildings are made of tiles and come in different shapes; caves, the underworld and the
    // sky use the local material instead (rock, stalagmites, pillars)
    let built = stack_kind == DimKind::Overworld && kind != "cave";
    let plain = houses()[0].clone();
    // a hall tries one of its largest shapes first, then one of each smaller size, then a plain house
    let tries: Vec<Shape> = if built { halls(kind).unwrap_or_else(|| vec![houses()]).iter().map(|sizes| st.rng.pick(sizes).clone()).collect() } else { vec![plain.clone()] };
    let mut shape = tries[0].clone();
    let mut at: Option<Pt> = None;
    let p_ = pts.entry(rid).or_default();
    let door_obj = |x: i64, y: i64, dir: Dir| entrance(format!("d.{edge_id}"), x, y, label, style, req.unwrap(), edge_id, Some(dir));
    if !is_house && kind == "cave" {
        // a cave opens in the face of a cliff that looks south, where there is one
        if let Some(m) = cliff_mouth(st, r.idx, p_) {
            st.dim.objects.push(door_obj(m.0, m.1, Dir::N));
            st.mouths[r.idx].push((m.1 * w + m.0) as usize);
            doors.set(edge_id.into(), Door { dim: st.dim.id.clone(), x: m.0 as usize, y: m.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
            p_.push(m);
            return;
        }
    }
    let all: Vec<Shape> = tries.iter().cloned().chain(std::iter::once(plain.clone())).collect();
    for s in &all {
        let (x0, y0, x1) = bounds(s);
        // a town is laid out: houses stand in rows along streets, on the lot nearest the square that is still free
        if r.biome == "town" && kind == "house" {
            let ls = lot_cache.entry(rid).or_insert_with(|| lots(st, r));
            at = ls.iter().copied().find(|l| free_block(st, r.idx, l.0 + x0, l.1 + y0, l.0 + x1, l.1 + 1));
        }
        if let Some(a) = at {
            p_.push(a);
        }
        if at.is_none() {
            at = find_block(st, r.idx, p_, x0, y0, x1, 1, None);
        }
        if let Some(a) = at {
            shape = s.clone();
            reserve(st, a.0 + x0, a.1 + y0, a.0 + x1, a.1 + 1);
            break;
        }
    }
    if at.is_none() && built {
        // no open lot left: a building can as well stand with its back in the region's own closed
        // rim (level ground of its own height: the trees and rocks along the edge), as long as
        // the ground in front of its door is open
        let backs = |st: &ST, x: i64, y: i64, e: i8| {
            let i = (y * w + x) as usize;
            x >= 1
                && y >= 1
                && x < w - 1
                && y < h - 1
                && st.owner[i] == r.idx as i16
                && st.reserved[i] == 0
                && st.river[i] == 0
                && !st.barriers.has(&i)
                && st.dim.elev[i] == e
                && !is_building(st.dim.deco[i])
                && is_land(st.dim.ground[i])
                && level_at(&st.dim, i)
        };
        for s in &all {
            let (x0, y0, x1) = bounds(s);
            let mut best_d = -1.0;
            for &i in &st.interior[r.idx] {
                let (x, y) = (i as i64 % w, i as i64 / w);
                if !free_block(st, r.idx, x - 1, y, x + 1, y + 1) {
                    continue;
                }
                let mut ok = true;
                let mut yy = y + y0;
                while yy <= y + 1 && ok {
                    for xx in x + x0..=x + x1 {
                        if yy >= y && (xx - x).abs() <= 1 {
                            continue;
                        }
                        if !backs(st, xx, yy, st.dim.elev[i]) {
                            ok = false;
                            break;
                        }
                    }
                    yy += 1;
                }
                if !ok {
                    continue;
                }
                let d = far_from(p_, x, y);
                if d > best_d {
                    best_d = d;
                    at = Some((x, y));
                }
            }
            if let Some(a) = at {
                shape = s.clone();
                p_.push(a);
                reserve(st, a.0 + x0, a.1 + y0, a.0 + x1, a.1 + 1);
                break;
            }
        }
    }
    let Some(at) = at else {
        if is_house {
            return;
        }
        // no open ground for a free-standing mouth: a cave can just as well open in the region's own rim
        let m = if built { None } else { rim_mouth(st, r.idx) };
        let Some((mx, my, dir)) = m else {
            st.problems.push(format!("no room for {label} in {}", r.name));
            return;
        };
        st.dim.objects.push(door_obj(mx, my, dir));
        st.mouths[r.idx].push((my * w + mx) as usize);
        doors.set(edge_id.into(), Door { dim: st.dim.id.clone(), x: mx as usize, y: my as usize, st: k, obj: st.dim.objects.len() - 1 });
        p_.push((mx, my));
        return;
    };
    let deco = match stack_kind {
        DimKind::Underworld => D::STALAG,
        DimKind::Sky => D::PILLAR,
        _ if kind == "cave" => D::ROCK,
        _ => D::HOUSE,
    };
    let tiles: Vec<usize> = shape.iter().map(|&(dx, dy)| ((at.1 + dy) * w + at.0 + dx) as usize).collect();
    for &t in &tiles {
        st.dim.solid[t] = 1;
        st.dim.deco[t] = deco;
    }
    if built {
        let structures = st.dim.structures.get_or_insert_with(Vec::new);
        let id = format!("b.{}", structures.len());
        let look = looks(kind);
        let sty = (*st.rng.pick(look)).to_owned();
        let floors = if kind == "house" {
            st.rng.range(1.0, 2.0)
        } else if kind == "shop" {
            1.0
        } else {
            2.0
        };
        structures.push(Structure { id, kind: kind.into(), style: sty, tiles: tiles.iter().map(|&t| t as f64).collect(), door: Xy { x: at.0 as f64, y: at.1 as f64 }, floors });
    }
    if r.biome == "town" {
        st.mouths[r.idx].push((at.1 * w + at.0) as usize); // every door is on a street
    }
    if is_house {
        return;
    }
    st.dim.objects.push(door_obj(at.0, at.1, Dir::N));
    st.mouths[r.idx].push((at.1 * w + at.0) as usize);
    doors.set(edge_id.into(), Door { dim: st.dim.id.clone(), x: at.0 as usize, y: at.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
    let _ = ctx;
}

/// The lots of a town: door tiles on a lattice around the square, nearest first. The square's own column stays a street.
fn lots(st: &ST, r: &RegionBP) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    let a = st.anchors.iter().find(|(_, loc)| **loc == r.id).map(|(&i, _)| i);
    if let Some(a) = a {
        let w = st.w as i64;
        let (ax, ay) = (a as i64 % w, a as i64 / w);
        for j in -6..=6 {
            for i in 0..8 {
                for side in [-1, 1] {
                    out.push((ax + side * (4 + 6 * i), ay + 6 * j));
                }
            }
        }
        let key = |p: &Pt| (p.0 - ax).abs() as f64 + 1.3 * (p.1 - ay).abs() as f64;
        out.sort_by(|p, q| jsnum::ordering(key(p) - key(q)));
    }
    out
}
