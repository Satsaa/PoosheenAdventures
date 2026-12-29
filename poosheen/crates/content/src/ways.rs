//! Ways through walls: which things are one, which bar one, and how both are made to fit the wall they are set in.

use crate::model::{Bone, Model, Motion, Shape, V3};
use crate::{Effect, Stands, Thing};

/// What a thing one goes through is tagged with, whatever wall it is in.
const WAYS: [&str; 6] = [
    "archway",
    "house-doorway",
    "door",
    "cave-mouth",
    "stairs-up",
    "stairs-down",
];

/// How high a way reaches up a wall of a house: the rest is wall between its top and the rim. Elsewhere it may reach up
/// to the rim.
pub const REACH: f32 = 0.8;
/// How much lower one may be that is made so.
const LOW: f32 = 0.68;
/// How much of its width one keeps that has to become lower, against its height: a door may be squat, not a hole.
const SQUAT: f32 = 1.3;

impl Thing {
    fn tagged(&self, word: &str) -> bool {
        self.tags.iter().any(|t| t.0 == word)
    }

    /// Set into a wall to go through.
    pub fn is_way(&self) -> bool {
        self.stands == Stands::Wall && WAYS.iter().any(|w| self.tagged(w))
    }

    /// Whether its opening shows where it leads. Lids, and holes one climbs down into, show their ladders instead.
    pub fn shows_way(&self) -> bool {
        let tagged = |word: &&str| self.tagged(word);
        self.bars()
            || WAYS.iter().any(tagged)
            || [
                "steps-out",
                "flight-up",
                "flight-down",
                "spiral-down",
                "house-ladder-down",
            ]
            .iter()
            .any(tagged)
    }

    /// Shuts whatever way it stands in: until something is done about it, or for good, as what one only sees through does.
    pub fn bars(&self) -> bool {
        let opens = |m: &crate::Mechanism| m.on.is_empty() && m.does.contains(&Effect::Opens);
        self.gate.as_ref().is_some_and(|g| self.solid || g.stays)
            || self.solid
                && (self.mechanism.as_ref().is_some_and(opens)
                    || self.tagged("one-way")
                    || self.tagged("grate"))
    }
}

/// The face of a wall something is set into. Measures are in tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    /// From its foot to its rim, as it is seen.
    pub high: f32,
    /// How much of that a way through it may take up, see [`Opening::reach`].
    pub reach: f32,
    /// How far its foot is from the edge of its tile.
    pub foot: f32,
}

/// What a model is made to fit into. Measures are in tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Opening {
    /// From the foot of the wall to its rim, as it is seen.
    pub wall: f32,
    /// How much of that it may take up: [`REACH`] in a house, and all of it elsewhere.
    pub reach: f32,
    /// How wide it may be.
    pub wide: f32,
    pub view: Seen,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Seen {
    /// The wall looks at the viewer, and it stands at its foot.
    Upright,
    /// The same for what bars the way: it stands between the posts, and nothing of it is before them.
    Between,
    /// Made to lie on a wall that looks elsewhere, its foot at the edge of the tile.
    Lying,
    /// Made to stand, and laid down on such a wall, so that it fills the doorway there.
    LaidDown,
}

core_::wire_choices! {
    Seen {
        0 Upright,
        1 Lying,
        2 LaidDown,
        3 Between,
    }
}

/// By how much across and up something changes that is so wide and high.
fn shares(wide: f32, high: f32, o: &Opening) -> (f32, f32) {
    let up = high.clamp(LOW * o.wall, o.reach * o.wall) / high.max(0.01);
    let across = if up < 1.0 { (up * SQUAT).min(1.0) } else { up };
    (across.min(o.wide / wide.max(0.01)), up)
}

