//! Port of `demo/src/gen/stackBase.ts`, part 3: the gated openings cut through region rims
//! (`carveOpenings`, `openCliff`).

use pcore::types::BiomeId;
use canon::U8a;
use content::{D, T};
use pcore::types::{DimKind, Dir, GateKind, ObjKind};

use crate::blueprint::Ctx;
use crate::stack_base::{cave_drop, CAVE_FACE, ST};
use crate::tile_util::{flight_depth, get, lay_flight, map_obj, style_of, truthy};

/// A way cut through two rims: where it starts and ends, the tiles cut, its direction, and the open
/// ground beside it that is walled up.
struct Cand {
    pa: usize,
    pb: usize,
    path: Vec<usize>,
    d: usize,
    walls: Vec<usize>,
}

/// Carve one gated opening per region edge: a straight, one-tile-wide cut through both rims.
pub fn carve_openings(ctx: &mut Ctx, st: &mut ST, drop: &mut dyn FnMut(&mut Ctx, &str)) {
    let (w, h) = (st.w, st.h);
    let (wi, hi) = (w as i64, h as i64);
    let mut carved = U8a::new(w * h);
    let openings = st.bp(ctx).openings.clone();
    for op in &openings {
        let mut cands: Vec<Cand> = Vec::new();
        // the longest way through: twice the wall between the two regions (five tiles) and one more, for
        // a border that runs at a slant. A cave's wall is as thick as the faces on either side of it up to
        // the top of the walls, two tiles a level, with a tile of top between (stack_base): thicker than
        // five where a floor lies more than a level under the top.
        let thick = if st.bp(ctx).kind == DimKind::Underworld {
            let regions = &st.bp(ctx).regions;
            let (ea, eb) = (regions[op.a].elev, regions[op.b].elev);
            2 * CAVE_FACE + 1 + cave_drop(ea, eb) + cave_drop(eb, ea)
        } else {
            5
        };
        let longest = 2 * thick + 1;
        // First look for a cut whose sides are already solid. If the border runs too diagonally for
        // that, accept a cut with open ground beside it and wall that ground up.
        for force in [false, true] {
            if !cands.is_empty() {
                break;
            }
            for &i in &st.interior[op.a] {
                if st.reserved[i] != 0 {
                    continue;
                }
                let (x, y) = ((i % w) as i64, (i / w) as i64);
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let mut path: Vec<usize> = Vec::new();
                    let mut walls: Vec<usize> = Vec::new();
                    let (mut cx, mut cy) = (x + dx, y + dy);
                    let mut ok = true;
                    let mut seen_b = false;
                    while ok && path.len() <= longest as usize {
                        if cx < 1 || cy < 1 || cx >= wi - 1 || cy >= hi - 1 {
                            ok = false;
                            break;
                        }
                        let j = (cy * wi + cx) as usize;
                        let rj = st.owner[j];
                        if st.border[j] == 0 {
                            ok = rj == op.b as i16 && path.len() >= 2 && seen_b && st.reserved[j] == 0;
                            break;
                        }
                        if rj == op.b as i16 {
                            seen_b = true;
                        } else if rj != op.a as i16 || seen_b {
                            ok = false;
                            break;
                        }
                        // both sides of the cut must stay solid, or the gate could be walked around
                        let l = ((cy + dx) * wi + cx + dy) as usize;
                        let r2 = ((cy - dx) * wi + cx - dy) as usize;
                        if carved[l] != 0 || carved[r2] != 0 || carved[j] != 0 {
                            ok = false;
                            break;
                        }
                        for side in [l, r2] {
                            if st.border[side] != 0 {
                                continue;
                            }
                            if !force || st.reserved[side] != 0 || (st.owner[side] != op.a as i16 && st.owner[side] != op.b as i16) {
                                ok = false;
                                break;
                            }
                            walls.push(side);
                        }
                        if !ok {
                            break;
                        }
                        path.push(j);
                        cx += dx;
                        cy += dy;
                    }
                    if ok && path.len() >= 2 && path.len() <= longest as usize && st.border[(cy * wi + cx) as usize] == 0 {
                        let d = if dy != 0 {
                            if dy > 0 {
                                2
                            } else {
                                0
                            }
                        } else if dx > 0 {
                            1
                        } else {
                            3
                        };
                        cands.push(Cand { pa: i, pb: (cy * wi + cx) as usize, path, walls, d });
                    }
                }
            }
        }
        if cands.is_empty() && op.optional == Some(true) {
            drop(ctx, &op.edge_id);
            continue;
        }
        let bp = &ctx.stacks[st.si];
        if cands.is_empty() {
            st.problems.push(format!("no room for {} between {} and {}", op.label, bp.regions[op.a].name, bp.regions[op.b].name));
            continue;
        }
        // (a water gate on the native terrain takes a cut with a seat for its water, if one has one)
        let native_water = op.gate == GateKind::Water && ctx.landscape.is_some() && bp.kind == DimKind::Overworld;
        if native_water {
            let seated: Vec<bool> = cands.iter().map(|k| water_gate_tile(&st.dim, &st.owner, op.a, k, false).is_some()).collect();
            if seated.contains(&true) {
                let mut keep = seated.into_iter();
                cands.retain(|_| keep.next().unwrap());
            } else if op.optional == Some(true) && !cands.iter().any(|k| water_gate_tile(&st.dim, &st.owner, op.a, k, true).is_some()) {
                // (water held by nothing would stand over the ground beside it: a way that may be
                // left out is, as one with no room is)
                drop(ctx, &op.edge_id);
                continue;
            }
        }
        // (and a cut with ground off the native cliff faces for its gate: never a door in a face
        // reached along the top of a wall)
        if op.gate != GateKind::Water && op.one_way != Some(true) && st.wall.is_some() {
            let off: Vec<bool> = cands.iter().map(|k| k.path.iter().any(|&t| !on_face(st, t) && choke(st, k, t))).collect();
            if off.contains(&true) {
                let mut keep = off.into_iter();
                cands.retain(|_| keep.next().unwrap());
            } else if op.optional == Some(true) {
                // (a shortcut that could only be gated on top of a wall is left out)
                drop(ctx, &op.edge_id);
                continue;
            }
        }
        // (and, for a door, a cut with a tile in a straight run of its wall once cut, off the native
        // cliff faces: `content::GateKindDef::door`, `Dimension::in_straight_wall`)
        if content::is_door(op.gate) {
            let dir_of = |k: &Cand| [Dir::N, Dir::E, Dir::S, Dir::W][k.d];
            let fits: Vec<bool> = cands
                .iter()
                .map(|k| {
                    let was: Vec<(usize, u8)> = k.walls.iter().chain(&k.path).map(|&t| (t, st.dim.solid[t])).collect();
                    k.walls.iter().for_each(|&t| st.dim.solid[t] = 1);
                    k.path.iter().for_each(|&t| st.dim.solid[t] = 0);
                    let fits = k.path.iter().any(|&t| !on_face(st, t) && st.dim.in_straight_wall(t % w, t / w, dir_of(k)));
                    was.into_iter().rev().for_each(|(t, s)| st.dim.solid[t] = s);
                    fits
                })
                .collect();
            if fits.contains(&true) {
                let mut keep = fits.into_iter();
                cands.retain(|_| keep.next().unwrap());
            }
        }
        let min = cands.iter().map(|c| c.path.len()).min().unwrap();
        cands.retain(|k| k.path.len() <= min + 1);
        let fewest = cands.iter().map(|k| k.walls.len()).min().unwrap();
        cands.retain(|k| k.walls.len() == fewest);
        // a way through goes through a straight stretch of wall where there is one: an outward corner
        // of raised ground within reach of it could not be cut at 45 degrees (the way would be in its
        // diagonal's place), and would stay square
        let dim = &st.dim;
        let turns = |k: &Cand| -> usize {
            let mut m = 0;
            let mut seen = std::collections::HashSet::new(); // (only asked, never iterated)
            for &j in std::iter::once(&k.pa).chain(k.path.iter()).chain(std::iter::once(&k.pb)) {
                let (jx, jy) = (j % w, j / w);
                for yy in jy.saturating_sub(3).max(1)..=(h - 2).min(jy + 3) {
                    for xx in jx.saturating_sub(3).max(1)..=(w - 2).min(jx + 3) {
                        let t = yy * w + xx;
                        if !seen.insert(t) {
                            continue;
                        }
                        let e = dim.elev[t];
                        if (dim.elev[t - 1] < e || dim.elev[t + 1] < e) && (dim.elev[t - w] < e || dim.elev[t + w] < e) {
                            m += 1;
                        }
                    }
                }
            }
            m
        };
        if cands.len() > 1 {
            let tv: Vec<usize> = cands.iter().map(turns).collect();
            let least = *tv.iter().min().unwrap();
            let mut k = 0;
            cands.retain(|_| {
                k += 1;
                tv[k - 1] == least
            });
        }
        let c = st.rng.pick(&cands);
        let ra = &bp.regions[op.a];
        let rb = &bp.regions[op.b];
        for &t in &c.walls {
            st.border[t] = 1;
            st.dim.solid[t] = 1;
            let owner = &bp.regions[st.owner[t] as usize];
            let sty = style_of(owner.biome);
            if let Some(rise) = sty.rim_rise.filter(|&x| x != 0.0 && !(st.dim.kind == DimKind::Overworld && ctx.landscape.is_some())) {
                st.dim.ground[t] = sty.rim_ground.unwrap();
                st.dim.elev[t] = st.terrain.as_ref().map_or(owner.elev as i8, |field| field[t]) + rise as i8;
            } else {
                st.dim.deco[t] = sty.rim.first().copied().unwrap_or(D::ROCK);
            }
        }
        let mut last_a = 0;
        for (k, &j) in c.path.iter().enumerate() {
            let in_a = st.owner[j] == op.a as i16;
            let side = if in_a { ra } else { rb };
            if in_a {
                last_a = k;
            }
            carved[j] = 1;
            st.dim.solid[j] = 0;
            st.dim.deco[j] = D::NONE;
            st.dim.region[j] = st.owner[j];
            st.dim.elev[j] = st.terrain.as_ref().map_or(side.elev as i8, |field| field[j]);
            if st.river[j] != 0 {
                st.bridge[j] = 1; // a bridge deck: walkers cross above, swimmers pass below
            }
            // (the deck begins where the water does: a tile of the higher bank with the river below it on
            // either side is deck already, not a path along a bare edge)
            let across = if c.d == 0 || c.d == 2 { 1 } else { w };
            let over_water = [j - across, j + across].iter().any(|&t| st.river[t] != 0 && f64::from(st.dim.elev[t]) < side.elev);
            st.dim.ground[j] = if op.gate == GateKind::Water && (ctx.landscape.is_none() || bp.kind != DimKind::Overworld) {
                T::WATER
            } else if st.river[j] != 0 || over_water || bp.kind == DimKind::Sky {
                T::PLANK
            } else if bp.kind == DimKind::Underworld {
                T::CAVE
            } else {
                T::PATH
            };
        }
        let dir = [Dir::N, Dir::E, Dir::S, Dir::W][c.d];
        // A way between two levels through a cliff that faces south becomes an opening in that cliff: a
        // flight of stairs two (or one) tiles wider than the way on either side, laid over the cliff's
        // face (as deep as that face), floored at the lower level in front of it where the rim is deeper
        // still. The gate stands one tile wide in the lower region's rim in front of it (moved there from
        // the higher rim when the way is cut from above). Any other way between two levels climbs a
        // flight as deep as the face along the cut itself, on its higher side.
        let climb = st.terrain.is_none() && ra.elev != rb.elev && op.one_way != Some(true) && last_a + 1 < c.path.len();
        let mut wide = false;
        let mut gate = c.path[last_a];
        if native_water {
            gate = water_gate_tile(&st.dim, &st.owner, op.a, c, true).unwrap_or(gate);
            st.dim.ground[gate] = T::WATER;
        }
        let (pa, pb) = (c.pa, c.pb);
        let path = c.path.clone();
        if climb && c.d == 0 && rb.elev > ra.elev {
            wide = open_cliff(st, rb.biome, &path[last_a + 1..], op.b, ra.elev, rb.elev, &mut carved);
        } else if climb && c.d == 2 && ra.elev > rb.elev {
            let rows: Vec<usize> = path[..=last_a].iter().rev().copied().collect();
            wide = open_cliff(st, ra.biome, &rows, op.a, rb.elev, ra.elev, &mut carved);
            if wide {
                gate = path[last_a + 1];
            }
        }
        // (a narrow climb: the gate stands on the lower side's tile at the step, off the flight)
        if climb && !wide && op.gate != GateKind::Water && ra.elev > rb.elev {
            gate = path[last_a + 1];
        }
        // A gate never stands in a native cliff face where the cut has a tile off it: the flight
        // cut through that face would run on up the wall above the door. It stands on the nearest
        // tile of the cut that is off the face and walled on both sides, so nothing goes round it,
        // the lower first where two are as near. (A cut that is face from end to end keeps its gate
        // in its own walled flight, reached up the flight and never along the top of the wall.)
        if on_face(st, gate) && op.gate != GateKind::Water && op.one_way != Some(true) {
            let at = path.iter().position(|&t| t == gate).unwrap_or(0);
            if let Some(k) = (0..path.len()).filter(|&k| !on_face(st, path[k]) && choke(st, c, path[k])).min_by_key(|&k| (k.abs_diff(at), st.dim.elev[path[k]], k)) {
                gate = path[k];
                // (the gate is the cut's border now: the cut on either side of it is walked as that
                // side's, though the geography's regions keep their own bounds)
                for (m, &t) in path.iter().enumerate().filter(|&(m, _)| m != k) {
                    st.owner[t] = if m < k { op.a } else { op.b } as i16;
                }
            }
        }
        st.barriers.insert(gate, op.edge_id.clone());
        let mut o = map_obj(format!("g.{}", op.edge_id), if op.one_way == Some(true) { ObjKind::Ledge } else { ObjKind::Gate }, gate % w, gate / w, op.label.clone());
        o.gate = Some(op.gate);
        o.req = Some(op.req.clone());
        o.edge_id = Some(op.edge_id.clone());
        o.dir = Some(dir);
        st.dim.objects.push(o);
        if climb && !wide && op.gate != GateKind::Water {
            // (its foot: the higher side's tile right above the step)
            let fwd = [(0, -1), (1, 0), (0, 1), (-1, 0)][c.d];
            let (foot, up) = if rb.elev > ra.elev { (path[last_a + 1], fwd) } else { (path[last_a], (-fwd.0, -fwd.1)) };
            lay_flight(&mut st.dim, foot, up, (rb.elev - ra.elev).abs(), ra.elev.max(rb.elev));
        }
        for m in [pa, pb] {
            let (mx, my) = (m % w, m / w);
            for yy in my - 1..=my + 1 {
                for xx in mx - 1..=mx + 1 {
                    st.reserved[yy * w + xx] = 1;
                }
            }
        }
        st.mouths[op.a].push(pa);
        st.mouths[op.b].push(pb);
    }
}

