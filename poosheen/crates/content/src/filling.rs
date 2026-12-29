//! What is seen in the opening of a way: a passage to the next room, steps up or steps down. It is painted on the dark
//! that models have in their openings, in the color of the wall they are in, so that any opening can show any of them.

use crate::model::{Bone, Mark, Model, Shape, Skin, V3};
use crate::storeys::Leads;
use crate::{Content, Ramp, Ref};

/// Of what the dark is that models have in their openings.
const DARK: &str = "depth";
/// How much is left of a wall's color, from where the light gets in to where it does not. It never gets to nothing.
const SHADES: [f32; 6] = [1.0, 0.8, 0.62, 0.46, 0.34, 0.25];
/// Steps that are seen, up or down.
const STEPS: u8 = 5;
/// The bone the opening goes to, and all that is painted on it.
const WAY: &str = "the-way";

fn named(of: &str, shade: usize) -> String {
    format!("~{of}~{shade}")
}

/// A ramp as it is where only so much of the light gets to.
fn dimmed(of: &Ramp, share: f32) -> Ramp {
    // What lies far in is not as rich in light and dark as what one stands before.
    const CALM: f32 = 0.3;
    let parts = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32);
    let joined = |c: [f32; 3]| {
        c.into_iter()
            .fold(0, |all, v| all << 8 | v.round().clamp(0.0, 255.0) as u32)
    };
    let middle = parts(of.steps[of.steps.len() / 2]);
    let dim = |c: u32| {
        let own = parts(c);
        joined(std::array::from_fn(|i| {
            (own[i] + (middle[i] - own[i]) * CALM) * share
        }))
    };
    Ramp {
        steps: of.steps.iter().map(|c| dim(*c)).collect(),
        ink: joined(parts(of.ink).map(|v| v * (0.4 + 0.6 * share))),
    }
}

impl Content {
    /// Makes the shades that openings have in walls of each material, and in what else has an opening.
    pub(crate) fn dim(&mut self) {
        let dark = self.ramps.find(DARK);
        let walls = self.materials.iter().map(|(.., m)| m.ramp);
        let bodies = self.models.iter().flat_map(|(.., m)| m.family());
        let bodies = bodies.filter_map(|m| dark.and_then(|d| m.stuff(d)));
        let mut of: Vec<Ref<Ramp>> = walls.chain(bodies).collect();
        // Sets are in the order of their names, and these are not in that of what they are made from.
        of.sort_by_cached_key(|r| named(self.ramps.name(*r), 0));
        of.dedup();
        for ramp in of {
            for (i, share) in SHADES.into_iter().enumerate() {
                let name = named(self.ramps.name(ramp), i);
                let made = dimmed(&self.ramps[ramp], share);
                self.ramps.push(name, made);
            }
        }
    }

    /// This model with what is seen in its openings of where they lead. `wall` is what the wall around it is of; without
    /// one that is what the model itself is of. One without an opening stays as it is.
    pub fn filled(&self, model: &Model, leads: Leads, wall: Option<Ref<Ramp>>) -> Model {
        let first = |r: Ref<Ramp>| self.ramps.find(&named(self.ramps.name(r), 0));
        let made = || {
            let dark = self.ramps.find(DARK)?;
            let own = || first(model.stuff(dark)?);
            model.leading(dark, leads, wall.and_then(first).or_else(own)?)
        };
        made().unwrap_or_else(|| model.clone())
    }
}

/// Where an opening is: along it, and from its foot to its top. What stands is higher, what lies is farther from the
/// viewer.
struct Hole<'a> {
    lies: bool,
    middle: f32,
    half: f32,
    foot: f32,
    long: f32,
    skin: usize,
    marks: &'a mut Vec<Mark>,
}

