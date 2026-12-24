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

    /// What still water under it shows of it, worked out from its own heights: each pixel goes as far below the ground
    /// under it as it is above. For what is seen of it from the front only: it has no underside to show.
    pub fn mirrored(&self) -> Self {
        let up = |t: &Texel| i32::from(t.height);
        let row = |i: usize| (i / usize::from(self.w.max(1))) as i32;
        let seen = || self.texels.iter().enumerate();
        let rows = seen()
            .filter(|(_, t)| t.cover != Cover::None && t.height > 0)
            .map(|(i, t)| row(i) + 2 * up(t));
        let (from, to) = rows.fold((i32::MAX, i32::MIN), |(a, b), r| (a.min(r), b.max(r)));
        if from > to {
            return Self::new(1, 1, Point::new(0, 0));
        }
        let pivot = Point::new(self.pivot.x, self.pivot.y - from);
        let mut out = Self::new(self.w, (to - from + 1) as u16, pivot);
        for (i, t) in seen().filter(|(_, t)| t.cover != Cover::None && t.height > 0) {
            let x = (i % usize::from(self.w)) as i32;
            if let Some(there) = out.get_mut(x, row(i) + 2 * up(t) - from) {
                // The water looks up: what is lower is nearer to it.
                if there.cover == Cover::None || there.height > t.height {
                    *there = *t;
                }
            }
        }
        // Where a surface leans one row is skipped now and then.
        let whole = out.clone();
        for y in 1..i32::from(out.h) - 1 {
            for x in 0..i32::from(out.w) {
                let is = |y: i32| whole.get(x, y).filter(|t| t.cover != Cover::None);
                if let (None, Some(a), Some(b)) = (is(y), is(y - 1), is(y + 1))
                    && a.height.abs_diff(b.height) <= 3
                    && let Some(there) = out.get_mut(x, y)
                {
                    *there = *a;
                }
            }
        }
        out
    }
}

/// All ramps as one picture: a row per ramp, [`Palette::STEPS`] colors from dark to light, then its ink.
#[derive(Clone, Debug)]
pub struct Palette {
    pub rows: Vec<[[u8; 4]; Self::STEPS + 1]>,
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
