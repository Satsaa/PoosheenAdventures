//! What is seen in the opening of a way: a passage to the next room, steps up or steps down. It is built into the dark
//! that models have in their openings, as rough stone or boards of what the wall or floor there is of, and soon goes under
//! in that dark. So any opening can show any of them.

use crate::model::{Bone, Grain, Join, Model, Part, Shape, Skin, V3};
use crate::storeys::Leads;
use crate::{Content, Ramp, Ref};

/// Of what the dark is that models have in their openings.
const DARK: &str = "depth";
/// Dim rock that mouths have within, all around their dark: they need no other.
const DIM: &str = "soot";
/// How much is left of a color, step by step into the dark. After these come [`LOST`] and the dark itself.
const SHADES: [f32; 3] = [1.0, 0.62, 0.34];
/// What is so far in that hardly anything is seen of it is of this, whatever it is made of.
const LOST: &str = "night-rock";
/// The bone the opening goes to, and all that is built in it.
const WAY: &str = "the-way";

/// The bone that has what a model shows by itself in its opening, if that is where it leads.
const fn own(leads: Leads) -> &'static str {
    match leads {
        Leads::Level => "level",
        Leads::Up => "up",
        Leads::Down => "down",
    }
}

/// Some of what is seen in an opening: its shade, half of how wide, thick and high it is, and where, all as they are in
/// the doorways of `archway`, `stairs-up` and `stairs-down`, that are drawn by hand. In others they are fitted in, before
/// anything is baked.
type Block = (usize, V3, V3);
/// Half of how wide those openings are, how high, and where their dark ends toward the viewer.
const DOORWAY: (f32, f32, f32) = (0.35, 0.93, -0.14);
/// What a wall is as thick as.
const FRAME: [Block; 3] = [
    (1, [0.03, 0.05, 0.47], [-0.33, -0.1, 0.47]),
    (1, [0.03, 0.05, 0.47], [0.33, -0.1, 0.47]),
    (2, [0.32, 0.03, 0.03], [0.0, -0.1, 0.91]),
];
/// To the next room: a worn sill and the floor that goes in, and soon lies in the dark.
const LEVEL: [Block; 6] = [
    (2, [0.13, 0.03, 0.025], [-0.17, -0.1, 0.165]),
    (2, [0.1, 0.03, 0.02], [0.1, -0.1, 0.155]),
    (1, [0.12, 0.03, 0.03], [-0.2, -0.06, 0.11]),
    (1, [0.18, 0.03, 0.03], [0.13, -0.06, 0.105]),
    (0, [0.2, 0.04, 0.03], [-0.14, 0.02, 0.04]),
    (0, [0.13, 0.04, 0.03], [0.2, 0.02, 0.035]),
];
/// Each step is a riser and the tread on it, farther back and with less light than the one before.
const UP: [Block; 10] = [
    (1, [0.33, 0.03, 0.045], [0.0, 0.03, 0.05]),
    (0, [0.33, 0.045, 0.026], [0.0, 0.05, 0.112]),
    (1, [0.32, 0.03, 0.045], [0.0, 0.0, 0.18]),
    (0, [0.32, 0.045, 0.026], [0.0, 0.02, 0.242]),
    (2, [0.31, 0.03, 0.045], [0.0, -0.03, 0.3]),
    (1, [0.31, 0.045, 0.026], [0.0, -0.01, 0.362]),
    (3, [0.3, 0.03, 0.045], [0.0, -0.06, 0.41]),
    (2, [0.3, 0.045, 0.026], [0.0, -0.04, 0.472]),
    (4, [0.29, 0.03, 0.045], [0.0, -0.09, 0.51]),
    (3, [0.29, 0.045, 0.026], [0.0, -0.07, 0.572]),
];
/// Each is less wide and darker than the one before.
const DOWN: [Block; 3] = [
    (0, [0.32, 0.04, 0.045], [0.0, 0.02, 0.08]),
    (1, [0.26, 0.03, 0.032], [0.0, -0.04, 0.17]),
    (2, [0.22, 0.03, 0.022], [0.0, -0.08, 0.235]),
];

