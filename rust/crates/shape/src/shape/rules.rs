//! `core/shape.ts`, for rules: straight from a map.

use super::surface::{fit_of, has_top, lows_in, lows_of, over};
use super::{at, field_of, game_pattern, is_wall_g, kind_at, levels_in, lift_at, lift_of, size, xy, wall_style, Corners, Field, BANK_STEP, KIND, LOWEST_LEVEL};
use content::{is_stairs, is_void, tile};
use pcore::types::Dimension;

/// Where a thing stands on a tile: down its middle. A face along the tile's west or east side
/// is beside it, not under it, so a side face never stops something standing there; a face that
/// comes across from the north or south does.
const FOOTPRINT: [(f64, f64); 3] = [(8.0, 8.0), (8.0, 4.0), (8.0, 12.0)];
/// Is anything within a face's reach of the tile lower than it? Most tiles: no, and then they are simply flat.
fn lower_near(f: &Field, i: usize) -> bool {
    let (w, h) = (f.w, f.h);
    let (x, y) = xy(i, w);
    let l = f.lift(i);
    let r = f.pat.reach(l);
    for dy in -r..=r {
        for dx in -r..=r {
            let (xx, yy) = (x + dx, y + dy);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                continue;
            }
            let j = at(xx, yy, w);
            if f.kind(j) & 3 != KIND::VOID && f.lift(j) < l {
                return true;
            }
        }
    }
    false
}

/// Is the tile level where something would stand on it: no face under the line down its middle?
pub fn level_at(dim: &Dimension, i: usize) -> bool {
    kind_at(dim, i) & KIND::WALK != 0 || level_when_solid(dim, i)
}

/// Check a prospective building tile with the cliff face it will expose once occupied.
pub fn level_when_solid(dim: &Dimension, i: usize) -> bool {
    if kind_at(dim, i) & 3 != 0 { return true; }
    let f = field_of(dim);
    if !lower_near(&f, i) {
        return true;
    }
    let (x, y) = xy(i, f.w);
    let l = lift_at(dim, i);
    let lows = lows_in(&f, x, y, false, true);
    // (faces are only ever fitted smaller: level under full-size faces is level, without working the fit out)
    if FOOTPRINT.iter().all(|&(px, py)| over(l, &lows, px, py, 1.0, 1.0) >= l - 0.5) {
        return true;
    }
    let (sx, sy) = fit_of(&f, x, y, Some(&lows));
    FOOTPRINT.iter().all(|&(px, py)| over(l, &lows, px, py, sx, sy) >= l - 0.5)
}

