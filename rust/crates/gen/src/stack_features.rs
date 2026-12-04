//! Port of `demo/src/gen/stackFeatures.ts`.
//! Put the blueprint's features onto the stacked tile maps: stairs between worlds, buildings,
//! gated alcoves, loose objects; then footpaths and scenery that can never block anything.
//! (Split by size: mouths, alcoves and piers are in `stack_mouths.rs`; paths, scenery, lava pools
//! and outcrops in `stack_scenery.rs`.)

use indexmap::IndexMap;
use std::collections::HashMap;

use content::D;
use pcore::types::{DimId, DimKind, DimPos, Dir, ObjKind, RegionInfo};
use shape::tileset::can_hold;

use crate::blueprint::{Ctx, Feature, RegionBP, RegionId};
use crate::cul_de_sacs;
use crate::stack_base::{map_obj, place, style_of, ST};
use crate::stack_buildings::{is_keep, place_building};
use crate::tile_util::set_region;
use crate::stack_mouths::{build_dock, rim_alcove};
use crate::stack_scenery::{paths, scenery, stamp_lava, stamp_outcrops};

/// the level of the open sea, and of the lowest land (plains, beaches, marshes, sandbars), on a map
/// without its own terrain: coasts are flush with the water. A map with terrain has its own sea
/// level (`sea_level`).
pub const SEA_LEVEL: f64 = 1.0;

/// The level of the open water of the sea `filler`: on a map with terrain, the commonest ground
/// level under that sea (the lower one on a tie). The native terrain's sea lies on its lowest
/// storey, 0, and a map whose edge never reaches that storey can have its sea higher, so a pier
/// deck or a sandbar flush with the water asks the water rather than assuming `SEA_LEVEL`.
pub(crate) fn sea_level(st: &ST, filler: i16) -> i8 {
    let Some(bed) = st.terrain.as_ref() else { return SEA_LEVEL as i8 };
    let mut count = std::collections::BTreeMap::<i8, usize>::new();
    for (i, &f) in st.fill_at.iter().enumerate() {
        if f == filler {
            *count.entry(bed[i]).or_default() += 1;
        }
    }
    count.into_iter().max_by_key(|&(level, n)| (n, std::cmp::Reverse(level))).map_or(SEA_LEVEL as i8, |(level, _)| level)
}

/// A door on a map: where it is, and the object standing there (`sts[st].dim.objects[obj]`).
#[derive(Clone, Debug)]
pub struct Door {
    pub dim: DimId,
    pub x: usize,
    pub y: usize,
    pub st: usize,
    pub obj: usize,
}

pub type DoorMap = IndexMap<String, Door>;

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
            if st.owner[i] != r as i16 || st.border[i] != 0 || st.reserved[i] != 0 || st.dim.solid[i] != 0
                || st.terrain.is_some() && (st.dim.elev[i] != st.dim.elev[(y0*w+x0) as usize] || content::joins_levels(st.dim.ground[i])) {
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
    let mut d: f64 = 1e9;
    for p in pts {
        d = d.min(((p.0 - x).abs() + (p.1 - y).abs()) as f64);
    }
    d
}

/// A spot in region r where the block fits, preferring spots far from what is already placed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn find_block(st: &ST, r: usize, pts: &mut Vec<Pt>, dx0: i64, dy0: i64, dx1: i64, dy1: i64, extra: Option<&dyn Fn(i64, i64) -> bool>) -> Option<Pt> {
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

/// The far end of region r's longest notable cul-de-sac whose tip can take an object of this kind:
/// a reward is worth the walk to the end of a passage that leads nowhere else.
fn sac_tip(st: &ST, r: usize, kind: ObjKind) -> Option<Pt> {
    let (w, n) = (st.w, st.w * st.h);
    let mut keep = vec![false; n];
    for o in st.dim.objects.iter().filter(|o| cul_de_sacs::leads_on(o)) {
        let i = cul_de_sacs::tile(&st.dim, o);
        if i < n {
            keep[i] = true;
        }
    }
    // (a way up to a gate, a door or a loc's anchor leads on)
    for &i in st.barriers.keys().chain(st.anchors.keys()).chain(st.mouths.iter().flatten()) {
        for j in [Some(i), i.checked_sub(1), Some(i + 1), i.checked_sub(w), Some(i + w)].into_iter().flatten().filter(|&j| j < n) {
            keep[j] = true;
        }
    }
    let open = |i: usize| st.dim.solid[i] == 0 && !st.barriers.contains_key(&i);
    cul_de_sacs::find(w, n, &open, &|i| keep[i])
        .into_iter()
        .filter(|c| {
            let (x, y) = ((c.tip % w) as i64, (c.tip / w) as i64);
            c.len >= cul_de_sacs::NOTABLE && free_block(st, r, x, y, x, y) && can_hold(&st.dim, c.tip, kind)
        })
        .max_by_key(|c| (c.len, std::cmp::Reverse(c.mouth)))
        .map(|c| ((c.tip % w) as i64, (c.tip / w) as i64))
}

