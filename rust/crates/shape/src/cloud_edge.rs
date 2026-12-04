//! The soft border of cloud land over open sky (`Piece::CloudEdge`), as geometry.
//!
//! A cloud tile is walkable ground and is always drawn whole: the border is a fringe of puffs that
//! bulges OUT of the cloud over the open sky beside it, and is drawn on the open tiles. Along every
//! side of a cloud tile that faces open sky runs a band [`BAND`] px deep with two round puffs on it
//! per tile, a big one and a small one ([`LOBES`]), centred on the tile's side, so the rhythm reads as
//! billows rather than teeth. A corner of the cloud that sticks out into the sky is wrapped in a round
//! puff ([`CORNER`]), and a corner where the sky reaches in is filled with a round fillet
//! ([`HOLLOW`]), so a staircase of tiles is one wavy line. Below the fringe hangs the cloud's underside: what is not cloud but has
//! cloud less than [`UNDER`] px above it.
//!
//! The border is one function of the map (which tiles are cloud), and every puff reaches less than a
//! tile, so an open tile's part of it depends only on which of its 8 neighbours are cloud: the sheet
//! bakes one ground mask and one rim-and-underside piece per neighbourhood ([`blob`]), and two open
//! tiles side by side agree along the side they share. Where a tile is only a few px across (the
//! overview of a whole map) puffs a px wide would only be noise, so the overview draws the border
//! from the cloud blurred over about a tile instead ([`Soft`]): a smooth coast a few px out from the
//! cloud that also never cuts into a cloud tile.

/// the puffs along a side that faces open sky: (centre along the side, radius) in px, centred on the
/// side, repeating every tile
const LOBES: [(f64, f64); 2] = [(4.0, 6.0), (12.0, 4.8)];
/// how far out from a side that faces open sky the fringe always reaches (px), so its puffs never part
const BAND: f64 = 3.0;
/// the radius (px) of the puff on a corner of the cloud that sticks out into the sky
const CORNER: f64 = 6.0;
/// the radius (px) of the fillet in a corner where the sky reaches into the cloud
const HOLLOW: f64 = 8.0;
/// how far the underside hangs below the border (px)
pub const UNDER: f64 = 6.0;

/// Bits of an 8-neighbourhood, as `shape::boundary::N8`: N E S W, then NE SE SW NW.
const N8: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];
/// the bits of the neighbours below an open tile (S, SE, SW)
const BELOW: u8 = 4 | 32 | 64;

/// The number of border shapes: one per neighbourhood with some cloud in it.
pub const BLOBS: usize = 255;

/// The index of the border shape of an open tile whose cloud neighbours are `mask` (None: none).
pub fn blob(mask: u8) -> Option<usize> {
    (mask != 0).then(|| usize::from(mask) - 1)
}

/// The neighbourhood of border shape `b`.
pub fn mask_of(b: usize) -> u8 {
    (b + 1) as u8
}

/// Is cell (cx, cy) about an open tile cloud, for the tile's cloud neighbours `mask`? (The tile
/// itself is open; the cells further out count as open: no puff from them reaches the tile.)
fn cloud(mask: u8, cx: i32, cy: i32) -> bool {
    N8.iter().enumerate().any(|(k, &d)| d == (cx, cy) && mask & (1 << k) != 0)
}

/// Is point (x, y) (px from the open tile's corner; it may lie in the tiles about it) cloud: a cloud
/// tile, or the fringe bulging out of one?
pub fn solid(mask: u8, x: f64, y: f64) -> bool {
    let (cx, cy) = (libm::floor(x / 16.0) as i32, libm::floor(y / 16.0) as i32);
    cloud(mask, cx, cy) || fringe(mask, x, y)
}

