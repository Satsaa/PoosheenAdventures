//! Cliff faces of the baked terrain tiles ([`crate::terrain_art`]), for light.
//!
//! The art draws a cliff face as a ramp: toe to crest across the ground it hangs over. For light it
//! is what a built wall's face is: upright, standing on its toe line, with the raised ground solid
//! behind it up to its crest. A tile's recipe has four triangular sectors (north, east, south, west),
//! each flat ground or one face, so everything the shaders need is four small words a tile, sent as
//! spare values of the tile's own instance: no texture, nothing per texel.
//!
//! One word, [`face_code`] (ART_FS unpacks it):
//! - bits 0-3: which way the face looks out along the ground (1..=8, [`OUT`]; 0: no face)
//! - bits 4-7: its run, toe to crest, in the units of `offset` (1..=[`MAX_RUN`])
//! - bits 8-12: `offset + 4`: where the tile's north-west corner is in that run
//! - bits 13-17: how many px of lift its crest is below the top storey of its tile (0..=31)
//!
//! A texel of a face goes into the G-buffer (ART_FS writes it, LIGHT_FS and CASTBLIT_FS read it) as
//! - `oT.b` bits 128 and 64 both set (128 alone is a built wall's face, 64 alone a fixture)
//! - `oT.a`: `(out - 1) << 5 | crest drop in px`
//! - `oE.a` high four bits: how far up the run the texel is, in halves ([`texel_face`])
//!
//! A toe line passes through corners of the tile grid (its strips are cut between whole tiles), so
//! `dot(out, point)` is a whole number on it, and half a unit of the run is enough to say which.
//! The functions below are the shaders' arithmetic, kept here so it can be checked without a GPU.

use pterrain::Sector;
use shape::shape::lift_of;

