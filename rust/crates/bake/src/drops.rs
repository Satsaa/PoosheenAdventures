//! Pieces of ground ending over a drop (`content::Relation::Void`), all drawn on the drop's tiles so
//! the ground's own tile stays whole: the fringe of cloud land bulging out over open sky
//! (`Piece::CloudEdge`, the shapes are `shape::cloud_edge`'s, one of each piece per neighbourhood)
//! and the face of ground falling away into a pit (`Piece::PitFace`).
//!
//!   cloud-edge     alpha mask of the cloud's fringe on an open tile (one per `BLOBS` entry)
//!   cloud-rim      the fringe's lit rim (one per blob)
//!   cloud-billow   a billow of the cloud's body hanging below it, one per radius and tone
//!                  (`shape::cloud_body`: frame `r * TONES + tone`), its square centred on the billow
//!   pit:<g>        the face of ground g (its wall face's ground) going down into a pit, a tile of
//!                  depth a frame: frames 0..PIT_ROWS from the rim down, darker the deeper; then the
//!                  lip alone, a deck's thickness, for ground that ends over open sky
//!   pit-side:<g>   the face of ground g on the west, east and south side of a pit, seen running down
//!                  it as a narrow band (frames 0 west, 1 east, 2 south: [`PitSide`])

use crate::ground::ground_ramp;
use crate::sdf::rgb;
use crate::wall_tiles::wall_tile;
use crate::Sprite;
use content::{tile, T};
use model::MAT;
use shape::cloud_body::{texel, RADII, TONES};
use shape::cloud_edge::{mask_of, rim, solid};

pub const CLOUD_EDGE: &str = "cloud-edge";
pub const CLOUD_RIM: &str = "cloud-rim";
pub const CLOUD_BILLOW: &str = "cloud-billow";
/// how many tiles deep the pit's face is drawn before the pit's own dark floor shows
pub const PIT_ROWS: usize = 3;
/// the frame of `pit:<g>` with only the lip: how deep (px) a deck's face is over open sky
pub const PIT_LIP: usize = PIT_ROWS;
const LIP: f64 = 6.0;
/// how wide (px) a pit's side face shows
const SIDE: f64 = 4.0;
/// how much of its depth (px) a px across a side face shows
const SIDE_DEPTH: f64 = 6.0;
/// how fast the face darkens going down (px of depth per e-fold)
const DARKEN: f64 = 18.0;

pub fn pit_key(g: u8) -> String {
    format!("pit:{}", tile(g).face_ground.unwrap_or(g))
}
pub fn pit_side_key(g: u8) -> String {
    format!("pit-side:{}", tile(g).face_ground.unwrap_or(g))
}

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

/// The cloud's fringe on an open tile, as a mask over the cloud's ground texture.
pub fn cloud_edge_mask(blob: usize, scale: f64) -> Sprite {
    let m = mask_of(blob);
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        for tx in 0..n {
            if solid(m, px(tx, scale), px(ty, scale)) {
                s.set(tx, ty, [255.0; 3], 0.0, 0.0, 1.0, 0.0, None, 0.0);
            }
        }
    }
    s
}

/// The fringe's rim, lit where it faces up or to the side and in shade where it faces down.
pub fn cloud_rim(blob: usize, scale: f64) -> Sprite {
    let m = mask_of(blob);
    let ramp = cloud_ramp();
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    let d = 1.0 / scale;
    for ty in 0..n {
        for tx in 0..n {
            let (x, y) = (px(tx, scale), px(ty, scale));
            if let Some(up) = rim(m, x, y) {
                // the normal leans out over the open side
                let out = |dx: f64, dy: f64| if solid(m, x + dx, y + dy) { 0.0 } else { 1.0 };
                let (nx, ny) = (out(d, 0.0) - out(-d, 0.0), out(0.0, d) - out(0.0, -d));
                let col = if up { ramp[3] } else { shade(ramp[1], 0.92) };
                s.set(tx, ty, col, nx * 0.8, ny * 0.8, 1.0, -0.05, None, MAT::CLOUD);
            }
        }
    }
    s
}

/// Billow `b` of the cloud's body (frame `r * TONES + tone` of `cloud-billow`): a ball of cloud,
/// its colour running from the cloud's lit tones at the top to its dusky ones at the bottom, darker
/// for the deeper tones, round in its normals, a little below the cloud.
pub fn cloud_billow(b: usize, scale: f64) -> Sprite {
    let (r, tone) = (RADII[b / TONES], b % TONES);
    let ramp = cloud_ramp();
    let side = 2.0 * r + 2.0;
    let n = (side * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        for tx in 0..n {
            let (dx, dy) = (px(tx, scale) - side / 2.0, px(ty, scale) - side / 2.0);
            let Some((k, nrm)) = texel(r, tone, dx, dy) else { continue };
            // banded, as the rest of the art: four steps from the dusk of the ramp's foot to its light
            let lit = libm::floor((0.5 - dy / r * 0.5) * 4.0).clamp(0.0, 3.0) / 3.0;
            let base: [f64; 3] = std::array::from_fn(|c| ramp[0][c] + (ramp[2][c] - ramp[0][c]) * lit);
            s.set(tx, ty, shade(base, k), nrm[0], nrm[1], nrm[2], -0.2 - 0.3 * tone as f64, None, MAT::CLOUD);
        }
    }
    s
}