/// A native cliff face tile.
fn on_face(st: &ST, t: usize) -> bool {
    st.wall.as_ref().is_some_and(|wall| wall[t])
}

/// A tile of a cut that a gate can close: walled (or about to be) on both sides across it.
fn choke(st: &ST, c: &Cand, t: usize) -> bool {
    let across = if c.d == 0 || c.d == 2 { 1 } else { st.w };
    [t.checked_sub(across), Some(t + across)].into_iter().all(|j| j.is_none_or(|j| j >= st.dim.solid.len() || st.dim.solid[j] != 0 || c.walls.contains(&j)))
}

/// The tile of a cut that holds a water gate on the native terrain. A cut there can
/// cross a cliff, and the tile at the region boundary may be on the cliff's crest. Use
/// the cut tile nearest that boundary that lies no higher than the ground around it and
/// stays closed on both sides. Water never stands as a pool above the path below.
/// With `ledge`, a tile above nothing lower but walls (a cut along a narrow terrace) also
/// does, where no tile of the cut lies at the foot of its ground: a wall is a bank, and rises
/// to hold the water (`settle::banks`); lower ground that is not a wall would not hold it.
fn water_gate_tile(dim: &pcore::types::Dimension, owner: &[i16], a: usize, c: &Cand, ledge: bool) -> Option<usize> {
    let (w, n) = (dim.w, dim.w * dim.h);
    let across = if c.d == 0 || c.d == 2 { 1 } else { w };
    let at = c.path.iter().rposition(|&j| owner[j] == a as i16).unwrap_or(0);
    let solid = |t: usize| dim.solid[t] != 0 || c.walls.contains(&t);
    let held = |t: usize, rock: bool| {
        crate::terrain_routes::neighbors(t, w, n).all(|j| {
            content::tile(dim.ground[j]).liquid
                || dim.ground[j] == T::VOID
                || dim.elev[j] >= dim.elev[t]
                || (rock && solid(j) && content::tile(dim.ground[j]).wall && !c.path.contains(&j))
        })
    };
    let closed = |t: usize| t >= across && t + across < n && solid(t - across) && solid(t + across);
    let mut order: Vec<usize> = (0..c.path.len()).collect();
    order.sort_by_key(|&k| k.abs_diff(at));
    let seat = |rock: bool| order.iter().map(|&k| c.path[k]).find(|&t| held(t, rock) && closed(t));
    seat(false).or_else(|| if ledge { seat(true) } else { None })
}

