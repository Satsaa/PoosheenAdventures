//! What is seen in the opening of a way: a passage to the next room, steps up or steps down. It is painted on the dark
//! that models have in their openings, in the color of the wall or floor there, so that any opening can show any of them.

use crate::model::{Bone, Join, Mark, Model, Part, Shape, Skin, V3};
use crate::storeys::Leads;
use crate::{Content, Ramp, Ref};

/// Of what the dark is that models have in their openings.
const DARK: &str = "depth";
/// How much is left of a color, from where light falls from above to where none gets. It never gets to nothing.
/// Lamps hang beside doors, and make much of what little is left: the last ones are very low, so that they stay dark.
const SHADES: [f32; 9] = [1.2, 1.0, 0.72, 0.52, 0.37, 0.27, 0.19, 0.14, 0.1];
/// The shade at a threshold, where all is as it is outside.
const PLAIN: usize = 1;
/// Where one sees next to nothing.
const FAR: usize = 8;
/// Steps that are seen, up or down.
const STEPS: usize = 5;
/// Bands of a way to the next room, where the ramp of the dark does not say.
const BANDS: i8 = 6;
/// From side to side, and beyond what one sees of it: rocks may hide where it ends.
const WHOLE: f32 = 3.0;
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
        bands: 0,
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

    /// This model with what is seen in its openings of where they lead. `of` is what is seen in them: the wall for
    /// steps, the floor for a way to the next room. Without it that is what the model itself is of. One without an
    /// opening stays as it is.
    pub fn filled(&self, model: &Model, leads: Leads, of: Option<Ref<Ramp>>) -> Model {
        let first = |r: Ref<Ramp>| self.ramps.find(&named(self.ramps.name(r), 0));
        let made = || {
            let dark = self.ramps.find(DARK)?;
            let own = || first(model.stuff(dark)?);
            let bands = match self.ramps[dark].bands {
                0 => BANDS,
                own => own,
            };
            model.leading(dark, leads, bands, of.and_then(first).or_else(own)?)
        };
        made().unwrap_or_else(|| model.clone())
    }
}

/// The edges of an opening.
#[derive(Clone, Copy)]
struct Room {
    left: f32,
    right: f32,
    foot: f32,
    top: f32,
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
            look: None,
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

    /// Down: a wide step at the threshold, and each after it less wide, less high and darker, in the middle of the dark.
    fn down(&mut self) {
        const HIGH: [f32; STEPS] = [0.2, 0.17, 0.15, 0.13, 0.11];
        /// How much less wide each is.
        const LESS: f32 = 0.17;
        /// The edge of a step, beyond which the next one lies lower.
        const EDGE: f32 = 0.045;
        self.band(FAR, -1.0, 2.0, WHOLE);
        let mut from = 0.0;
        for (i, high) in HIGH.into_iter().enumerate() {
            let to = from + high;
            self.band(PLAIN + i, from, to - EDGE, 1.0 - LESS * i as f32);
            from = to;
        }
    }

    /// Up: from post to post and up to the lintel, a riser and a tread with light on it, and again. None is less wide
    /// than the one below or darker, as the light comes from above.
    fn up(&mut self) {
        /// How much of a step is its riser.
        const RISER: f32 = 0.6;
        const TREADS: [usize; STEPS] = [2, 1, 1, 0, 0];
        self.band(TREADS[0] + 2, -1.0, 0.0, WHOLE);
        for (i, tread) in TREADS.into_iter().enumerate() {
            let at = |part: f32| (i as f32 + part) / STEPS as f32;
            self.band(tread + 2, at(0.0), at(RISER), WHOLE);
            // Above the last one there is light.
            let top = if i + 1 == STEPS { 2.0 } else { at(1.0) };
            self.band(tread, at(RISER), top, WHOLE);
        }
    }

    /// To the next room: so many flat bands from the threshold in, each darker. Below 0 the darkest is at the threshold.
    fn level(&mut self, bands: i8) {
        let many = usize::from(bands.unsigned_abs()).clamp(2, SHADES.len() - PLAIN);
        for i in 0..many {
            let part = |i: usize| match i {
                0 => -1.0,
                i if i == many => 2.0,
                i => i as f32 / many as f32,
            };
            let shade = PLAIN + (i * (FAR - PLAIN) + (many - 1) / 2) / (many - 1);
            let i = if bands < 0 { many - 1 - i } else { i };
            self.band(shade, part(i), part(i + 1), WHOLE);
        }
    }

