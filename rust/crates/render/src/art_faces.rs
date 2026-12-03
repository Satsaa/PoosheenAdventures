//! Cliff faces of the baked terrain tiles ([`crate::terrain_art`]), for light.
//!
//! The art draws a cliff face as a ramp: toe to crest across the ground it hangs over. For light it
//! is what a built wall's face is: upright, standing on its toe line, with the raised ground solid
//! behind it up to its crest. A tile's recipe has four triangular sectors (north, east, south, west),
//! each flat ground or one face, so everything the shaders need is four small words a tile, sent as
//! spare values of the tile's own instance. A per-cell RGBA texture carries stack counts for those sectors.
//!
//! One word, [`face_code`] (ART_FS unpacks it):
//! - bits 0-3: which way the face looks out along the ground (1..=8, [`OUT`]; 0: no face)
//! - bit 4: its run minus one, toe to crest, in the units of `offset` (1..=[`MAX_RUN`])
//! - bits 5-9: `offset + 4`: where the tile's north-west corner is in that run
//! - bits 10-14: how many px of lift its crest is below the top storey of its tile (0..=31)
//! - bits 15-23: the adjoining face at each triangle vertex (two edge ends, then centre)
//!
//! A texel of a face goes into the G-buffer (ART_FS writes it, LIGHT_FS and CASTBLIT_FS read it) as
//! - `oT.b` bits 128 and 64 both set (128 alone is a built wall's face, 64 alone a fixture)
//! - `oT.a`: `(out - 1) << 5 | crest drop in px`
//! - `oE.a` high four bits: how far up the run the texel is, in halves ([`texel_face`])
//! - `oE.r`: signed distance along the toe tangent in 1/48 tile units, biased by 128;
//!   a waterfall instead uses RGB for its receiver height, direction and distance to landing.
//!
//! A toe line passes through corners of the tile grid (its strips are cut between whole tiles), so
//! `dot(out, point)` is a whole number on it, and half a unit of the run is enough to say which.
//! The functions below are the shaders' arithmetic, kept here so it can be checked without a GPU.

use std::collections::BTreeMap;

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
    (out as u32 + 1) | ((s.depth - 1) as u32) << 4 | (offset as u32) << 5 | (drop as u32) << 10
}