/// Widen the cut through region b's rim (the tiles of `rows`, from the lower side northward) into an
/// opening in its cliff: the cut and two (or one) tiles either side of it, a flight of stairs from
/// the lower region's level up to b's (`high_elev`) laid over the cliff's face, as deep as that face,
/// ending on b's open ground behind the rim; where the rim is deeper than the face, the rows in front
/// of the flight are floored at the lower level. Only where the rim is solid all round the opening and
/// b's open ground lies behind it, so the opening is closed on its sides and leads nowhere but up.
/// Returns whether it was opened. (`biome`: region b's.)
fn open_cliff(st: &mut ST, biome: BiomeId, rows: &[usize], b: usize, low_elev: f64, high_elev: f64, carved: &mut U8a) -> bool {
    let w = st.w as i64;
    if rows.is_empty() {
        return false;
    }
    let ground = style_of(biome).ground;
    let b16 = b as i16;
    let levels = high_elev - low_elev;
    let depth = flight_depth(&st.dim, (0, -1), levels) as usize;
    // (a flight deeper than the rim runs on into b's open ground: those rows must be open too, as must the one it ends on)
    let behind = depth.saturating_sub(rows.len()) as i64;
    let back = rows[rows.len() - 1] as i64 - w;
    for half in [2i64, 1] {
        let mut ok = true;
        {
            let dim = &st.dim;
            let rim = |t: i64| get(&st.owner, t) == Some(b16) && truthy(&st.border, t) && truthy(&dim.solid, t) && !truthy(carved, t) && !truthy(&st.reserved, t) && !truthy(&st.river, t) && !(t >= 0 && st.barriers.contains_key(&(t as usize)));
            for &j in rows {
                let j = j as i64;
                let mut k = 1;
                while k <= half && ok {
                    if !rim(j - k) || !rim(j + k) {
                        ok = false;
                    }
                    k += 1;
                }
                // (closed on both sides)
                if ok && (!truthy(&dim.solid, j - half - 1) || !truthy(&dim.solid, j + half + 1)) {
                    ok = false;
                }
                if !ok {
                    break;
                }
            }
            for row in 0..=behind {
                let mut k = -half;
                while k <= half && ok {
                    let t = back - row * w + k;
                    if truthy(&dim.solid, t) || truthy(&st.border, t) || get(&st.owner, t) != Some(b16) || truthy(&st.river, t) || (t >= 0 && st.barriers.contains_key(&(t as usize))) {
                        ok = false;
                    }
                    k += 1;
                }
            }
        }
        if !ok {
            continue;
        }
        for &j in rows {
            for k in -half..=half {
                let t = (j as i64 + k) as usize;
                carved[t] = 1;
                st.reserved[t] = 1;
                st.dim.solid[t] = 0;
                st.dim.deco[t] = D::NONE;
                st.dim.region[t] = b16;
                if k != 0 {
                    st.dim.ground[t] = ground;
                }
                st.dim.elev[t] = low_elev as i8;
            }
        }
        // the flight: its foot on the row `depth` rows from the top of the rim (or the rim's first)
        let foot_row = rows[rows.len().saturating_sub(depth)] as i64;
        for k in -half..=half {
            for t in lay_flight(&mut st.dim, (foot_row + k) as usize, (0, -1), levels, high_elev) {
                carved[t] = 1;
                st.reserved[t] = 1;
                st.dim.deco[t] = D::NONE;
                st.dim.region[t] = b16;
            }
            st.reserved[(back - behind * w + k) as usize] = 1;
        }
        return true;
    }
    false
}

