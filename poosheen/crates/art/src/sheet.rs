//! The pixel format shared by everything that is drawn: baked models, tiles, effects.
//!
//! A pixel does not hold a color but a place on a ramp. Light moves it along the ramp, so shadows turn
//! purple and lights turn gold the way the ramp says, and the same picture can wear another ramp.

use crate::cast::Part;
use core_::geom::Point;

/// One pixel, 12 bytes, in the order the GPU reads it: three RGBA8 layers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(C)]
pub struct Texel {
    /// Row of the palette, low byte and high byte.
    pub ramp: [u8; 2],
    /// Own tone: 0 the ramp's darkest step, 128 its middle, 255 its lightest. Paint and grain, not light.
    pub tone: u8,
    pub cover: Cover,
    /// East, south, up. 128 is 0.
    pub normal: [u8; 3],
    /// Pixels above the base of what it belongs to.
    pub height: u8,
    pub shine: u8,
    pub polish: u8,
    pub glow: u8,
    /// How far it goes on behind this pixel before there is air again: rows of ground along the line of sight. Shadows
    /// are as thick as this. 0 for what has no end, as land and houses; there it names the glass of a lit pane instead.
    pub deep: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Cover {
    #[default]
    None = 0,
    /// A drawn line: takes the ramp's ink and hardly any light.
    Line = 128,
    Full = 255,
}

/// A picture. `pivot` is the pixel that stands on the map position it is placed at.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Bitmap {
    pub w: u16,
    pub h: u16,
    pub pivot: Point,
    pub texels: Vec<Texel>,
    /// What of it throws shadows. Land has none: its pixels are as good.
    pub parts: Vec<Part>,
}

impl Bitmap {
    pub fn new(w: u16, h: u16, pivot: Point) -> Self {
        Self {
            w,
            h,
            pivot,
            texels: vec![Texel::default(); w as usize * h as usize],
            parts: Vec::new(),
        }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<&Texel> {
        let inside = x >= 0 && y >= 0 && x < i32::from(self.w) && y < i32::from(self.h);
        if inside {
            self.texels.get(y as usize * self.w as usize + x as usize)
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, x: i32, y: i32) -> Option<&mut Texel> {
        let inside = x >= 0 && y >= 0 && x < i32::from(self.w) && y < i32::from(self.h);
        if inside {
            self.texels
                .get_mut(y as usize * self.w as usize + x as usize)
        } else {
            None
        }
    }
}

/// All ramps as one picture: a row per ramp, [`Palette::STEPS`] colors from dark to light, then its ink.
#[derive(Clone, Debug)]
pub struct Palette {
    pub rows: Vec<[[u8; 4]; Self::STEPS + 1]>,
    /// The ramp of a liquid and that of the scum afloat on it.
    pub scum: Vec<(u16, u16)>,
}

impl Palette {
    pub const STEPS: usize = 7;

    pub fn new(ramps: &content::Set<content::Ramp>) -> Self {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
        let row = |r: &content::Ramp| {
            let last = r.steps.len() - 1;
            std::array::from_fn(|i| {
                if i == Self::STEPS {
                    return rgb(r.ink);
                }
                // Ramps with another number of steps are read at even distances, never mixed: a color that
                // is not in the ramp is not in the picture.
                rgb(r.steps[(i * last + (Self::STEPS - 1) / 2) / (Self::STEPS - 1)])
            })
        };
        Self {
            rows: ramps.iter().map(|(_, _, r)| row(r)).collect(),
            scum: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texel_is_three_layers() {
        assert_eq!(size_of::<Texel>(), 12);
    }
}
