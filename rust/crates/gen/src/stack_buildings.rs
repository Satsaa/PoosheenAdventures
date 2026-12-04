//! Port of `demo/src/gen/stackFeatures.ts`, part 4: buildings and cave mouths (the footprints of
//! houses and halls, the lots of a town).

use pcore::types::BiomeId;
use std::collections::HashMap;

use content::{is_building, is_land, D, T};
use pcore::types::{DimKind, Dir, ObjKind, Structure, Xy};
use shape::shape::level_when_solid;

use crate::blueprint::{Feature, RegionBP, RegionId};
use crate::stack_base::ST;
use crate::stack_features::{entrance, far_from, find_block, free_block, reserve, spot_for, Door, DoorMap, Pt};
use crate::stack_mouths::{cliff_mouth, rim_mouth};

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
/// Footprints as offsets from the tile in front of the door. Every one covers (0, -1), where the
/// door is, and the front wall either side of it, (-1, -1) and (1, -1): a door stands in a straight
/// run of its wall (`Dimension::in_straight_wall`).
fn houses() -> Vec<Shape> {
    vec![
        rect(-1, 1, -2, -1),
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

/// Whether `f` is the keep of the castle `r`: the sanctum where the castle holds it, or the hall
/// with the royal treasury (`logic_places`).
pub(crate) fn is_keep(r: &RegionBP, f: &Feature) -> bool {
    r.biome == BiomeId::Castle
        && matches!(f, Feature::Entrance { style, label, .. } if style.name() == "sanctum" || content::is_keep_name(label))
}

/// `[x0, y0, x1]`: the block a footprint needs, one tile of room round it (its bottom is the door's row + 1).
fn bounds(s: &Shape) -> (i64, i64, i64) {
    let x0 = s.iter().map(|o| o.0).min().unwrap() - 1;
    let y0 = s.iter().map(|o| o.1).min().unwrap() - 1;
    let x1 = s.iter().map(|o| o.0).max().unwrap() + 1;
    (x0, y0, x1)
}

/// An entrance (a building, a cave mouth) or a house nobody needs to enter.
#[allow(clippy::too_many_arguments)]
pub(crate) fn place_building(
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
        Feature::Entrance { edge_id, style, label, req, .. } => (edge_id.as_str(), style.name(), label.as_str(), Some(req)),
        _ => ("", "", "", None),
    };
    let kind = if is_house { "house" } else { style };
    // buildings are made of tiles and come in different shapes; a cave, and every way in below the
    // land or above it, opens in the land itself instead (a face of higher ground, or a hole)
    let built = stack_kind == DimKind::Overworld && kind != "cave";
    let plain = houses()[0].clone();
    // a hall tries one of its largest shapes first, then one of each smaller size, then a plain house
    let tries: Vec<Shape> = if built { halls(kind).unwrap_or_else(|| vec![houses()]).iter().map(|sizes| st.rng.pick(sizes).clone()).collect() } else { vec![plain.clone()] };
    let mut shape = tries[0].clone();
    let mut at: Option<Pt> = None;
    let p_ = pts.entry(rid).or_default();
    let door_obj = |x: i64, y: i64, dir: Dir| entrance(format!("d.{edge_id}"), x, y, label, style, req.unwrap(), edge_id, Some(dir));
    if f.stands_free() {
        // a way that stands free (a grotto's hole) is a reward of its own: it goes where a chest would
        let Some(m) = spot_for(st, r.idx, ObjKind::Entrance, true, p_) else {
            st.problems.push(format!("no room for {label} in {}", r.name));
            return;
        };
        reserve(st, m.0 - 1, m.1 - 1, m.0 + 1, m.1 + 1);
        st.dim.objects.push(entrance(format!("d.{edge_id}"), m.0, m.1, label, style, req.unwrap(), edge_id, None));
        st.mouths[r.idx].push((m.1 * w + m.0) as usize);
        doors.insert(edge_id.into(), Door { dim: st.dim.id.clone(), x: m.0 as usize, y: m.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
        return;
    }
    if !is_house && !built {
        // a way into the ground opens in the face of a cliff that looks south, where there is one
        if let Some(m) = cliff_mouth(st, r.idx, p_) {
            st.dim.objects.push(door_obj(m.0, m.1, Dir::N));
            st.mouths[r.idx].push((m.1 * w + m.0) as usize);
            doors.insert(edge_id.into(), Door { dim: st.dim.id.clone(), x: m.0 as usize, y: m.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
            p_.push(m);
            return;
        }
        // none in its region: it is a hole down, standing free like a grotto's (and left by a
        // pedestal of light, `tiles`), never a door in a heap of rock, stalagmites or pillars
        let Some(m) = spot_for(st, r.idx, ObjKind::Entrance, false, p_) else {
            st.problems.push(format!("no room for {label} in {}", r.name));
            return;
        };
        reserve(st, m.0 - 1, m.1 - 1, m.0 + 1, m.1 + 1);
        st.dim.objects.push(entrance(format!("d.{edge_id}"), m.0, m.1, label, content::SUNK_ENTRANCE.name(), req.unwrap(), edge_id, None));
        st.mouths[r.idx].push((m.1 * w + m.0) as usize);
        doors.insert(edge_id.into(), Door { dim: st.dim.id.clone(), x: m.0 as usize, y: m.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
        return;
    }
    let all: Vec<Shape> = tries.iter().cloned().chain(std::iter::once(plain.clone())).collect();
    // A castle's keep stands in its court, on the gate's axis with its back to the north wall: the
    // largest hall that leaves a way round it and room before its door.
    if built && is_keep(r, f) {
        if let Some(c) = st.castle_of(r.idx) {
            let (cx0, cy0, cx1, cy1) = c.court();
            let (cx0, cy0, cx1, cy1) = ((c.x0 + cx0) as i64, (c.y0 + cy0) as i64, (c.x0 + cx1) as i64, (c.y0 + cy1) as i64);
            let x = (c.x0 + c.axis()) as i64;
            for s in &tries {
                let (x0, y0, x1) = bounds(s);
                let y = cy0 - y0;
                let fits = x + x0 > cx0 && x + x1 < cx1 - 1 && y + 3 <= cy1;
                let supported = st.terrain.is_none() || s.iter().all(|&(dx, dy)| level_when_solid(&st.dim, ((y + dy) * w + x + dx) as usize));
                // (the court's own centre, a tile before the door, is already kept clear)
                if fits && supported && free_block(st, r.idx, x + x0, y + y0, x + x1, y) {
                    shape = s.clone();
                    at = Some((x, y));
                    p_.push((x, y));
                    reserve(st, x + x0, y + y0, x + x1, y + 1);
                    break;
                }
            }
        }
    }
    // A compact fort can use the north curtain as its keep. Put the existing entrance at
    // the foot of that wall, with a clear approach from the yard and its original gate condition.
    let court_door = if at.is_none() && is_keep(r, f) {
        st.castle_of(r.idx).and_then(|castle| {
            let (left, north, right, _) = castle.court();
            (left..right).filter_map(|x| {
                let tile = castle.at(st.w, x, north);
                let (mx,my) = ((tile % st.w) as i64,(tile / st.w) as i64);
                (st.dim.ground[tile-st.w] == T::WALL && free_block(st,r.idx,mx,my,mx,my+1))
                    .then_some((x.abs_diff(castle.axis()),mx,my))
            }).min().map(|(_,x,y)| (x,y,Dir::N))
        })
    } else { None };
    let in_court = at.is_some();
    for s in all.iter().filter(|_| !in_court && court_door.is_none()) {
        let (x0, y0, x1) = bounds(s);
        let supported = |x: i64, y: i64| st.terrain.is_none() || s.iter().all(|&(dx,dy)| level_when_solid(&st.dim, ((y+dy)*w+x+dx) as usize));
        // a town is laid out: houses stand in rows along streets, on the lot nearest the square that is still free
        if r.biome == BiomeId::Town && kind == "house" {
            let ls = lot_cache.entry(rid).or_insert_with(|| lots(st, r));
            at = ls.iter().copied().find(|l| free_block(st, r.idx, l.0 + x0, l.1 + y0, l.0 + x1, l.1 + 1) && supported(l.0,l.1));
        }
        if let Some(a) = at {
            p_.push(a);
        }
        if at.is_none() {
            at = find_block(st, r.idx, p_, x0, y0, x1, 1, Some(&supported));
        }
        if let Some(a) = at {
            shape = s.clone();
            reserve(st, a.0 + x0, a.1 + y0, a.0 + x1, a.1 + 1);
            break;
        }
    }
    if at.is_none() && built && court_door.is_none() {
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
                && !st.barriers.contains_key(&i)
                && st.dim.elev[i] == e
                && !is_building(st.dim.deco[i])
                && is_land(st.dim.ground[i])
                && level_when_solid(&st.dim, i)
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
        // A required interior can open in the hillside or through a cellar
        // stair on a narrow terrace. Both keep the original progression lock.
        let mut m = court_door.or_else(|| {
            if !built || st.terrain.is_some() { rim_mouth(st, r.idx) } else { None }
        });
        if let Some((x,y,_)) = court_door {
            reserve(st,x,y,x,y);
        }
        if m.is_none() && st.terrain.is_some() {
            if let Some((x, y)) = find_block(st, r.idx, &mut Vec::new(), 0, 0, 0, 0, None) {
                reserve(st, x, y, x, y);
                m = Some((x, y, Dir::N));
            }
        }
        let Some((mx, my, dir)) = m else {
            st.problems.push(format!("no room for {label} in {}", r.name));
            return;
        };
        st.dim.objects.push(door_obj(mx, my, dir));
        st.mouths[r.idx].push((my * w + mx) as usize);
        doors.insert(edge_id.into(), Door { dim: st.dim.id.clone(), x: mx as usize, y: my as usize, st: k, obj: st.dim.objects.len() - 1 });
        p_.push((mx, my));
        return;
    };
    // (only a building comes here: every other way in opened in the land above)
    let deco = D::HOUSE;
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
            st.rng.range(1, 2) as u8
        } else if kind == "shop" {
            1
        } else {
            2
        };
        structures.push(Structure { id, kind: kind.into(), style: sty, tiles: tiles.to_vec(), door: Xy { x: at.0 as f64, y: at.1 as f64 }, floors });
    }
    if r.biome == BiomeId::Town {
        st.mouths[r.idx].push((at.1 * w + at.0) as usize); // every door is on a street
    }
    if is_house {
        return;
    }
    st.dim.objects.push(door_obj(at.0, at.1, Dir::N));
    st.mouths[r.idx].push((at.1 * w + at.0) as usize);
    doors.insert(edge_id.into(), Door { dim: st.dim.id.clone(), x: at.0 as usize, y: at.1 as usize, st: k, obj: st.dim.objects.len() - 1 });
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
        out.sort_by(|p, q| key(p).total_cmp(&key(q)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every footprint has its front wall either side of the door, so the door stands in a
    /// straight run of it.
    #[test]
    fn every_door_has_front_wall_on_both_sides() {
        let halls = ["dungeon", "sanctum", "shop"].into_iter().flat_map(|k| halls(k).unwrap().into_iter().flatten());
        for s in houses().into_iter().chain(halls) {
            for x in -1..=1 {
                assert!(s.contains(&(x, -1)), "{s:?} lacks ({x}, -1)");
            }
        }
    }
}
