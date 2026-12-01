//! A launch is aimed at a tile. The same range and clearance test serves play and world validation.
use crate::tiles::Layers;
use content::{tile, D, T};
use indexmap::IndexMap;
use pcore::types::{Dimension, LogicGraph, ObjKind, PlaceStyle, Req};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::stack_base::ST;
use crate::tile_util::map_obj;

pub const FLOWER_RANGE: i32 = 4;
pub const HOOKSHOT_RANGE: i32 = 5;

pub fn landings(dim: &Dimension, from: usize, range: i32, blocked: impl Fn(usize) -> bool) -> Vec<usize> {
    let (x, y) = ((from % dim.w) as i32, (from / dim.w) as i32);
    let at = |x: i32, y: i32| y as usize * dim.w + x as usize;
    let region = dim.region[from];
    let clear = |i: usize| {
        dim.region[i] == region
            && !blocked(i)
            && (dim.solid[i] == 0 && dim.elev[i].abs_diff(dim.elev[from]) <= 1
                || tile(dim.ground[i]).liquid && dim.elev[i] <= dim.elev[from])
    };
    let mut out = Vec::new();
    if region < 0 || !clear(from) {
        return out;
    }
    for ny in (y - range).max(0)..=(y + range).min(dim.h as i32 - 1) {
        for nx in (x - range).max(0)..=(x + range).min(dim.w as i32 - 1) {
            let (dx, dy) = (nx - x, ny - y);
            let d2 = dx * dx + dy * dy;
            let end = at(nx, ny);
            if d2 == 0 || d2 > range * range || dim.solid[end] != 0 || tile(dim.ground[end]).liquid || !clear(end) {
                continue;
            }
            // Supercover from centre to centre. At an exact corner both side cells must be clear.
            let (ax, ay) = (dx.abs(), dy.abs());
            let (mut ix, mut iy) = (0, 0);
            let mut ok = true;
            while ix < ax || iy < ay {
                let (cx, cy) = (x + ix * dx.signum(), y + iy * dy.signum());
                let (tx, ty) = ((2 * ix + 1) * ay, (2 * iy + 1) * ax);
                if tx == ty && (!clear(at(cx + dx.signum(), cy)) || !clear(at(cx, cy + dy.signum()))) {
                    ok = false;
                    break;
                }
                if tx <= ty {
                    ix += 1;
                }
                if tx >= ty {
                    iy += 1;
                }
                if !clear(at(x + ix * dx.signum(), y + iy * dy.signum())) {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push(end);
            }
        }
    }
    out
}

pub(crate) fn add_flower(dim: &mut Dimension, i: usize) {
    let mut o = map_obj(
        format!("flower.{}.{i}", dim.id),
        ObjKind::Entrance,
        i % dim.w,
        i / dim.w,
        "Launch flower",
    );
    o.style = Some(PlaceStyle::LaunchFlower.name().into());
    dim.objects.push(o);
}

/// The long island sends the player off its far end. Its flower cannot reach any tile on
/// the western shore. Players return to the approach by walking around the inlet.
pub(crate) fn seed_underworld(st: &mut ST) {
    let d = &mut st.dim;
    let mut used: std::collections::HashSet<usize> = d.objects.iter().map(|o| o.y as usize * d.w + o.x as usize).collect();
    for candidates in &st.interior {
        let long_island = st.rng.chance(0.16);
        for &c in candidates {
            let (x, y) = (c % d.w, c / d.w);
            let island_w = if long_island { 4 } else { 2 + x % 2 };
            let island_h = 2 + y % 2;
            if x < 2 || y < 2 || x + island_w + 2 > d.w || y + island_h + 2 > d.h {
                continue;
            }
            let area = (y - 2..y + island_h + 2).flat_map(|yy| (x - 2..x + island_w + 2).map(move |xx| (xx, yy)));
            if !area.clone().all(|(xx, yy)| {
                let i = yy * d.w + xx;
                d.solid[i] == 0
                    && d.region[i] == d.region[c]
                    && d.elev[i] == d.elev[c]
                    && d.ground[i] == T::CAVE
                    && st.reserved[i] == 0
                    && !used.contains(&i)
                    && !st.barriers.contains_key(&i)
                    && !st.anchors.contains_key(&i)
            }) {
                continue;
            }
            for (xx, yy) in area {
                let i = yy * d.w + xx;
                used.insert(i);
                if xx == x - 2 || yy == y - 2 || xx == x + island_w + 1 || yy == y + island_h + 1 {
                    continue;
                }
                d.deco[i] = D::NONE;
                if xx < x || yy < y || xx >= x + island_w || yy >= y + island_h {
                    d.ground[i] = T::WATER;
                    d.solid[i] = 1;
                } else {
                    // This narrow islet has no closed rock rim to support a higher walkable top.
                    d.ground[i] = T::STONE;
                }
            }
            d.deco[c - 2] = D::NONE;
            add_flower(d, c - 2);
            add_flower(d, if long_island { c + island_w - 1 + (island_h - 1) * d.w } else { c });
            break;
        }
    }
}

const NO_AREA: usize = usize::MAX;

fn neighbours(d: &Dimension, i: usize) -> impl Iterator<Item = usize> {
    let x = i % d.w;
    [
        i.checked_sub(d.w),
        (i + d.w < d.ground.len()).then_some(i + d.w),
        (x > 0).then(|| i - 1),
        (x + 1 < d.w).then_some(i + 1),
    ]
    .into_iter()
    .flatten()
}

/// Condense reversible walking into single vertices. Gates stay closed during this pass.
fn walking_areas(d: &Dimension, barriers: &IndexMap<usize, String>, count: &mut usize) -> Vec<usize> {
    let mut areas = vec![NO_AREA; d.ground.len()];
    let floor = |i| d.solid[i] == 0 && !barriers.contains_key(&i) && d.zone[i] >= 0;
    for start in 0..areas.len() {
        if areas[start] != NO_AREA || !floor(start) {
            continue;
        }
        let area = *count;
        *count += 1;
        areas[start] = area;
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for j in neighbours(d, i) {
                if areas[j] == NO_AREA && d.zone[j] == d.zone[start] && floor(j) {
                    areas[j] = area;
                    todo.push(j);
                }
            }
        }
    }
    areas
}