impl Hole<'_> {
    fn paint(&mut self, shade: usize, shape: Shape, at: V3, turn: V3) {
        self.marks.push(Mark {
            bone: WAY.into(),
            skin: self.skin + shade.min(SHADES.len() - 1),
            shape,
            at,
            turn,
            mirror: false,
            keep: false,
            on: None,
            from: 0,
            glint: None,
        });
    }

    /// A band across it, all as shares of it.
    fn band(&mut self, shade: usize, from: f32, to: f32, wide: f32) {
        const THROUGH: f32 = 2.0;
        // What lies flat has its foot toward the viewer.
        let half = (to - from) * 0.5 * self.long;
        let up = self.foot + (from + to) * 0.5 * self.long;
        let across = self.half * wide;
        let (shape, at) = if self.lies {
            ([across, half, THROUGH], [self.middle, -up, 0.0])
        } else {
            ([across, THROUGH, half], [self.middle, 0.0, up])
        };
        self.paint(shade, Shape::Box(shape, 0.0), at, [0.0; 3]);
    }

    /// Down: each step is less wide and darker than the one before, between walls that close in on it.
    fn down(&mut self) {
        const HIGH: [f32; STEPS as usize] = [0.2, 0.17, 0.15, 0.13, 0.11];
        self.band(5, 0.0, 1.0, 1.1);
        let mut from = 0.0;
        for (i, high) in HIGH.into_iter().enumerate() {
            let to = from + high;
            let wide = 1.0 - 0.17 * i as f32;
            self.band(i, from, to, wide);
            // Beyond its edge the next one lies lower.
            self.band(5, to - 0.045, to, wide);
            from = to;
        }
    }

    /// Up: each step stands on the one before and has more light, and at their top is the light of the floor above.
    fn up(&mut self) {
        const HIGH: f32 = 0.17;
        self.band(0, 0.0, 1.0, 1.1);
        for i in 0..STEPS as usize {
            let from = HIGH * i as f32;
            let wide = 1.0 - 0.05 * i as f32;
            self.band(5 - i, from, from + HIGH, 1.1);
            self.band(4 - i.min(3), from, from + HIGH * 0.62, wide);
            self.band(
                2_usize.saturating_sub(i),
                from + HIGH * 0.62,
                from + HIGH,
                wide,
            );
        }
    }

    /// To the next room: bands that go in, each darker.
    fn level(&mut self, holes: &[(Shape, V3, V3)]) {
        if self.lies {
            let bands = SHADES.len() - 1;
            for i in 0..bands {
                let part = |i: usize| i as f32 / bands as f32;
                self.band(i + 1, part(i), part(i + 1), 1.1);
            }
            return;
        }
        // One looks along it from above, and sees more of its floor than of its roof.
        const SEEN: f32 = 0.36;
        self.band(1, -0.1, 1.1, 1.1);
        let to = [self.middle, 0.0, self.foot + SEEN * self.long];
        for shade in 2..SHADES.len() {
            let less = 1.0 - 0.18 * (shade - 1) as f32;
            for (shape, at, turn) in holes {
                let at = std::array::from_fn(|i| {
                    if i == 1 {
                        at[i]
                    } else {
                        to[i] + (at[i] - to[i]) * less
                    }
                });
                self.paint(shade, shape.shared([less, 3.0, less]), at, *turn);
            }
        }
    }

    /// Down around a post: the steps go round it, and each is shorter and darker than the one before.
    fn winding(&mut self) {
        const ROUND: usize = 11;
        let middle = self.foot + self.long * 0.5;
        self.band(5, -0.1, 1.1, 1.1);
        for i in 0..ROUND {
            let turn = 90.0 - i as f32 * 300.0 / ROUND as f32;
            let long = self.half * (1.0 - 0.045 * i as f32);
            let (sin, cos) = (libm::sinf(turn.to_radians()), libm::cosf(turn.to_radians()));
            for (shade, wide, ahead) in [(i / 2 + 2, 0.19, 0.0), (i / 2, 0.15, 0.05)] {
                let (x, y) = (long * 0.5, ahead * self.half);
                let at = [
                    self.middle + x * cos - y * sin,
                    -middle + x * sin + y * cos,
                    0.0,
                ];
                let shape = Shape::Box([long * 0.5, wide * self.half * 2.0, 2.0], 0.0);
                self.paint(shade, shape, at, [0.0, 0.0, turn]);
            }
        }
    }
}

