//! Walls of earth: one body in beds that lie on one another, with stones and roots in it. Its face is found as that
//! of [`super::rock`] is, by a ray from the viewer, and it is a matter of the place alone how far it stands out, so
//! beds go on from tile to tile and round every corner.

use super::rock::{Hit, Rock, V3, VIEW, dot, sized};
use super::{Frame, Stock};
use crate::key::ROCK_PERIOD;
use crate::noise::{cells, hash, noise, unit};
use crate::paint::{Ink, MIDDLE};
use content::Form;

/// How far the foot runs out onto the ground.
const FLARE: f32 = 0.15;
/// How deep a ray looks into what it did not meet.
const DEEP: f32 = -0.4;

pub struct Earth {
    of: Vec<u16>,
    /// Beds to a tier.
    beds: i32,
    ledge: f32,
    lumps: f32,
    gullies: f32,
    seed: u32,
    stones: Option<(Rock, u16, f32)>,
    roots: Option<(u16, f32)>,
    /// As that of [`Rock`]: tiles that all of it lies farther south.
    lies: f32,
}

/// Where a wall of earth comes to an end.
#[derive(Clone, Copy, Default)]
pub struct Ends {
    pub foot: bool,
    pub top: bool,
}

/// Smooth noise in space, 0 to 1, that comes back as walls do and with every tier.
fn space(at: V3, size: f32, seed: u32) -> f32 {
    let n = cells(1.0, size);
    let z = at[2] * n as f32;
    let k = z.floor();
    let t = z - k;
    let t = t * t * (3.0 - 2.0 * t);
    let period = ROCK_PERIOD.map(f32::from);
    // Wound about, or its cells would show as upright blocks.
    let turn = at[2] * core::f32::consts::TAU;
    let (x, y) = (
        at[0] + 0.13 * libm::sinf(turn),
        at[1] + 0.13 * libm::cosf(turn),
    );
    let layer = |k: i32| noise(x, y, size, period, hash(k.rem_euclid(n), 0x3d, seed));
    let low = layer(k as i32);
    low + (layer(k as i32 + 1) - low) * t
}

impl Earth {
    pub fn new(form: &Form, seed: u32) -> Option<Self> {
        let Form::Beds {
            of,
            h,
            ledge,
            lumps,
            gullies,
            stones,
            roots,
        } = form
        else {
            return None;
        };
        Some(Self {
            of: of.iter().map(|r| r.index).collect(),
            beds: cells(1.0, *h),
            ledge: *ledge,
            lumps: *lumps,
            gullies: *gullies,
            seed,
            stones: stones
                .map(|(ramp, share)| (Rock::new(0.3, 0.27, seed ^ 0x57), ramp.index, share)),
            roots: roots.map(|(ramp, share)| (ramp.index, share)),
            lies: 0.0,
        })
    }

    /// The same earth as it is so many tiers up.
    pub fn lying(self, tiers: i32) -> Self {
        Self {
            lies: tiers as f32,
            ..self
        }
    }

    /// The bed at a place, and how far up in it that is, 0 to 1.
    fn bed(&self, at: V3) -> (i32, f32) {
        let period = ROCK_PERIOD.map(f32::from);
        let thick = 1.0 / self.beds as f32;
        let sway = (noise(at[0], at[1], 1.3, period, self.seed ^ 1) - 0.5) * 0.9
            + (noise(at[0], at[1], 0.3, period, self.seed ^ 2) - 0.5) * 0.35;
        let g = at[2] / thick + sway;
        // No two beds are as thick as each other.
        let line = |k: i32| {
            k as f32
                + 0.6
                    * (unit(
                        hash(k.rem_euclid(self.beds), 9, self.seed),
                        self.beds as u32,
                    ) - 0.5)
        };
        let mut k = g.floor() as i32;
        if g < line(k) {
            k -= 1;
        } else if g >= line(k + 1) {
            k += 1;
        }
        let (low, high) = (line(k), line(k + 1));
        (k, ((g - low) / (high - low)).clamp(0.0, 1.0))
    }