/// Where an object of this kind stands in region r: a reward (`sac`) at the end of a cul-de-sac
/// first, where there is one; else the free spot farthest from the region's other things, with
/// room round it where there is some.
pub(crate) fn spot_for(st: &ST, r: usize, kind: ObjKind, sac: bool, p: &mut Vec<Pt>) -> Option<Pt> {
    let w = st.w as i64;
    let holds = |x: i64, y: i64| can_hold(&st.dim, (y * w + x) as usize, kind);
    let tip = if sac { sac_tip(st, r, kind) } else { None };
    if let Some(t) = tip {
        p.push(t);
    }
    tip.or_else(|| find_block(st, r, p, -1, -1, 1, 1, Some(&holds))).or_else(|| find_block(st, r, p, 0, 0, 0, 0, Some(&holds)))
}

/// A pocket can sit against a terrace edge if its open perimeter still joins
/// all approaches. The chest and its gate use the same footprint and rules.
fn compact_pocket(st: &ST, r: usize) -> Option<Pt> {
    let offsets = [(-2,-2),(-1,-2),(0,-2),(1,-2),(2,-2),(2,-1),(2,0),(2,1),
                   (2,2),(1,2),(0,2),(-1,2),(-2,2),(-2,1),(-2,0),(-2,-1)];
    for &i in &st.interior[r] {
        let (x,y) = ((i%st.w) as i64,(i/st.w) as i64);
        if x<2 || y<2 || x+2>=st.w as i64 || y+2>=st.h as i64 || !free_block(st,r,x-1,y-1,x+1,y+1) { continue; }
        let ring = offsets.map(|(dx,dy)| ((y+dy)*st.w as i64+x+dx) as usize);
        if ring.iter().any(|j| st.barriers.contains_key(j)) || st.dim.solid[ring[10]] != 0 { continue; }
        let changes = (0..16).filter(|&k| st.dim.solid[ring[k]] != st.dim.solid[ring[(k+1)%16]]).count();
        if changes <= 2 { return Some((x,y)); }
    }
    None
}

fn order(f: &Feature) -> f64 {
    match f {
        Feature::Vertical { .. } => 0.0,
        // (a hole that stands free is a reward: it takes a cul-de-sac the chests leave)
        f if f.stands_free() => 3.5,
        Feature::Entrance { .. } => 1.0,
        Feature::Dock { .. } => 1.2,
        Feature::House => 1.5,
        Feature::Pocket { .. } => 2.0,
        Feature::Spot { .. } => 3.0,
    }
}

