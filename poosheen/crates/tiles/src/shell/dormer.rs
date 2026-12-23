//! Windows that stand in the slope of a roof: a small front with a roof of its own, which runs back into the big
//! one. Matter like the rest, so chimneys and other wings hide them as they should.

use super::cover::{Lie, cover_of, ink, seen};
use super::form::{E, S, W};
use super::look::{At, plain};
use super::{House, Kind, Slab};
use crate::bake::{Frame, Stock, facing};
use crate::noise::{hash, unit};
use crate::paint::{Ink, MIDDLE};
use content::RoofForm;
use core_::Dir8;

/// In pixels.
#[derive(Clone, Copy, Debug)]
pub struct Dormer {
    /// Its middle, and half its width.
    pub x: f32,
    pub half: f32,
    /// The line its front stands on, and how high the roof is there.
    pub front: f32,
    pub base: f32,
    /// Height of its walls.
    tall: f32,
    /// Its number for windows. Never that of a bay of the walls.
    id: i32,
}

/// How steep its own small roof is.
const PITCH: f32 = 0.85;

impl House<'_> {
    pub fn place_dormers(&self) -> Vec<Dormer> {
        let likely = self.shell.roof.dormers;
        let mut out: Vec<Dormer> = Vec::new();
        if likely <= 0.0 || self.b.ruin > 0 || self.shell.windows.is_none() {
            return out;
        }
        let p = self.px;
        let half = (0.36 * p).round();
        let tall = (0.62 * p).round();
        // A house has them or it has none.
        if unit(self.dice(30), 0) > (likely * 2.0).min(0.9) {
            return out;
        }
        for k in &self.blocks {
            let sloped = !k.tower && !matches!(k.roof, RoofForm::Flat { .. }) && k.slopes(S);
            if !sloped {
                continue;
            }
            let (from, to) = (-k.sides[W], k.sides[E]);
            let bays = ((to - from) / p).round() as i32;
            let inward = 0.3 * p;
            let front = (k.sides[S] - inward).round();
            for bay in 1..bays - 1 {
                // The same on both sides of the middle.
                let m = bay.min(bays - 1 - bay);
                if unit(hash(m, 31, self.b.seed), 0) >= likely * 1.6 {
                    continue;
                }
                let x = from + (bay as f32 + 0.5) * p;
                let Some((over, base)) = self.roof(x, front, false) else {
                    continue;
                };
                // It must stick out of its own slope only, and stay below the ridge.
                let own = |x: f32| {
                    self.roof(x, front, false).is_some_and(|(o, z)| {
                        o == over
                            && (z - base).abs() < 3.0
                            && self.blocks[o].slope(x, front).0 == S
                            && (self.blocks[o].sides[S] - k.sides[S]).abs() < 1.0
                    })
                };
                let ridge = self.shell.roof.pitch * k.reach * (1.0 - self.sag);
                let top = base - k.walls + tall + half * PITCH;
                let clear = self.chimney.is_none_or(|[x0, _, x1, _]| {
                    x + half + 4.0 < x0 as f32 || x - half - 4.0 > x1 as f32
                });
                let apart = out.iter().all(|o| (o.x - x).abs() > 2.0 * half + 0.6 * p);
                if own(x - half - 3.0) && own(x + half + 3.0) && top < ridge && clear && apart {
                    out.push(Dormer {
                        x,
                        half,
                        front,
                        base,
                        tall,
                        id: 1000 + out.len() as i32,
                    });
                }
            }
        }
        out
    }

    pub fn dormer_slabs(&self, n: usize, x: i32, y: i32, out: &mut Vec<Slab>) {
        let d = &self.dormers[n];
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (aside, back) = ((fx - d.x).abs(), d.front - fy);
        // Its roof reaches out a little on all sides.
        if aside > d.half + 2.0 || back < -2.0 || back > 4.0 * self.px {
            return;
        }
        let thick = (0.09 * self.px).round();
        let top = d.base + d.tall + (d.half - aside) * PITCH;
        // It ends in the slope it stands in. Beyond the ridge that falls again, and a dormer does not come out there.
        let Some((over, below)) = self.roof(fx, fy, false) else {
            return;
        };
        if top <= below || self.blocks[over].slope(fx, fy).0 != S {
            return;
        }
        out.push(Slab {
            kind: Kind::Hood,
            block: n as u8,
            low: (top - thick).max(below) as i32,
            high: top as i32,
        });
        if aside <= d.half && back >= 0.0 && top - thick > below {
            out.push(Slab {
                kind: Kind::Dormer,
                block: n as u8,
                low: below as i32 - 1,
                high: (top - thick) as i32,
            });
        }
    }

    pub fn dormer_wall(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let d = &self.dormers[h.block as usize];
        let (x, up) = (h.x as f32 + 0.5 - d.x, h.z as f32 - 0.5 - d.base);
        let material = self.choice.walls;
        let frame = facing(Dir8::S);
        // The window as in a wall whose sill is at the slope.
        let size = self.shell.windows.as_ref().map_or(0.0, |w| w.size.1);
        let storey = self.shell.storey * self.px;
        let low = ((storey - (size * self.px).round()) * 0.55).round();
        if let Some(i) = self.window(x, up + low - 0.12 * self.px, d.id, 1, true) {
            return (i, frame, material);
        }
        let post = d.half - x.abs() < (0.08 * self.px).round();
        if post || up < 1.5 {
            let step = if x < 0.0 { MIDDLE + 1.0 } else { MIDDLE - 1.0 };
            return (plain(self.choice.trim, step), frame, material);
        }
        (
            self.masonry(stock, material, h.x as f32, h.z as f32),
            frame,
            material,
        )
    }

    pub fn hood(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let d = &self.dormers[h.block as usize];
        let material = self.choice.roof;
        let ramp = stock.material(material).ramp.index;
        let x = h.x as f32 + 0.5 - d.x;
        let len = (1.0 + PITCH * PITCH).sqrt();
        let side = if x < 0.0 { -1.0 } else { 1.0 };
        let frame = Frame {
            out: [side * PITCH / len, 0.0, 1.0 / len],
            along: [0.0, side, 0.0],
            down: [side / len, 0.0, -PITCH / len],
        };
        // The board at its front, then its shingles from the ridge down.
        if h.edge && h.under > 0 || h.y as f32 + 1.5 > d.front + 2.0 {
            let step = if h.under > 1 {
                MIDDLE - 2.0
            } else {
                MIDDLE + 1.0
            };
            return (plain(self.choice.trim, step), facing(Dir8::S), material);
        }
        if x.abs() < 1.5 {
            return (plain(ramp, MIDDLE + 2.0), frame, material);
        }
        let c = cover_of(stock.material(material));
        let at = (h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32);
        let own = self.b.seed ^ d.id as u32;
        let s = seen(
            &c,
            self.px,
            own,
            at,
            |_, _| 0.0,
            |x, y| {
                let aside = (x - d.x).abs();
                (aside <= d.half + 2.5).then(|| {
                    let v = (d.half + 2.0 - aside) * len;
                    let u = if x < d.x { -y } else { y };
                    (d.base + d.tall + (d.half - aside) * PITCH, Lie { u, v })
                })
            },
        );
        match s {
            Some(s) => (ink(stock, material, &c, self.px, &s), s.frame, material),
            None => (plain(ramp, MIDDLE - 1.0), frame, material),
        }
    }
}