// Sector vertices in half tiles, clockwise around the tile and then its centre.
const CORNERS: [(i32, i32); 4] = [(0, 0), (2, 0), (2, 2), (0, 2)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FaceTile {
    /// Face and mitre at each sector, from north clockwise.
    pub sectors: [u32; 4],
    /// Three bits per sector: distance along the tangent from the tile origin to the
    /// start/end of the finite toe. Zero means the bound is beyond the tile's reach.
    pub toe_min: u16,
    pub toe_max: u16,
}

// The toe of a straight wall or a 45-degree wall is on the half-tile grid. Store the
// intervals along each line where an upright face actually stands. A short diagonal
// can extend past its toe at the crest; a triangular face can stand on a single point.
type ToeLines = BTreeMap<(i32, i32, i32, i32), Vec<(i32, i32)>>;

fn toe_lines(art: &crate::terrain_art::TerrainArt) -> ToeLines {
    let w = art.layer().w();
    let mut lines = ToeLines::new();
    for i in 0..art.ids().len() {
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        for (k, s) in art.layer().recipe(art.id(i)).tile.sectors.iter().enumerate() {
            if !s.wall {
                continue;
            }
            let mut range = (i32::MAX, i32::MIN);
            for (u, v) in [CORNERS[k], CORNERS[(k + 1) % 4], (1, 1)] {
                if 2 * s.offset + s.nx * u + s.ny * v == 0 {
                    let along = s.ny * (x * 2 + u) - s.nx * (y * 2 + v);
                    range = (range.0.min(along), range.1.max(along));
                }
            }
            if range.0 <= range.1 {
                lines.entry((s.level, s.nx, s.ny, s.offset - s.nx * x - s.ny * y)).or_default().push(range);
            }
        }
    }
    for ranges in lines.values_mut() {
        ranges.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for &(lo, hi) in ranges.iter() {
            if let Some(last) = merged.last_mut().filter(|last| lo <= last.1) {
                last.1 = last.1.max(hi);
            } else {
                merged.push((lo, hi));
            }
        }
        *ranges = merged;
    }
    lines
}

/// Sample across the actual crest/toe into the next storey. A flat shelf
/// or change of facing ends the vertical stack. The drawn width of a
/// south wall is two tiles per storey, but its physical foot is one line.
pub fn cliff_stacks(art: &crate::terrain_art::TerrainArt) -> Vec<u8> {
    let layer = art.layer();
    let w = layer.w();
    let centers = [(0.5, 0.2), (0.8, 0.5), (0.5, 0.8), (0.2, 0.5)];
    let mut result = vec![0; layer.w() * layer.h() * 4];
    for i in 0..art.ids().len() {
        let r = layer.recipe(art.id(i));
        for (k, &face) in r.tile.sectors.iter().enumerate() {
            if !face.wall {
                continue;
            }
            let trace = |toward_crest: bool| {
                let (nx, ny) = (f64::from(face.nx), f64::from(face.ny));
                let norm = nx * nx + ny * ny;
                let (mut x, mut y) = ((i % w) as f64 + centers[k].0, (i / w) as f64 + centers[k].1);
                let mut s = face;
                let mut count = 0u8;
                loop {
                    let up = f64::from(s.offset) + x.fract() * nx + y.fract() * ny;
                    let step = (if toward_crest { f64::from(s.depth) + 0.01 } else { -0.01 }) - up;
                    x += nx * step / norm;
                    y += ny * step / norm;
                    if x < 0.0 || y < 0.0 || x >= w as f64 || y >= layer.h() as f64 {
                        break;
                    }
                    let next = layer.recipe(art.id(y as usize * w + x as usize));
                    let side = next.tile.sectors[sector_of(x.fract(), y.fract())];
                    if !side.wall
                        || side.nx != face.nx
                        || side.ny != face.ny
                        || side.depth != face.depth
                        || side.level != s.level + if toward_crest { 1 } else { -1 }
                    {
                        break;
                    }
                    count += 1;
                    if count == 15 {
                        break;
                    }
                    s = side;
                }
                count
            };
            result[4 * i + k] = trace(true) << 4 | trace(false);
        }
    }
    result
}

/// Attach the direction and depth of the adjoining plane at each 45-degree mitre. The two
/// faces then project the seam to the same toe and light it with the same bisector normal.
/// This uses nine spare bits of each instance float. Recipes can occur beside different walls.
pub fn joined_codes(art: &crate::terrain_art::TerrainArt) -> Vec<FaceTile> {
    let layer = art.layer();
    let w = layer.w();
    let lines = toe_lines(art);
    let plain: Vec<_> = (0..art.recipes()).map(|r| art.face_codes(r)).collect();
    (0..art.ids().len())
        .map(|i| {
            let id = art.id(i);
            let mut result = FaceTile { sectors: plain[id], ..Default::default() };
            for (k, word) in result.sectors.iter_mut().enumerate().filter(|(_, word)| **word != 0) {
                let face = layer.recipe(id).tile.sectors[k];
                let tx = (i % w) as i32;
                let ty = (i / w) as i32;
                let line = (face.level, face.nx, face.ny, face.offset - face.nx * tx - face.ny * ty);
                if let Some(parts) = lines.get(&line) {
                    let origin = 2 * (face.ny * tx - face.nx * ty);
                    let centre = origin + face.ny - face.nx;
                    let &(lo, hi) = parts.iter().min_by_key(|&&(a, b)| (a - centre).max(centre - b).max(0)).unwrap();
                    // Only a toe end within reach of this tile needs a bound. Ends of a whole
                    // contour segment are tile corners, i.e. even in the half-tile coordinate.
                    let lo = (lo - origin).div_euclid(2);
                    let hi = (hi - origin + 1).div_euclid(2);
                    if lo > -3 {
                        result.toe_min |= ((lo.clamp(-2, 4) as i16 + 3) as u16) << (3 * k);
                    }
                    if hi < 4 {
                        result.toe_max |= ((4 - hi.clamp(-3, 3)) as u16) << (3 * k);
                    }
                }
                for (slot, (vx, vy)) in [CORNERS[k], CORNERS[(k + 1) % 4], (1, 1)].into_iter().enumerate() {
                    let x = 2 * tx + vx;
                    let y = 2 * ty + vy;
                    let up = 2 * face.offset + face.nx * vx + face.ny * vy;
                    // At a tile corner exactly two sectors of each incident tile touch this vertex.
                    // At the tile centre all four meet. Only faces of the same storey can form a mitre.
                    'incident: for oy in ((y - 1).div_euclid(2)).max(0)..=(y / 2).min(layer.h() as i32 - 1) {
                        for ox in ((x - 1).div_euclid(2)).max(0)..=(x / 2).min(w as i32 - 1) {
                            let local = (x - 2 * ox, y - 2 * oy);
                            let tile = &layer.recipe(art.id(oy as usize * w + ox as usize)).tile;
                            for (j, other) in tile.sectors.iter().enumerate() {
                                if !other.wall
                                    || face.level != other.level
                                    || !(1..=MAX_RUN).contains(&other.depth)
                                    || (local != (1, 1) && CORNERS[j] != local && CORNERS[(j + 1) % 4] != local)
                                {
                                    continue;
                                }
                                let cross = face.nx * other.ny - face.ny * other.nx;
                                let dot = face.nx * other.nx + face.ny * other.ny;
                                let along = 2 * other.offset + other.nx * local.0 + other.ny * local.1;
                                if dot == 1 && cross.abs() == 1 && up * other.depth == along * face.depth {
                                    let joint = 1 + (cross > 0) as u32 + 2 * (other.depth - 1) as u32;
                                    *word |= joint << (15 + 3 * slot);
                                    break 'incident;
                                }
                            }
                        }
                    }
                }
            }
            result
        })
        .collect()
}