/// A raised place is never smaller than its walls plus one tile of top: across, the west face,
/// a tile of top and the east face; up and down, the north face, a tile of top and the south
/// face. Each face as deep as the step at its end needs: for a step of one level outdoors that is 3
/// by 4 tiles (the south face is two tiles), indoors 3 by 3; a step twice as high, twice the faces.
/// For the raised ground tile i is part of, this gives each direction in which it falls short:
/// the two lower tiles just beyond its ends, and how many tiles are missing. Ground that ends at
/// the void or the map's edge on one side has no face there and is not measured. Water or lava a
/// bank's height below is not "lower": a bank is not a wall. (`extra`: the TS default is 0.)
pub fn thin_pairs(dim: &Dimension, i: usize, extra: f64) -> Vec<(usize, usize, f64)> {
    // (stairs are no place: they are laid over the face of the step they climb)
    if kind_at(dim, i) & (3 | KIND::WALK) != 0 || is_stairs(dim.ground[i]) {
        return Vec::new();
    }
    let (w, h) = size(dim);
    let (x, y) = xy(i, w);
    let l = lift_at(dim, i);
    let mut out = Vec::new();
    let (g, el) = (&dim.ground, &dim.elev);
    let floor = lift_of(f64::from(LOWEST_LEVEL));
    for (dx, dy) in [(1, 0), (0, 1)] {
        // (the size a place needs depends on the steps at its ends; it needs no more than with the
        // deepest faces there can be at both, and is long enough this way alone past that)
        let most = face_depth(dim, -dx, -dy, l - floor) + 1.0 + face_depth(dim, dx, dy, l - floor) + extra;
        // walk to both ends of the ground that is at least this high; -1: it ends at nothing, or it is
        // long enough this way alone
        let end = |s: i32| -> (isize, f64) {
            let mut k = 1;
            while f64::from(k) < most {
                let (xx, yy) = (x + dx * k * s, y + dy * k * s);
                if xx < 0 || yy < 0 || xx >= w || yy >= h {
                    return (-1, f64::from(k - 1));
                }
                let j = at(xx, yy, w);
                let gj = g[j];
                if is_void(gj) {
                    return (-1, f64::from(k - 1));
                }
                // (the same height as lift_at gives, without the rounding: only the comparison matters here)
                let liquid = tile(gj).liquid;
                if el[j] == el[i] && gj == g[i] {
                    k += 1;
                    continue;
                }
                if lift_at(dim, j) < l - (if liquid { BANK_STEP } else { 0.0 }) {
                    return (j as isize, f64::from(k - 1));
                }
                k += 1;
            }
            (-1, most)
        };
        let (a, na) = end(-1);
        if a < 0 {
            continue;
        }
        let (b, nb) = end(1);
        if b < 0 {
            continue;
        }
        let need = face_depth(dim, -dx, -dy, l - lift_at(dim, a as usize)) + 1.0 + face_depth(dim, dx, dy, l - lift_at(dim, b as usize)) + extra;
        if na + nb + 1.0 < need {
            out.push((b as usize, a as usize, need - (na + nb + 1.0)));
        }
    }
    out
}
/// `extra`: ask for that many tiles more than the least (a place whose corners are cut needs one
/// more, or the diagonals leave its top no whole tile); the TS default is 0
pub fn thin_at(dim: &Dimension, i: usize, extra: f64) -> bool {
    !thin_pairs(dim, i, extra).is_empty()
}

/// Is walkable tile i clear of every wall face: is all lower ground far enough away that its face,
/// as deep as its step needs, stays on the closed ground between? Each height difference must be
/// separated by its wall: a face that would run on into walkable ground is cut short there.
/// Returns the lower tile whose face would reach into this one, or -1. Ground right beside the tile
/// is `bare_edge`'s business (and stairs' where the two heights are joined), banks into liquid are
/// no walls. (`field`: a field of the map, as `field_of` gives.)
pub fn crowded(f: &Field, i: usize) -> isize {
    if f.kind(i) & KIND::WALK == 0 {
        return -1;
    }
    let (x, y) = xy(i, f.w);
    let l = f.lift(i);
    for q in lows_in(f, x, y, false, false) {
        let (k, j) = ((q.ox / 16.0) as i32, (q.oy / 16.0) as i32);
        // (into the tile: a face that ends right on its side or corner leaves it whole)
        let reaches = (0..8).any(|b| (0..8).any(|a| over(l, std::slice::from_ref(&q), f64::from(a * 2 + 1), f64::from(b * 2 + 1), 1.0, 1.0) < l - 0.01));
        // (a face stands on closed ground between the two, at this tile's level: where all there is
        // between them is higher ground and walkable ground, stairs and such, no face runs from here)
        let between = || {
            let fl = f.lift(at(x + k, y + j, f.w));
            (j.min(0)..=j.max(0)).any(|b| {
                (k.min(0)..=k.max(0)).any(|a| {
                    let c = at(x + a, y + b, f.w);
                    (a, b) != (0, 0) && (a, b) != (k, j) && f.kind(c) & 3 == KIND::GROUND && f.kind(c) & KIND::WALK == 0 && f.lift(c) <= l + 0.01 && f.lift(c) > fl + 0.01
                })
            })
        };
        if k.abs().max(j.abs()) > 1 && reaches && between() {
            return at(x + k, y + j, f.w) as isize;
        }
    }
    -1
}

