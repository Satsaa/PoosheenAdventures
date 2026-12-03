//! End the cliff locally at each side of a walkable passage. A 3×3 mask lets
//! neighbours sample the same boundary, including the apron at crest and toe.
use super::{info, landscape::palette, texel, Layer, Recipe, View};
use crate::Sector;
use std::collections::HashMap;

impl Layer {
    /// Apply the final playable openings after progression and structure placement.
    /// The original recipes, heights and named regions remain available.
    pub fn apply_openings(&mut self, open: &[bool]) {
        assert_eq!(open.len(), self.ids.len());
        // A passage continues onto each of its dry landings. Including their
        // centres keeps each bank straight through the crest and toe, including
        // the two rows of a south-facing cliff.
        let band = |level: i32| 1u32.rotate_left(level as u32);
        let mut passage = vec![0u32; open.len()];
        for (i, &crossing) in open.iter().enumerate() {
            if !crossing {
                continue;
            }
            let tile = &self.recipe(self.tile_id(i)).tile;
            for sector in tile.sectors.iter().filter(|s| s.wall) {
                let level = band(sector.level);
                passage[i] |= level;
                for sign in [-1, 1] {
                    let dx = sector.nx as isize * sign;
                    let dy = sector.ny as isize * sign;
                    let Some(x) = (i % self.w).checked_add_signed(dx) else {
                        continue;
                    };
                    let Some(y) = (i / self.w).checked_add_signed(dy) else {
                        continue;
                    };
                    if x >= self.w || y >= self.h {
                        continue;
                    }
                    let j = y * self.w + x;
                    let landing = &self.recipe(self.tile_id(j)).tile;
                    // Extend the *outline* up to an adjacent stratum or body of
                    // water; paint only the part that belongs to this height band.
                    if !landing.sectors.iter().any(|s| s.wall && s.level == sector.level) {
                        passage[j] |= level;
                    }
                }
            }
        }
        let mut changed = HashMap::new();
        for i in 0..open.len() {
            let id = self.ids[i];
            let tile = &self.recipes[id as usize].tile;
            if super::is_water(self.material(i))
                || (tile.borders.is_empty() && !tile.sectors.iter().any(|s| s.wall))
            {
                continue;
            }
            let mut levels = tile
                .sectors
                .iter()
                .filter(|s| s.wall)
                .fold(0, |all, s| all | band(s.level));
            if levels == 0 {
                for edge in &tile.borders {
                    levels |= band(edge.level);
                }
            }
            let mut mask = 0u16;
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let Some(x) = (i % self.w).checked_add_signed(dx) else {
                        continue;
                    };
                    let Some(y) = (i / self.w).checked_add_signed(dy) else {
                        continue;
                    };
                    if x < self.w && y < self.h && passage[y * self.w + x] & levels != 0 {
                        mask |= 1 << ((dy + 1) * 3 + dx + 1);
                    }
                }
            }
            if mask == self.recipes[id as usize].opening {
                continue;
            }
            self.ids[i] = *changed.entry((id, mask)).or_insert_with(|| {
                let mut recipe = self.recipes[id as usize].clone();
                recipe.opening = mask;
                let id = self.recipes.len() as u32;
                self.recipes.push(recipe);
                id
            });
        }
        if !changed.is_empty() {
            self.overview.clear();
        }
    }
}

/// Signed distance to the nearest side of the opening, with its normal pointing
/// into the passage. Marching-squares edges between lane centres are horizontal,
/// vertical, or diagonal. Long edges stay straight through tile seams.
fn opening_edge(mask: u16, u: f64, v: f64) -> (f64, i32, i32) {
    let (a, x) = if u < 0.5 { (0, u + 0.5) } else { (1, u - 0.5) };
    let (b, y) = if v < 0.5 { (0, v + 0.5) } else { (3, v - 0.5) };
    let p = a + b;
    let corners = [p, p + 1, p + 3, p + 4].map(|i| mask & (1u16 << i) != 0);
    let count = corners.iter().filter(|&&c| c).count();
    let corner = |k: usize| {
        let nx = if k % 2 == 0 { -1 } else { 1 };
        let ny = if k < 2 { -1 } else { 1 };
        let (cx, cy) = ((k % 2) as f64, (k / 2) as f64);
        (
            (0.5 - (x - cx).abs() - (y - cy).abs()) * std::f64::consts::FRAC_1_SQRT_2,
            nx,
            ny,
        )
    };
    match count {
        0 => (-1., 0, 0),
        4 => (1., 0, 0),
        1 => corner(corners.iter().position(|&b| b).unwrap()),
        3 => {
            let (d, nx, ny) = corner(corners.iter().position(|&b| !b).unwrap());
            (-d, -nx, -ny)
        }
        _ if corners[0] == corners[1] => {
            if corners[0] {
                (0.5 - y, 0, -1)
            } else {
                (y - 0.5, 0, 1)
            }
        }
        _ if corners[0] == corners[2] => {
            if corners[0] {
                (0.5 - x, -1, 0)
            } else {
                (x - 0.5, 1, 0)
            }
        }
        _ => (0..4)
            .filter(|&k| corners[k])
            .map(corner)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap(),
    }
}