fn named(of: &str, shade: usize) -> String {
    format!("~{of}~{shade}")
}

/// A ramp as it is where only so much of the light gets to.
fn dimmed(of: &Ramp, share: f32) -> Ramp {
    // What lies far in is not as rich in light and dark as what one stands before.
    const CALM: f32 = 0.12;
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

    /// This model with what is seen in its openings of where they lead. `of` is what is seen in them: the wall for
    /// steps, the floor for a way to the next room. Without it that is what the model itself is of. One without an
    /// opening stays as it is.
    pub fn filled(&self, model: &Model, leads: Leads, of: Option<Ref<Ramp>>) -> Model {
        let first = |r: Ref<Ramp>| self.ramps.find(&named(self.ramps.name(r), 0));
        let made = || {
            let dark = self.ramps.find(DARK)?;
            let own = || first(model.stuff(dark)?);
            let of = of.and_then(first).or_else(own)?;
            model.leading(dark, [DIM, LOST].map(|r| self.ramps.find(r)), leads, of)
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
/// viewer. `front` is where its dark ends toward whoever looks into it.
struct Hole<'a> {
    lies: bool,
    middle: f32,
    half: f32,
    foot: f32,
    long: f32,
    front: f32,
    /// How much of the depth of what is in it there is room for.
    deep: f32,
    skin: usize,
    parts: &'a mut Vec<Part>,
}

impl Hole<'_> {
    fn put(&mut self, shade: usize, shape: Shape, at: V3, turn: f32) {
        self.parts.push(Part {
            bone: WAY.into(),
            skin: self.skin + shade,
            shape,
            at,
            turn: [0.0, 0.0, turn],
            mirror: false,
            join: Join::Hard,
            toward: None,
            and: None,
            link: false,
        });
    }

    fn fit(&mut self, blocks: &[Block]) {
        /// How much of their depth is left where they lie: as much as shows which is before which.
        const FLAT: f32 = 0.25;
        let (half, high, dark) = DOORWAY;
        let (wider, longer) = (self.half / half, self.long / high);
        for &(shade, [wide, thick, tall], [x, y, z]) in blocks {
            let across = self.middle + x * wider;
            let along = self.foot + z * longer;
            let (wide, tall) = (wide * wider, tall * longer);
            let (size, at) = if self.lies {
                let flat = [wide, tall, thick * FLAT];
                (flat, [across, -along, self.front + (y - dark) * FLAT])
            } else {
                let deep = [wide, thick * self.deep, tall];
                (deep, [across, self.front + (y - dark) * self.deep, along])
            };
            let round = if self.lies { 0.005 } else { 0.01 };
            self.put(shade, Shape::Box(size, round), at, 0.0);
        }
    }

    /// Down around a post: the steps go round it, and each is shorter and darker than the one before.
    fn winding(&mut self) {
        const ROUND: usize = 11;
        const LAYER: f32 = 0.0025;
        let middle = self.foot + self.long * 0.5;
        for i in 0..ROUND {
            let turn = 90.0 - i as f32 * 27.0;
            let long = self.half * (1.0 - 0.027 * i as f32);
            let (sin, cos) = (libm::sinf(turn.to_radians()), libm::cosf(turn.to_radians()));
            let wide = self.half * (0.21 - 0.005 * i as f32);
            let up = self.front + LAYER * (ROUND - i) as f32;
            let at = [
                self.middle + long * 0.5 * cos,
                long * 0.5 * sin - middle,
                up,
            ];
            let shape = Shape::Box([long * 0.5, wide, 0.012], 0.005);
            self.put((i / 3).min(SHADES.len()), shape, at, turn);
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

    /// With its openings built in the shades of which `first` is the lightest. `dim` is what mouths have around their dark.
    fn leading(
        &self,
        dark: Ref<Ramp>,
        [dim, lost]: [Option<Ref<Ramp>>; 2],
        leads: Leads,
        first: Ref<Ramp>,
    ) -> Option<Self> {
        let has = |l: Leads| self.bones.iter().any(|b| b.name == own(l));
        if has(leads) {
            return Some(self.clone());
        }
        if [Leads::Level, Leads::Up, Leads::Down].into_iter().any(has) {
            // What it shows by itself is of another way.
            let mut bare = self.clone();
            let others = [Leads::Level, Leads::Up, Leads::Down].map(own);
            bare.parts.retain(|p| !others.contains(&p.bone.as_str()));
            bare.bones.retain(|b| !others.contains(&b.name.as_str()));
            return bare.leading(dark, [dim, lost], leads, first);
        }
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
        let mouth = (self.parts.iter()).any(|p| Some(self.skins[p.skin].ramp) == dim);
        if leads == Leads::Level && mouth {
            return Some(self.clone());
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
        // Boards are of boards within too, and all else is of rough stone.
        let own = self.stuff(dark);
        let of = self.skins.iter().filter(|s| Some(s.ramp) == own);
        let grain = of.filter_map(|s| s.grain).next();
        let grain = grain.unwrap_or(Grain::Rock(0.2));
        let like = &self.skins[self.parts[open[0]].skin];
        model.skins.extend((0..SHADES.len()).map(|i| Skin {
            ramp: Ref::new(first.index + i as u16),
            grain: Some(grain),
            bare: false,
            ..like.clone()
        }));
        // What is lost in the dark has no grain, or it would be seen.
        model
            .skins
            .extend([lost.unwrap_or(dark), dark].map(|ramp| Skin {
                ramp,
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
            front: if lies { ends([0.0, 0.0, 1.0]) } else { front },
            // Behind a door that is shut there is less room.
            deep: if self.bones.iter().any(|b| b.name == "door") {
                0.4
            } else {
                1.0
            },
            skin,
            parts: &mut model.parts,
        };
        // The rock of a mouth is its own frame.
        if !mouth && !round {
            hole.fit(&FRAME);
        }
        match leads {
            Leads::Level => hole.fit(&LEVEL),
            Leads::Up => hole.fit(&UP),
            Leads::Down if round => hole.winding(),
            Leads::Down => hole.fit(&DOWN),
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
    fn each_way_is_built_otherwise() {
        let all = crate::Content::embedded().expect("content");
        for name in ["timber-doorway", "archway-aside"] {
            let model = &all.models[all.models.find(name).expect(name)];
            let of = |l| all.filled(model, l, None).parts.len() - model.parts.len();
            let many = [Leads::Level, Leads::Up, Leads::Down].map(of);
            assert!(many.iter().all(|m| *m > 4), "{name}: {many:?}");
            assert!(many[0] != many[1] && many[1] != many[2], "{name}: {many:?}");
        }
        // What is drawn by hand stays as it is, and shows nothing of it where it leads elsewhere.
        for (name, leads) in [
            ("archway", Leads::Level),
            ("stairs-up", Leads::Up),
            ("stairs-down", Leads::Down),
        ] {
            let model = &all.models[all.models.find(name).expect(name)];
            assert_eq!(
                all.filled(model, leads, None).parts.len(),
                model.parts.len(),
                "{name}"
            );
            let other = all.filled(
                model,
                if leads == Leads::Up {
                    Leads::Down
                } else {
                    Leads::Up
                },
                None,
            );
            assert!(other.parts.iter().all(|p| p.bone != own(leads)), "{name}");
            assert!(other.bones.iter().any(|b| b.name == WAY), "{name}");
        }
        // The steps of a cave are as wide as what its rocks leave free.
        let cave = &all.models[all.models.find("cave-mouth").expect("a cave")];
        assert_eq!(
            all.filled(cave, Leads::Level, None).parts.len(),
            cave.parts.len()
        );
        let steps = all.filled(cave, Leads::Down, None);
        let wide = |p: &Part| p.shape.reach([1.0, 0.0, 0.0]);
        let dark = cave.parts[2].shape.reach([1.0, 0.0, 0.0]);
        let first = wide(&steps.parts[cave.parts.len()]);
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
