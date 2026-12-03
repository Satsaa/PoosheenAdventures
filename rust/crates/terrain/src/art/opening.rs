//! End the cliff locally at each side of a walkable passage. A 3×3 mask lets
//! neighbours sample the same boundary, including the apron at crest and toe.
use super::{bake, info, Layer, Recipe, View, BLEND_OFF};
use crate::Sector;
use std::collections::HashMap;

impl Layer {
    /// Apply the final playable openings after progression and structure placement.
    /// The original recipes, heights and named regions remain available.
    pub fn apply_openings(&mut self, open: &[bool]) {
        assert_eq!(open.len(), self.ids.len());
        let mut changed = HashMap::new();
        for i in 0..open.len() {
            let id = self.ids[i];
            let tile = &self.recipes[id as usize].tile;
            if super::is_water(self.material(i))
                || (tile.borders.is_empty() && !tile.sectors.iter().any(|s| s.wall))
            {
                continue;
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
                    if x < self.w && y < self.h && open[y * self.w + x] {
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

fn inside(mask: u16, u: f64, v: f64, height: f64) -> bool {
    let (a, x) = if u < 0.5 { (0, u + 0.5) } else { (1, u - 0.5) };
    let (b, y) = if v < 0.5 { (0, v + 0.5) } else { (3, v - 0.5) };
    let f = |k| f64::from(((mask >> k) & 1u16) as u8);
    let p = a + b;
    let proximity =
        (1.0 - y) * (f(p) * (1.0 - x) + f(p + 1) * x) + y * (f(p + 3) * (1.0 - x) + f(p + 4) * x);
    // The lip stays a little broader at each cap than the toe. Equal world
    // heights on either side of a tile edge give exactly the same cut.
    let slope = height.fract();
    let local = slope * (1.0 - slope);
    proximity >= 0.34 + 0.55 * local
}

pub(super) fn paint(
    recipe: &Recipe,
    size: usize,
    view: View,
    pixels: &mut [u8],
    mut out: Option<&mut [u8]>,
) {
    let mut floor = recipe.tile.clone();
    let level = floor.sectors.iter().map(|s| s.level).max().unwrap_or(0);
    floor.sectors.fill(Sector {
        level,
        ..Sector::default()
    });
    floor.contacts.clear();
    floor.borders.clear();
    let mut surface = recipe.art;
    let land = surface.edges[4];
    surface.edges = surface
        .edges
        .map(|e| if super::is_water(e) { land } else { e });
    surface.has_water = false;
    surface.pool = 0;
    surface.impact = 0;
    let ground = bake(&floor, Some(&surface), size, BLEND_OFF, view);
    for y in 0..size {
        for x in 0..size {
            let u = (x as f64 + 0.5) / size as f64;
            let v = (y as f64 + 0.5) / size as f64;
            let s = super::texel::surface_of(&recipe.tile, u, v).s;
            let h = if s.wall {
                f64::from(s.level - 1)
                    + ((s.offset as f64 + u * s.nx as f64 + v * s.ny as f64) / s.depth as f64)
                        .clamp(0.0, 1.0)
            } else {
                f64::from(s.level)
            };
            if !inside(recipe.opening, u, v, h) {
                continue;
            }
            let i = y * size + x;
            if out
                .as_ref()
                .is_some_and(|samples| samples[2 * i + 1] >> 5 != info::GROUND)
            {
                continue;
            }
            pixels[4 * i..4 * i + 3].copy_from_slice(&ground[4 * i..4 * i + 3]);
            if let Some(data) = out.as_deref_mut() {
                data[i * 2..i * 2 + 2].copy_from_slice(&info::encode(
                    if s.wall { info::SLOPE } else { info::GROUND },
                    h,
                ));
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
        for x in 0..w {
            let i = w + x;
            let (colours, info) =
                cut.bake_tile_info(cut.tile_id(i), size, super::super::BLEND_BOTH);
            assert_eq!(
                colours,
                cut.bake_tile(cut.tile_id(i), size, super::super::BLEND_BOTH)
            );
            let (old, old_info) =
                original.bake_tile_info(original.tile_id(i), size, super::super::BLEND_BOTH);
            for (p, (updated, previous)) in info
                .as_chunks::<2>()
                .0
                .iter()
                .zip(old_info.as_chunks::<2>().0.iter())
                .enumerate()
            {
                let (cls, height) = info::decode([updated[0], updated[1]]);
                let (old_cls, old_height) = info::decode([previous[0], previous[1]]);
                assert_eq!(height, old_height);
                if old_cls != info::GROUND || x == 0 || x == 5 {
                    assert_eq!(old_cls, cls);
                    assert_eq!(colours[4 * p..4 * p + 4], old[4 * p..4 * p + 4]);
                }
                if p / size == size / 2 {
                    after.push(cls == info::SLOPE);
                }
                if p / size == 0 {
                    before.push(cls == info::SLOPE);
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
        assert!(span(&after) >= 2 * size);
    }
}