fn direction(x: i32, y: i32) -> u8 {
    match (x, y) {
        (0, 1) => 1,
        (0, -1) => 2,
        (-1, 0) => 3,
        (1, 0) => 4,
        (1, -1) => 5,
        (1, 1) => 6,
        (-1, 1) => 7,
        (-1, -1) => 8,
        _ => unreachable!(),
    }
}

/// Sample the walkable grade and the two tapered side faces at the same
/// position used by the colour bake and Depth inspector.
pub(super) fn height(recipe: &Recipe, u: f64, v: f64, s: Sector, t: f64) -> (f64, f64, i32, i32) {
    let (d, nx, ny) = opening_edge(recipe.opening, u, v);
    // A stacked face has one toe and crest. Keep the taper continuous over
    // every shared bedding seam, including a third or fourth intermediate face.
    let section = match (s.joined_bottom, s.joined_top) {
        (true, true) => 0.5,
        (true, false) => 0.5 + 0.5 * t,
        (false, true) => 0.5 * t,
        _ => t,
    };
    let toe = -0.16 + 0.36 * section;
    let start = toe - (0.43 - 0.19 * section);
    let inset = ((d - start) / (toe - start)).clamp(0., 1.);
    let height = if s.wall {
        // Hermite grade: meet an adjoining floor horizontally and pass through
        // a stacked cliff at unit grade on both sides of their shared seam.
        let m0 = f64::from(s.joined_bottom);
        let m1 = f64::from(s.joined_top);
        let correction = (m0 - 1.) * t * (1. - t) * (1. - t) + (1. - m1) * t * t * (1. - t);
        f64::from(s.level) - 1. + t + correction * inset
    } else {
        f64::from(s.level)
    };
    (height, inset, nx, ny)
}