/// Does walkable tile i stand at the edge of a drop with no wall under it: is the ground right
/// beside it lower by more than a bank? Every step down is a wall, and a wall is closed ground;
/// a walkable tile at a bare edge would show an upright sliver. Returns the lower tile, or -1.
/// (Where stairs, a ledge or a gate joins the two heights is the caller's to excuse.)
pub fn bare_edge(dim: &Dimension, i: usize) -> isize {
    if kind_at(dim, i) & KIND::WALK == 0 {
        return -1;
    }
    let (w, h) = size(dim);
    let (x, y) = xy(i, w);
    let l = lift_at(dim, i);
    for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
        let (xx, yy) = (x + dx, y + dy);
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            continue;
        }
        let j = at(xx, yy, w);
        let k = kind_at(dim, j) & 3;
        if k != KIND::VOID && lift_at(dim, j) < l - BANK_STEP {
            return j as isize;
        }
    }
    -1
}

/// How deep a wall is across a 45 degree cut that looks south (sy > 0) or north, for a step of dL px: as the model draws it.
pub fn diag_depth(dim: &Dimension, sy: f64, d_l: f64) -> f64 {
    let w = game_pattern(dim.kind);
    (w[3] + if sy > 0.0 { w[0] } else { w[2] }) * levels_in(d_l)
}

/// Which tiles lie within R tiles, along their row or column, of a step in height: the only ones a
/// wall rule can concern. Everything else is flat ground among flat ground, and is skipped.
pub fn step_mask(dim: &Dimension, r: i32) -> Vec<u8> {
    let (w, h) = size(dim);
    let mut out = vec![0u8; (w * h) as usize];
    let differs = |a: usize, b: usize| dim.elev[a] != dim.elev[b] || is_wall_g(dim.ground[a]) != is_wall_g(dim.ground[b]);
    for y in 0..h {
        for x in 0..w {
            let i = at(x, y, w);
            if x + 1 < w && differs(i, i + 1) {
                for k in -r..=r + 1 {
                    if x + k >= 0 && x + k < w {
                        out[at(x + k, y, w)] = 1;
                    }
                }
            }
            if y + 1 < h && differs(i, i + w as usize) {
                for k in -r..=r + 1 {
                    if y + k >= 0 && y + k < h {
                        out[at(x, y + k, w)] = 1;
                    }
                }
            }
        }
    }
    out
}

/// How many tiles of closed raised ground a face needs behind its edge, for a step of `d_l` px:
/// its footprint in whole tiles (its depth per level times the levels of the step: see run_of).
pub fn face_depth(dim: &Dimension, dx: i32, dy: i32, d_l: f64) -> f64 {
    let w = game_pattern(dim.kind);
    ((if dx != 0 { w[3] } else if dy > 0 { w[0] } else { w[2] }) * levels_in(d_l) / 16.0 - 1e-6).ceil()
}

/// Is the face that tile i shows toward (dx, dy) cut short: does walkable ground begin behind the
/// edge before the face has the depth it needs? (Raised ground that is simply thin is `thin_at`'s
/// business; the void and the map's edge end a wall without spoiling its face.)
/// Returns the tile that would have to be closed for the face to fit, or -1.
pub fn short_face(dim: &Dimension, i: usize, dx: i32, dy: i32) -> isize {
    if kind_at(dim, i) & (3 | KIND::WALK) != 0 {
        return -1;
    }
    let (w, h) = size(dim);
    let (x, y) = xy(i, w);
    let l = lift_at(dim, i);
    let (fx, fy) = (x + dx, y + dy);
    if fx < 0 || fy < 0 || fx >= w || fy >= h {
        return -1;
    }
    let f = at(fx, fy, w);
    let kf = kind_at(dim, f) & 3;
    if kf == KIND::VOID || lift_at(dim, f) >= l - (if kf == KIND::LIQUID { BANK_STEP } else { 0.0 }) {
        return -1; // no face this way
    }
    let d = face_depth(dim, dx, dy, l - lift_at(dim, f));
    let mut k = 1;
    while f64::from(k) < d {
        let (bx, by) = (x - dx * k, y - dy * k);
        if bx < 0 || by < 0 || bx >= w || by >= h {
            return -1;
        }
        let b = at(bx, by, w);
        let kb = kind_at(dim, b);
        if (kb & 3) == KIND::VOID {
            return -1;
        }
        if (kb & KIND::WALK) != 0 && lift_at(dim, b) >= l - 0.5 {
            return b as isize;
        }
        if (kb & 3) != 0 || lift_at(dim, b) < l {
            return -1;
        }
        k += 1;
    }
    -1
}