/// A falling sheet is upright even where its footprint covers a flat shelf or a diagonal cliff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Curtain {
    pub dir: u8,
    pub toe: u8,
    pub high: u8,
    pub low: u8,
}

/// Each connected sheet projects to its landing line. Cross-sections share a height from lip
/// to landing, so two lanes entering the same sheet can start or end at different map rows.
pub fn curtains(art: &crate::terrain_art::TerrainArt, directions: &[u8]) -> Vec<Curtain> {
    let layer = art.layer();
    let w = layer.w();
    let mut result = vec![Curtain::default(); directions.len()];
    pterrain::art::each_sheet(
        w,
        directions.len(),
        |i| directions[i] != 0,
        |sheet| {
            let dir = directions[sheet[0]];
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(dir - 1)];
            let axis = |i: usize| (i % w) as i32 * dx + (i / w) as i32 * dy;
            let (start, end) = sheet.iter().map(|&i| axis(i)).fold((i32::MAX, i32::MIN), |(lo, hi), row| (lo.min(row), hi.max(row)));
            let mut lip: f64 = 0.0;
            let mut landing = f64::INFINITY;
            for &i in sheet {
                let h = |sign: f64| layer.height_at(i, 0.5 + sign * f64::from(dx) * 0.499, 0.5 + sign * f64::from(dy) * 0.499);
                if axis(i) == start {
                    lip = lip.max(h(-1.0));
                }
                if axis(i) == end {
                    landing = landing.min(h(1.0));
                }
            }
            let height = |row: i32| {
                let t = f64::from(row - start) / f64::from(end + 1 - start);
                ((lip + (landing - lip) * t) * 32.0).round().clamp(0.0, 255.0) as u8
            };
            for &i in sheet {
                let row = axis(i);
                result[i] =
                    Curtain { dir, toe: (end - row + dx.max(0) + dy.max(0)).clamp(0, 255) as u8, high: height(row), low: height(row + 1) };
            }
        },
    );
    result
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
    let up = f64::from((code >> 5 & 31) as i32 - 4) - f64::from(ox) * u - f64::from(oy) * v;
    if up < 0.0 || up > f64::from(1 + (code >> 4 & 1)) {
        return None;
    }
    Some((((out - 1) << 5 | (code >> 10 & 31)) as u8, (up * 2.0 + 0.5).floor() as u8))
}

