//! The soft scalloped border of ground that ends over open sky (`Piece::CloudEdge`), as geometry.
//!
//! Along each open side the border is a row of puffs: two round lobes per tile side, a big one and a
//! small one, bulging out toward the open side from a line [`DEPTH`] px in, so the rhythm reads as
//! billows rather than teeth. Where two open sides meet (an outer corner) the tile is rounded off
//! with a wide arc; where only the diagonal is open (an inner corner) the two sides' rows of lobes
//! run on into the corner and meet in a cusp. The lobes repeat every tile along a side, so two tiles
//! that share a side agree along it and the border runs on unbroken. Under the border hangs the
//! cloud's underside: what is not cloud but has cloud less than [`UNDER`] px above it.
//!
//! The 256 neighbourhoods come down to [`BLOBS`] (a diagonal counts only where neither side beside
//! it is open, as in `content::Shape`). The sheet bakes one mask, rim and underside per blob, and the
//! composer and the overview read the same shapes from here.

/// how far in from an open side the puffs sit (px): deeper than this is always ground
const DEPTH: f64 = 6.5;
/// the puffs along a side: (centre along the side, radius) in px, repeating every tile
const LOBES: [(f64, f64); 2] = [(4.5, 4.8), (12.0, 3.6)];
/// the radius of an outer corner's rounding (px)
const ROUND: f64 = 12.0;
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

/// Is point (x, y) (px, in the tile) part of the ground, for a tile with open neighbours `mask`?
/// Points beyond the tile are ground unless their tile is open.
pub fn inside(mask: u8, x: f64, y: f64) -> bool {
    let (cx, cy) = (libm::floor(x / 16.0) as i32, libm::floor(y / 16.0) as i32);
    if (cx, cy) != (0, 0) {
        return !N8.iter().enumerate().any(|(k, &d)| d == (cx, cy) && mask & (1 << k) != 0);
    }
    if (0..4).any(|k| mask & (1 << k) != 0 && !{
        let (a, d) = from_side(k, x, y);
        in_puffs(a, d)
    }) {
        return false;
    }
    // the corners, NE SE SW NW: k between sides k and k + 1
    for k in 0..4 {
        let (a, b) = (k, (k + 1) % 4);
        let (ia, ib) = (from_side(a, x, y).1, from_side(b, x, y).1);
        let (open_a, open_b) = (mask & (1 << a) != 0, mask & (1 << b) != 0);
        if open_a && open_b {
            // an outer corner, rounded
            let (u, v) = (ROUND - ia, ROUND - ib);
            if ia < ROUND && ib < ROUND && libm::sqrt(u * u + v * v) > ROUND - 0.3 {
                return false;
            }
        } else if mask & (16 << k) != 0 && !open_a && !open_b && ia < DEPTH && ib < DEPTH {
            // an inner corner: both sides' puffs run on into it and meet in a cusp
            let (sa, sb) = (from_side(a, x, y), from_side(b, x, y));
            if !in_puffs(sa.0, sa.1) && !in_puffs(sb.0, sb.1) {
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
}
