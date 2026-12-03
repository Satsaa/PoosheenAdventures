//! Rasterize each connected staircase in one uphill/across frame. The cliff
//! sectors determine its silhouette and shadow heights.
use super::{info, is_water, texel, Layer, Recipe, LAND_START};
use std::collections::HashMap;

// The order doubles as the compact on-disk direction code.
pub(super) const DIRECTIONS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

impl Layer {
    pub fn apply_stairs(&mut self, stairs: &[bool]) {
        assert_eq!(stairs.len(), self.ids.len());
        let mut flights = vec![None; stairs.len()];
        super::landscape::each_component(
            self.w,
            stairs.len(),
            |i| stairs[i] && !is_water(self.material(i)),
            |cells| {
                // Each sector covers a quarter of a tile. Vote once for the whole
                // connected crossing, including the shoulders on either landing.
                let mut votes = [0usize; 8];
                for &i in cells {
                    for face in &self.recipe(self.tile_id(i)).tile.sectors {
                        if !face.wall { continue; }
                        if let Some(k) = DIRECTIONS.iter().position(|&n| n == face.facing()) {
                            votes[k] += 1;
                        }
                    }
                }
                let mut axis = 0;
                for k in 1..8 {
                    if votes[k] > votes[axis] {
                        axis = k;
                    }
                }
                if votes[axis] != 0 {
                    for &i in cells {
                        flights[i] = Some(DIRECTIONS[axis]);
                    }
                }
            },
        );
        let mut changed = HashMap::new();
        for (id, flight) in self.ids.iter_mut().zip(flights) {
            let recipe = &self.recipes[*id as usize];
            if recipe.stairs == flight {
                continue;
            }
            *id = *changed.entry((*id, flight)).or_insert_with(|| {
                let mut recipe = self.recipes[*id as usize].clone();
                recipe.stairs = flight;
                self.recipes.push(recipe);
                (self.recipes.len() - 1) as u32
            });
        }
        if !changed.is_empty() {
            self.overview.clear();
        }
    }
}

pub(super) fn paint(recipe: &Recipe, size: usize, pixels: &mut [u8], samples: Option<&[u8]>) {
    let Some(biome) = recipe.art.edges[4]
        .checked_sub(LAND_START)
        .and_then(|b| content::BIOMES.get(b as usize))
    else {
        return;
    };
    let material = content::stairs::finish(biome.id);
    let (nx, ny) = recipe
        .stairs
        .expect("a baked flight has an uphill direction");
    let (nx, ny) = (f64::from(nx), f64::from(ny));
    let cut = recipe.tile.sectors.iter().any(|s| s.wall);
    for y in 0..size {
        for x in 0..size {
            let i = y * size + x;
            if samples.is_some_and(|s| s[2 * i + 1] >> 5 != info::GROUND) {
                continue;
            }
            let (u, v) = (
                (x as f64 + 0.5) / size as f64,
                (y as f64 + 0.5) / size as f64,
            );
            let face = texel::surface_of(&recipe.tile, u, v).s;
            if cut && !face.wall {
                continue;
            }
            // Whole tiles span four complete courses, so phase agrees at every seam.
            let up = (nx * u + ny * v) * 16.;
            let across = (ny * u - nx * v) * 16.;
            let grain = (f64::from(pixels[4 * i] % 9) - 4.) * 0.7;
            pixels[4 * i..4 * i + 3].copy_from_slice(&material.texel(across, up, grain));
        }
    }
}
