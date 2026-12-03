//! Pieces of ground ending over a drop (`content::Relation::Void`): the scalloped border of cloud
//! land over open sky (`Piece::CloudEdge`) and the face of a floor falling into a chasm
//! (`Piece::Beyond`). The cloud's shapes are `shape::cloud_edge`'s; one of each piece per blob.
//!
//!   cloud-edge   alpha mask of the ground of a border tile (one per `BLOBS` entry)
//!   cloud-rim    the lit rim along the border (one per blob)
//!   cloud-under  the cloud's underside hanging below the border, 16 x 32: the tile and the one below
//!   beyond       alpha mask of a face falling into a chasm, dithered away into the dark below

use crate::ground::ground_ramp;
use crate::sdf::rgb;
use crate::Sprite;
use content::T;
use model::MAT;
use shape::cloud_edge::{inside, rim, under, BLOBS, UNDER};

pub const CLOUD_EDGE: &str = "cloud-edge";
pub const CLOUD_RIM: &str = "cloud-rim";
pub const CLOUD_UNDER: &str = "cloud-under";
pub const BEYOND: &str = "beyond";

/// 4x4 ordered dither thresholds
const BAYER: [f64; 16] = [0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.];

fn cloud_ramp() -> Vec<[f64; 3]> {
    ground_ramp(T::CLOUD).iter().map(|c| rgb(c)).collect()
}

fn shade(c: [f64; 3], k: f64) -> [f64; 3] {
    c.map(|v| v * k)
}

/// a texel's centre in the tile's px
fn px(t: usize, scale: f64) -> f64 {
    (t as f64 + 0.5) / scale
}

pub fn cloud_edge_mask(blob: usize, scale: f64) -> Sprite {
    let m = BLOBS[blob];
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        for tx in 0..n {
            if inside(m, px(tx, scale), px(ty, scale)) {
                s.set(tx, ty, [255.0; 3], 0.0, 0.0, 1.0, 0.0, None, 0.0);
            }
        }
    }
    s
}

pub fn cloud_rim(blob: usize, scale: f64) -> Sprite {
    let m = BLOBS[blob];
    let ramp = cloud_ramp();
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    let d = 1.0 / scale;
    for ty in 0..n {
        for tx in 0..n {
            let (x, y) = (px(tx, scale), px(ty, scale));
            let Some(up) = rim(m, x, y) else { continue };
            // the normal leans out over the open side
            let out = |dx: f64, dy: f64| if inside(m, x + dx, y + dy) { 0.0 } else { 1.0 };
            let (nx, ny) = (out(d, 0.0) - out(-d, 0.0), out(0.0, d) - out(0.0, -d));
            let col = if up { ramp[3] } else { shade(ramp[1], 0.92) };
            s.set(tx, ty, col, nx * 0.8, ny * 0.8, 1.0, -0.05, None, MAT::CLOUD);
        }
    }
    s
}

pub fn cloud_under(blob: usize, scale: f64) -> Sprite {
    let m = BLOBS[blob];
    let ramp = cloud_ramp();
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, 2 * n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..2 * n {
        for tx in 0..n {
            let (x, y) = (px(tx, scale), px(ty, scale));
            let Some(k) = under(m, x, y) else { continue };
            // banded like the rest of the art: lit just under the edge, dusky deeper down
            let t = k / UNDER;
            let col = if t <= 0.34 { shade(ramp[1], 0.8) } else if t <= 0.67 { shade(ramp[0], 0.78) } else { shade(ramp[0], 0.6) };
            s.set(tx, ty, col, 0.0, 0.75, 0.35, -k / 16.0, None, MAT::CLOUD);
        }
    }
    s
}

/// The face of a floor falling into a chasm, as a mask over the face's texture: whole near the rim,
/// dithered away to nothing by three quarters of the tile.
pub fn beyond_mask(scale: f64) -> Sprite {
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        for tx in 0..n {
            let fade = (px(ty, scale) - 4.0) / 8.0;
            let bx = (px(tx, scale) as usize) & 3;
            let by = (px(ty, scale) as usize) & 3;
            if (BAYER[by * 4 + bx] + 0.5) / 16.0 >= fade {
                s.set(tx, ty, [255.0; 3], 0.0, 0.0, 1.0, 0.0, None, 0.0);
            }
        }
    }
    s
}
