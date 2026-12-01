//! `core/shape.ts`, the surface: lower ground around a tile, the height of every point of it, and
//! how its faces are fitted.

use super::{at, levels_in, Field, BANK_RUN, BANK_STEP, KIND, MAX_REACH, MIN_TOP};
use canon::Canon;

const NO_FIT: bool = true;

/// The run in px of a face of this tile toward a neighbour `d_l` px lower, before fitting.
/// It is the depth the wall table gives per level, times the levels of the step: a face spans the
/// difference in height linearly, so every face of a map has the same slope. The map is drawn as a
/// flat grid of tiles, so a face covers exactly the tiles it stands on. (A lip is a bevel: the same
/// whatever the step.)
pub fn run_of(f: &Field, lip: bool, sideways: bool, south: bool, kq: u8, d_l: f64, walk: bool) -> f64 {
    // into water or lava on its own level: a bank. A real step down to water is a wall like any other.
    if kq == KIND::LIQUID && d_l <= BANK_STEP {
        return BANK_RUN;
    }
    if walk {
        return 0.0;
    }
    let w = if lip { &f.pat.lip } else { &f.pat.main };
    let per = if sideways { w[3] } else if south { w[0] } else { w[2] };
    if lip {
        per
    } else {
        per * levels_in(d_l)
    }
}

/// One piece of lower ground, as far as a tile's surface is concerned: a whole tile, or the cut
/// half of a tile cut at 45 degrees (then `cx, cy` is the corner the cut half lies at).
/// All positions are px relative to the tile's own north-west corner.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Low {
    pub ox: f64,
    pub oy: f64,
    #[canon(rename = "Lq")]
    pub lq: f64,
    #[canon(rename = "dL")]
    pub d_l: f64,
    pub rx: f64,
    pub ry: f64,
    pub cx: Option<f64>,
    pub cy: Option<f64>,
}
impl Low {
    /// Tile owning this lower surface. A cut shares the level and fog of its adjacent floor.
    pub fn owner(self, field: &Field, x: i32, y: i32) -> [i32; 2] {
        let lx = x + (self.ox / 16.) as i32;
        let ly = y + (self.oy / 16.) as i32;
        if let (Some(cx), Some(cy)) = (self.cx, self.cy) {
            let xx = lx + if cx > self.ox { 1 } else { -1 };
            if field.lift((ly * field.w + xx) as usize) == self.lq {
                return [xx, ly];
            }
            return [lx, ly + if cy > self.oy { 1 } else { -1 }];
        }
        [lx, ly]
    }
}

/// the four corners of a tile, by the way they point
pub const CORNERS: [(i32, i32); 4] = [(1, -1), (1, 1), (-1, 1), (-1, -1)];

/// The cut halves of tile (qx, qy): for each corner where the ground beside it is lower on both
/// sides that meet there, [sx, sy, level of that lower ground, is it water on the tile's own level].
pub fn cuts_of(f: &Field, qx: i32, qy: i32) -> Vec<(i32, i32, f64, bool)> {
    let mut out = Vec::new();
    if f.kind(at(qx, qy, f.w)) & KIND::CUT == 0 {
        return out;
    }
    let top = f.lift(at(qx, qy, f.w));
    let beside = |x: i32, y: i32| -> Option<(f64, bool)> {
        if x < 0 || y < 0 || x >= f.w || y >= f.h {
            return None;
        }
        let j = at(x, y, f.w);
        let k = f.kind(j) & 3;
        if k == KIND::VOID || f.lift(j) >= top {
            None
        } else {
            Some((f.lift(j), k == KIND::LIQUID))
        }
    };
    for (sx, sy) in CORNERS {
        let (a, b) = (beside(qx + sx, qy), beside(qx, qy + sy));
        let (Some(a), Some(b)) = (a, b) else { continue };
        let lc = a.0.max(b.0);
        out.push((sx, sy, lc, (a.1 || b.1) && top - lc <= BANK_STEP));
    }
    out
}