pub struct SeaOpts {
    pub boat: bool,
    pub ferries: f64,
    pub outcrops: u32,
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
pub(crate) fn entrance(id: String, x: i64, y: i64, label: &str, style: &str, req: &pcore::types::Req, edge_id: &str, dir: Option<Dir>) -> pcore::types::MapObject {
    let mut o = map_obj(id, ObjKind::Entrance, x as usize, y as usize, label);
    o.style = Some(style.into());
    o.req = Some(req.clone());
    o.edge_id = Some(edge_id.into());
    o.dir = dir;
    o
}

/// `sts`: one per stack, in the order of `ctx.stacks`.
pub fn place_features(ctx: &mut Ctx, sts: &mut [ST], drop: &mut dyn FnMut(&mut Ctx, &str), sea: &SeaOpts) -> DoorMap {
    let mut doors: DoorMap = IndexMap::new();
    let mut pts: HashMap<RegionId, Vec<Pt>> = HashMap::new(); // (looked up only)
    let mut lot_cache: HashMap<RegionId, Vec<Pt>> = HashMap::new();

    // region anchors first: they name the zone and give the camera something to look at
    for st in sts.iter_mut() {
        let regions = &ctx.stacks[st.si].regions;
        for r in regions {
            let tiles = &st.interior[r.idx];
            let w = st.w;
            let len = (tiles.len() as f64).max(1.0);
            let cx = tiles.iter().fold(0.0, |a, &i| a + (i % w) as f64) / len;
            let cy = tiles.iter().fold(0.0, |a, &i| a + (i / w) as f64) / len;
            let mut best: i64 = -1;
            let mut best_d = 1e9;
            // a castle is looked at from its court: the tile inside the gate, before the keep's door
            if let Some(c) = st.castle_of(r.idx).filter(|c| c.towered()) {
                let i = c.at(w, c.axis(), c.court().3 - 2);
                if tiles.contains(&i) && st.reserved[i] == 0 {
                    best = i as i64;
                    best_d = -1.0;
                }
            }
            for &i in tiles {
                let d = ((i % w) as f64 - cx).abs() + ((i / w) as f64 - cy).abs();
                if d < best_d && st.reserved[i] == 0 {
                    best_d = d;
                    best = i as i64;
                }
            }
            if best < 0 {
                st.problems.push(format!("{} has no walkable tile", r.name));
                // the region is still listed (every index of `dim.regions` names its region), at the
                // tile of it nearest its middle, walkable or not; with no zone anchored there
                let own: Vec<usize> = (0..st.dim.region.len()).filter(|&i| st.dim.region[i] == r.idx as i16).collect();
                let pool = if tiles.is_empty() { &own } else { tiles };
                let len = (pool.len() as f64).max(1.0);
                let (cx, cy) = (pool.iter().fold(0.0, |a, &i| a + (i % w) as f64) / len, pool.iter().fold(0.0, |a, &i| a + (i / w) as f64) / len);
                let at = pool.iter().copied().min_by(|&i, &j| {
                    let d = |i: usize| ((i % w) as f64 - cx).abs() + ((i / w) as f64 - cy).abs();
                    d(i).total_cmp(&d(j))
                });
                let (x, y) = at.map_or((cx, cy), |i| ((i % w) as f64, (i / w) as f64));
                let info = RegionInfo { id: r.id.clone(), name: r.name.clone(), biome: r.biome.name().into(), elev: r.elev, x, y, color: r.color.clone() };
                set_region(&mut st.dim, r.idx, info);
                continue;
            }
            let best = best as usize;
            st.anchors.insert(best, r.id.clone());
            st.reserved[best] = 1;
            let info = RegionInfo { id: r.id.clone(), name: r.name.clone(), biome: r.biome.name().into(), elev: r.elev, x: (best % w) as f64, y: (best / w) as f64, color: r.color.clone() };
            set_region(&mut st.dim, r.idx, info);
        }
    }

    for k in 0..sts.len() {
        let si = sts[k].si;
        for ri in 0..ctx.stacks[si].regions.len() {
            let r: RegionBP = ctx.stacks[si].regions[ri].clone();
            let rid = RegionId { stack: si, idx: ri };
            // a pier that carries the way to an island goes first: it has the fewest places it can be
            // (so does a castle's keep, which has one place: its court)
            let rank = |f: &Feature| if matches!(f, Feature::Dock { edge_id: Some(_), .. }) { 0.5 } else if is_keep(&r, f) { -1.0 } else { order(f) };
            let mut feats = r.feats.clone();
            feats.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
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
        crate::stack_scenery::dress_castle_gates(st);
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
            let mut radius = 1;
            if at.is_none() && !optional && (st.terrain.is_some() || st2.terrain.is_some()) {
                // A vertical passage only needs one reachable landing on each terrace.
                radius = 0;
                at = find_block(st, r.idx, &mut Vec::new(), 0, 0, 0, 0, None);
                to = find_block(st2, other.idx, &mut Vec::new(), 0, 0, 0, 0, None);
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
            reserve(st, at.0 - radius, at.1 - radius, at.0 + radius, at.1 + radius);
            reserve(st2, to.0 - radius, to.1 - radius, to.0 + radius, to.1 + radius);
            pts.entry(*other).or_default().push(to);
            let mut here = entrance(format!("v.{edge_id}"), at.0, at.1, label, style.name(), req, edge_id, None);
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
            doors.insert(edge_id.clone(), Door { dim: st.dim.id.clone(), x: at.0 as usize, y: at.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
        }
        Feature::Entrance { .. } | Feature::House => place_building(&mut sts[k], k, r, rid, f, pts, lot_cache, doors, stack_kind),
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
            let at = find_block(st, r.idx, pts.entry(rid).or_default(), -2, -2, 2, 2, None);
            let Some(at) = at.or_else(|| st.terrain.as_ref().and_then(|_| compact_pocket(st, r.idx))) else {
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
                _ => style_of(r.biome).rim.first().copied().unwrap_or(D::ROCK),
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
            st.barriers.insert(gt, edge_id.clone());
            st.anchors.insert((at.1 * w + at.0) as usize, loc.clone());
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
                let at = spot_for(st, r.idx, obj.kind, matches!(obj.kind, ObjKind::Chest | ObjKind::Source), pts.entry(rid).or_default());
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