/// Can this tile be cut at 45 degrees? Any ground can: lower ground on exactly two sides that
/// meet, and ground at least as high on the other two, so the half that stays joins the rest.
/// Closed ground is cut toward any lower ground. Ground one can walk on is cut only toward
/// water or lava on its own level (a shore), never toward a drop.
pub fn corner_direction(dim: &Dimension, i: usize) -> Option<(i32, i32)> {
    let ki = kind_at(dim, i);
    if ki & 3 != 0 {
        return None;
    }
    let walk = (ki & KIND::WALK) != 0;
    let (w, h) = size(dim);
    let (x, y) = xy(i, w);
    let l = lift_at(dim, i);
    // 1 lower, 0 as high or higher, -1 nothing or not allowed
    let side = |xx: i32, yy: i32| -> i32 {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            return -1;
        }
        let j = at(xx, yy, w);
        let k = kind_at(dim, j) & 3;
        if k == KIND::VOID {
            return -1;
        }
        if lift_at(dim, j) >= l {
            return 0;
        }
        if walk && !(k == KIND::LIQUID && l - lift_at(dim, j) <= BANK_STEP) {
            -1
        } else {
            1
        }
    };
    let (n, e, s, wst) = (side(x, y - 1), side(x + 1, y), side(x, y + 1), side(x - 1, y));
    match (n, e, s, wst) {
        (1, 1, 0, 0) => Some((1, -1)),
        (0, 1, 1, 0) => Some((1, 1)),
        (0, 0, 1, 1) => Some((-1, 1)),
        (1, 0, 0, 1) => Some((-1, -1)),
        _ => None,
    }
}

pub fn corner_at(dim: &Dimension, i: usize) -> bool {
    corner_direction(dim, i).is_some()
}

/// Masonry follows a diagonal drawn in the floor plan when consecutive steps expose
/// the same face. A single right-angled turn in a room or doorway stays square.
pub fn wall_cut_at(dim: &Dimension, i: usize) -> bool {
    let Some((sx, sy)) = corner_direction(dim, i) else { return false };
    match wall_style(dim.kind, dim.ground[i]).corners {
        Corners::Cut => true,
        Corners::Square => false,
        Corners::Run => {
            let (w, h) = size(dim);
            let (x, y) = xy(i, w);
            [(x + sx, y - sy), (x - sx, y + sy)].into_iter().any(|(xx, yy)| {
                if xx < 0 || yy < 0 || xx >= w || yy >= h { return false }
                let j = at(xx, yy, w);
                dim.ground[j] == dim.ground[i] && dim.elev[j] == dim.elev[i] && corner_direction(dim, j) == Some((sx, sy))
            })
        }
    }
}

/// Does the tile show a face at all: is anything beside it lower? (Walkable ground and liquid never do.)
pub fn faced_at(dim: &Dimension, i: usize) -> bool {
    if kind_at(dim, i) & (3 | KIND::WALK) != 0 {
        return false;
    }
    let (w, h) = size(dim);
    let (x, y) = xy(i, w);
    let l = lift_at(dim, i);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (xx, yy) = (x + dx, y + dy);
            if (dx == 0 && dy == 0) || xx < 0 || yy < 0 || xx >= w || yy >= h {
                continue;
            }
            let j = at(xx, yy, w);
            if (kind_at(dim, j) & 3) != KIND::VOID && lift_at(dim, j) < l {
                return true;
            }
        }
    }
    false
}

