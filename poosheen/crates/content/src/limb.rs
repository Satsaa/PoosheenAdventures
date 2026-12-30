//! Limbs, and what clips want of them: a hand at a place, a hand on a shaft, the way a blade points. Clips say where the
//! end of a limb should be, and where its joints go then is worked out when a pose is: see `art::limb`.

use crate::model::V3;
use serde::Deserialize;

/// Bones that keep their length: a leg, an arm.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Limb {
    /// From where it hangs to its end, three or four: hip, knee and foot; or hip, knee, ankle and foot, of which the last
    /// two lean together as they do at rest as long as they can.
    pub bones: Vec<String>,
    /// The side its first joint goes to, as seen by what it hangs on.
    pub bends: V3,
    /// Degrees that joint opens: 0 is folded shut, 180 straight.
    #[serde(default = "joint")]
    pub opens: (f32, f32),
    /// The bone that goes down when the end is out of reach, and so many tiles at most: a body on its legs.
    #[serde(default)]
    pub gives: Option<(String, f32)>,
}

/// A knee or an elbow. It stays a little bent, as a straight one could not tell which way it bends.
pub const fn joint() -> (f32, f32) {
    (25.0, 172.0)
}

/// What a clip wants of one bone.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub bone: String,
    pub aim: Aim,
    /// The bone that places and ways are seen from.
    #[serde(default = "root")]
    pub on: String,
    /// Places or ways over the clip: time 0 to 1, value. Eased between, as in tracks.
    #[serde(default)]
    pub keys: Vec<(f32, V3)>,
    /// How much of it: time, and 0 to 1 from where the bone would be anyway to all of it. All of it when not said.
    #[serde(default)]
    pub share: Vec<(f32, f32)>,
    /// For what lands: when that is.
    #[serde(default)]
    pub lands: Option<Landing>,
}

/// A moment something comes down on the ground.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Landing {
    pub clip: String,
    /// Of that clip, 0 to 1.
    pub time: f32,
    /// What comes down, with all that hangs on it: the lowest of it is what meets the ground.
    pub of: Vec<String>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    /// The end of a limb goes to `keys`, in lengths of the limb from where it hangs.
    Reach,
    /// The bone goes to `keys`, in tiles from the other. When it is the end of a limb, that goes along.
    At,
    /// The up of the bone points as `keys` say: a blade.
    Way,
    /// The bone turns about its own up until its side, x, points as near to `keys` as it gets: the edge of an axe.
    Edge,
    /// The end of a limb holds the other bone at this place on it, or as near to it as it can reach on the way `to` there.
    /// The middle of the hand is as far from there as the place in its palm is, `palm` as the hand sees it.
    Hold {
        at: V3,
        to: V3,
        #[serde(default)]
        palm: V3,
    },
    /// The bone lies in the palm of the hand it hangs on, there where it is held, and the hand closes around it: its x goes
    /// along the up of what it holds.
    Grip { at: V3, palm: V3 },
    /// Stays, all through the clip, where something else comes down on the ground: see [`Landing`]. `keys` say what place on
    /// the ground it was made around.
    Lands,
    /// The bone does not lean along with what it is on: a head.
    Level,
    /// What is its front as it rests looks at `keys`, a place in tiles as seen from the other: a head, or a neck. It turns
    /// no farther for that than necks do.
    Look,
    /// The same for what is at this place on it: an arm without an elbow and its hand.
    Point(V3),
}

impl Aim {
    /// Later ones need to know where earlier ones have put things.
    pub const fn turn(&self) -> u8 {
        match self {
            Self::Reach | Self::At => 0,
            Self::Way => 1,
            Self::Edge => 2,
            Self::Grip { .. } => 3,
            Self::Hold { .. } => 4,
            Self::Level | Self::Look | Self::Point(_) | Self::Lands => 5,
        }
    }
}

impl Limb {
    pub(crate) fn names(&mut self) -> impl Iterator<Item = &mut String> {
        let gives = self.gives.iter_mut().map(|g| &mut g.0);
        self.bones.iter_mut().chain(gives)
    }

    /// Left for right.
    pub(crate) fn mirror(&mut self) {
        self.bends[0] = -self.bends[0];
    }
}