/// How much of its colour the face keeps `d` px down from the rim: banded every 2 px, as the rest of
/// the art is.
fn kept(d: f64) -> f64 {
    libm::exp(-(libm::floor(d / 2.0) * 2.0 + 1.0) / DARKEN)
}

/// A texel of a face (the joined crown-and-body panel `src` of the wall face, texel (sx, sy)) at depth
/// `d` px, darkened toward the dark of a pit, with a normal facing out of the face and its height
/// `height` tiles over the piece's base.
fn face_texel(out: &mut Sprite, tx: usize, ty: usize, src: &Sprite, sx: usize, sy: usize, d: f64, lean: (f64, f64), height: f64) {
    let j = (sy * src.w + sx) * 4;
    let dark = rgb(ground_ramp(T::CHASM)[0]);
    let k = kept(d);
    let col: [f64; 3] = std::array::from_fn(|c| dark[c] + (f64::from(src.alb[j + c]) - dark[c]) * k);
    let emit = (src.emi[j] | src.emi[j + 1] | src.emi[j + 2] != 0).then(|| std::array::from_fn(|c| f64::from(src.emi[j + c]) * k));
    // the panel's relief, leaning the face's own normal
    let (rx, ry) = ((f64::from(src.nrm[j]) - 127.5) / 127.5, (f64::from(src.nrm[j + 1]) - 127.5) / 127.5);
    out.set(tx, ty, col, lean.0 + rx * 0.5, lean.1, 0.45 + ry * 0.3, height, emit, f64::from(src.emi[j + 3]));
}

/// The face of ground `g` going down into a pit, `row` tiles below the rim (the rim's crown panel,
/// then its body repeating), or its lip alone (`PIT_LIP`).
pub fn pit_face(g: u8, row: usize, scale: f64) -> Sprite {
    let src = wall_tile(g, 6, scale as usize);
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        let y = px(ty, scale);
        if row == PIT_LIP && y > LIP {
            break;
        }
        let depth = if row == PIT_LIP { 0.0 } else { (row * 16) as f64 + y };
        // (the crown at the rim, the body below it)
        let sy = if row == 0 || row == PIT_LIP { ty } else { n + ty };
        for tx in 0..n {
            face_texel(&mut s, tx, ty, &src, tx, sy.min(src.h - 1), depth, (0.0, 0.9), 1.0 - y / 16.0);
        }
    }
    s
}

/// Which side of a pit a wall's face runs down on (the frame of `pit-side:<g>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PitSide {
    West = 0,
    East = 1,
    /// the pit's south side: the wall south of it, its far face falling away north into the pit
    South = 2,
}

impl PitSide {
    pub const ALL: [PitSide; 3] = [PitSide::West, PitSide::East, PitSide::South];
    /// where the wall is, from the pit's tile
    pub fn offset(self) -> (i64, i64) {
        match self {
            PitSide::West => (-1, 0),
            PitSide::East => (1, 0),
            PitSide::South => (0, 1),
        }
    }
}

/// The face of ground `g` on side `side` of a pit: a band along that side, lit at its outer edge
/// where it leaves the ground and fading into the pit's dark, as the face runs down.
pub fn pit_side(g: u8, side: PitSide, scale: f64) -> Sprite {
    let src = wall_tile(g, 6, scale as usize);
    let n = (16.0 * scale) as usize;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..n {
        for tx in 0..n {
            let (x, y) = (px(tx, scale), px(ty, scale));
            let (across, lean) = match side {
                PitSide::West => (x, (0.9, 0.2)),
                PitSide::East => (16.0 - x, (-0.9, 0.2)),
                PitSide::South => (16.0 - y, (0.0, -0.9)),
            };
            if across > SIDE {
                continue;
            }
            face_texel(&mut s, tx, ty, &src, tx, n + ty, across * SIDE_DEPTH, lean, 1.0 - across * SIDE_DEPTH / 16.0);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The face darkens going down, and is drawn the whole of the tile below the rim.
    #[test]
    fn a_pit_face_darkens_with_depth() {
        let lum = |s: &Sprite, y: usize| (0..s.w).map(|x| (s.alb[(y * s.w + x) * 4..][..3]).iter().map(|&v| f64::from(v)).sum::<f64>()).sum::<f64>();
        let rows: Vec<Sprite> = (0..PIT_ROWS).map(|r| pit_face(T::WALL, r, 1.0)).collect();
        for r in &rows {
            assert!(r.alb.chunks(4).all(|t| t[3] == 255), "a face row covers its tile");
        }
        assert!(lum(&rows[0], 1) > lum(&rows[1], 1) && lum(&rows[1], 1) > lum(&rows[2], 1));
        let lip = pit_face(T::WALL, PIT_LIP, 1.0);
        assert!(lip.alb[(15 * 16) * 4 + 3] == 0 && lip.alb[3] == 255, "the lip ends at its thickness");
        let (w, e, s) = (pit_side(T::WALL, PitSide::West, 1.0), pit_side(T::WALL, PitSide::East, 1.0), pit_side(T::WALL, PitSide::South, 1.0));
        assert!(w.alb[3] == 255 && w.alb[15 * 4 + 3] == 0 && e.alb[3] == 0 && e.alb[15 * 4 + 3] == 255);
        assert!(s.alb[3] == 0 && s.alb[(15 * 16) * 4 + 3] == 255, "the south side runs along the pit's south edge");
    }
}
