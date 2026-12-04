//! The soft scalloped border of ground that ends over open sky (`Piece::CloudEdge`), as geometry.
//!
//! Along each open side the border is a row of puffs: two round lobes per tile side, a big one and a
//! small one, bulging out toward the open side from a line [`DEPTH`] px in, so the rhythm reads as
//! billows rather than teeth. Where two open sides meet (an outer corner) the border swings round
//! on a quarter circle about the far corner; where only the diagonal is open (an inner corner) it
//! bends round the corner the other way, so a staircase of tiles is one wavy line. The lobes repeat
//! every tile along a side and along each arc, so two tiles that share a side agree along it and
//! the border runs on unbroken. Under the border hangs the cloud's underside: what is not cloud but
//! has cloud less than [`UNDER`] px above it.
//!
//! The 256 neighbourhoods come down to [`BLOBS`] (a diagonal counts only where neither side beside
//! it is open, as in `content::Shape`). The sheet bakes one mask, rim and underside per blob, and the
//! composer reads the same shapes from here. Where a tile is only a few px across (the overview of
//! a whole map) puffs a px wide would only be noise and a coast a tile deep still a staircase, so
//! the overview draws the border from the ground blurred over about a tile instead ([`Soft`]): a
//! smooth coast that lies where the pieces' does along a straight run, and rounds what is a tile or
//! two across, with the same rim and underside.

/// how far in from an open side the puffs sit (px): deeper than this is always ground
const DEPTH: f64 = 6.5;
/// the puffs along a side: (centre along the side, radius) in px, repeating every tile
const LOBES: [(f64, f64); 2] = [(4.5, 4.8), (12.0, 3.6)];
/// how far the underside hangs below the border (px)
pub const UNDER: f64 = 6.0;

/// Bits of an 8-neighbourhood, as `shape::boundary::N8`: N E S W, then NE SE SW NW.
const N8: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];

/// The neighbourhood with the diagonals that do not change the shape left out.
pub fn canonical(mask: u8) -> u8 {
    let mut m = mask;
    for k in 0..4 {
        if mask & (1 << k) != 0 || mask & (1 << ((k + 1) % 4)) != 0 {
            m &= !(16 << k);
        }
    }
    m
}

/// Every border shape: the canonical neighbourhoods with something open, in ascending order.
pub static BLOBS: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| (1..=255u8).filter(|&m| canonical(m) == m).collect());

/// The index in [`BLOBS`] of a neighbourhood with something open (None: nothing open).
pub fn blob(mask: u8) -> Option<usize> {
    let c = canonical(mask);
    (c != 0).then(|| BLOBS.binary_search(&c).expect("a canonical neighbourhood is a blob"))
}

/// Point (x, y) as (along, in from) side k (N E S W) of the tile.
fn from_side(k: usize, x: f64, y: f64) -> (f64, f64) {
    match k {
        0 => (x, y),
        1 => (y, 16.0 - x),
        2 => (x, 16.0 - y),
        _ => (y, x),
    }
}

/// Is the point at (along, in from) an open side ground: deep enough, or within one of its puffs?
fn in_puffs(along: f64, depth: f64) -> bool {
    depth >= DEPTH
        || LOBES.iter().any(|&(c, r)| {
            [-16.0, 0.0, 16.0].iter().any(|&o| {
                let (ds, dd) = (along - c - o, depth - DEPTH);
                ds * ds + dd * dd <= r * r
            })
        })
}

/// Point (x, y) turned about the tile's centre so that corner k (NE SE SW NW) is the NE corner.
fn to_ne(k: usize, x: f64, y: f64) -> (f64, f64) {
    (0..(4 - k) % 4).fold((x, y), |(x, y), _| (16.0 - y, x))
}