/// How far along its way a door is moved to stand in a straight run of its wall.
const SEAT_REACH: i64 = 3;

/// A door gate the walls were shaped round after it was cut (`shape_routes`, `settle_shape`) stands
/// in a straight run of its wall again (`content::GateKindDef::door`, `Dimension::in_straight_wall`):
/// moved along its way to the nearest tile where it does, the nearer side first, through open floor
/// with nothing on it at its own level, or onto the end of the way's own flight beside it, walled
/// on both sides (as a door in a cut that is face from end to end stands, `carve_openings`). The gate
/// still shuts the way: a straight run walls it on both sides, and the zones are flooded from the
/// gates later. A door with no such tile in reach stays, and the tile check names it.
pub(crate) fn seat_doors(st: &mut ST) {
    let (w, h) = (st.w as i64, st.h as i64);
    for k in 0..st.dim.objects.len() {
        let o = &st.dim.objects[k];
        let (Some(gate), Some(dir), ObjKind::Gate) = (o.gate, o.dir, o.kind) else { continue };
        let (x, y) = (o.x as i64, o.y as i64);
        let at = (y * w + x) as usize;
        if !content::is_door(gate) || !st.barriers.contains_key(&at) || st.dim.in_straight_wall(x as usize, y as usize, dir) {
            continue;
        }
        let (dx, dy) = dir.delta();
        let taken: Vec<usize> = st.dim.objects.iter().map(|o| (o.y as i64 * w + o.x as i64) as usize).collect();
        let free = |st: &ST, t: usize, flight: bool| {
            let step = content::is_stairs(st.dim.ground[t]);
            let ground = if flight { step } else { !step && !on_face(st, t) && st.dim.elev[t] == st.dim.elev[at] };
            ground && st.dim.solid[t] == 0 && !st.barriers.contains_key(&t) && !st.anchors.contains_key(&t) && !taken.contains(&t)
        };
        let seat = (1..=SEAT_REACH).find_map(|m| {
            [false, true].into_iter().filter(|&flight| !flight || m == 1).find_map(|flight| {
                [-1, 1].into_iter().find_map(|s| {
                    // (every tile on the way there is free too)
                    let tiles: Option<Vec<usize>> = (1..=m)
                        .map(|q| {
                            let (tx, ty) = (x + s * q * dx, y + s * q * dy);
                            (tx >= 0 && ty >= 0 && tx < w && ty < h).then(|| (ty * w + tx) as usize).filter(|&t| free(st, t, flight))
                        })
                        .collect();
                    tiles?.last().copied().filter(|&t| st.dim.in_straight_wall(t % st.w, t / st.w, dir))
                })
            })
        });
        let Some(t) = seat else { continue };
        // (the gate keeps its place in the order of the gates)
        st.barriers = std::mem::take(&mut st.barriers).into_iter().map(|(i, id)| (if i == at { t } else { i }, id)).collect();
        let o = &mut st.dim.objects[k];
        (o.x, o.y) = ((t % st.w) as f64, (t / st.w) as f64);
    }
}
