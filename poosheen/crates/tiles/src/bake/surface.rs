//! Level surfaces and falls.

use super::{FLAT, Frame, Stock, facing, offset, texel};
use crate::key::{GROUND_PERIOD, Phase};
use crate::noise::{hash, noise};
use crate::paint::{Ink, MIDDLE, Spot, look};
use art::Texel;
use core_::{Dir8, Tri};

/// Two materials with the same pattern do not lie in step.
pub const fn seed(material: u16) -> u32 {
    hash(material as i32, 11, 0x5eed)
}

impl Stock {
    pub fn spot(&self, phase: Phase, x: i32, y: i32, variant: u32, time: f32) -> Spot {
        let (ox, oy) = offset(phase, self.px);
        let p = self.px as f32;
        Spot {
            u: ((ox + x) as f32 + 0.5) / p,
            v: ((oy + y) as f32 + 0.5) / p,
            px: [p, p],
            period: [f32::from(GROUND_PERIOD); 2],
            time,
            flow: None,
            variant,
            lively: 1.0,
        }
    }

    pub fn ground_texel(
        &self,
        material: u16,
        phase: Phase,
        x: i32,
        y: i32,
        variant: u32,
        time: f32,
    ) -> Texel {
        let m = self.material(material);
        let ink = look(
            &m.ground,
            m,
            &self.spot(phase, x, y, variant, time),
            seed(material),
        );
        texel(&ink, &FLAT, 0.0, m)
    }

    pub fn liquid_ink(
        &self,
        material: u16,
        depth: u8,
        spot: &Spot,
    ) -> Ink {
        let m = self.material(material);
        let mut ink = look(&m.ground, m, spot, seed(material));
        let darkens = m.liquid.as_ref().map_or(0.0, |l| l.darkens);
        if ink.ramp == m.ramp.index {
            ink.step -= (f32::from(depth.max(1) - 1) * darkens).min(MIDDLE);
        }
        ink
    }

    pub fn liquid_texel(
        &self,
        material: u16,
        depth: u8,
        phase: Phase,
        flow: Option<Dir8>,
        calm: u8,
        x: i32,
        y: i32,
        time: f32,
    ) -> Texel {
        let mut spot = self.spot(phase, x, y, 0, time);
        spot.flow = flow;
        let reach = self.px as f32 * 0.3;
        for t in Tri::ALL {
            if calm & (1 << t as u8) != 0 {
                let d = match t {
                    Tri::N => y,
                    Tri::E => self.px - 1 - x,
                    Tri::S => self.px - 1 - y,
                    Tri::W => x,
                };
                spot.lively = spot.lively.min(d as f32 / reach);
            }
        }
        texel(
            &self.liquid_ink(material, depth, &spot),
            &FLAT,
            0.0,
            self.material(material),
        )
    }

    /// Falling liquid: streaks straight along the flow that race down it, whatever way the wall looks.
    pub fn fall_ink(&self, material: u16, flow: Dir8, x: i32, y: i32, time: f32) -> Ink {
        let p = self.px as f32;
        let period = f32::from(GROUND_PERIOD);
        let (dx, dy) = flow.delta();
        // Tile diagonals for a diagonal fall, so that it wraps with the tiles.
        let (px, py) = ((x as f32 + 0.5) / p, (y as f32 + 0.5) / p);
        let along = px * dx as f32 + py * dy as f32;
        let across = px * dy as f32 - py * dx as f32;
        let s = seed(material);
        let run = |size: f32, long: f32, s: u32| {
            noise(across, along - time, size, [period, 1.0], s) * long
        };
        // Coarse strands, and fine ones within them.
        let n = noise(across, 0.5, 0.21, [period, 1.0], s) * 0.35
            + run(0.12, 0.4, s ^ 1)
            + noise(across, (along - time) * 2.0, 0.07, [period, 2.0], s ^ 2) * 0.25;
        let m = self.material(material);
        let foam = self.foam(material);
        let (ramp, step) = if n > 0.66 {
            (foam.unwrap_or(m.ramp.index), MIDDLE + 2.0)
        } else if n > 0.56 {
            (foam.unwrap_or(m.ramp.index), MIDDLE + 1.0)
        } else if n > 0.44 {
            (m.ramp.index, MIDDLE + 1.0)
        } else if n > 0.33 {
            (m.ramp.index, MIDDLE)
        } else {
            (m.ramp.index, MIDDLE - 1.0)
        };
        Ink {
            ramp,
            step,
            lean: [0.0; 2],
            rise: 0.0,
        }
    }

    pub fn fall_texel(
        &self,
        material: u16,
        flow: Dir8,
        phase: Phase,
        x: i32,
        y: i32,
        time: f32,
    ) -> Texel {
        let (ox, oy) = offset(phase, self.px);
        let ink = self.fall_ink(material, flow, ox + x, oy + y, time);
        texel(&ink, &gentle(flow), 0.0, self.material(material))
    }
}

/// Water lies less steep than its wall, so it stays bright.
fn gentle(d: Dir8) -> Frame {
    let mut f = facing(d);
    f.out = [f.out[0] * 0.4, f.out[1] * 0.4, 0.95];
    f
}