/// The eight ways a face looks out along the ground, by code - 1 (as a built wall's `fdir`): south,
/// north, west, east, then the diagonals. Uphill (`Sector::nx`, `ny`) is the opposite way.
pub const OUT: [(i32, i32); 8] = [(0, 1), (0, -1), (-1, 0), (1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];

/// The longest run a face may have to be upright for light: its pixels are lit where its toe is, up to
/// this far outside the view, and the sun's shadow maps are built two tiles around the view
/// (`sun_shadows`). The terrain's faces run one or two; a longer one would stay the drawn ramp.
pub const MAX_RUN: i32 = 2;

/// A sector's word (0: flat ground, or a face that does not fit the word, which then stays the ramp
/// the art draws). `top`: the highest storey of the sector's tile, which the tile's lift stands for.
pub fn face_code(s: &Sector, top: i32) -> u32 {
    if !s.wall {
        return 0;
    }
    let Some(out) = OUT.iter().position(|&o| o == (-s.nx, -s.ny)) else { return 0 };
    let drop = lift_of(f64::from(top)) - lift_of(f64::from(s.level));
    let offset = s.offset + 4;
    if !(1..=MAX_RUN).contains(&s.depth) || !(0..32).contains(&offset) || !(0.0..32.0).contains(&drop) {
        return 0;
    }
    (out as u32 + 1) | (s.depth as u32) << 4 | (offset as u32) << 8 | (drop as u32) << 13
}

/// which sector of its tile the point (u, v) in 0..1 is in (`pterrain`'s `surface_of`)
pub fn sector_of(u: f64, v: f64) -> usize {
    match (u >= v, u + v >= 1.0) {
        (true, false) => 0,
        (true, true) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }
}

/// What ART_FS writes for a texel at (u, v) of a sector with word `code`: (the `oT.a` byte, the four
/// high bits of `oE.a`). None: not a face (flat ground, or a part of the sector's triangle that lies
/// in front of the toe or behind the crest, which the art draws flat).
pub fn texel_face(code: u32, u: f64, v: f64) -> Option<(u8, u8)> {
    let out = code & 15;
    if out == 0 {
        return None;
    }
    let (ox, oy) = OUT[out as usize - 1];
    let up = f64::from((code >> 8 & 31) as i32 - 4) - f64::from(ox) * u - f64::from(oy) * v;
    if up < 0.0 || up > f64::from(code >> 4 & 15) {
        return None;
    }
    Some((((out - 1) << 5 | code >> 13) as u8, (up * 2.0 + 0.5).floor() as u8))
}

/// LIGHT_FS: where a face's pixel drawn at world point (x, y) (tiles) stands: the point of its toe
/// line straight out from it, and the way the face looks.
pub fn toe_point(t_a: u8, e_hi: u8, x: f64, y: f64) -> ([f64; 2], (i32, i32)) {
    let (ox, oy) = OUT[(t_a >> 5) as usize];
    let (sx, sy) = (f64::from(ox), f64::from(oy));
    let along = sx * x + sy * y;
    let foot = (along + f64::from(e_hi) * 0.5 + 0.5).floor();
    let k = (foot - along) / (sx * sx + sy * sy);
    ([x + sx * k, y + sy * k], (ox, oy))
}

/// CASTBLIT_FS: the lift (px) of the crest of the face a texel is on, in a tile whose lift is `tile_lift_px`
pub fn crest_px(t_a: u8, tile_lift_px: f64) -> f64 {
    tile_lift_px - f64::from(t_a & 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain_art::{sample_layer, TerrainArt};

    /// Every texel of every face of `art` (a `w` wide map): the texel says where its toe line is,
    /// exactly, and how high its crest is. Returns how many face texels were checked.
    fn check_layer(art: &TerrainArt, w: usize, size: usize) -> usize {
        let layer = art.layer();
        let mut seen = 0;
        for i in 0..art.ids().len() {
            let id = art.id(i);
            let tile = &layer.recipe(id).tile;
            let codes = art.face_codes(id);
            let (tx, ty) = ((i % w) as f64, (i / w) as f64);
            for py in 0..size {
                for px in 0..size {
                    let (u, v) = ((px as f64 + 0.5) / size as f64, (py as f64 + 0.5) / size as f64);
                    let k = sector_of(u, v);
                    let s = tile.sectors[k];
                    let Some((t_a, e_hi)) = texel_face(codes[k], u, v) else {
                        // only flat ground, or a face's texels outside its own run, go unmarked
                        let up = f64::from(s.offset) + f64::from(s.nx) * u + f64::from(s.ny) * v;
                        assert!(!s.wall || up < 0.0 || up > f64::from(s.depth), "tile {i} texel {px},{py}: an unmarked face texel");
                        continue;
                    };
                    seen += 1;
                    assert!(s.wall && e_hi < 16);
                    // anywhere in the texel (the screen's pixel is not the texel's middle), the toe is the same line
                    for (du, dv) in [(0.0, 0.0), (-0.49, 0.49), (0.49, 0.49), (0.49, -0.49), (-0.49, -0.49)] {
                        let (x, y) = (tx + u + du / size as f64, ty + v + dv / size as f64);
                        let (toe, out) = toe_point(t_a, e_hi, x, y);
                        assert_eq!(out, (-s.nx, -s.ny));
                        // the toe line is where the face's plane is at the storey below: offset + n . (p - tile) = 0
                        let at_toe = f64::from(s.offset) + f64::from(s.nx) * (toe[0] - tx) + f64::from(s.ny) * (toe[1] - ty);
                        assert!(at_toe.abs() < 1e-9, "tile {i} texel {px},{py}: toe off its line by {at_toe}");
                        // and straight out from the pixel
                        let side = (toe[0] - x) * f64::from(s.ny) - (toe[1] - y) * f64::from(s.nx);
                        assert!(side.abs() < 1e-9);
                    }
                    // the crest is the face's own storey, as ART_FS lifts a floor of that storey in this tile
                    let top = art.top(id);
                    let tile_lift = 40.0;
                    assert_eq!(crest_px(t_a, tile_lift), tile_lift - lift_of(f64::from(top)) + lift_of(f64::from(s.level)));
                    // and the art's own height there is on the ramp below it
                    let h = layer.height_at(i, u, v);
                    assert!(h >= f64::from(s.level) - 1.0 - 1e-9 && h <= f64::from(s.level) + 1e-9);
                }
            }
        }
        seen
    }

    #[test]
    fn every_face_texel_of_the_sample_hill_finds_its_toe_and_crest() {
        let w = 12;
        let art = TerrainArt::decode(&sample_layer(w, w), w, w).unwrap();
        for size in [16, 32] {
            assert!(check_layer(&art, w, size) > 16 * size, "the hill has faces on all four sides");
        }
        // all eight ways out are met on a ring: four sides and four corners
        let mut outs = std::collections::BTreeSet::new();
        for id in 0..art.recipes() {
            for c in art.face_codes(id) {
                if c != 0 {
                    outs.insert(c & 15);
                }
            }
        }
        assert!(outs.len() >= 4, "{outs:?}");
    }

    #[test]
    fn every_face_of_a_generated_overworld_fits_its_word() {
        let v = canon::serde_json::json!({ "tileWidth": 96, "tileHeight": 96 });
        let world = gen::index::generate_world("face-shadows", Some(&v)).expect("a world");
        let dim = world.dims.iter().find(|d| d.kind == pcore::types::DimKind::Overworld).unwrap();
        let art = TerrainArt::of(dim).expect("baked terrain").expect("decodes");
        let (mut faces, mut ramps, mut run) = (0, 0, 0);
        for id in 0..art.recipes() {
            let top = art.top(id);
            for s in art.layer().recipe(id).tile.sectors {
                if s.wall {
                    faces += 1;
                    ramps += usize::from(face_code(&s, top) == 0);
                    run = run.max(s.depth);
                }
            }
        }
        assert!(faces > 100, "{faces} faces");
        assert_eq!(ramps, 0, "of {faces} faces (longest run {run})");
        assert!(check_layer(&art, dim.w, 16) > 1000);
    }

    #[test]
    fn a_face_that_does_not_fit_its_word_stays_a_ramp() {
        let s = Sector { wall: true, level: 1, nx: 0, ny: -1, offset: 0, depth: 1, ..Sector::default() };
        assert_ne!(face_code(&s, 1), 0);
        assert_eq!(face_code(&Sector { depth: MAX_RUN + 1, ..s }, 1), 0);
        assert_eq!(face_code(&Sector { offset: 28, ..s }, 1), 0);
        assert_eq!(face_code(&Sector { offset: -5, ..s }, 1), 0);
        assert_eq!(face_code(&s, 7), 0, "a crest more than 31 px below its tile's top");
        assert_eq!(face_code(&Sector { wall: false, ..s }, 1), 0);
        // a word is a whole number a float keeps exactly, and never one of SPRITE_VS's flag ranges
        assert!(face_code(&Sector { depth: MAX_RUN, offset: 27, level: 1, ..s }, 5) < 1 << 18);
        assert_ne!(face_code(&Sector { depth: MAX_RUN, offset: 27, level: 1, ..s }, 5), 0);
    }

    /// The face parity/face-shadows.mjs lights through the shaders: one storey, looking south, its
    /// crest on the tile's north edge and its toe on the south one.
    #[test]
    fn the_word_of_the_lighting_check() {
        let s = Sector { wall: true, level: 1, nx: 0, ny: -1, offset: 1, depth: 1, ..Sector::default() };
        assert_eq!(face_code(&s, 1), 1297);
        // the crest (v = 0) is two halves of a tile up the run, the toe (v = 1) none; no drop, way out 1
        assert_eq!(texel_face(1297, 0.5, 1.0 / 32.0), Some((0, 2)));
        assert_eq!(texel_face(1297, 0.5, 31.0 / 32.0), Some((0, 0)));
    }

    #[test]
    fn a_south_face_stands_on_its_toe_whatever_its_height() {
        // one storey, looking south, two tiles of run: toe on y = 7, crest on y = 5
        let s = Sector { wall: true, level: 1, nx: 0, ny: -1, offset: 1, depth: 2, ..Sector::default() };
        let code = face_code(&s, 1);
        // the tile whose north edge is one unit above the toe... its texels run from 1 up at v = 0 to 0 at v = 1
        let (lo, hi) = (texel_face(code, 0.5, 0.97).unwrap(), texel_face(code, 0.5, 0.03).unwrap());
        assert_eq!((lo.1, hi.1), (0, 2));
        for (f, v) in [(lo, 0.97), (hi, 0.03)] {
            let (toe, out) = toe_point(f.0, f.1, 3.5, 6.0 + v);
            assert_eq!((toe, out), ([3.5, 7.0], (0, 1)));
        }
    }
}