pub(super) fn paint(recipe: &Recipe, size: usize, view: View, pixels: &mut [u8], mut out: Option<&mut [u8]>) {
    let tile = &recipe.tile;
    let art = &recipe.art;
    let land = art.edges[4];
    for y in 0..size {
        for x in 0..size {
            let i = y * size + x;
            if out.as_ref().is_some_and(|s| s[2 * i + 1] >> 5 != info::GROUND) {
                continue;
            }
            let (u, v) = ((x as f64 + 0.5) / size as f64, (y as f64 + 0.5) / size as f64);
            let s = texel::surface_of(tile, u, v).s;
            let t = if s.wall {
                ((s.offset as f64 + u * s.nx as f64 + v * s.ny as f64) / s.depth as f64).clamp(0., 1.)
            } else {
                1.
            };
            let (floor_height, inset, nx, ny) = height(recipe, u, v, s, t);
            if inset == 0. || (!s.wall && inset < 1.) {
                continue;
            }
            let p = 4 * i;
            let mut sample = if s.wall {
                info::encode_grade(floor_height, s.joined_bottom, s.joined_top)
            } else {
                info::encode(info::GROUND, floor_height)
            };
            if s.wall && inset < 1. {
                if view == View::Terrain {
                    let top = floor_height + 1. - f64::from(s.level);
                    let rock = texel::texel_at_height(tile, &s, u, v, x as i32, y as i32, top);
                    for k in 0..3 {
                        pixels[p + k] = crate::js::clamp8(rock[k] - 5. * inset);
                    }
                }
                sample = info::encode_cap(direction(nx, ny), floor_height);
            } else {
                // Pick the ground from both landings along this face, including a
                // biome transition between them. The slope keeps its native grain.
                let pick = |sign: i32| {
                    let m = art.edges[(4 + sign * (s.nx + 3 * s.ny)) as usize];
                    if super::is_water(m) {
                        land
                    } else {
                        m
                    }
                };
                let (low, high) = (palette(pick(-1)), palette(pick(1)));
                let floor = Sector {
                    level: s.level,
                    ..Sector::default()
                };
                let grain = texel::texel(tile, &floor, u, v, x as i32, y as i32)[0]
                    - if floor.lower() && tile.low == crate::geometry::Ground::Grass {
                        91.
                    } else {
                        185.
                    };
                for k in 0..3 {
                    let material = low[k] + (high[k] - low[k]) * t;
                    let colour = match view {
                        View::Terrain => material + grain * 0.8,
                        View::Regions => {
                            let boundary = art.boundary;
                            let on_edge = (boundary & 1 != 0 && y == 0)
                                || (boundary & 2 != 0 && x + 1 == size)
                                || (boundary & 4 != 0 && y + 1 == size)
                                || (boundary & 8 != 0 && x == 0);
                            palette(land)[k] * ((if on_edge { 0.67 } else { 1. }) + f64::from(art.tint) * 0.014)
                        }
                        View::Rivers => [102., 111., 92.][k] + floor_height * 13.,
                    };
                    pixels[p + k] = crate::js::clamp8(colour);
                }
            }
            if let Some(data) = out.as_deref_mut() {
                data[2 * i..2 * i + 2].copy_from_slice(&sample);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geography::water,
        geometry::{Ground, Tile},
    };

    #[test]
    fn slope_and_caps_share_edges_and_leave_the_neighbouring_pond_intact() {
        let w = 6;
        let h = 3;
        let size = 32;
        let mut wet = vec![water::DRY; w * h];
        let tiles = (0..w * h)
            .map(|i| {
                let sector = match i / w {
                    0 => Sector {
                        level: 1,
                        ..Sector::default()
                    },
                    1 => Sector {
                        wall: true,
                        level: 1,
                        nx: 0,
                        ny: -1,
                        offset: 1,
                        depth: 1,
                        ..Sector::default()
                    },
                    _ => {
                        wet[i] = water::POND;
                        Sector::default()
                    }
                };
                Tile {
                    sectors: [sector; 4],
                    low: Ground::Grass,
                    variant: 0,
                    corners: 0,
                    contacts: vec![],
                    borders: vec![],
                }
            })
            .collect();
        let original = Layer::new(
            w,
            h,
            tiles,
            &wet,
            &vec![-1; w * h],
            &vec![0; w * h],
            &vec![0; w * h],
            &vec![0; w * h],
        );
        let mut cut = original.clone();
        let mut open = vec![false; w * h];
        open[w + 2..=w + 3].fill(true);
        cut.apply_openings(&open);
        let cut = Layer::decode(&cut.encode()).unwrap();
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut cap_dirs = std::collections::BTreeSet::new();
        for x in 0..w {
            let i = w + x;
            let (colours, info) = cut.bake_tile_info(cut.tile_id(i), size, super::super::BLEND_BOTH);
            assert_eq!(
                colours,
                cut.bake_tile(cut.tile_id(i), size, super::super::BLEND_BOTH)
            );
            let (old, old_info) = original.bake_tile_info(original.tile_id(i), size, super::super::BLEND_BOTH);
            for (p, (updated, previous)) in info
                .as_chunks::<2>()
                .0
                .iter()
                .zip(old_info.as_chunks::<2>().0.iter())
                .enumerate()
            {
                let (cls, height) = info::decode([updated[0], updated[1]]);
                let (old_cls, old_height) = info::decode([previous[0], previous[1]]);
                if let Some(dir) = info::cap_direction(*updated) {
                    assert!((height - old_height).abs() < 0.17 && (0.0..=1.0).contains(&height));
                    cap_dirs.insert(dir);
                } else if cls == info::SLOPE {
                    assert!((height - old_height).abs() < 0.17 && (0.0..=1.0).contains(&height));
                } else {
                    assert_eq!(height, old_height);
                }
                if old_cls != info::GROUND || x == 0 || x == 5 {
                    assert_eq!(old_cls, cls);
                    assert_eq!(colours[4 * p..4 * p + 4], old[4 * p..4 * p + 4]);
                }
                if p / size == size / 2 {
                    after.push(cls == info::SLOPE && info::cap_direction(*updated).is_none());
                }
                if p / size == 0 {
                    before.push(cls == info::SLOPE && info::cap_direction(*updated).is_none());
                }
            }
            let pond = 2 * w + x;
            assert_eq!(
                cut.recipe(cut.tile_id(pond)),
                original.recipe(original.tile_id(pond))
            );
        }
        let span = |line: &[bool]| {
            let start = line.iter().position(|&s| s).unwrap();
            let end = line.iter().rposition(|&s| s).unwrap();
            assert!(
                line[start..=end].iter().all(|&s| s),
                "wall seam across the corridor"
            );
            assert!(start > size && end < 5 * size);
            end + 1 - start
        };
        // At the toe and crest the wall ends taper, as the reference ramp does.
        assert_ne!(span(&before), span(&after));
        assert!(span(&after) >= 3 * size / 2);
        assert!(
            cap_dirs.contains(&3) && cap_dirs.contains(&4),
            "opposite facing walls: {cap_dirs:?}"
        );
    }
}