    /// How far it stands out at a place.
    fn stands(&self, at: V3, ends: Ends) -> f32 {
        let period = ROCK_PERIOD.map(f32::from);
        let mut far = 0.0;
        if self.ledge > 0.0 {
            let (k, up) = self.bed(at);
            let own = hash(k.rem_euclid(self.beds), 5, self.seed);
            let hard = unit(own, 1) * 0.65 + 0.35 * noise(at[0], at[1], 0.55, period, own);
            // Worn off at its upper edge, and a little at its lower one.
            let worn =
                ((up - 0.7) / 0.3).max(0.0).powi(2) * 0.7 + ((0.18 - up) / 0.18).max(0.0) * 0.3;
            far += self.ledge * (hard * 1.5 - 0.6 - worn);
        }
        if self.lumps > 0.0 {
            far += self.lumps
                * ((space(at, 0.33, self.seed ^ 11) - 0.5) * 1.3
                    + (space(at, 0.14, self.seed ^ 12) - 0.5) * 0.6);
        }
        if self.gullies > 0.0 {
            let run = noise(at[0], at[1], 0.45, period, self.seed ^ 13);
            let deep = (1.0 - (run - 0.5).abs() / 0.13).max(0.0);
            far -= self.gullies * deep * (0.4 + 0.6 * space(at, 0.5, self.seed ^ 14));
        }
        if ends.foot {
            let low = (1.0 - at[2].max(0.0) / 0.3).max(0.0);
            far +=
                FLARE * low * low * (0.4 + 0.9 * noise(at[0], at[1], 0.5, period, self.seed ^ 15));
        }
        if ends.top {
            // Rain washes it out from under the turf.
            far -= 0.07 * ((at[2] - 0.7) / 0.3).clamp(0.0, 1.0);
        }
        far
    }

    /// The first of it on the way from the viewer to a spot on a wall that looks along `out`.
    pub fn look(&self, spot: V3, out: V3, ends: Ends) -> Hit {
        let spot = [spot[0], spot[1] + self.lies, spot[2]];
        let on = |t: f32| [spot[0], spot[1] + t, spot[2] + t];
        let way = dot(VIEW, out).max(0.2);
        // Less than nothing inside.
        let inside = |t: f32| t * way - self.stands(on(t), ends);
        let most = self.ledge + self.lumps + if ends.foot { FLARE * 1.3 } else { 0.0 };
        let mut high = most / way + 0.01;
        let mut low = high;
        let mut room = inside(high);
        while low > DEEP {
            // Long steps where it is far off; never so long as to pass through a ledge.
            low = high - (room / way * 0.6).clamp(0.03, 0.09);
            room = inside(low);
            if room <= 0.0 {
                break;
            }
            high = low;
        }
        for _ in 0..3 {
            let middle = (low + high) * 0.5;
            if inside(middle) <= 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let at = on(low);
        let here = self.stands(at, ends);
        let e = 0.035;
        let lean: V3 = core::array::from_fn(|i| {
            let mut q = at;
            q[i] += e;
            (self.stands(q, ends) - here) / e
        });
        let (k, _) = self.bed(at);
        let own = hash(k.rem_euclid(self.beds), 21, self.seed);
        let mut hit = Hit {
            near: low,
            facing: sized(core::array::from_fn(|i| {
                out[i] - lean[i].clamp(-1.15, 1.15)
            })),
            up: at[2],
            stone: own | 1,
            sits: at[2],
            ramp: Some(self.of[(unit(own, 2) * self.of.len() as f32) as usize % self.of.len()]),
            soft: true,
        };
        if let Some((rock, ramp, share)) = &self.stones {
            let stone = rock.look_among(spot, out, 0.06, |s| {
                unit(s.id, 47) < *share && (0.06..0.86).contains(&s.middle[2].rem_euclid(1.0))
            });
            if stone.stone != 0 && stone.near > hit.near {
                hit = Hit {
                    ramp: Some(*ramp),
                    ..stone
                };
            }
        }
        hit
    }
}

impl Stock {
    pub(super) fn earth_of(&self, material: u16) -> Option<Earth> {
        let form = self.wall_look(material).form.as_ref()?;
        Earth::new(form, super::surface::seed(material) ^ 0xea7)
    }

