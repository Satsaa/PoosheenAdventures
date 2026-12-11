//! The dead ends of a stacked map while it is being made: its land is shaped again without the
//! small ones (they are never there), rewards go to the nooks that stay, and a nook nothing went
//! to grows something to find.

use content::{joins_levels, tile, ItemId, TileIs, DEAD_ENDS as RULE};
use pcore::types::ObjKind;
use shape::tileset::can_hold;

use super::{census_of, DeadEnd, Shape};
use crate::blueprint::Ctx;
use crate::stack_base::{paint_rim, place, rim_height, style_of, ST};
use crate::stack_features::{free_block, reserve, Pt};

/// The dead ends of a stack's land as it stands: shaped, with whatever is placed on it so far.
/// Gates lead on. While its features are still to come (`bare`), so do the mouths of its openings,
/// the ground reserved for what will stand there and the tiles that name a zone (ground nothing
/// may close); after, what stands there says so itself.
pub(crate) fn of_stack(st: &ST, bare: bool) -> Vec<DeadEnd> {
    let n = st.w * st.h;
    let mut keep = vec![false; n];
    let walk = |i: usize| st.dim.solid[i] == 0 && st.owner[i] >= 0 && tile(st.dim.ground[i]).is != TileIs::Gap;
    let coming = st.mouths.iter().flatten().chain(st.anchors.keys()).copied().chain((0..n).filter(|&i| st.reserved[i] != 0 && walk(i))).filter(|_| bare);
    for i in st.barriers.keys().copied().chain(coming) {
        if i < n {
            keep[i] = true;
        }
    }
    census_of(&st.dim, &walk, &|i| keep[i])
}

/// A dead end worth keeping as a place: it widens to a nook's size.
pub(crate) fn is_nook(e: &DeadEnd) -> bool {
    e.shape == Shape::Pocket && e.tiles.len() >= RULE.nook
}

/// The tiles of a shaped stack's dead ends that are no nooks, each with whether it is level with
/// the ground the dead end leaves: what [`close_as_rim`] closes on the land before it is shaped.
pub(crate) fn closable(st: &ST) -> Vec<(usize, bool)> {
    let mut out = vec![];
    for e in of_stack(st, true).into_iter().filter(|e| !is_nook(e)) {
        let ground = st.dim.elev[e.mouth];
        out.extend(e.tiles.iter().map(|&i| (i, st.dim.elev[i] == ground)));
    }
    out
}

/// Close open ground of a stack, before its land is shaped or after (`shaped`), as its region's
/// own rim: the land simply is not walkable there, as at the region's edge (forest, rock, cave wall, the end of a
/// cloud). `tiles`: each with whether it is level with the ground one would come from; ground at
/// another height is closed by the face between them, so it only grows a share of the rim growth
/// (a plateau, as an island nobody reaches is). The ground of a built region closes as bare rock,
/// as outside its walls, and not at all where its rim is built wall. Gates, water and whatever is
/// reserved stay. Returns how many tiles closed.
pub(crate) fn close_as_rim(ctx: &Ctx, st: &mut ST, tiles: &[(usize, bool)], shaped: bool) -> usize {
    let regions = &ctx.stacks[st.si].regions;
    let native = st.wall.is_some();
    let mut closed = vec![];
    for &(i, level) in tiles {
        let r = st.owner[i];
        if r < 0 || st.border[i] != 0 || st.dim.solid[i] != 0 || st.reserved[i] != 0 || st.river[i] != 0 || st.barriers.contains_key(&i) {
            continue;
        }
        let built = regions[r as usize].blocky == Some(true);
        // (ground beside another region is that border's own: a natural cliff there carries no rim)
        let (x, y) = ((i % st.w) as i64, (i / st.w) as i64);
        let edge = crate::stack_base::N8.iter().any(|(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            nx < 0 || ny < 0 || nx >= st.w as i64 || ny >= st.h as i64 || st.owner[ny as usize * st.w + nx as usize] != r
        });
        let sty = style_of(regions[r as usize].biome);
        // (a rim that stands above its floor is a wall with faces of its own: it is raised only
        // before the land is shaped)
        if built && !native || edge || shaped && rim_height(sty) != 0 {
            continue;
        }
        st.border[i] = 1;
        st.dim.solid[i] = 1;
        if let Some(zone) = st.dim.zone.get_mut(i) {
            *zone = -1;
        }
        let cliff = st.wall.as_ref().is_some_and(|wall| wall[i]);
        if !cliff && (level || !native || st.rng.chance(content::DEAD_ENDS.growth)) {
            paint_rim(st, sty, i, st.dim.elev[i], native, built);
        }
        closed.push(i);
    }
    for r in 0..st.interior.len() {
        st.interior[r].retain(|i| st.border[*i] == 0);
    }
    closed.len()
}

/// Tile `i` is open ground of region r with nothing on it: no object, no gate, no anchor, no step.
/// (Ground only kept clear round something else can still take what the dead end is given.)
fn bare(st: &ST, r: usize, i: usize) -> bool {
    st.owner[i] == r as i16
        && st.border[i] == 0
        && st.dim.solid[i] == 0
        && !joins_levels(st.dim.ground[i])
        && !tile(st.dim.ground[i]).liquid
        && !st.barriers.contains_key(&i)
        && !st.anchors.contains_key(&i)
        && !st.dim.objects.iter().any(|o| o.y as usize * st.w + o.x as usize == i)
}