fn reachable(start: usize, edges: &[HashSet<usize>]) -> HashSet<usize> {
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(i) = todo.pop() {
        for &j in &edges[i] {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

/// A logic location promises access to its checks, exits and resources, including after any
/// legal landing. Its walking areas may connect by different routes in each direction.
/// An exit into another map counts when the player can get back around without another item.
pub(crate) fn check_routes(layers: &Layers, graph: &LogicGraph, problems: &mut Vec<String>) {
    if !(0..layers.len()).any(|k| layers.get(k).0.objects.iter().any(|o| o.is_launch_flower())) {
        return;
    }
    let mut count = 0;
    let areas: Vec<_> = (0..layers.len())
        .map(|k| {
            let (d, barriers, _) = layers.get(k);
            walking_areas(d, barriers, &mut count)
        })
        .collect();
    let mut forward = vec![HashSet::new(); count];
    let mut backward = vec![HashSet::new(); count];
    let mut join = |a: usize, b: usize| {
        if a != b && a != NO_AREA && b != NO_AREA {
            forward[a].insert(b);
            backward[b].insert(a);
        }
    };
    let empty_caps = pcore::req::Caps {
        any_time: Some(graph.time_flows),
        ..Default::default()
    };
    let empty_items = pcore::record::Record::new();
    let free = |req: &Req| pcore::req::eval_req(req, &empty_caps, &empty_items);
    let free_edges: HashMap<_, _> = graph
        .edges
        .iter()
        .filter(|e| free(&e.req) && e.lock.is_none())
        .map(|e| (e.id.as_str(), e))
        .collect();
    let dims: HashMap<_, _> = (0..layers.len()).map(|k| (layers.get(k).0.id.as_str(), k)).collect();
    let mut flower_zones = Vec::new();
    for (k, area) in areas.iter().enumerate() {
        let (d, barriers, anchors) = layers.get(k);
        let mut zones = BTreeMap::<i32, HashSet<usize>>::new();
        for f in &d.objects {
            let i = f.y as usize * d.w + f.x as usize;
            if f.is_launch_flower() {
                let targets = landings(d, i, FLOWER_RANGE, |j| {
                    barriers.contains_key(&j) || d.solid[j] == 0 && d.zone[j] != d.zone[i]
                });
                if area[i] == NO_AREA || targets.is_empty() {
                    problems.push(format!("{} has no accessible flower landing in {}", f.id, d.name));
                    continue;
                }
                zones.entry(d.zone[i]).or_default();
                for j in targets {
                    join(area[i], area[j]);
                }
            } else if let (Some(to), Some(edge)) = (&f.to, f.edge_id.as_deref().and_then(|id| free_edges.get(id))) {
                if f.req.as_ref().is_some_and(|req| !free(req)) {
                    continue;
                }
                let Some(&dest) = dims.get(to.dim.as_str()) else { continue };
                let target = layers.get(dest).0;
                let j = to.y as usize * target.w + to.x as usize;
                if area[i] == NO_AREA || areas[dest].get(j).copied().unwrap_or(NO_AREA) == NO_AREA {
                    continue;
                }
                let here = &d.zone_loc[d.zone[i] as usize];
                let there = &target.zone_loc[target.zone[j] as usize];
                if (here == &edge.a && there == &edge.b) || (edge.one_way != Some(true) && here == &edge.b && there == &edge.a) {
                    join(area[i], areas[dest][j]);
                }
            }
        }
        // Treat each contiguous gate footprint separately. Two disconnected tiles carrying
        // the same edge id cannot teleport the player between different walking areas.
        let mut visited = HashSet::new();
        for (&start, id) in barriers {
            let Some(edge) = free_edges.get(id.as_str()) else { continue };
            if !visited.insert(start) {
                continue;
            }
            let mut a = HashSet::new();
            let mut b = HashSet::new();
            let mut todo = vec![start];
            while let Some(i) = todo.pop() {
                for j in neighbours(d, i) {
                    if barriers.get(&j) == Some(id) && visited.insert(j) {
                        todo.push(j);
                    }
                    if area[j] == NO_AREA {
                        continue;
                    }
                    let loc = &d.zone_loc[d.zone[j] as usize];
                    if loc == &edge.a {
                        a.insert(area[j]);
                    }
                    if loc == &edge.b {
                        b.insert(area[j]);
                    }
                }
            }
            for &from in &a {
                for &to in &b {
                    join(from, to);
                    if edge.one_way != Some(true) {
                        join(to, from);
                    }
                }
            }
        }
        if !zones.is_empty() {
            for (i, &part) in area.iter().enumerate().filter(|(_, part)| **part != NO_AREA) {
                if let Some(parts) = zones.get_mut(&d.zone[i]) {
                    parts.insert(part);
                }
            }
            for (z, parts) in zones {
                let loc = &d.zone_loc[z as usize];
                let anchor = anchors.iter().find(|(_, id)| *id == loc).map(|(&i, _)| area[i]);
                flower_zones.push((loc, anchor, parts));
            }
        }
    }
    for (loc, anchor, parts) in flower_zones {
        let Some(start) = anchor.filter(|&i| i != NO_AREA) else {
            problems.push(format!("Flower zone {loc} has no accessible anchor"));
            continue;
        };
        if parts.len() > 1 && (!parts.is_subset(&reachable(start, &forward)) || !parts.is_subset(&reachable(start, &backward))) {
            problems.push(format!("Flower landings in {loc} leave an unreachable or trapped walking area"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::new_dim;
    use crate::tiles::Layer;
    use pcore::types::{DimKind, DimPos, Edge, GateKind};

    fn room(id: &str, width: usize) -> Layer {
        let mut d = new_dim(id, id, DimKind::Interior, width, 1, width, 1, None);
        d.region.fill(0);
        d.zone.fill(0);
        d.zone_loc.push(id.into());
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        Layer {
            dim: d,
            barriers: IndexMap::new(),
            anchors: IndexMap::from([(0, id.into())]),
        }
    }

    fn door(layer: &mut Layer, x: usize, edge: &str, dest: &str, to_x: usize) {
        let mut o = map_obj(edge, ObjKind::Entrance, x, 0, "Passage");
        o.to = Some(DimPos {
            dim: dest.into(),
            x: to_x as f64,
            y: 0.0,
        });
        o.edge_id = Some(edge.into());
        layer.dim.objects.push(o);
    }

    #[test]
    fn free_aim_respects_corners_water_and_the_full_gate_footprint() {
        let mut d = new_dim("aim", "aim", DimKind::Interior, 7, 5, 7, 5, None);
        d.region.fill(0);
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        let at = |x: usize, y: usize| 7 * y + x;
        let start = at(1, 1);
        let water = at(2, 1);
        d.ground[water] = T::WATER;
        d.solid[water] = 1;
        let open = landings(&d, start, FLOWER_RANGE, |_| false);
        assert!(open.contains(&at(5, 1)) && open.contains(&at(3, 3)));
        assert!(!open.contains(&water) && !open.contains(&at(6, 1)));
        // The marked center is on the other row of a two-tile flooded gate.
        let footprint = [at(2, 0), water];
        let gate = landings(&d, start, FLOWER_RANGE, |i| footprint.contains(&i));
        assert!(!gate.contains(&at(5, 1)) && !gate.contains(&at(2, 2)));
        assert!(gate.contains(&at(1, 3)));
    }

    #[test]
    fn one_way_landing_can_escape_through_another_map() {
        let mut cave = room("cave", 4);
        cave.dim.solid[1] = 1;
        cave.dim.ground[1] = T::WATER;
        add_flower(&mut cave.dim, 0);
        let mut hall = room("hall", 2);
        // The isolated landing at x=2 has no flower. Its one-way door reaches
        // a hall whose other end leads back to the original cave shore.
        door(&mut cave, 3, "out", "hall", 0);
        door(&mut hall, 1, "back", "cave", 0);
        let layers = Layers {
            sts: vec![],
            ins: vec![cave, hall],
        };
        let edge = |id: &str, a: &str, b: &str| Edge {
            id: id.into(),
            a: a.into(),
            b: b.into(),
            req: Req::None,
            gate: GateKind::Open,
            one_way: Some(true),
            lock: None,
        };
        let mut graph = LogicGraph {
            time_flows: true,
            start: "cave".into(),
            goal: "gem".into(),
            locs: vec![],
            checks: vec![],
            sources: vec![],
            edges: vec![edge("out", "cave", "hall"), edge("back", "hall", "cave")],
        };
        let check = |g: &LogicGraph| {
            let mut problems = Vec::new();
            check_routes(&layers, g, &mut problems);
            problems
        };
        assert!(check(&graph).is_empty());
        graph.edges[1].req = Req::Has {
            item: "hookshot".into(),
            n: None,
        };
        assert!(!check(&graph).is_empty(), "escape cannot depend on finding a future item");
        graph.edges[1] = edge("back", "cave", "hall");
        assert!(!check(&graph).is_empty(), "the one-way exit cannot be used backwards");
        graph.edges.clear();
        assert!(!check(&graph).is_empty(), "an isolated landing with no escape must fail");
    }
}