/// Is point (x, y), off the cloud tiles, in the fringe? The band and the puffs along each side of a
/// cloud tile that faces open sky, the puffs on the corners that stick out and the fills of those
/// that reach in.
fn fringe(mask: u8, x: f64, y: f64) -> bool {
    let c = |cx: i32, cy: i32| cloud(mask, cx, cy);
    for cy in -1..=1 {
        for cx in -1..=1 {
            if !c(cx, cy) {
                continue;
            }
            let (x0, y0) = (f64::from(cx) * 16.0, f64::from(cy) * 16.0);
            for (k, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
                if c(cx + dx, cy + dy) {
                    continue;
                }
                // (along the side, out from it)
                let (along, out) = match k {
                    0 => (x - x0, y0 - y),
                    1 => (y - y0, x - x0 - 16.0),
                    2 => (x - x0, y - y0 - 16.0),
                    _ => (y - y0, x0 - x),
                };
                if out < 0.0 {
                    continue;
                }
                if (0.0..=16.0).contains(&along) && out <= BAND {
                    return true;
                }
                if LOBES.iter().any(|&(lc, r)| (along - lc) * (along - lc) + out * out <= r * r) {
                    return true;
                }
            }
        }
    }
    // the corners of the grid near the point: one cloud tile of the four about it (or two across
    // from each other) is a corner sticking out, three a corner reaching in
    for j in -1..=2 {
        for i in -1..=2 {
            let about = [c(i - 1, j - 1), c(i, j - 1), c(i - 1, j), c(i, j)];
            let n = about.iter().filter(|&&b| b).count();
            let across = n == 2 && about[0] == about[3];
            let (qx, qy) = (x - f64::from(i) * 16.0, y - f64::from(j) * 16.0);
            if n == 1 || across {
                if qx * qx + qy * qy <= CORNER * CORNER {
                    return true;
                }
            } else if n == 3 {
                // the fillet, in the open tile of the four: within HOLLOW of the corner along both
                // sides, and outside the circle that touches both sides HOLLOW from the corner
                let open = about.iter().position(|&b| !b).expect("one open");
                let (u, v) = (if open % 2 == 0 { -qx } else { qx }, if open < 2 { -qy } else { qy });
                if (0.0..=HOLLOW).contains(&u) && (0.0..=HOLLOW).contains(&v) && (u - HOLLOW) * (u - HOLLOW) + (v - HOLLOW) * (v - HOLLOW) >= HOLLOW * HOLLOW {
                    return true;
                }
            }
        }
    }
    false
}

/// Does the border on an open tile have an underside to show (is there cloud but below it)?
pub fn hangs(mask: u8) -> bool {
    mask & !BELOW != 0
}

/// How far (px) point (x, y) of the open tile is below the cloud, if it is not cloud and the cloud
/// is at most [`UNDER`] px above it.
pub fn under(mask: u8, x: f64, y: f64) -> Option<f64> {
    if solid(mask, x, y) {
        return None;
    }
    (1..=UNDER as i32).map(f64::from).find(|&k| solid(mask, x, y - k))
}

/// Is point (x, y) of the open tile on the fringe's rim (fringe, with open sky within a px beside it)?
/// Some(true) where it faces up the screen or to the side, Some(false) where it faces down.
pub fn rim(mask: u8, x: f64, y: f64) -> Option<bool> {
    if !fringe(mask, x, y) {
        return None;
    }
    if !solid(mask, x, y + 1.0) {
        return Some(false);
    }
    (!solid(mask, x, y - 1.0) || !solid(mask, x - 1.0, y) || !solid(mask, x + 1.0, y)).then_some(true)
}

/// how far (tiles) the cloud is blurred for [`Soft`]
const SIGMA: f64 = 0.7;
/// the blurred cloud's level at the coast: about 3 px out from a straight run of cloud (the normal
/// distribution's tail past 0.69 sigma)
const LEVEL: f64 = 0.38;
/// how far (tiles) out from every cloud tile [`Soft`] holds the fringe at least, so a lone tile or a
/// neck a tile wide is rounded too
const NEAR: f64 = 0.12;

/// The border as the overview draws it: the cloud (per tile, `ground(x, y)`, true for cloud) blurred
/// over about a tile, with the fringe where that is over [`LEVEL`] or near a cloud tile. A cloud tile
/// is always all cloud. Points are in tiles of the map.
pub struct Soft<F: Fn(i64, i64) -> bool> {
    pub ground: F,
}