/// Point (x, y) as (along, in from) the border around a corner of the tile, for corner k turned to
/// the NE: about the SW corner for an outer corner (the arc that carries the border round from the
/// N side to the E side), about the NE corner itself for an inner one (the hollow between the two
/// sides' borders). The arc is in from its ends as far as the sides it joins are, so it runs on
/// into the tiles beside it unbroken, and along it runs one tile's worth of puffs, so their rhythm
/// agrees there too.
fn from_corner(k: usize, outer: bool, x: f64, y: f64) -> (f64, f64) {
    let (x, y) = to_ne(k, x, y);
    let (dx, dy) = if outer { (x, 16.0 - y) } else { (16.0 - x, y) };
    let d = libm::sqrt(dx * dx + dy * dy);
    let along = 16.0 * libm::atan2(dx, dy) / std::f64::consts::FRAC_PI_2;
    (along, if outer { 16.0 - d } else { d })
}

/// Is point (x, y) (px, in the tile) part of the ground, for a tile with open neighbours `mask`?
/// Points beyond the tile are ground unless their tile is open.
///
/// Along an open side the border is a row of puffs. Where two open sides meet (an outer corner)
/// the border swings round between them on a quarter circle about the far corner, which leaves the
/// sides where their straight runs in the tiles beside would; where only the diagonal is open (an
/// inner corner) it bends round the corner on a quarter circle the other way. So a staircase of
/// tiles comes out as one wavy line, never as steps, at any size the map is drawn.
pub fn inside(mask: u8, x: f64, y: f64) -> bool {
    let (cx, cy) = (libm::floor(x / 16.0) as i32, libm::floor(y / 16.0) as i32);
    if (cx, cy) != (0, 0) {
        return !N8.iter().enumerate().any(|(k, &d)| d == (cx, cy) && mask & (1 << k) != 0);
    }
    let open = |k: usize| mask & (1 << k) != 0;
    // (a tile open all round keeps its straight rows: four arcs would leave nothing of it)
    let island = (0..4).all(open);
    let outer = |k: usize| !island && open(k) && open((k + 1) % 4);
    // a side an outer corner's arc carries is drawn by the arc
    let arced = |k: usize| outer(k) || outer((k + 3) % 4);
    if (0..4).any(|k| open(k) && !arced(k) && !{
        let (a, d) = from_side(k, x, y);
        in_puffs(a, d)
    }) {
        return false;
    }
    // the corners, NE SE SW NW: k between sides k and k + 1
    for k in 0..4 {
        let inner = mask & (16 << k) != 0 && !open(k) && !open((k + 1) % 4);
        if outer(k) || inner {
            let (a, d) = from_corner(k, outer(k), x, y);
            if !in_puffs(a, d) {
                return false;
            }
        }
    }
    true
}

/// Does the border have an underside to show (is anything open but up the screen)?
pub fn hangs(mask: u8) -> bool {
    canonical(mask) & !(1 | 16 | 128) != 0
}

/// How far (px) point (x, y) is below the ground of the border, if it is not ground and the ground
/// is at most [`UNDER`] px above it (y may run into the tile below, to 32).
pub fn under(mask: u8, x: f64, y: f64) -> Option<f64> {
    if y < 16.0 && inside(mask, x, y) {
        return None;
    }
    if y >= 16.0 && mask & 4 == 0 {
        return None;
    }
    let mut k = 1.0;
    while k <= UNDER {
        let yy = y - k;
        if (0.0..16.0).contains(&yy) && inside(mask, x, yy) {
            return Some(k);
        }
        k += 1.0;
    }
    None
}

/// Is point (x, y) on the ground's rim (ground, with open sky within a px beside it)? Some(true)
/// where it faces up the screen or to the side, Some(false) where it faces down.
pub fn rim(mask: u8, x: f64, y: f64) -> Option<bool> {
    if !inside(mask, x, y) {
        return None;
    }
    if !inside(mask, x, y + 1.0) {
        return Some(false);
    }
    (!inside(mask, x, y - 1.0) || !inside(mask, x - 1.0, y) || !inside(mask, x + 1.0, y)).then_some(true)
}