/// Where an object of this kind stands in dead end `e`, as region r's. In a nook: its free tile
/// with the most of the nook around it (the middle of the place, not its way in), with room round
/// it where there is some. In a passage: its free tile farthest in.
fn spot_in(st: &ST, r: usize, e: &DeadEnd, kind: ObjKind) -> Option<Pt> {
    let w = st.w as i64;
    let at = |i: usize| (i as i64 % w, i as i64 / w);
    let nook = is_nook(e);
    let around = |i: usize| e.tiles.iter().filter(|&&j| (at(j).0 - at(i).0).abs() <= 1 && (at(j).1 - at(i).1).abs() <= 1).count();
    let far = |i: usize| (at(i).0 - at(e.mouth).0).abs() + (at(i).1 - at(e.mouth).1).abs();
    e.tiles
        .iter()
        .copied()
        .filter(|&i| bare(st, r, i) && can_hold(&st.dim, i, kind))
        .max_by_key(|&i| {
            let (x, y) = at(i);
            (nook && free_block(st, r, x - 1, y - 1, x + 1, y + 1), if nook { around(i) } else { 0 }, far(i), std::cmp::Reverse(i))
        })
        .map(at)
}

/// The middle of region r's largest empty nook that can take an object of this kind: a reward is
/// what makes a nook a place.
pub(crate) fn nook_spot(st: &ST, r: usize, kind: ObjKind) -> Option<Pt> {
    let mut nooks: Vec<DeadEnd> = of_stack(st, false).into_iter().filter(|e| is_nook(e) && st.owner[e.tip] == r as i16).collect();
    nooks.sort_by_key(|e| (std::cmp::Reverse(e.tiles.len()), e.tip));
    nooks.iter().find_map(|e| spot_in(st, r, e, kind))
}

/// The loc whose anchor the ground of tile `from` walks to without passing a gate.
fn loc_at(st: &ST, from: usize) -> Option<&String> {
    let (w, n) = (st.w, st.w * st.h);
    let mut seen = vec![false; n];
    let mut todo = vec![from];
    seen[from] = true;
    let mut k = 0;
    while k < todo.len() {
        let i = todo[k];
        k += 1;
        if let Some(loc) = st.anchors.get(&i) {
            return Some(loc);
        }
        let x = i % w;
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
            if !seen[j] && st.dim.solid[j] == 0 && !st.barriers.contains_key(&j) {
                seen[j] = true;
                todo.push(j);
            }
        }
    }
    None
}

/// Whether dead end `e` can close where it lies on shaped land: plain ground on one level, with
/// nothing on it but creatures (no stairs lead into it, nothing stands in it, it is no shore), and
/// no door's wall beside it (`doors`).
fn plain(st: &ST, e: &DeadEnd, doors: &[i64]) -> bool {
    let (w, level) = (st.w, st.dim.elev[e.mouth]);
    let held = |i: usize| st.dim.objects.iter().any(|o| o.kind != ObjKind::Enemy && o.y as usize * w + o.x as usize == i);
    e.tiles.iter().all(|&i| st.dim.solid[i] == 0 && st.dim.elev[i] == level && !joins_levels(st.dim.ground[i]) && !tile(st.dim.ground[i]).liquid && st.bridge[i] == 0 && !held(i) && doors[i] > super::DOOR_REACH)
}

/// Move the creatures standing in dead end `e` out of it, each to the nearest free ground of its
/// region it can walk to. False when one has nowhere to go.
fn step_out(st: &mut ST, e: &DeadEnd) -> bool {
    let w = st.w;
    let r = st.owner[e.tip];
    let pass = |j: usize| st.owner[j] == r && !st.barriers.contains_key(&j);
    let free = |j: usize| free_block(st, r as usize, (j % w) as i64, (j / w) as i64, (j % w) as i64, (j / w) as i64) && can_hold(&st.dim, j, ObjKind::Enemy);
    let Some(moves) = super::ways_out(&st.dim, &e.tiles, &pass, &free) else { return false };
    for (k, to) in moves {
        let o = &mut st.dim.objects[k];
        st.reserved[o.y as usize * w + o.x as usize] = 0;
        st.reserved[to] = 1;
        (o.x, o.y) = ((to % w) as f64, (to / w) as f64);
    }
    true
}

/// What is left of a stack's dead ends once its features, its scenery or its water are in. A
/// passage of plain ground that a building, a stand of trees or a shore made closes as the rim of
/// its region, with the creatures that stood in it moved out. What cannot close (a nook, kept as a
/// place; ground that names a zone; ground that stairs lead up to; a strip along a natural cliff, which carries no rim)
/// grows a patch of what its region's creatures drop coins from: the reward of a dead end that
/// costs nothing to reach (`slots`). True when anything closed or grew.
pub(crate) fn settle(ctx: &mut Ctx, st: &mut ST) -> bool {
    let mut any = false;
    for _ in 0..RULE.rounds {
        let mut changed = false;
        let doors = super::by_doors(&st.dim);
        for e in &of_stack(st, false) {
            let tiles: Vec<(usize, bool)> = e.tiles.iter().map(|&i| (i, true)).collect();
            if !is_nook(e) && plain(st, e, &doors) && !e.tiles.iter().any(|i| st.anchors.contains_key(i)) && step_out(st, e) {
                // (ground kept clear round something is not needed where nothing stands and no way
                // leads on)
                for &i in &e.tiles {
                    st.reserved[i] = 0;
                }
                if close_as_rim(ctx, st, &tiles, true) > 0 {
                    changed = true;
                    continue;
                }
            }
            let Some(at) = spot_in(st, st.owner[e.tip] as usize, e, ObjKind::Source) else { continue };
            let Some(loc) = loc_at(st, e.tip).cloned() else { continue };
            let patch = crate::regions::growth(ctx, &loc, ItemId::Rupees.as_ref());
            reserve(st, at.0, at.1, at.0, at.1);
            st.dim.objects.push(place(&patch, at.0 as usize, at.1 as usize));
            changed = true;
        }
        if !changed {
            break;
        }
        any = true;
    }
    any
}
