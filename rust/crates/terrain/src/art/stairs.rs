//! Bake the steps in the coordinates of the cliff face. Both rows of a south
//! face and every lane of a wide flight then meet on the same tread.
use super::{info, is_water, texel, Layer, Recipe, LAND_START};
use std::collections::HashMap;

impl Layer {
    pub fn apply_stairs(&mut self, stairs: &[bool]) {
        assert_eq!(stairs.len(), self.ids.len());
        let mut changed = HashMap::new();
        for (id, &placed) in self.ids.iter_mut().zip(stairs) {
            let recipe = &self.recipes[*id as usize];
            let flight = placed
                && !is_water(recipe.art.edges[4])
                && recipe.tile.sectors.iter().any(|s| s.wall);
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
            if !face.wall {
                continue;
            }
            let (nx, ny) = (f64::from(face.nx), f64::from(face.ny));
            let up = (f64::from(face.offset) + nx * u + ny * v) * 16.;
            let across = (ny * u - nx * v) * 16.;
            let grain = (f64::from(pixels[4 * i] % 9) - 4.) * 0.7;
            pixels[4 * i..4 * i + 3].copy_from_slice(&material.texel(across, up, grain));
        }
    }
}
