//! Which lamps may touch which part of the picture, so that a pixel only asks those near it.

use crate::frame::Lamp;

/// Side of a bin in pixels.
pub const BIN: i32 = 32;
/// Lamps one bin can name. Beyond it the weakest there are left out.
pub const MOST: usize = 255;

#[derive(Default)]
pub struct Bins {
    pub across: u32,
    pub down: u32,
    /// Per bin: where its lamps start in `list`, times 256, plus how many.
    pub heads: Vec<u32>,
    pub list: Vec<u32>,
    counts: Vec<u32>,
    spans: Vec<[i32; 4]>,
}

/// Whether a lamp may touch a bin of its span. What it lights is a ball, and that is an oval on the picture, as high as
/// `span` says; its haze is a smaller circle within.
fn touches(l: &Lamp, corner: (i32, i32), x: i32, y: i32) -> bool {
    let off = |at: i32, from: i32| {
        let near = at.clamp(from, from + BIN);
        ((at - near).abs() - 1).max(0) as f32
    };
    let dx = off(l.at.x - corner.0, x * BIN);
    let dy = off(l.at.y - l.up - corner.1, y * BIN);
    dx * dx + dy * dy * 0.5 <= l.reach * l.reach
}

/// The part of the picture a lamp may touch: left, top, right, bottom.
fn span(l: &Lamp, corner: (i32, i32)) -> [i32; 4] {
    let r = l.reach.ceil() as i32;
    // A point (dx, dy, dz) from the light is drawn dy - dz below it: at most reach * sqrt(2) away.
    let v = (l.reach * std::f32::consts::SQRT_2).ceil() as i32;
    let (x, y) = (l.at.x - corner.0, l.at.y - l.up - corner.1);
    [x - r, y - v, x + r, y + v]
}

impl Bins {
    pub fn fill(&mut self, lamps: &[Lamp], corner: (i32, i32), w: u32, h: u32) {
        self.across = w.div_ceil(BIN as u32);
        self.down = h.div_ceil(BIN as u32);
        let n = (self.across * self.down) as usize;
        self.counts.clear();
        self.counts.resize(n, 0);
        self.spans.clear();
        let (across, down) = (self.across as i32, self.down as i32);
        for l in lamps {
            let [x0, y0, x1, y1] = span(l, corner);
            self.spans.push([
                x0.div_euclid(BIN).max(0),
                y0.div_euclid(BIN).max(0),
                x1.div_euclid(BIN).min(across - 1),
                y1.div_euclid(BIN).min(down - 1),
            ]);
        }
        let each = |(l, s): (&Lamp, &[i32; 4]), f: &mut dyn FnMut(usize)| {
            for y in s[1]..=s[3] {
                for x in (s[0]..=s[2]).filter(|x| touches(l, corner, *x, y)) {
                    f((y * across + x) as usize);
                }
            }
        };
        for one in lamps.iter().zip(&self.spans) {
            each(one, &mut |b| self.counts[b] += 1);
        }
        self.heads.clear();
        let mut start = 0;
        for c in &mut self.counts {
            let kept = (*c).min(MOST as u32);
            self.heads.push(start << 8);
            start += kept;
            *c = kept;
        }
        self.list.clear();
        self.list.resize(start as usize, 0);
        for (i, one) in lamps.iter().zip(&self.spans).enumerate() {
            each(one, &mut |b| {
                let head = &mut self.heads[b];
                let (at, have) = (*head >> 8, *head & 255);
                if have < self.counts[b] {
                    self.list[(at + have) as usize] = i as u32;
                    *head += 1;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Point, Rng};

    #[test]
    fn every_pixel_a_lamp_reaches_knows_it() {
        let mut rng = Rng::new(9);
        let lamps: Vec<Lamp> = (0..60)
            .map(|_| Lamp {
                moves: false,
                before: 0,
                at: Point::new(rng.below(700) as i32 - 100, rng.below(500) as i32 - 100),
                z: rng.below(300) as i32,
                up: rng.below(60) as i32,
                reach: 20.0 + rng.below(120) as f32,
                steady: 140.0,
                color: [1.0; 3],
                power: 1.0,
            })
            .collect();
        let mut bins = Bins::default();
        bins.fill(&lamps, (0, 0), 500, 300);
        // And few others do: the corners of what it may touch are left out.
        let whole: i32 = bins
            .spans
            .iter()
            .map(|s| (s[2] - s[0] + 1).max(0) * (s[3] - s[1] + 1).max(0))
            .sum();
        assert!((bins.list.len() as i32) < whole);
        for (i, l) in lamps.iter().enumerate() {
            // Points of space within reach.
            for _ in 0..400 {
                let d: [f32; 3] =
                    std::array::from_fn(|_| (rng.unit() as f32 * 2.0 - 1.0) * l.reach);
                if d.iter().map(|v| v * v).sum::<f32>() > l.reach * l.reach {
                    continue;
                }
                let x = l.at.x as f32 + d[0];
                let y = (l.at.y - l.up) as f32 + d[1] - d[2];
                if x < 0.0 || y < 0.0 || x >= 500.0 || y >= 300.0 {
                    continue;
                }
                let b = (y as i32 / BIN * bins.across as i32 + x as i32 / BIN) as usize;
                let (at, n) = (
                    (bins.heads[b] >> 8) as usize,
                    (bins.heads[b] & 255) as usize,
                );
                assert!(bins.list[at..at + n].contains(&(i as u32)));
            }
        }
    }
}
