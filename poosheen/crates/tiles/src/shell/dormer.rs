//! Windows that stand in the slope of a roof: a small front with a roof of its own, which runs back into the big
//! one. Matter like the rest, so chimneys and other wings hide them as they should.

use super::cover::Laid;
use super::form::{Block, E, S, W};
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
    pub tall: f32,
    /// How far its roof reaches out beyond its walls and its front.
    pub over: f32,
    /// Half the width of the caps on its ridge.
    pub cap: f32,
    /// Its number for windows. Never that of a bay of the walls.
    id: i32,
}

/// How steep its own small roof is.
pub const PITCH: f32 = 0.8;

impl Dormer {
    /// Height of its roof so far aside from its ridge.
    pub fn top(&self, aside: f32) -> f32 {
        let off = (aside / (1.6 * self.cap)).min(1.0);
        self.base + self.tall + (self.half - aside) * PITCH + 0.6 * self.cap * (1.0 - off * off)
    }
}

impl House<'_> {
    pub fn place_dormers(&self) -> Vec<Dormer> {
        let likely = self.shell.roof.dormers;
        let mut out: Vec<Dormer> = Vec::new();
        if likely <= 0.0 || self.b.ruin > 0 || self.shell.windows.is_none() {
            return out;
        }
        let p = self.px;
        let half = (0.36 * p).round();
        let tall = (0.6 * p).round();
        let over = (0.12 * p).round();
        let cap = (0.09 * p).round().max(2.0);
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
                let high = [tall + half * PITCH + 0.6 * cap, tall - over * PITCH];
                let Some(x) = self.room_for(k, bay, half + over, front, high) else {
                    continue;
                };
                let Some((_, base)) = self.roof(x, front, false) else {
                    continue;
                };
                // Where a chimney is in the way of one, its twin on the other side is left out too.
                let clear = self.chimney.is_none_or(|[x0, _, x1, _]| {
                    [x, from + to - x]
                        .iter()
                        .all(|x| x + half + over < x0 as f32 || x - half - over > x1 as f32)
                });
                let apart = out.iter().all(|o| (o.x - x).abs() > 2.0 * half + 0.6 * p);
                if clear && apart {
                    out.push(Dormer {
                        x,
                        half,
                        front,
                        base,
                        tall,
                        over,
                        cap,
                        id: 1000 + out.len() as i32,
                    });
                }
            }
        }
        out
    }

    /// The middle of a window over a bay, or as little nearer to the middle of the house as it takes for its roof to end
    /// in the one slope it stands in, clear of hips and of the ridge. `wide` is half of all its width, and `high`
    /// the heights of its own ridge with the cap on it and of its eaves.
    fn room_for(&self, k: &Block, bay: i32, wide: f32, front: f32, high: [f32; 2]) -> Option<f32> {
        let p = self.px;
        let middle = (k.sides[E] - k.sides[W]) / 2.0;
        let there = -k.sides[W] + (bay as f32 + 0.5) * p;
        let aside = self.caps[0] * 1.6 + 1.0;
        let fits = |x: f32| {
            let Some((over, base)) = self.roof(x, front, false) else {
                return false;
            };
            let own = |x: f32, y: f32| {
                let at = self.roof(x, y, false);
                at.filter(|(o, _)| {
                    *o == over && self.blocks[over].slope(x, y).0 == S && {
                        (self.blocks[over].sides[S] - k.sides[S]).abs() < 1.0
                    }
                })
            };
            let level = |x: f32| own(x, front).is_some_and(|(_, z)| (z - base).abs() < 3.0);
            // Its ridge and both eaves go back until the slope is as high as they are.
            let ends = |x: f32, high: f32, more: f32| {
                let mut y = front;
                while y > front - 4.0 * p {
                    match own(x + more, y - 2.0) {
                        None => return false,
                        Some((_, z)) if z >= base + high => return true,
                        _ => y -= 3.0,
                    }
                }
                false
            };
            level(x - wide)
                && level(x + wide)
                && ends(x, high[0], 0.0)
                && ends(x - wide, high[1], -aside)
                && ends(x + wide, high[1], aside)
        };
        let far = (middle - there).abs();
        let way = (middle - there).signum();
        let x = (0..=(far / 2.0) as i32)
            .map(|n| there + way * 2.0 * n as f32)
            .find(|x| fits(*x))?;
        // Two that would come to stand side by side are one.
        let lone = (x - middle).abs() < wide + 0.3 * p;
        Some(if lone { middle } else { x }).filter(|x| fits(*x))
    }

    pub fn dormer_slabs(&self, n: usize, x: i32, y: i32, out: &mut Vec<Slab>) {
        let d = &self.dormers[n];
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (aside, back) = ((fx - d.x).abs(), d.front - fy);
        // Its roof reaches out a little on all sides.
        if aside > d.half + d.over || back < -d.over || back > 4.0 * self.px {
            return;
        }
        let thick = (0.09 * self.px).round();
        let top = d.top(aside);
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
        // Its own eaves keep the light off.
        if h.under < 2 {
            return (plain(self.choice.trim, MIDDLE - 2.0), frame, material);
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

    pub fn hood(&self, stock: &Stock, h: &At, laid: Option<Laid>) -> (Ink, Frame, u16) {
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
        if h.edge && h.under > 0 || h.y as f32 + 1.5 > d.front + d.over {
            let step = if h.under > 1 {
                MIDDLE - 2.0
            } else {
                MIDDLE + 1.0
            };
            return (plain(self.choice.trim, step), facing(Dir8::S), material);
        }
        // A gutter where it ends in the big one.
        let below = self.roof(h.x as f32 + 0.5 + side, h.y as f32 - 0.5, false);
        if below.is_some_and(|(_, z)| d.top(x.abs() + 1.0) < z + 1.5) {
            return (plain(ramp, 0.0), frame, material);
        }
        if let Some(l) = laid.filter(|l| l.cap) {
            // So small a ridge is told by its light alone, so all of it looks up.
            let up = Frame {
                out: [0.0, 0.28, 0.96],
                ..frame
            };
            let (ink, _) = l.seen(&up);
            let step = ink.step + 1.0;
            return (Ink { ramp, step, ..ink }, up, material);
        }
        laid.map_or((plain(ramp, MIDDLE - 1.0), frame, material), |l| {
            let (ink, frame) = l.seen(&frame);
            (Ink { ramp, ..ink }, frame, material)
        })
    }

    /// Steps by which the windows in a slope darken it, under their eaves and before them.
    pub fn under_dormers(&self, x: f32, y: f32, z: f32) -> f32 {
        let near = |d: &Dormer| {
            let (aside, back) = ((x - d.x).abs(), d.front - y);
            let out = (aside - d.half).max(-back) - d.over;
            let eaves = d.top(aside.min(d.half + d.over));
            if out > (0.1 * self.px).round() || eaves < z + 1.0 {
                0.0
            } else if out > 0.0 {
                1.0
            } else {
                2.0
            }
        };
        self.dormers.iter().map(near).fold(0.0, f32::max)
    }
}