    /// Down around a post: the steps go round it, and each is shorter and darker than the one before.
    fn winding(&mut self) {
        const ROUND: usize = 11;
        let middle = self.foot + self.long * 0.5;
        self.band(FAR, -1.0, 2.0, WHOLE);
        for i in 0..ROUND {
            let turn = 90.0 - i as f32 * 300.0 / ROUND as f32;
            let long = self.half * (1.0 - 0.045 * i as f32);
            let (sin, cos) = (libm::sinf(turn.to_radians()), libm::cosf(turn.to_radians()));
            for (shade, wide, ahead) in
                [(PLAIN + i / 2 + 2, 0.19, 0.0), (PLAIN + i / 2, 0.15, 0.05)]
            {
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

    /// What is left to see of an opening one looks into, as rocks and posts stand before its edges. `front` is how far
    /// forward it is, and `within` the bone it is on.
    fn free(&self, all: &Room, front: f32, within: &str, dark: Ref<Ramp>) -> Room {
        const STEP: f32 = 0.01;
        /// Where its width is measured, as shares of its height.
        const ROWS: [f32; 4] = [0.3, 0.4, 0.5, 0.6];
        let before = self.parts.iter().filter(|p| {
            let skin = &self.skins[p.skin];
            let seen = skin.ramp != dark && skin.sheds.is_none() && !skin.beams;
            let near = p.at[1] + p.shape.reach([0.0, 1.0, 0.0]) > front;
            seen && near && p.bone == within && p.join != Join::Cut
        });
        let before: Vec<&Part> = before.collect();
        let hidden = |x: f32, z: f32| {
            let by = |p: &Part, x: f32| {
                let (x, z) = ((x - p.at[0]).abs(), (z - p.at[2]).abs());
                match p.shape {
                    Shape::Egg([wide, _, high]) => (x / wide).powi(2) + (z / high).powi(2) < 1.0,
                    Shape::Box([wide, _, high], _) => x < wide && z < high,
                    _ => false,
                }
            };
            (before.iter()).any(|p| by(p, x) || p.mirror && by(p, -x))
        };
        let (middle, high) = ((all.left + all.right) * 0.5, all.top - all.foot);
        let heart = all.foot + high * 0.5;
        if hidden(middle, heart) {
            return *all;
        }
        // From the middle on, as far as nothing is before it.
        let reach = |far: f32, hidden: &dyn Fn(f32) -> bool| {
            let steps = (far / STEP) as usize;
            let free = (1..=steps).take_while(|i| !hidden(*i as f32 * STEP));
            free.count() as f32 * STEP
        };
        let side = |way: f32| {
            let row = |share: f32| {
                let z = all.foot + high * share;
                reach((all.right - all.left) * 0.5, &|x| {
                    hidden(middle + way * x, z)
                })
            };
            ROWS.into_iter().map(row).sum::<f32>() / ROWS.len() as f32
        };
        Room {
            left: middle - side(-1.0),
            right: middle + side(1.0),
            foot: heart - reach(high * 0.5, &|z| hidden(middle, heart - z)),
            top: heart + reach(high * 0.5, &|z| hidden(middle, heart + z)),
        }
    }

    /// With its openings painted in the shades of which `first` is the lightest.
    fn leading(&self, dark: Ref<Ramp>, leads: Leads, bands: i8, first: Ref<Ramp>) -> Option<Self> {
        // As much from the front as this, it is an opening one looks into and not one in the ground.
        const STANDS: f32 = 0.5;
        let lies = self.front < STANDS;
        let mut open: Vec<usize> = (self.parts.iter().enumerate())
            .filter(|(_, p)| self.skins[p.skin].ramp == dark)
            .map(|(i, _)| i)
            .collect();
        // What is cut out besides, such as the eyes of a skull, leads nowhere.
        let cut = |i: &usize| self.parts[*i].join == Join::Cut;
        if !open.iter().all(cut) {
            open.retain(|i| !cut(i));
        }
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
        let whole = Room {
            left: -ends([-1.0, 0.0, 0.0]),
            right: ends([1.0, 0.0, 0.0]),
            foot: -ends(up.map(|v| -v)),
            top: ends(up),
        };
        let front = ends([0.0, 1.0, 0.0]);
        let Room {
            left,
            right,
            foot,
            top,
        } = if lies {
            whole
        } else {
            self.free(&whole, front, &within, dark)
        };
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
        for i in &open {
            model.parts[*i].bone = WAY.into();
        }
        let mut hole = Hole {
            lies,
            middle: (right + left) * 0.5,
            half: (right - left) * 0.5,
            foot,
            long: top - foot,
            skin,
            marks: &mut model.marks,
        };
        match leads {
            Leads::Level => hole.level(bands),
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
            assert!(steps[steps.len() / 2] > 3_000, "{name} is black: {steps:?}");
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
        // The steps of a cave are as wide as what its rocks leave free.
        let cave = &all.models[all.models.find("cave-mouth").expect("a cave")];
        let steps = all.filled(cave, Leads::Down, None);
        let wide = |m: &Mark| m.shape.reach([1.0, 0.0, 0.0]);
        let dark = cave.parts[2].shape.reach([1.0, 0.0, 0.0]);
        let first = wide(&steps.marks[steps.marks.len() - STEPS]);
        assert!(
            first > dark * 0.4 && first < dark * 0.98,
            "{first} of {dark}"
        );
        let table = &all.models[all.models.find("table").expect("a table")];
        assert_eq!(
            all.filled(table, Leads::Up, None).skins.len(),
            table.skins.len()
        );
    }
}