impl<F: Fn(i64, i64) -> bool> Soft<F> {
    /// How much cloud there is about map point (x, y), 0..1.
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
    /// Is map point (x, y) cloud: on a cloud tile, or in the fringe out from one?
    pub fn inside(&self, x: f64, y: f64) -> bool {
        let (tx, ty) = (libm::floor(x) as i64, libm::floor(y) as i64);
        if (self.ground)(tx, ty) {
            return true;
        }
        let near = (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (gx, gy) = (tx + dx, ty + dy);
                // (how far the point is from that tile's square)
                let ox = (gx as f64 - x).max(x - (gx + 1) as f64).max(0.0);
                let oy = (gy as f64 - y).max(y - (gy + 1) as f64).max(0.0);
                (self.ground)(gx, gy) && ox * ox + oy * oy <= NEAR * NEAR
            })
        });
        near || self.field(x, y) >= LEVEL
    }
    /// How far (px) point (x, y) is below the cloud, if it is not cloud and the cloud is at most
    /// [`UNDER`] px above it.
    pub fn under(&self, x: f64, y: f64) -> Option<f64> {
        if self.inside(x, y) {
            return None;
        }
        (1..=UNDER as i32).map(f64::from).find(|&k| self.inside(x, y - k / 16.0))
    }
    /// Is point (x, y) on the fringe's rim (fringe off the cloud tiles, with open sky `d` tiles beside
    /// it)? Some(true) where it faces up the screen or to the side, Some(false) where it faces down, as
    /// [`rim`].
    pub fn rim(&self, x: f64, y: f64, d: f64) -> Option<bool> {
        if (self.ground)(libm::floor(x) as i64, libm::floor(y) as i64) || !self.inside(x, y) {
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

    /// a point of the open tile at texel (x, y) of a 16 x 16 grid
    fn at(x: i32, y: i32) -> (f64, f64) {
        (f64::from(x) + 0.5, f64::from(y) + 0.5)
    }

    #[test]
    fn a_shape_per_neighbourhood_with_cloud() {
        assert_eq!(blob(0), None);
        for m in 1..=255u8 {
            let b = blob(m).expect("cloud about it");
            assert!(b < BLOBS);
            assert_eq!(mask_of(b), m);
        }
    }

    /// The border never cuts into a cloud tile: every point of a cloud tile is cloud, whatever is
    /// about it, so the walkable tile is drawn whole and the fringe lies off it.
    #[test]
    fn cloud_tiles_stay_whole() {
        for m in 1..=255u8 {
            for (k, &(dx, dy)) in N8.iter().enumerate() {
                if m & (1 << k) == 0 {
                    continue;
                }
                for y in 0..16 {
                    for x in 0..16 {
                        let (fx, fy) = at(x, y);
                        assert!(solid(m, fx + 16.0 * f64::from(dx), fy + 16.0 * f64::from(dy)), "mask {m}: cloud tile {k} at {x},{y}");
                    }
                }
            }
        }
    }

    /// Every neighbourhood with cloud beside the open tile bulges into it, and leaves sky in it.
    #[test]
    fn every_border_has_fringe_and_open_sky() {
        for m in 1..=255u8 {
            let mut fringe = 0;
            let mut open = 0;
            for y in 0..16 {
                for x in 0..16 {
                    let (fx, fy) = at(x, y);
                    if solid(m, fx, fy) {
                        fringe += 1;
                    } else {
                        open += 1;
                    }
                }
            }
            assert!(fringe > 0 && open > 0, "mask {m}: fringe {fringe} open {open}");
        }
    }

    /// The fringe reaches out over the sky a few px, at most about a third of a tile.
    #[test]
    fn the_fringe_bulges_a_few_px_out() {
        // cloud to the north: the fringe runs along the top, at least BAND deep, at most a puff deep
        let n = 1u8;
        for x in 0..16 {
            let depth = (0..16).take_while(|&y| solid(n, f64::from(x) + 0.5, f64::from(y) + 0.5)).count();
            assert!((3..=6).contains(&depth), "column {x}: depth {depth}");
        }
    }

    /// A corner where the sky reaches in is filled round: along the diagonal the fillet reaches a
    /// few px past where the two sides' bands meet, and the open tile's far corner stays sky.
    #[test]
    fn inner_corners_are_filled_round() {
        // cloud to the north, the west and the north-west: the sky reaches in at (0, 0)
        let m = 1 | 8 | 128;
        let d = (0..16).take_while(|&k| solid(m, f64::from(k) + 0.5, f64::from(k) + 0.5)).count();
        assert!(d > BAND as usize + 1 && d < 8, "fillet reaches {d} px along the diagonal");
        assert!(!solid(m, 15.5, 15.5));
    }

    /// Two open tiles side by side agree along the side they share, and so do two one above the other.
    #[test]
    fn neighbours_agree_along_their_side() {
        // a 5x5 window of cloud cells (bit per cell, row-major from (-2,-2)); the mask of the open tile at
        // (ox, oy) of it
        let mask_at = |w: u32, ox: i32, oy: i32| -> u8 {
            N8.iter().enumerate().fold(0, |m, (k, &(dx, dy))| {
                let (x, y) = (ox + dx + 2, oy + dy + 2);
                if (0..5).contains(&x) && (0..5).contains(&y) && w & (1 << (y * 5 + x)) != 0 { m | 1 << k } else { m }
            })
        };
        let mut rng = 12345u32;
        for _ in 0..3000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            // the open tile (0,0) and its east neighbour (1,0), and its south one (0,1), all open
            let w = rng & !(1 << 12 | 1 << 13 | 1 << 17);
            let (a, e, s) = (mask_at(w, 0, 0), mask_at(w, 1, 0), mask_at(w, 0, 1));
            for t in 0..160 {
                let f = f64::from(t) / 10.0 + 0.05;
                assert_eq!(solid(a, 15.99, f), solid(e, -0.01, f), "east, window {w:x} at {f}");
                assert_eq!(solid(a, f, 15.99), solid(s, f, -0.01), "south, window {w:x} at {f}");
            }
        }
    }

    #[test]
    fn undersides_hang_below_the_cloud_only() {
        for m in 1..=255u8 {
            let hang = (0..16).flat_map(|y| (0..16).map(move |x| at(x, y))).filter(|&(x, y)| under(m, x, y).is_some()).count();
            if !hangs(m) {
                assert_eq!(hang, 0, "mask {m}: nothing above, but an underside");
            }
            if m & 1 != 0 {
                assert!(hang > 0, "mask {m}: cloud above, no underside");
            }
        }
    }

    /// A corner of cloud sticking out is round: the fringe holds a puff about the corner, and the
    /// square corner of the open tiles beyond it stays sky.
    #[test]
    fn outer_corners_are_round() {
        // cloud only to the south-east: a corner sticking out at (16, 16)
        let m = 32u8;
        for k in 0..=8 {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(k) / 8.0;
            let (dx, dy) = (libm::cos(a), libm::sin(a));
            assert!(solid(m, 16.0 - 5.5 * dx, 16.0 - 5.5 * dy), "5.5 px out at {k}");
            assert!(!solid(m, 16.0 - 7.0 * dx, 16.0 - 7.0 * dy), "7 px out at {k}");
        }
    }

    /// The overview's soft border lies a few px out from a straight run, the same all along it, and
    /// never cuts into a cloud tile.
    #[test]
    fn soft_border_lies_out_from_the_cloud() {
        let soft = Soft { ground: |_x: i64, y: i64| y >= 0 };
        for t in 0..32 {
            let x = f64::from(t) / 8.0;
            let coast = (0..64).map(|k| f64::from(k) / 64.0 - 1.0).find(|&y| soft.inside(x, y)).expect("cloud below");
            assert!((-6.0 / 16.0..=-1.0 / 16.0).contains(&coast), "at {x}: coast {coast}");
        }
        // a lone tile is all there, with a rounded fringe about it
        let blob = Soft { ground: |x: i64, y: i64| x == 0 && y == 0 };
        for k in 0..100 {
            let (x, y) = (f64::from(k % 10) / 10.0 + 0.05, f64::from(k / 10) / 10.0 + 0.05);
            assert!(blob.inside(x, y), "{x},{y}");
        }
        assert!(blob.inside(0.5, -0.05));
        assert!(!blob.inside(0.5, -0.5));
        assert!(blob.rim(0.5, 0.5, 0.1).is_none());
    }
}