/// Everything lower than tile (x, y) within a face's reach, looked up once.
pub fn lows_of(f: &Field, x: i32, y: i32) -> Vec<Low> {
    let walk = (f.kind(at(x, y, f.w)) & KIND::WALK) != 0;
    lows_in(f, x, y, walk, true)
}
/// The same as though the tile were walkable or not (`walk`), with or without the banks into
/// liquid on its own level (`banks`).
pub(crate) fn lows_in(f: &Field, x: i32, y: i32, walk: bool, banks: bool) -> Vec<Low> {
    let (w, h) = (f.w, f.h);
    let i = at(x, y, w);
    let l = f.lift(i);
    let lip = (f.kind(i) & KIND::LIP) != 0;
    let mut out = Vec::new();
    // (walkable ground only banks into liquid, a bank's run from it)
    let r = if walk { 1 } else { f.pat.reach(l) };
    for j in -r..=r {
        for k in -r..=r {
            let (xx, yy) = (x + k, y + j);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                continue;
            }
            let q = at(xx, yy, w);
            let kq = f.kind(q) & 3;
            if kq == KIND::VOID {
                continue;
            }
            let lq = f.lift(q);
            if lq < l {
                if j == 0 && k == 0 {
                    continue;
                }
                let bank = kq == KIND::LIQUID && l - lq <= BANK_STEP;
                if (walk && !bank) || (bank && !banks) {
                    continue;
                }
                // lower ground diagonally beside this tile, reached past two tiles that are cut at 45 degrees:
                // the wall there is the diagonal one of those cuts, not a square corner around that ground
                if j != 0 && k != 0 {
                    // (the two tiles that close that ground in on this tile's side: beside it and above or below it)
                    let a = at(xx, yy - j.signum(), w);
                    let b = at(xx - k.signum(), yy, w);
                    if (f.kind(a) & KIND::CUT) != 0 && (f.kind(b) & KIND::CUT) != 0 && f.lift(a) >= l && f.lift(b) >= l {
                        continue;
                    }
                }
                let rx = run_of(f, lip, true, false, kq, l - lq, walk);
                let ry = run_of(f, lip, false, j > 0, kq, l - lq, walk);
                // (too far for its face to reach any point of this tile: it changes nothing here)
                if f64::from(k.abs() - 1) * 16.0 >= rx || f64::from(j.abs() - 1) * 16.0 >= ry {
                    continue;
                }
                out.push(Low { ox: f64::from(k * 16), oy: f64::from(j * 16), lq, d_l: l - lq, rx, ry, cx: None, cy: None });
                continue;
            }
            // ground at least as high that is cut at 45 degrees: its cut half is lower ground too,
            // and the wall follows the diagonal
            if (f.kind(q) & KIND::CUT) == 0 {
                continue;
            }
            for (sx, sy, lc, bank) in cuts_of(f, xx, yy) {
                if lc >= l || (walk && !bank) || (bank && !banks) {
                    continue;
                }
                let kc = if bank { KIND::LIQUID } else { KIND::GROUND };
                let rx = run_of(f, lip, true, false, kc, l - lc, walk);
                let ry = run_of(f, lip, false, sy > 0, kc, l - lc, walk);
                // (a cut half reaches no further than its whole tile would: past that, it changes nothing here)
                if f64::from(k.abs() - 1) * 16.0 >= rx || f64::from(j.abs() - 1) * 16.0 >= ry {
                    continue;
                }
                out.push(Low {
                    ox: f64::from(k * 16),
                    oy: f64::from(j * 16),
                    lq: lc,
                    d_l: l - lc,
                    rx,
                    ry,
                    cx: Some(f64::from(k * 16 + if sx > 0 { 16 } else { 0 })),
                    cy: Some(f64::from(j * 16 + if sy > 0 { 16 } else { 0 })),
                });
            }
        }
    }
    out
}

/// How many tiles away the farthest lower ground that shapes tile i is (0: none does). Asked only
/// where the map's floor lets a face reach past MAX_REACH: below that, it is within it anyway.
pub fn reach_at(f: &Field, i: usize) -> i32 {
    if f.kind(i) & (3 | KIND::WALK) != 0 || f.pat.reach(f.lift(i)) <= MAX_REACH {
        return 0;
    }
    let (x, y) = (i as i32 % f.w, i as i32 / f.w);
    lows_of(f, x, y).iter().map(|q| ((q.ox / 16.0).abs() as i32).max((q.oy / 16.0).abs() as i32)).max().unwrap_or(0)
}

/// How far point (px, py) is into the face of `q`, with the runs scaled by (sx, sy): (dx, dy, d,
/// dd, rd, rx, ry), as `over` and `over_info` both work it out.
#[inline]
fn reach(q: &Low, px: f64, py: f64, sx: f64, sy: f64) -> (f64, f64, f64, f64, f64, f64, f64) {
    let gx = (q.ox - px).max(px - (q.ox + 16.0)).max(0.0);
    let gy = (q.oy - py).max(py - (q.oy + 16.0)).max(0.0);
    let (rx, ry) = (q.rx * sx, q.ry * sy);
    let dx = if gx <= 0.0 { 0.0 } else if rx < 0.25 { 9.0 } else { gx / rx };
    let dy = if gy <= 0.0 { 0.0 } else if ry < 0.25 { 9.0 } else { gy / ry };
    let mut d = dx.max(dy);
    let (mut dd, mut rd) = (-1.0, 0.0);
    if let (Some(cx), Some(cy)) = (q.cx, q.cy) {
        // A cut half is lower ground like any other, measured by the same rule: a wall reaches rx
        // sideways and ry up or down from the ground it rises from. From a diagonal edge that is
        // rx + ry measured across and down together, which is exactly the two straight walls on
        // either side of the corner carried round it. (One rule, so walls always meet.)
        rd = rx + ry;
        let past = (px - cx).abs() + (py - cy).abs() - 16.0;
        dd = if past <= 0.0 { 0.0 } else if rd < 0.25 { 9.0 } else { past / rd };
        d = d.max(dd);
    }
    (dx, dy, d, dd, rd, rx, ry)
}