impl Goal {
    pub(crate) fn names(&mut self) -> impl Iterator<Item = &mut String> {
        let of = self.lands.iter_mut().flat_map(|l| &mut l.of);
        [&mut self.bone, &mut self.on].into_iter().chain(of)
    }

    /// Every place in it that is in tiles.
    pub(crate) fn places(&mut self) -> impl Iterator<Item = &mut V3> {
        let all = matches!(self.aim, Aim::At | Aim::Look | Aim::Point(_) | Aim::Lands);
        let held = match &mut self.aim {
            Aim::Hold { at, to, palm } => vec![at, to, palm],
            Aim::Grip { at, palm } => vec![at, palm],
            Aim::Point(at) => vec![at],
            _ => Vec::new(),
        };
        let keys = self.keys.iter_mut().filter(move |_| all).map(|k| &mut k.1);
        held.into_iter().chain(keys)
    }

    /// Left for right.
    pub(crate) fn mirror(&mut self) {
        match &mut self.aim {
            Aim::Hold { at, to, palm } => [at, to, palm].into_iter().for_each(|v| v[0] = -v[0]),
            Aim::Grip { at, palm } => [at, palm].into_iter().for_each(|v| v[0] = -v[0]),
            Aim::Point(at) => at[0] = -at[0],
            _ => {}
        }
        self.keys.iter_mut().for_each(|k| k.1[0] = -k.1[0]);
    }
}

fn root() -> String {
    "root".into()
}

/// What is wrong with the limbs of a model.
pub(crate) fn unsound(limbs: &[Limb], bone: impl Fn(&str) -> bool, out: &mut Vec<String>) {
    for l in limbs {
        for b in l.bones.iter().chain(l.gives.iter().map(|g| &g.0)) {
            if !bone(b) {
                out.push(format!("limb: no bone {b}"));
            }
        }
        let twice = (l.bones.iter().enumerate()).any(|(i, b)| l.bones[..i].contains(b));
        if !(3..=4).contains(&l.bones.len()) || twice || l.bones.iter().any(|b| b == "root") {
            out.push("a limb has 3 or 4 bones, and the root is none of them".into());
        }
        if l.gives.as_ref().is_some_and(|g| g.0 == "root") {
            out.push("limb: feet would go down with the root".into());
        }
        let (least, most) = l.opens;
        if !(0.0..180.0).contains(&least) || most <= least || most > 180.0 {
            out.push("limb: a joint opens from less to more, 0 to 180".into());
        }
    }
}

/// What is wrong with the goals of a clip.
pub(crate) fn astray(
    clip: &str,
    goals: &[Goal],
    limbs: &[Limb],
    bone: impl Fn(&str) -> bool,
    out: &mut Vec<String>,
) {
    for g in goals {
        for b in [&g.bone, &g.on] {
            if !bone(b) {
                out.push(format!("clip {clip}: goal: no bone {b}"));
            }
        }
        let ends = limbs.iter().any(|l| l.bones.last() == Some(&g.bone));
        if matches!(g.aim, Aim::Reach | Aim::Hold { .. }) && !ends {
            out.push(format!("clip {clip}: {} is the end of no limb", g.bone));
        }
        if (g.aim == Aim::Lands) != g.lands.is_some() {
            out.push(format!("clip {clip}: {} lands, or it does not", g.bone));
        }
        for b in g.lands.iter().flat_map(|l| &l.of) {
            if !bone(b) {
                out.push(format!("clip {clip}: goal: no bone {b}"));
            }
        }
        let placed = !matches!(g.aim, Aim::Hold { .. } | Aim::Grip { .. } | Aim::Level);
        if placed && g.keys.is_empty() {
            out.push(format!("clip {clip}: a goal for {} has no keys", g.bone));
        }
        let late = |a: &f32, b: &f32| a >= b;
        if g.keys.windows(2).any(|k| late(&k[0].0, &k[1].0))
            || g.share.windows(2).any(|k| late(&k[0].0, &k[1].0))
        {
            out.push(format!(
                "clip {clip}: goal: keys of {} out of order",
                g.bone
            ));
        }
    }
}