impl Model {
    /// Of what most of it is, besides the dark in its opening. None if it has no opening.
    fn stuff(&self, dark: Ref<Ramp>) -> Option<Ref<Ramp>> {
        let ramps = || self.parts.iter().map(|p| self.skins[p.skin].ramp);
        ramps().find(|r| *r == dark)?;
        let solid = |r: &Ref<Ramp>| *r != dark;
        ramps()
            .filter(solid)
            .max_by_key(|r| (ramps().filter(|o| o == r).count(), std::cmp::Reverse(*r)))
    }

    /// With its openings painted in six shades, of which `first` is the lightest.
    fn leading(&self, dark: Ref<Ramp>, leads: Leads, first: Ref<Ramp>) -> Option<Self> {
        // As much from the front as this, it is an opening one looks into and not one in the ground.
        const STANDS: f32 = 0.5;
        let lies = self.front < STANDS;
        let open: Vec<usize> = (self.parts.iter().enumerate())
            .filter(|(_, p)| self.skins[p.skin].ramp == dark)
            .map(|(i, _)| i)
            .collect();
        let within = self.parts[*open.first()?].bone.clone();
        let up: V3 = if lies {
            [0.0, -1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let ends = |way: V3| {
            let far = open.iter().map(|i| {
                let p = &self.parts[*i];
                p.at.iter().zip(way).map(|(a, w)| a * w).sum::<f32>() + p.shape.reach(way)
            });
            far.fold(f32::MIN, f32::max)
        };
        let (right, left) = (ends([1.0, 0.0, 0.0]), ends([-1.0, 0.0, 0.0]));
        let (top, foot) = (ends(up), -ends(up.map(|v| -v)));
        let round = lies
            && open
                .iter()
                .all(|i| matches!(self.parts[*i].shape, Shape::Drum { .. }));

        let mut model = self.clone();
        let skin = model.skins.len();
        let like = &self.skins[self.parts[open[0]].skin];
        model.skins.extend((0..SHADES.len()).map(|i| Skin {
            ramp: Ref::new(first.index + i as u16),
            grain: None,
            ..like.clone()
        }));
        model.bones.push(Bone {
            name: WAY.into(),
            parent: Some(within),
            ..Bone::default()
        });
        let mut holes = Vec::new();
        for i in &open {
            let p = &mut model.parts[*i];
            p.bone = WAY.into();
            holes.push((p.shape, p.at, p.turn));
        }
        let mut hole = Hole {
            lies,
            middle: (right - left) * 0.5,
            half: (right + left) * 0.5,
            foot,
            long: top - foot,
            skin,
            marks: &mut model.marks,
        };
        match leads {
            Leads::Level => hole.level(&holes),
            Leads::Up => hole.up(),
            Leads::Down if round => hole.winding(),
            Leads::Down => hole.down(),
        }
        Some(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_dimmed_keeps_its_order_and_is_never_black() {
        let all = crate::Content::embedded().expect("content");
        let light = |c: u32| 299 * (c >> 16 & 255) + 587 * (c >> 8 & 255) + 114 * (c & 255);
        let mut many = 0;
        for (_, name, r) in all.ramps.iter().filter(|r| r.1.starts_with('~')) {
            many += 1;
            let steps: Vec<u32> = r.steps.iter().map(|c| light(*c)).collect();
            assert!(steps.is_sorted(), "{name}: {steps:?}");
            assert!(steps[steps.len() / 2] > 9_000, "{name} is black: {steps:?}");
        }
        assert!(many > 100, "only {many}");
        for (r, name, _) in all.ramps.iter() {
            assert_eq!(all.ramps.find(name), Some(r), "{name}");
        }
    }

    #[test]
    fn each_way_is_painted_otherwise() {
        let all = crate::Content::embedded().expect("content");
        for name in ["archway", "archway-aside", "cave-mouth"] {
            let model = &all.models[all.models.find(name).expect(name)];
            let of = |l| all.filled(model, l, None).marks.len() - model.marks.len();
            let many = [Leads::Level, Leads::Up, Leads::Down].map(of);
            assert!(many.iter().all(|m| *m > 4), "{name}: {many:?}");
            assert!(many[0] != many[1] && many[1] != many[2], "{name}: {many:?}");
        }
        let table = &all.models[all.models.find("table").expect("a table")];
        assert_eq!(
            all.filled(table, Leads::Up, None).skins.len(),
            table.skins.len()
        );
    }
}