/// The surface at (px, py) of a tile whose top is at L, with its face runs scaled by (sx, sy).
pub(crate) fn over(l: f64, lows: &[Low], px: f64, py: f64, sx: f64, sy: f64) -> f64 {
    let mut out = l;
    for q in lows {
        let (_, _, d, _, _, _, _) = reach(q, px, py, sx, sy);
        let hq = q.lq + q.d_l * d.min(1.0);
        if hq < out {
            out = hq;
        }
    }
    out
}

/// What `over_info` gives: the height, which way the face looks, the level it rises from and how
/// deep the face is.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct OverInfo {
    pub h: f64,
    pub dir: u8,
    #[canon(skip)]
    pub source: Option<usize>,
    #[canon(rename = "lowL")]
    pub low_l: f64,
    pub run: f64,
}

/// The surface at a point with what a picture of it needs: its height, which way the face there
/// looks (0 top, 1 south, 2 north, 3 west, 4 east, 5..8 a 45 degree cut that faces NE, SE, SW, NW),
/// the level it rises from and how deep the face is.
pub fn over_info(l: f64, lows: &[Low], px: f64, py: f64, sx: f64, sy: f64) -> OverInfo {
    let mut out = OverInfo { h: l, dir: 0, low_l: l, run: 0.0, source: None };
    for (index, q) in lows.iter().enumerate() {
        let (dx, dy, d, dd, rd, rx, ry) = reach(q, px, py, sx, sy);
        let hq = q.lq + q.d_l * d.min(1.0);
        if hq >= out.h {
            continue;
        }
        out.h = hq;
        out.source = Some(index);
        out.low_l = q.lq;
        let cut = if dd >= dx.max(dy) { q.cx.zip(q.cy) } else { None };
        if let Some((cx, cy)) = cut {
            let east = cx > q.ox;
            let south = cy > q.oy;
            out.dir = if east {
                if south {
                    6
                } else {
                    5
                }
            } else if south {
                7
            } else {
                8
            };
            out.run = rd * std::f64::consts::FRAC_1_SQRT_2;
        } else if dx >= dy {
            out.dir = if q.ox < 0.0 { 3 } else { 4 };
            out.run = rx;
        } else {
            out.dir = if q.oy > 0.0 { 1 } else { 2 };
            out.run = ry;
        }
    }
    out
}

/// Is any of the tile level top, with these scales? (A top of MIN_TOP px cannot slip between the samples.)
pub(crate) fn has_top(l: f64, lows: &[Low], sx: f64, sy: f64) -> bool {
    for py in [2.0, 6.0, 10.0, 14.0] {
        for px in [2.0, 6.0, 10.0, 14.0] {
            if over(l, lows, px, py, sx, sy) >= l - 0.5 {
                return true;
            }
        }
    }
    false
}

/// Faces along a row or a column share the room there is: where raised ground ends in a face on
/// both sides, the two runs shrink together until MIN_TOP of top is left between them.
fn axis_fit(f: &Field, x: i32, y: i32) -> (f64, f64) {
    let (w, h) = (f.w, f.h);
    let l = f.lift(at(x, y, w));
    let lip = (f.kind(at(x, y, w)) & KIND::LIP) != 0;
    // how far the raised ground goes one way, and the run of the face at its end: lower ground ends
    // it with a face, nothing (the void, the map edge) without one; over two tiles away does not matter
    let end = |dx: i32, dy: i32| -> Option<(f64, f64)> {
        for k in 1..=f.pat.reach(l) {
            let (xx, yy) = (x + dx * k, y + dy * k);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                return Some((f64::from(k), 0.0));
            }
            let q = at(xx, yy, w);
            let kq = f.kind(q) & 3;
            if kq == KIND::VOID {
                return Some((f64::from(k), 0.0));
            }
            if f.lift(q) < l {
                return Some((f64::from(k), run_of(f, lip, dx != 0, dy > 0, kq, l - f.lift(q), false)));
            }
        }
        None
    };
    let fit = |a: Option<(f64, f64)>, b: Option<(f64, f64)>| -> f64 {
        let (Some((ak, arun)), Some((bk, brun))) = (a, b) else { return 1.0 };
        if arun + brun <= 0.0 {
            return 1.0;
        }
        // (ground that ends at the void or the map's edge needs no top there: the face may run right up to it)
        let room = (ak + bk - 1.0) * 16.0 - (if arun > 0.0 && brun > 0.0 { MIN_TOP } else { 0.0 });
        if arun + brun > room {
            room.max(0.0) / (arun + brun)
        } else {
            1.0
        }
    };
    (fit(end(-1, 0), end(1, 0)), fit(end(0, -1), end(0, 1)))
}