impl Model {
    /// This model as it is built for an opening, with the same parts and clips. `reach` is how far it goes on its
    /// picture: left, up, right and down of where it stands. It is made anew in other measures before anything is
    /// drawn, so its lines and its grain stay what they are.
    pub fn set_in(&self, [left, top, right, bottom]: [f32; 4], o: &Opening) -> Self {
        let size = self.size.max(0.01);
        let wide = right.max(-left) * 2.0;
        // A bit before the stones, so that it is not lost among them.
        const PROUD: f32 = 0.06;
        // What is in the floor is flush with it, and lies between the posts, from the sill inward.
        const FLUSH: f32 = 0.3;
        const SILL: f32 = 0.55;
        if self.sunk {
            let x = (o.wide / wide.max(0.01)).min(1.0);
            return match o.view {
                Seen::Upright | Seen::Between => {
                    let at = [0.0, -0.5 * SILL / size, 0.0];
                    self.built([x, x * SILL, FLUSH], at, [0.0; 3])
                }
                Seen::Lying | Seen::LaidDown => {
                    // From the foot of the wall as far inward as the way is open.
                    let y = x * o.reach;
                    let at = [0.0, 0.5 * (1.0 - o.reach) / size, 0.0];
                    let mut model = self.built([x, y, FLUSH], at, [0.0; 3]);
                    (model.front, model.views) = (0.0, 8);
                    model
                }
            };
        }
        match o.view {
            Seen::Upright => {
                let (x, z) = shares(wide, -top, o);
                self.built([x, x, z], [0.0; 3], [0.0; 3])
            }
            Seen::Between => {
                // Of what is deep the front half would be on the floor before the door: it is made less deep, and moved
                // in by the rest.
                let (x, z) = shares(wide, -top, o);
                let flat = x * 0.5;
                let at = [0.0, -bottom.max(0.0) * flat / size, 0.0];
                self.built([x, flat, z], at, [0.0; 3])
            }
            Seen::Lying => {
                let (x, y) = shares(wide, 0.5 - top, o);
                self.built(
                    [x, y, x.min(1.0)],
                    [0.0, 0.5 * (1.0 - y) / size, 0.0],
                    [0.0; 3],
                )
            }
            Seen::LaidDown => {
                // Standing, what is deep hides some of its height behind its front. Lying, it shows all of it.
                const DEEP: f32 = 0.1;
                let wall = o.wall * (1.0 - DEEP);
                let (x, z) = shares(wide, -top, &Opening { wall, ..*o });
                // What is round stands out from the wall no farther than a door does.
                let flat = x * 0.5;
                let at = [0.0, 0.5 / size, PROUD / size];
                let mut model = self.built([x, flat, z], at, [90.0, 0.0, 0.0]);
                // Seen from above, and from every side.
                (model.front, model.views) = (0.0, 8);
                model
            }
        }
    }

    /// Other measures along the model's own axes, then moved and turned as a whole.
    fn built(&self, by: V3, at: V3, turn: V3) -> Self {
        const HOLD: &str = "set-in";
        let mut model = self.clone();
        let all = |by: V3| libm::cbrtf(by[0] * by[1] * by[2]);
        // How each bone is turned at rest, the root first.
        let mut turned: Vec<(&str, Turn)> = vec![("root", Turn::NONE)];
        let of = |turned: &[(&str, Turn)], name: &str| {
            let known = turned.iter().rev().find(|t| t.0 == name);
            known.map_or(Turn::NONE, |t| t.1)
        };
        let mut parents = Vec::new();
        for b in &self.bones {
            let parent = of(&turned, b.parent.as_deref().unwrap_or("root"));
            parents.push((b.name.as_str(), parent));
            let from = if b.upright { Turn::NONE } else { parent };
            turned.push((&b.name, from.then(Turn::of(b.turn))));
        }
        for (b, (_, parent)) in model.bones.iter_mut().zip(&parents) {
            b.at = times(b.at, parent.share(by));
            if b.parent.as_deref().unwrap_or("root") == "root" {
                b.parent = Some(HOLD.into());
            }
        }
        let on = |bone: &mut String| {
            if bone == "root" {
                *bone = HOLD.into();
            }
        };
        for p in &mut model.parts {
            let bone = of(&turned, &p.bone);
            p.at = times(p.at, bone.share(by));
            p.shape = p.shape.shared(bone.then(Turn::of(p.turn)).share(by));
            if let crate::model::Join::Soft(k) = &mut p.join {
                *k *= all(by);
            }
            on(&mut p.bone);
        }
        for m in &mut model.marks {
            let bone = of(&turned, &m.bone);
            m.at = times(m.at, bone.share(by));
            m.shape = m.shape.shared(bone.then(Turn::of(m.turn)).share(by));
            on(&mut m.bone);
            m.on.as_mut().map(on);
        }
        for g in model.clips.values_mut().flat_map(|c| &mut c.goals) {
            g.places().for_each(|p| *p = times(*p, by));
            g.names().for_each(on);
        }
        for t in model.clips.values_mut().flat_map(|c| &mut c.tracks) {
            if matches!(t.of, Motion::Move | Motion::Tread) {
                let parent = parents.iter().find(|p| p.0 == t.bone);
                let share = parent.map_or(by, |p| p.1.share(by));
                t.waves
                    .iter_mut()
                    .for_each(|w| w.amount = times(w.amount, share));
                t.keys.iter_mut().for_each(|k| k.1 = times(k.1, share));
            }
            on(&mut t.bone);
        }
        model.bones.insert(
            0,
            Bone {
                name: HOLD.into(),
                at,
                turn,
                ..Bone::default()
            },
        );
        model
    }
}

fn times(v: V3, by: V3) -> V3 {
    std::array::from_fn(|i| v[i] * by[i])
}

