//! Level surfaces and falls.

use super::{FLAT, Frame, Stock, facing, offset, texel};
use crate::key::{GROUND_PERIOD, Phase};
use crate::noise::{hash, noise};
use crate::paint::{Dice, Ink, MIDDLE, Spot, Trait, look};
use art::Texel;
use core::f32::consts::SQRT_2;
use core_::Dir8;

/// Two materials with the same pattern do not lie in step.
pub const fn seed(material: u16) -> u32 {
    hash(material as i32, 11, 0x5eed)
}

impl Stock {
    pub fn spot(&self, phase: Phase, x: i32, y: i32, time: f32) -> Spot {
        let (ox, oy) = offset(phase, self.px);
        let p = self.px as f32;
        Spot {
            u: ((ox + x) as f32 + 0.5) / p,
            v: ((oy + y) as f32 + 0.5) / p,
            px: [p, p],
            period: [f32::from(GROUND_PERIOD); 2],
            time,
            dice: None,
        }
    }

    pub fn ground_texel(
        &self,
        material: u16,
        phase: Phase,
        x: i32,
        y: i32,
        corners: u8,
        time: f32,
    ) -> Texel {
        let m = self.material(material);
        let tile = [phase.0, phase.1].map(i32::from);
        let corners = core::array::from_fn(|i| corners >> (2 * i) & 3);
        let dice = Dice::at(tile, corners, &Trait::of(m));
        let spot = self.spot(phase, x, y, time);
        texel(&self.diced_ink(material, &spot, dice), &FLAT, 0.0, m)
    }

    /// Ground at a spot of the edge of its like, where no dice are thrown and it wraps.
    pub fn ground_ink(&self, material: u16, spot: &Spot) -> Ink {
        let tile = [spot.u, spot.v].map(|v| v.floor() as i32);
        let kind = Trait::of(self.material(material));
        self.diced_ink(material, spot, Dice::at(tile, [0; 4], &kind))
    }

    /// Ground at a spot, as the map's dice say.
    pub fn diced_ink(&self, material: u16, spot: &Spot, dice: Dice) -> Ink {
        let m = self.material(material);
        look(
            &m.ground,
            m,
            &Spot {
                period: [f32::from(GROUND_PERIOD); 2],
                dice: Some(dice),
                ..*spot
            },
            seed(material),
        )
    }

    /// The surface of what is built of a material, with the cracks in it.
    pub fn built_ink(&self, material: u16, spot: &Spot) -> Ink {
        look(
            &self.built[material as usize],
            self.material(material),
            &Spot {
                period: [f32::from(GROUND_PERIOD); 2],
                ..*spot
            },
            seed(material),
        )
    }

    /// A liquid as it is where it is shallow and nothing lies on it. Its depth is a matter of light.
    pub fn liquid_ink(&self, material: u16, spot: &Spot) -> Ink {
        let m = self.material(material);
        look(&m.ground, m, spot, seed(material))
    }

    pub fn liquid_texel(&self, material: u16, x: i32, y: i32) -> Texel {
        let ink = self.liquid_ink(material, &self.spot((0, 0), x, y, 0.0));
        texel(&ink, &FLAT, 0.0, self.material(material))
    }

    /// Falling liquid: streaks straight along the flow that race down it, whatever way the wall looks.
    pub fn fall_ink(&self, material: u16, flow: Dir8, x: i32, y: i32, time: f32) -> Ink {
        let p = self.px as f32;
        let period = f32::from(GROUND_PERIOD);
        let (dx, dy) = flow.delta();
        // Half tile diagonals for a diagonal fall, so that it wraps with the tiles. A strand is as wide and as long there as
        // anywhere, so in these it is more.
        let slant = if flow.diagonal() { SQRT_2 } else { 1.0 };
        let (px, py) = ((x as f32 + 0.5) / p, (y as f32 + 0.5) / p);
        let along = px * dx as f32 + py * dy as f32;
        let across = px * dy as f32 - py * dx as f32;
        let s = seed(material);
        // Strands a few pixels wide, broken a few times to a tile of fall.
        let run = |size: f32, breaks: f32, s: u32| {
            let (size, breaks) = (size * slant, (breaks / slant).round());
            let high = size * breaks;
            noise(across, (along - time) * high, size, [period, high], s)
        };
        let n = noise(across, 0.5, 0.19 * slant, [period, 1.0], s) * 0.3
            + run(0.11, 2.0, s ^ 1) * 0.45
            + run(0.06, 3.0, s ^ 2) * 0.25;
        let m = self.material(material);
        let foam = self.foam(material);
        let (ramp, step) = if n > 0.68 {
            (foam.unwrap_or(m.ramp.index), MIDDLE + 2.0)
        } else if n > 0.61 {
            (foam.unwrap_or(m.ramp.index), MIDDLE + 1.0)
        } else if n > 0.5 {
            (m.ramp.index, MIDDLE + 1.0)
        } else if n > 0.24 {
            (m.ramp.index, MIDDLE)
        } else {
            (m.ramp.index, MIDDLE - 1.0)
        };
        Ink {
            ramp,
            step,
            lean: [0.0; 2],
            rise: 0.0,
            glow: 0.0,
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

/// Water lies far less steep than its wall, so it stays as bright as what it comes from.
fn gentle(d: Dir8) -> Frame {
    let mut f = facing(d);
    f.out = [f.out[0] * 0.15, f.out[1] * 0.15, 0.98];
    f
}