/// `topOn` of `reachesTop`: is some of tile (xx, yy) level top, with its faces fitted?
fn top_on(f: &Field, xx: i32, yy: i32, memo: &mut Option<&mut [i8]>) -> bool {
    let j = at(xx, yy, f.w);
    if f.kind(j) & KIND::WALK != 0 {
        return true;
    }
    if let Some(m) = memo.as_deref() {
        if m[j] != 0 {
            return m[j] == 1;
        }
    }
    let lows = lows_of(f, xx, yy);
    let lj = f.lift(j);
    // (faces are only ever fitted smaller: a top under full-size faces is a top, without working the fit out)
    let mut ok = lows.is_empty() || over(lj, &lows, 8.0, 8.0, 1.0, 1.0) >= lj - 0.5 || has_top(lj, &lows, 1.0, 1.0);
    if !ok {
        let (sx, sy) = fit_of(f, xx, yy, Some(&lows));
        ok = has_top(lj, &lows, sx, sy);
    }
    if let Some(m) = memo.as_deref_mut() {
        m[j] = if ok { 1 } else { 2 };
    }
    ok
}

/// `quick` of `reachesTop`: first what is cheap to tell: the middle of this tile, or of equally
/// high ground within reach, is level under full-size faces (faces are only ever fitted smaller,
/// so that is a top)
fn quick(f: &Field, xx: i32, yy: i32, memo: &mut Option<&mut [i8]>) -> bool {
    let (w, h) = (f.w, f.h);
    let j = at(xx, yy, w);
    if f.kind(j) & KIND::WALK != 0 {
        return true;
    }
    if let Some(m) = memo.as_deref() {
        if m[j] != 0 {
            return m[j] == 1;
        }
    }
    // nothing lower within two tiles: certainly level (asked first, it settles most tiles at once)
    let mut flat = xx >= 2 && yy >= 2 && xx < w - 2 && yy < h - 2;
    let lj = f.lift(j);
    let mut dy = -2;
    while dy <= 2 && flat {
        for dx in -2..=2 {
            let q = (j as isize + (dy * w + dx) as isize) as usize;
            if f.lift(q) < lj && (f.kind(q) & 3) != KIND::VOID {
                flat = false;
                break;
            }
        }
        dy += 1;
    }
    if flat {
        if let Some(m) = memo.as_deref_mut() {
            m[j] = 1;
        }
        return true;
    }
    let lows = lows_of(f, xx, yy);
    if !lows.is_empty() && over(lj, &lows, 8.0, 8.0, 1.0, 1.0) < lj - 0.5 {
        return false;
    }
    if let Some(m) = memo.as_deref_mut() {
        m[j] = 1;
    }
    true
}

/// Does raised ground reach its full height here: is some of this tile, or of the equally high
/// ground within a face's reach of it (two tiles, along either axis), level top? A tile may be
/// all face when the ground behind it carries the top; what may not happen is ground that is
/// marked high and never gets there. (`field`: the TS default is `field_of(dim)`.)
pub fn reaches_top(dim: &Dimension, i: usize, mut memo: Option<&mut [i8]>, field: Option<&Field>) -> bool {
    let own;
    let f = match field {
        Some(f) => f,
        None => {
            own = field_of(dim);
            &own
        }
    };
    let (w, h) = size(dim);
    let l = f.lift(i);
    let (x, y) = xy(i, w);
    if f.kind(i) & (3 | KIND::WALK) != 0 {
        return true;
    }
    if quick(f, x, y, &mut memo) {
        return true;
    }
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for k in 1..=2 {
            let (xx, yy) = (x + dx * k, y + dy * k);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                return true;
            }
            let j = at(xx, yy, w);
            if (f.kind(j) & 3) == KIND::VOID {
                return true;
            }
            if (f.kind(j) & 3) != 0 || f.lift(j) < l {
                break;
            }
            if quick(f, xx, yy, &mut memo) {
                return true;
            }
        }
    }
    if top_on(f, x, y, &mut memo) {
        return true;
    }
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for k in 1..=2 {
            let (xx, yy) = (x + dx * k, y + dy * k);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                return true;
            }
            let j = at(xx, yy, w);
            if (f.kind(j) & 3) == KIND::VOID {
                return true;
            }
            if (f.kind(j) & 3) != 0 || f.lift(j) < l {
                break;
            }
            if top_on(f, xx, yy, &mut memo) {
                return true;
            }
        }
    }
    false
}