impl Shape {
    /// The same shape in other measures along its own axes. What is round about an axis stays so.
    fn shared(self, by: V3) -> Self {
        let round = |a: usize, b: usize| (by[a] * by[b]).sqrt();
        let all = libm::cbrtf(by[0] * by[1] * by[2]);
        match self {
            Self::Ball(r) => Self::Egg(by.map(|b| r * b)),
            Self::Egg(half) => Self::Egg(times(half, by)),
            Self::Box(half, r) => Self::Box(times(half, by), r * all),
            Self::Limb { to, from_r, to_r } => Self::Limb {
                to: times(to, by),
                from_r: from_r * all,
                to_r: to_r * all,
            },
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => Self::Bough {
                to: times(to, by),
                bow: times(bow, by),
                sway: times(sway, by),
                from_r: from_r * all,
                to_r: to_r * all,
            },
            Self::Drum { r, half, round: e } => Self::Drum {
                r: r * round(0, 1),
                half: half * by[2],
                round: e * all,
            },
            Self::Cone { base, tip, height } => Self::Cone {
                base: base * round(0, 1),
                tip: tip * round(0, 1),
                height: height * by[2],
            },
            Self::Ring { r, tube } => Self::Ring {
                r: r * round(0, 1),
                tube: tube * all,
            },
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => Self::Blade {
                half: half * by[0],
                length: length * by[2],
                thick: thick * by[1],
                bend: bend * by[1],
            },
            Self::Crystal {
                sides,
                foot,
                wide,
                at,
                height,
                tip,
                cut,
                uneven,
            } => Self::Crystal {
                sides,
                foot: foot * round(0, 1),
                wide: wide * round(0, 1),
                at,
                height: height * by[2],
                tip: [tip[0] * by[0], tip[1] * by[1]],
                cut,
                uneven,
            },
            Self::Web { a, b, thick, sag } => Self::Web {
                a: times(a, by),
                b: times(b, by),
                thick: thick * all,
                sag,
            },
        }
    }
}

/// How something is turned, as `art` turns it: about x, then y, then z.
#[derive(Clone, Copy)]
struct Turn([V3; 3]);

impl Turn {
    const NONE: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    fn of(degrees: V3) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|d| {
            let a = d.to_radians();
            (libm::sinf(a), libm::cosf(a))
        });
        let x = Self([[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]]);
        let y = Self([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]]);
        let z = Self([[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]]);
        z.then(y).then(x)
    }

    fn then(self, o: Self) -> Self {
        let cell = |r: usize, c: usize| (0..3).map(|k| self.0[r][k] * o.0[k][c]).sum();
        Self(std::array::from_fn(|r| std::array::from_fn(|c| cell(r, c))))
    }

    /// Shares along the model's axes, as they are along those of what is turned so.
    fn share(self, by: V3) -> V3 {
        std::array::from_fn(|c| {
            let long: f32 = (0..3).map(|r| (self.0[r][c] * by[r]).powi(2)).sum();
            long.sqrt()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Part;

    #[test]
    fn a_turned_part_changes_along_the_axes_of_the_whole() {
        // A board that stands, made lying and turned up about x: its long side is y there, and up in the end.
        let part = Part {
            bone: "root".into(),
            skin: 0,
            shape: Shape::Box([0.5, 0.6, 0.1], 0.0),
            at: [0.0, 0.0, 0.6],
            turn: [90.0, 0.0, 0.0],
            mirror: false,
            join: crate::model::Join::Hard,
            toward: None,
            and: None,
            link: false,
        };
        let model = Model {
            parts: vec![part],
            ..Model::default()
        };
        let o = Opening {
            wall: 1.0,
            reach: REACH,
            wide: 1.0,
            view: Seen::Upright,
        };
        let set = model.set_in([-0.5, -1.2, 0.5, 0.0], &o);
        let Shape::Box(half, _) = set.parts[0].shape else {
            panic!("still a box");
        };
        assert!((2.0 * half[1] - REACH).abs() < 1e-4, "{half:?}");
        assert!((set.parts[0].at[2] - REACH / 2.0).abs() < 1e-4);
    }

    /// A block a tile deep and a tile high, in a doorway.
    fn in_a_doorway(sunk: bool) -> ([f32; 3], [f32; 3]) {
        let part = Part {
            bone: "root".into(),
            skin: 0,
            shape: Shape::Box([0.5, 0.5, 0.5], 0.0),
            at: [0.0, 0.0, 0.5],
            turn: [0.0; 3],
            mirror: false,
            join: crate::model::Join::Hard,
            toward: None,
            and: None,
            link: false,
        };
        let model = Model {
            parts: vec![part],
            sunk,
            ..Model::default()
        };
        let o = Opening {
            wall: 1.0,
            reach: 1.0,
            wide: 1.0,
            view: Seen::Between,
        };
        let set = model.set_in([-0.5, -1.0, 0.5, 0.5], &o);
        let Shape::Box(half, _) = set.parts[0].shape else {
            panic!("still a box");
        };
        (half, set.bones[0].at)
    }

    #[test]
    fn what_bars_a_way_is_not_before_it() {
        let (half, at) = in_a_doorway(false);
        assert!(at[1] + half[1] < 1e-4, "{half:?} at {at:?}");
        assert!(half[2] > 0.4, "it still fills the way");
    }

    #[test]
    fn what_is_let_into_the_floor_stays_low() {
        let (half, at) = in_a_doorway(true);
        assert!(at[1] + half[1] < 1e-4, "{half:?} at {at:?}");
        assert!(half[2] < 0.2, "{half:?}");
    }
}