/// How much the faces of tile (x, y) are scaled, sideways and up-down, so that the raised ground
/// it belongs to always has a top. Rows and columns are fitted first. If neither this tile nor
/// the equally high ground within a face's reach ends up with any top (a ridge that runs
/// diagonally, a lone peak in a corner), the tile shrinks its own faces until it has one; with
/// the faces shrunk to nothing it is a plain block, so this always ends.
/// (`lows`: the TS default is `lows_of(f, x, y)`.)
pub fn fit_of(f: &Field, x: i32, y: i32, lows: Option<&[Low]>) -> (f64, f64) {
    // Faces are never fitted: a wall is the depth the wall table gives, everywhere. That every raised
    // place has room for its walls and a top is the generator's business (it lays regions out with
    // that room, and the tile check reports any place that lacks it). Shrinking faces tile by tile to
    // force a top only made specks of top and odd stubs at corners.
    if NO_FIT {
        return (1.0, 1.0);
    }
    let own;
    let lows = match lows {
        Some(l) => l,
        None => {
            own = lows_of(f, x, y);
            &own[..]
        }
    };
    let (w, h) = (f.w, f.h);
    let i = at(x, y, w);
    let l = f.lift(i);
    if (f.kind(i) & (3 | KIND::WALK)) != 0 || lows.is_empty() {
        return (1.0, 1.0);
    }
    let (sx, sy) = axis_fit(f, x, y);
    if over(l, lows, 8.0, 8.0, sx, sy) >= l - 0.5 || has_top(l, lows, sx, sy) {
        return (sx, sy);
    }
    // equally high ground within reach that has a top: first what is cheap to tell (the map's edge,
    // the void, ground one can walk on, ground with nothing lower near it), then the rest
    let mut later: Vec<(i32, i32)> = Vec::new();
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for k in 1..=2 {
            let (xx, yy) = (x + dx * k, y + dy * k);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                return (sx, sy); // it ends at the map's edge
            }
            let j = at(xx, yy, w);
            if (f.kind(j) & 3) == KIND::VOID {
                return (sx, sy); // or at the void: no top needed
            }
            if (f.kind(j) & 3) != 0 || f.lift(j) < l {
                break;
            }
            if f.kind(j) & KIND::WALK != 0 {
                return (sx, sy);
            }
            later.push((xx, yy));
        }
    }
    for (xx, yy) in later {
        let j = at(xx, yy, w);
        let lq = lows_of(f, xx, yy);
        if lq.is_empty() {
            return (sx, sy);
        }
        let (ax, ay) = axis_fit(f, xx, yy);
        if over(f.lift(j), &lq, 8.0, 8.0, ax, ay) >= f.lift(j) - 0.5 || has_top(f.lift(j), &lq, ax, ay) {
            return (sx, sy);
        }
    }
    for t in [0.7, 0.5, 0.3, 0.15] {
        if has_top(l, lows, sx * t, sy * t) {
            return (sx * t, sy * t);
        }
    }
    (0.0, 0.0)
}

/// Lift in px of the surface at point (px, py) of tile (x, y), px and py in 0..16.
pub fn surface(f: &Field, x: i32, y: i32, px: f64, py: f64) -> f64 {
    let i = at(x, y, f.w);
    if f.kind(i) & 3 != 0 {
        return f.lift(i);
    }
    let lows = lows_of(f, x, y);
    let (sx, sy) = fit_of(f, x, y, Some(&lows));
    over(f.lift(i), &lows, px, py, sx, sy)
}

/// How much of a tile is level top, in sixteenths (its neighbourhood is read once for all sixteen).
pub fn top_share(f: &Field, x: i32, y: i32) -> f64 {
    let i = at(x, y, f.w);
    let l = f.lift(i);
    if f.kind(i) & 3 != 0 {
        return 16.0;
    }
    let lows = lows_of(f, x, y);
    let (sx, sy) = fit_of(f, x, y, Some(&lows));
    if lows.is_empty() {
        return 16.0;
    }
    let mut top = 0.0;
    for b in 0..4 {
        for a in 0..4 {
            if over(l, &lows, f64::from(a * 4 + 2), f64::from(b * 4 + 2), sx, sy) >= l - 0.3 {
                top += 1.0;
            }
        }
    }
    top
}
