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
        // Its own colors to the lightest: plain white is violet in the shade that a fall is so often in.
        let step = if n > 0.68 {
            MIDDLE + 2.0
        } else if n > 0.55 {
            MIDDLE + 1.0
        } else if n > 0.24 {
            MIDDLE
        } else {
            MIDDLE - 1.0
        };
        Ink {
            ramp: m.ramp.index,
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

impl Stock {
    /// Carve one irregular arch across a run of tiles. The water nearest the
    /// lip catches light, while the spring recedes into the rock above it.
    pub(super) fn vault(
        &self,
        x: i32,
        y: i32,
        run: Phase,
        spring: bool,
        mut stone: Texel,
        mut water: Texel,
    ) -> Texel {
        let p = self.px as f32;
        let width = 1.0 + f32::from(run.0) + f32::from(run.1);
        let u = (x as f32 + 0.5) / p + f32::from(run.0);
        let v = (y as f32 + 0.5) / p;
        let along = (2.0 * u / width - 1.0).abs();
        let arch = (1.0 - along * along).max(0.0).sqrt();
        let chip = |size| noise(u, v, size, [8.0; 2], 0x7d2) - 0.5;
        let rough = 0.13 * chip(0.22) + 0.065 * chip(0.08);
        let roof = if spring {
            0.48 - 0.36 * arch
        } else {
            0.81 - 0.48 * arch
        };
        let depth = v - roof - rough;
        let bank = u.min(width - u) - (1.0 - v) * (0.18 + rough);
        let inside = depth.min(bank);
        if inside < 0.0 {
            if -inside < 0.08 {
                stone.tone = stone.tone.saturating_sub(45);
            } else if -inside < 0.13 {
                stone.tone = stone.tone.saturating_add(32);
            }
            return stone;
        }
        let shadow = if spring {
            (0.44 - v).max(0.0)
        } else {
            (0.93 - v).max(0.0)
        };
        if inside * p < 1.3 || (!spring && v < 0.76 + rough * 0.35) {
            stone.cover = art::Cover::Line;
            stone.shine = 0;
            stone.glow = 0;
            stone.tone = 0;
            return stone;
        }
        let shade = (shadow * 2.8 + (0.2 - inside).max(0.0) * 2.0).min(1.0);
        water.tone = water.tone.saturating_sub((shade * 5.0).round() as u8 * 42);
        water.shine = ((1.0 - shade) * f32::from(water.shine)) as u8;
        water
    }
}
