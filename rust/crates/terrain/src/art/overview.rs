//! Far-view swatches, box-filtered from the standard 16-texel tile bake.
use std::borrow::Cow;
use super::{Layer, BLEND_BOTH};

const TILE: usize = 16;
const FAR: usize = 4;

fn downsample(source: &[[u8; 3]], size: usize, side: usize, result: &mut Vec<[u8; 3]>) {
    for y in 0..side {
        for x in 0..side {
            let mut sum = [0; 3];
            let mut count = 0;
            for row in y * size / side..(y + 1) * size / side {
                for col in x * size / side..(x + 1) * size / side {
                    let rgb = source[row * size + col];
                    for c in 0..3 {
                        sum[c] += u32::from(rgb[c]);
                    }
                    count += 1;
                }
            }
            result.push(sum.map(|v| ((v + count / 2) / count) as u8));
        }
    }
}

impl Layer {
    /// Called in the generation worker before sending the world to the page.
    pub fn prepare_overview(&mut self) {
        if self.overview.is_empty() {
            self.overview = self.overview_tiles(FAR, BLEND_BOTH).into_owned();
        }
    }

    /// One RGB square per distinct recipe, in recipe order.
    pub fn overview_tiles(&self, side: usize, blend: u8) -> Cow<'_, [[u8; 3]]> {
        let side = side.clamp(1, FAR);
        let cached = blend == BLEND_BOTH && !self.overview.is_empty();
        if cached && side == FAR {
            return Cow::Borrowed(&self.overview);
        }
        let mut result = Vec::with_capacity(self.recipes() * side * side);
        if cached {
            for tile in self.overview.as_chunks::<{ FAR * FAR }>().0 {
                downsample(tile, FAR, side, &mut result);
            }
        } else {
            let mut rgb = [[0; 3]; TILE * TILE];
            for id in 0..self.recipes() {
                let pixels = self.bake_tile(id, TILE, blend);
                for (dest, rgba) in rgb.iter_mut().zip(pixels.as_chunks::<4>().0) {
                    dest.copy_from_slice(&rgba[..3]);
                }
                downsample(&rgb, TILE, side, &mut result);
            }
        }
        Cow::Owned(result)
    }
}