/// how far (tiles) the ground is blurred for [`Soft`]
const SIGMA: f64 = 0.7;
/// the blurred ground's level at the coast: where a straight run of the pieces' border lies, about
/// 5 px in from the open side (the normal distribution's value at 5/16 / SIGMA)
const LEVEL: f64 = 0.67;

/// how far (tiles) about a tile's centre and its arms its ground holds in [`Soft::inside`]
const CORE: f64 = 0.3;

/// The border as the overview draws it: the ground (per tile, `ground(x, y)`, true for land) blurred
/// over about a tile, ground where that is over [`LEVEL`]. Points are in tiles of the map.
pub struct Soft<F: Fn(i64, i64) -> bool> {
    pub ground: F,
}

impl<F: Fn(i64, i64) -> bool> Soft<F> {
    /// How much ground there is about map point (x, y), 0..1.
    pub fn field(&self, x: f64, y: f64) -> f64 {
        let (tx, ty) = (libm::floor(x) as i64, libm::floor(y) as i64);
        let wt = |d: f64| libm::exp(-d * d / (2.0 * SIGMA * SIGMA));
        let (mut f, mut sum) = (0.0, 0.0);
        for dy in -2..=2 {
            let wy = wt(y - (ty + dy) as f64 - 0.5);
            for dx in -2..=2 {
                let w = wy * wt(x - (tx + dx) as f64 - 0.5);
                sum += w;
                if (self.ground)(tx + dx, ty + dy) {
                    f += w;
                }
            }
        }
        f / sum
    }
    /// Is map point (x, y) ground? Where the blur leaves less than the level (a lone tile, a spit or
    /// a neck a tile wide) the tile's ground still holds a core: a disc about its centre and arms
    /// out to the centres of the ground beside it, [`CORE`] tiles about, so no ground is lost.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        if self.field(x, y) >= LEVEL {
            return true;
        }
        let (tx, ty) = (libm::floor(x) as i64, libm::floor(y) as i64);
        if !(self.ground)(tx, ty) {
            return false;
        }
        let (u, v) = (x - tx as f64 - 0.5, y - ty as f64 - 0.5);
        // the arm toward a side runs out to the side: there it is only the across that counts
        let arm = |along: f64, across: f64, k: (i64, i64)| along > 0.0 && (self.ground)(tx + k.0, ty + k.1) && across.abs() <= CORE;
        u * u + v * v <= CORE * CORE || arm(-v, u, (0, -1)) || arm(u, v, (1, 0)) || arm(v, u, (0, 1)) || arm(-u, v, (-1, 0))
    }
    /// How far (px) point (x, y) is below the ground, if it is not ground and the ground is at most
    /// [`UNDER`] px above it.
    pub fn under(&self, x: f64, y: f64) -> Option<f64> {
        if self.inside(x, y) {
            return None;
        }
        (1..=UNDER as i32).map(f64::from).find(|&k| self.inside(x, y - k / 16.0))
    }
    /// Is point (x, y) on the rim (ground, with open sky `d` tiles beside it)? Some(true) where it
    /// faces up the screen or to the side, Some(false) where it faces down, as [`rim`].
    pub fn rim(&self, x: f64, y: f64, d: f64) -> Option<bool> {
        if !self.inside(x, y) {
            return None;
        }
        if !self.inside(x, y + d) {
            return Some(false);
        }
        (!self.inside(x, y - d) || !self.inside(x - d, y) || !self.inside(x + d, y)).then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forty_seven_shapes() {
        // the 47 of a blob tile set, less the one with nothing open
        assert_eq!(BLOBS.len(), 46);
        for m in 0..=255u8 {
            assert_eq!(blob(m).is_some(), canonical(m) != 0);
        }
    }

    #[test]
    fn diagonals_beside_an_open_side_change_nothing() {
        for m in 0..=255u8 {
            let c = canonical(m);
            for y in 0..16 {
                for x in 0..16 {
                    let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    assert_eq!(inside(m, fx, fy), inside(c, fx, fy), "mask {m} at {x},{y}");
                }
            }
        }
    }

    /// Two border tiles side by side agree along the side they share: the left one's last column is
    /// ground where the right one's first is (each sees the open cells near that side).
    #[test]
    fn neighbours_agree_along_their_side() {
        // the right tile's view of the open cells the left one sees too: NE of left is N of right, ...
        let to_right = |m: u8| -> u8 { u8::from(m & 16 != 0) | (if m & 32 != 0 { 4 } else { 0 }) | (if m & 1 != 0 { 128 } else { 0 }) | (if m & 4 != 0 { 64 } else { 0 }) };
        // and the tile below's: SW of upper is W of lower, ...
        let to_below = |m: u8| -> u8 { (if m & 64 != 0 { 8 } else { 0 }) | (if m & 32 != 0 { 2 } else { 0 }) | (if m & 8 != 0 { 128 } else { 0 }) | (if m & 2 != 0 { 16 } else { 0 }) };
        for m in 0..=255u8 {
            for t in 0..160 {
                let f = f64::from(t) / 10.0 + 0.05;
                if m & 2 == 0 {
                    assert_eq!(inside(m, 15.99999, f), inside(to_right(m), 0.00001, f), "left {m} at {f}");
                }
                if m & 4 == 0 {
                    assert_eq!(inside(m, f, 15.99999), inside(to_below(m), f, 0.00001), "upper {m} at {f}");
                }
            }
        }
    }

    #[test]
    fn every_border_has_ground_open_sky_and_an_underside() {
        for &m in BLOBS.iter() {
            let mut ground = 0;
            let mut open = 0;
            let mut hang = 0;
            for y in 0..32 {
                for x in 0..16 {
                    let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    if y < 16 {
                        if inside(m, fx, fy) {
                            ground += 1;
                        } else {
                            open += 1;
                        }
                    }
                    if under(m, fx, fy).is_some() {
                        hang += 1;
                    }
                }
            }
            assert!(ground > 0 && open > 0, "mask {m}: ground {ground} open {open}");
            assert_eq!(hang > 0, hangs(m), "mask {m}: underside {hang}");
        }
    }

    /// An outer corner swings round on an arc rather than turning square, so a staircase of tiles
    /// does not come out as steps: the square corner's tip is open sky, the far corner ground.
    #[test]
    fn outer_corners_are_round() {
        for k in 0..4 {
            let m = (1u8 << k) | (1 << ((k + 1) % 4));
            let turn = |(x, y): (f64, f64)| (0..k).fold((x, y), |(x, y), _| (16.0 - y, x));
            let (tx, ty) = turn((10.0, 6.0));
            assert!(!inside(m, tx, ty), "corner {k}: the square corner's tip is open");
            let (fx, fy) = turn((4.0, 12.0));
            assert!(inside(m, fx, fy), "corner {k}: the far corner is ground");
        }
    }

    /// The overview's soft border lies where the pieces' does along a straight run: 2 to 7 px in
    /// from the open side, and is the same all along it.
    #[test]
    fn soft_border_lies_where_the_pieces_do() {
        let soft = Soft { ground: |_x: i64, y: i64| y >= 0 };
        for t in 0..32 {
            let x = f64::from(t) / 8.0;
            let coast = (0..64).map(|k| f64::from(k) / 64.0 - 0.5).find(|&y| soft.inside(x, y)).expect("ground below");
            assert!((2.0 / 16.0..=7.0 / 16.0).contains(&coast), "at {x}: coast {coast}");
        }
        // a lone tile is a round blob, still there; a neck a tile wide runs on unbroken
        let blob = Soft { ground: |x: i64, y: i64| x == 0 && y == 0 };
        assert!(blob.inside(0.5, 0.5));
        assert!(!blob.inside(0.05, 0.05));
        let neck = Soft { ground: |_x: i64, y: i64| y == 0 };
        assert!((0..40).all(|t| neck.inside(f64::from(t) / 10.0, 0.5)));
    }
}