/// LIGHT_FS's perpendicular projection before the mitre correction and finite toe bounds.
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
    fn adjoining_storeys_share_a_toe_only_until_the_next_shelf() {
        use pterrain::{art::Layer, geometry, Contour, Scene};
        let (w, h) = (28, 28);
        let ring = |r: i32| vec![[14 - r, 14 - r], [14 + r, 14 - r], [14 + r, 14 + r], [14 - r, 14 + r]];
        for shelf in [0, 1] {
            let contours = [(1, 10, 9), (2, 9 - shelf, 8 - shelf), (3, 8 - shelf, 7 - shelf)].map(|(level, toe, crest)| Contour {
                level,
                hole: false,
                closed: true,
                toe: ring(toe),
                crest: ring(crest),
            });
            let scene = Scene { w, h, contours: contours.to_vec(), local_terraces: false };
            let zero = vec![0; w * h];
            let mut layer = Layer::new(w, h, geometry::compile(&scene), &zero, &vec![-1; w * h], &zero, &zero, &vec![0; w * h]);
            let art = TerrainArt::decode(&layer.encode(), w, h).unwrap();
            let stacks = cliff_stacks(&art);
            let stair_lane = (0..w*h).map(|i| i % w == 14).collect::<Vec<_>>();
            layer.apply_stairs(&stair_lane);
            let stair_art = TerrainArt::decode(&layer.encode(), w, h).unwrap();
            assert!(layer.recipe(layer.tile_id(23*w+14)).stairs.is_some());
            assert_eq!(cliff_stacks(&stair_art), stacks);
            assert_eq!(joined_codes(&stair_art), joined_codes(&art));
            for (row, want) in [
                (23, if shelf == 0 { 0x20 } else { 0 }),
                (22 - shelf, if shelf == 0 { 0x11 } else { 0x10 }),
                (21 - shelf, if shelf == 0 { 0x02 } else { 0x01 }),
            ] {
                let start = 4 * (row as usize * w + 14);
                assert_eq!(&stacks[start..start + 4], &[want; 4], "row {row} with a {shelf}-tile shelf");
            }
        }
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
    fn wisp_basin_concave_northwest_toe_ends_at_the_south_wall() {
        let world = gen::index::generate_world("1pk9tes", None).unwrap();
        let dim = world.dims.iter().find(|d| d.kind == pcore::types::DimKind::Overworld).unwrap();
        let art = TerrainArt::of(dim).unwrap().unwrap();
        let faces = joined_codes(&art);
        // Find every shared wall triangle edge in the octagon. Both sides of a
        // physical bend must encode each other at both ends, including the two
        // unequal runs where a south diagonal meets a one-tile side face.
        let mut edges = BTreeMap::new();
        let mut turns = std::collections::BTreeSet::new();
        for y in 72..81 {
            for x in 26..34 {
                let i = y * dim.w + x;
                for (k, sector) in art.layer().recipe(art.id(i)).tile.sectors.iter().enumerate() {
                    if !sector.wall {
                        continue;
                    }
                    let word = faces[i].sectors[k];
                    let points = [CORNERS[k], CORNERS[(k + 1) % 4], (1, 1)];
                    for j in 0..3 {
                        let corner = |slot: usize| {
                            let (u, v) = points[slot];
                            ((2 * x as i32 + u, 2 * y as i32 + v), (word >> (15 + 3 * slot)) & 7)
                        };
                        let (mut a, mut b) = (corner(j), corner((j + 1) % 3));
                        if a.0 > b.0 {
                            std::mem::swap(&mut a, &mut b);
                        }
                        let normal = (sector.nx, sector.ny);
                        if let Some((other, depth, ends)) = edges.insert((a.0, b.0), (normal, sector.depth, [a.1, b.1])) {
                            let cross = normal.0 * other.1 - normal.1 * other.0;
                            if sector.nx * other.0 + sector.ny * other.1 != 1 || cross.abs() != 1 {
                                continue;
                            }
                            assert_eq!([a.1, b.1], [1 + (cross > 0) as u32 + 2 * (depth - 1) as u32; 2]);
                            assert_eq!(ends, [1 + (cross < 0) as u32 + 2 * (sector.depth - 1) as u32; 2]);
                            turns.insert((normal.min(other), normal.max(other)));
                        }
                    }
                }
            }
        }
        assert_eq!(turns.len(), 8);
        let elbow = [
            (288, 72, [0, 1179894, 131318, 0]),
            (585, 2340, [98513, 209, 786641, 884945]),
            (1755, 1170, [1048790, 1179862, 131286, 214]),
            (585, 2340, [98481, 177, 786609, 884913]),
        ];
        for (i, (min, max, sectors)) in elbow.into_iter().enumerate() {
            let face = faces[(73 + i / 2) * dim.w + 28 + i % 2];
            assert_eq!((face.toe_min, face.toe_max, face.sectors), (min, max, sectors));
        }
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
        assert_eq!(face_code(&s, 1), 161);
        // the crest (v = 0) is two halves of a tile up the run, the toe (v = 1) none; no drop, way out 1
        assert_eq!(texel_face(161, 0.5, 1.0 / 32.0), Some((0, 2)));
        assert_eq!(texel_face(161, 0.5, 31.0 / 32.0), Some((0, 0)));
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