    /// A pixel of earth from what is seen there and around it.
    pub(super) fn earth_ink(
        &self,
        material: u16,
        at: [f32; 2],
        hit: impl Fn(i32, i32) -> Hit,
    ) -> (Ink, Frame, f32) {
        let h = hit(0, 0);
        let own = super::surface::seed(material);
        let period = ROCK_PERIOD.map(f32::from);
        // A little lighter than stone, or its dark beds are lost in the dusk.
        let mut step = MIDDLE + (unit(h.stone, 3) * 2.6 - 0.8).round();
        // Damp and dry places, and grit.
        let damp = noise(at[0], at[1], 0.42, period, own ^ 0x2b);
        if damp > 0.68 {
            step -= 1.0;
        }
        let p = self.px as f32;
        let grain = |dy: f32| {
            unit(
                hash(
                    (at[0] * p / 2.0).floor() as i32,
                    (at[1] * p + dy).floor() as i32,
                    own ^ 0x6e,
                ),
                0,
            )
        };
        if grain(0.0) < 0.045 {
            step += 1.0;
        } else if grain(-1.0) < 0.045 || grain(0.0) > 0.95 {
            step -= 1.0;
        }
        let before = |x: i32, y: i32| hit(x, y).near - h.near;
        let shut: f32 = [
            (0, -1, 1.0),
            (0, -3, 1.0),
            (-3, 0, 0.6),
            (3, 0, 0.6),
            (0, 2, 0.3),
        ]
        .iter()
        .map(|(x, y, share)| (before(*x, *y) * 7.0).clamp(0.0, 1.0) * share)
        .sum();
        step -= (shut * 0.9).round().min(2.0);
        // The top of a ledge lies in the light, what is right under one does not.
        if hit(0, 2).near < h.near - 0.035 || h.facing[2] > 0.88 && h.up > 0.3 {
            step += 1.0;
        }
        if before(0, -1) > 0.05 {
            step = step.min(1.0);
        }
        if [(0, -1), (-1, 0), (1, 0), (0, 1)]
            .iter()
            .any(|(x, y)| before(*x, *y) > 0.03 && !hit(*x, *y).soft)
        {
            // Around a stone.
            step = 0.0;
        }
        let ink = Ink {
            ramp: h.ramp.unwrap_or_else(|| self.wall_ramp(material)),
            step: step.clamp(0.0, 6.0),
            lean: [0.0; 2],
            rise: 0.0,
            glow: 0.0,
        };
        let frame = Frame {
            out: h.facing,
            along: [0.0; 3],
            down: [0.0; 3],
        };
        (ink, frame, h.up)
    }

    /// A pixel of a root that comes out under the top of a wall and lies down along it, or of its shadow.
    pub(super) fn root(
        &self,
        earth: &Earth,
        [dx, dy]: [i32; 2],
        deep: f32,
        h: &Hit,
        at: V3,
    ) -> Option<Ink> {
        let (ramp, share) = earth.roots?;
        let p = self.px as f32;
        let below = 1.0 - at[2];
        // Up along the fall line to where it came out.
        let run = (deep - dy as f32) * below / (dx * dx + dy * dy) as f32;
        let turned = dy == 0;
        let from = if turned {
            at[1]
        } else {
            at[0] - dx as f32 * run
        };
        const EVERY: f32 = 0.25;
        let round = f32::from(ROCK_PERIOD[usize::from(turned)]) / EVERY;
        let cell = (from / EVERY).floor();
        for c in [cell - 1.0, cell, cell + 1.0] {
            // Roots on walls far apart from each other are not the same ones.
            let place = if turned { at[0] } else { at[1] + below };
            let id = hash(
                c.rem_euclid(round) as i32,
                (place / 4.0).floor().rem_euclid(6.0) as i32,
                earth.seed ^ 0x70,
            );
            let long = 0.2 + 0.65 * unit(id, 2) * unit(id, 3);
            if unit(id, 1) > share || below > long {
                continue;
            }
            let bend = 0.09 * libm::sinf(below * (6.0 + 6.0 * unit(id, 4)) + 6.0 * unit(id, 5))
                + 0.05 * libm::sinf(below * 23.0 + 6.0 * unit(id, 6));
            let middle = (c + 0.5 + 0.4 * (unit(id, 7) - 0.5)) * EVERY + bend;
            let off = (from - middle) * p;
            let wide = if below < 0.4 * long { 2.0 } else { 1.0 };
            let step = if (0.0..wide).contains(&off) {
                MIDDLE + if off < 1.0 { 1.0 } else { -1.0 }
            } else if (wide..wide + 1.0).contains(&off) && h.soft {
                return Some(Ink {
                    ramp: h.ramp.unwrap_or(ramp),
                    step: 0.0,
                    lean: [0.0; 2],
                    rise: 0.0,
                    glow: 0.0,
                });
            } else {
                continue;
            };
            return Some(Ink {
                ramp,
                step,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            });
        }
        None
    }
}
