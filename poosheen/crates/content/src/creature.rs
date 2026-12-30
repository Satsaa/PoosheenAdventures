//! What creatures are grown from. A species starts from a way of life, which leans everything that follows:
//! its plan (the skeleton and what is on it), the measures of that plan, the features in its sockets, its
//! colors and cover, its gait and its attacks.
//!
//! Every choice is made among files by their [`Fit`] with the words gathered so far, and what is chosen adds
//! its own words. So a new file starts to show up where it fits, and nothing asks for a file by name but
//! other files: a [`Breed`] is a design someone thought out, in the same terms.

use crate::formula::{Name, Num, Word};
use crate::model::{Gaze, Grain, Join, Model, Motion, Shape};
use crate::{Ability, Kind, Light, Ramp, Ref, Role, Shed, Tag, Wanted};
use serde::Deserialize;

pub type N3 = [Num; 3];

/// How well an entry goes with the words gathered: of the country, the hour, the rank, the way of life, and
/// of everything chosen before it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Fit {
    pub weight: f32,
    /// Times this much where the word is.
    pub suits: Vec<(Word, f32)>,
    /// One of these must be there.
    pub only: Vec<Word>,
    /// All of these must be.
    pub needs: Vec<Word>,
    pub never: Vec<Word>,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            weight: 1.0,
            suits: Vec::new(),
            only: Vec::new(),
            needs: Vec::new(),
            never: Vec::new(),
        }
    }
}

/// A drawing whose measures are formulas. They may use its dials, what it worked out from them, and what
/// surrounds it: see the `life` crate.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Sketch {
    /// Measures that vary between species, from and to, and a little between the members of one.
    pub dials: Vec<(String, (f32, f32))>,
    /// Worked out in this order.
    pub lets: Vec<(String, Num)>,
    /// Own skins, by the name parts use.
    pub skins: Vec<(Word, SkinSketch)>,
    pub bones: Vec<BoneSketch>,
    pub limbs: Vec<LimbSketch>,
    pub grips: Vec<GripSketch>,
    pub parts: Vec<PartSketch>,
    pub marks: Vec<MarkSketch>,
    pub sockets: Vec<Socket>,
}

/// A bone. The one named `@` is what the sketch is fixed to; a feature's own joint is `root`. What a clip brings
/// along may hang on the body: `^head` is the bone clips call head.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct BoneSketch {
    pub name: Name,
    #[serde(default)]
    pub parent: Option<Name>,
    #[serde(default)]
    pub at: N3,
    #[serde(default)]
    pub turn: N3,
    #[serde(default)]
    pub swell: N3,
    /// What clips call it. Its name without numbers when not said.
    #[serde(default)]
    pub role: Option<Word>,
    /// There is one on the left, as written, and its mirror image on the right. What hangs on it as well.
    #[serde(default)]
    pub both: bool,
    /// So many of it, with `i` from 1.
    #[serde(default)]
    pub times: Option<Num>,
    /// For a foot: when in a stride it is set down, 0 to 1.
    #[serde(default)]
    pub phase: Option<Num>,
    /// Goes along with where other bones move, by a share: a knee between hip and foot.
    #[serde(default)]
    pub follows: Vec<(Name, f32)>,
    /// Degrees it stays turned toward the viewer when seen from the side.
    #[serde(default)]
    pub cheat: f32,
}

/// Bones that keep their length however they are bent: see [`crate::limb::Limb`]. Where there is a left and a right one of
/// its last bone, there is one on each side, as written on the left.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct LimbSketch {
    pub bones: Vec<Name>,
    pub bends: N3,
    #[serde(default = "crate::limb::joint")]
    pub opens: (f32, f32),
    /// The bone that goes down when its end is out of reach, and how far at most.
    #[serde(default)]
    pub gives: Option<(Name, Num)>,
    #[serde(default)]
    pub times: Option<Num>,
}

/// Where hands go on something. What hangs on a hand is held there, and the other hand is at the `second` place in every
/// clip that says nothing else. What hangs on none is held only when a clip says so, by the left hand at the first place
/// and the right one at the second.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GripSketch {
    pub bone: Name,
    #[serde(default)]
    pub first: N3,
    #[serde(default)]
    pub second: Option<N3>,
    /// The second hand slides from its place toward this one as far as it has to, to reach.
    #[serde(default)]
    pub to: Option<N3>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct PartSketch {
    #[serde(default)]
    pub bone: Name,
    pub skin: Word,
    pub shape: Shape<Num>,
    #[serde(default)]
    pub at: N3,
    #[serde(default)]
    pub turn: N3,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default)]
    pub join: Join,
    #[serde(default)]
    pub toward: Option<Name>,
    /// For a web, the bone of its other corner.
    #[serde(default)]
    pub and: Option<Name>,
    #[serde(default)]
    pub times: Option<Num>,
    /// Left out unless more than 0.
    #[serde(default)]
    pub when: Option<Num>,
    /// It is a horn of a creature, and grown: with a rough collar where it leaves the head and rings along it, as far as
    /// its size has room for them. Broken off so far along; 1 is whole.
    #[serde(default)]
    pub horn: Option<Num>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct MarkSketch {
    #[serde(default)]
    pub bone: Name,
    pub skin: Word,
    pub shape: Shape<Num>,
    #[serde(default)]
    pub at: N3,
    #[serde(default)]
    pub turn: N3,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default)]
    pub keep: bool,
    #[serde(default)]
    pub on: Option<Name>,
    #[serde(default)]
    pub from: u16,
    #[serde(default)]
    pub glint: Option<Word>,
    #[serde(default)]
    pub look: Option<(Gaze, Word)>,
    #[serde(default)]
    pub times: Option<Num>,
    #[serde(default)]
    pub when: Option<Num>,
}

/// A place for a feature.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Socket {
    pub name: Name,
    #[serde(default)]
    pub bone: Name,
    #[serde(default)]
    pub at: N3,
    #[serde(default)]
    pub turn: N3,
    /// Features are drawn this many times as big.
    #[serde(default = "one")]
    pub size: Num,
    /// Slots of features that go in.
    pub takes: Vec<Word>,
    /// How likely it is filled at all.
    #[serde(default = "one")]
    pub chance: Num,
    /// Half sizes of the egg it is on, which features know as `hx`, `hy`, `hz`, in their own scale.
    #[serde(default)]
    pub dims: N3,
    #[serde(default)]
    pub times: Option<Num>,
    /// One on the left, as written, and its mirror image on the right.
    #[serde(default)]
    pub both: bool,
    /// On a bone there are two of: only on this side.
    #[serde(default)]
    pub side: Option<Side>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What a part is covered in. Without a ramp it takes the one its coat has for `like`, or for its own name.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct SkinSketch {
    pub ramp: Option<Ref<Ramp>>,
    /// One of these, drawn for the species.
    pub any: Vec<Ref<Ramp>>,
    pub like: Option<Word>,
    pub shine: f32,
    pub polish: f32,
    pub glow: f32,
    pub grain: Option<Grain>,
    pub bare: bool,
    /// See [`crate::model::Skin::sheds`].
    pub sheds: Option<Shed>,
    pub sheer: f32,
    /// Moving colors: height of a band, and the ramps.
    pub flow: Option<(f32, Vec<Ref<Ramp>>)>,
}

/// A body: its skeleton, the shapes on it, and the sockets that features go in.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// What it is, in a line or two, for the encyclopedia.
    #[serde(default)]
    pub about: String,
    /// What such a creature is called: "Skitter", "Lurker".
    pub nouns: Vec<String>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// Ways of life its body is good for.
    pub ways: Vec<(Ref<Way>, f32)>,
    pub gaits: Vec<(Ref<Gait>, f32)>,
    /// How big an ordinary enemy of it is, as a factor.
    #[serde(default = "same")]
    pub size: (f32, f32),
    /// 1 light, 2 like the hero, 3 heavy, for an ordinary one.
    #[serde(default = "plain")]
    pub weight: u8,
    /// It is the lower body of another plan and carries the upper body of any that has one to give. Its own sketch
    /// goes over that.
    #[serde(default)]
    pub joined: Option<Joined>,
    /// Its upper body goes on the lower one of others.
    #[serde(default)]
    pub above: Option<Above>,
    /// It is one of these things of the world, awake. Its own sketch goes over that.
    #[serde(default)]
    pub things: Vec<Sham>,
    #[serde(default)]
    pub sketch: Sketch,
}

/// A lower body with a place for an upper one: which, is drawn from all plans with [`Above`]. The lower one says how
/// it gets about and the upper one how it fights: what both have a bone for, each does its own of in full and answers
/// the other's with a share.
///
/// The sketch of the plan knows the bones of the lower one by their names, those of the upper one with `upper.`
/// before them, and `waist` between them. Numbers are those of the lower one, and with `up_` before them those of
/// the upper one.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Joined {
    pub lower: Half,
    /// Bones and sockets the upper one does without here, as the lower one has its own.
    #[serde(default)]
    pub bars: Vec<Word>,
    /// The bone of the lower one that the waist is on, where on it, and how it leans. In numbers of the lower one.
    #[serde(default = "trunk")]
    pub on: Name,
    pub at: N3,
    #[serde(default)]
    pub turn: N3,
    /// The place of the upper one that comes to the waist, from the middle of its trunk and in its own numbers: `bw`,
    /// `bd` and `bh` are half as wide, deep and high as any trunk is. How far below the trunk is how long the waist is.
    pub from: N3,
    /// Of the upper one, in numbers of the lower one.
    #[serde(default = "one")]
    pub size: Num,
    /// How wide the waist is where it leaves the lower one and where it goes over into the upper one, each in the
    /// numbers of that one.
    pub waist: (Num, Num),
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Half {
    pub plan: Ref<Plan>,
    /// Bones left out, with all that is on them or reaches for them, and sockets.
    #[serde(default)]
    pub without: Vec<Word>,
    /// Measures it takes from another range than its plan has.
    #[serde(default)]
    pub dials: Vec<(String, (f32, f32))>,
}

/// What the upper body of a plan is on a lower one that is not its own.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Above {
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// Its legs, and sockets it has no use for then.
    pub without: Vec<Word>,
    #[serde(default)]
    pub dials: Vec<(String, (f32, f32))>,
    /// Times what the lower one asks for. Both together are `up_size`.
    #[serde(default = "fone")]
    pub size: f32,
    /// Goes over it, in the names and numbers of the sketch of a joined plan.
    #[serde(default)]
    pub sketch: Sketch,
}

/// A thing that can wake: as large as the real one and in all its colors. All of it is on a bone `body`, and its own
/// bones keep their names. Sketches know its measures: half as wide, half as deep and as high as it is are `thing_x`,
/// `thing_y` and `thing_z`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sham {
    pub thing: Ref<Model>,
    /// Instead of those of the plan.
    pub nouns: Vec<String>,
    #[serde(default)]
    pub fit: Fit,
    /// What shows when it opens.
    pub sketch: Sketch,
}

impl Kind for Plan {
    const FOLDER: &'static str = "plans";
    fn problems(&self, out: &mut Vec<String>) {
        if self.ways.is_empty() || self.gaits.is_empty() || self.nouns.is_empty() {
            out.push("a plan has ways of life, gaits and nouns".into());
        }
        // Whether the bones of what it is made from are there is only known when it is grown.
        if self.joined.is_none() && self.things.is_empty() {
            self.sketch.problems(out);
        }
    }
}

/// How something lives, and therefore looks and fights.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Way {
    pub about: String,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// Where on a dial it likes to be, 0 to 1, for dials of any sketch.
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    /// Times how likely sockets for these slots are filled.
    #[serde(default)]
    pub wants: Vec<(Word, f32)>,
    #[serde(default = "same")]
    pub size: (f32, f32),
    pub temper: Temper,
    pub senses: Senses,
    /// Times the gait's speed.
    #[serde(default = "fone")]
    pub speed: f32,
    pub weakness: Weakness,
    /// How many are met together.
    #[serde(default = "single")]
    pub group: (u8, u8),
    /// Steps it goes from home, while nobody chases it.
    #[serde(default = "five")]
    pub range: u8,
    /// How many attacks it has.
    #[serde(default = "single")]
    pub attacks: (u8, u8),
    /// Tags of what it leaves behind.
    #[serde(default)]
    pub drops: Vec<Wanted>,
}
impl Kind for Way {
    const FOLDER: &'static str = "ways";
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temper {
    /// Runs away.
    Timid,
    /// Minds its own business until it is hit.
    Calm,
    /// Comes to look, and may be friend or foe.
    Curious,
    /// Attacks who comes too near its place.
    Watchful,
    /// Waits unseen for who comes near.
    Lurking,
    /// Hunts whatever it notices.
    Fierce,
}

impl Temper {
    /// The word habits know it by.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Timid => "timid",
            Self::Calm => "calm",
            Self::Curious => "curious",
            Self::Watchful => "watchful",
            Self::Lurking => "lurking",
            Self::Fierce => "fierce",
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Senses {
    /// Tiles it sees, and how wide in degrees.
    pub sight: f32,
    #[serde(default = "wide")]
    pub angle: f32,
    /// Tiles at which it notices steps, seen or not.
    #[serde(default)]
    pub hearing: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Weakness {
    pub about: String,
    /// Clips in which it can be hurt more.
    #[serde(default)]
    pub during: Vec<Word>,
    /// Where on it, by role of its bones. Anywhere when empty.
    #[serde(default)]
    pub at: Vec<Word>,
    /// Abilities that help, the best first.
    #[serde(default)]
    pub to: Vec<Ref<Ability>>,
}

/// Something for a socket: a head, eyes, horns, a tail, spikes, a hat, a spear, spots on the flank.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    /// Which sockets take it.
    pub slot: Word,
    #[serde(default)]
    pub fit: Fit,
    /// What it adds to the words.
    #[serde(default)]
    pub words: Vec<Word>,
    /// Words to name its owner with: "Horned".
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub light: Option<Light>,
    /// Now and then one of a pair is missing.
    #[serde(default)]
    pub breaks: bool,
    pub sketch: Sketch,
    /// Drawn in its place when a clip shuts it: eyelids. On a joint with the role `shut`, hidden until then.
    #[serde(default)]
    pub shut: Option<Sketch>,
}
impl Kind for Feature {
    const FOLDER: &'static str = "features";
    fn problems(&self, out: &mut Vec<String>) {
        self.sketch.problems(out);
        if let Some(s) = &self.shut {
            s.problems(out);
        }
    }
}

/// A part of the body as the great have it: large enough to be gone over once more, in layers. Which plan it is on
/// does not matter, only what the bone is called.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    /// Roles of its bones, of those that are the plan's own.
    #[serde(default)]
    pub roles: Vec<Word>,
    /// And of those that came with a feature.
    #[serde(default)]
    pub worn: Vec<Word>,
    /// Also whatever bones of a plan no zone asks for.
    #[serde(default)]
    pub rest: bool,
    /// Only shapes like that. Otherwise what is round of a bone, and what is long when nothing is.
    #[serde(default)]
    pub form: Option<Form>,
    /// Which way its up is.
    #[serde(default)]
    pub along: Along,
    /// Half as many pixels it is across at least, at 32 to a tile.
    pub least: f32,
    /// What goes on it, one over the other: each takes one detail, this likely.
    pub layers: Vec<(Word, Num)>,
    /// Those of them that also go on the smaller shapes of the same bone, such as the shoulders of a breastplate.
    #[serde(default)]
    pub lesser: Vec<Word>,
    /// Roles of what no detail may hide, wherever it is.
    #[serde(default)]
    pub clear: Vec<Word>,
}
impl Kind for Zone {
    const FOLDER: &'static str = "zones";
    fn problems(&self, out: &mut Vec<String>) {
        if self.layers.is_empty() {
            out.push("a zone has layers".into());
        }
        for l in &self.lesser {
            if !self.layers.iter().any(|(k, _)| k.key == l.key) {
                out.push(format!("{} is no layer of it", l.text));
            }
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Round,
    Long,
    /// Boards. Around one, -90 to 90 is its front from edge to edge, and the rest its back.
    Flat,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Along {
    /// Up, or for what is long, along it toward the body.
    #[default]
    Up,
    /// The same, but for a body on all fours toward its head: its front is the belly then, and its back the back.
    Longest,
}

/// Something the great have on a [`Zone`]: tufts, scutes, muscles, a belt. The file draws one piece and tells how
/// many there are and where. Each is set on the surface by itself, with `y` out of it, `z` up along it and `x` to
/// the left, whatever the shape is, so the same file goes on every plan.
///
/// All its numbers know `hx`, `hy` and `hz`, the half sizes of what it is on, `px`, the size of a pixel, `who`, a
/// number of its own for `roll`, and `side`. The skin `it` is that of whatever the piece is on.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    pub on: Vec<Ref<Zone>>,
    /// Which layer of those it is.
    pub layer: Word,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub dials: Vec<(String, (f32, f32))>,
    #[serde(default)]
    pub lets: Vec<(String, Num)>,
    /// So many rows, with `j` from 1 to `m`, of so many pieces, with `i` from 1 to `n`.
    #[serde(default = "one")]
    pub rows: Num,
    #[serde(default = "one")]
    pub times: Num,
    /// Degrees around it: 0 is its front, 90 its left, 180 its back.
    #[serde(default)]
    pub round: Num,
    /// How far up, -1 to 1.
    #[serde(default)]
    pub up: Num,
    /// And its mirror image on the other side.
    #[serde(default)]
    pub both: bool,
    /// Up is up, and not along the surface: for what hangs from it.
    #[serde(default)]
    pub hangs: bool,
    /// Each piece has a joint of its own, which clips know by this.
    #[serde(default)]
    pub role: Option<Word>,
    /// One piece. It has skins, lets, parts and marks.
    pub sketch: Sketch,
}
impl Detail {
    /// Every number in it.
    pub fn numbers<'a>(&'a self, each: &mut impl FnMut(&'a Num)) {
        self.lets.iter().for_each(|l| each(&l.1));
        [&self.rows, &self.times, &self.round, &self.up]
            .into_iter()
            .for_each(&mut *each);
        self.sketch.numbers(each);
    }
}
impl Kind for Detail {
    const FOLDER: &'static str = "details";
    fn problems(&self, out: &mut Vec<String>) {
        let s = &self.sketch;
        if self.on.is_empty() {
            out.push("a detail is on some zone".into());
        }
        let limbs = !(s.limbs.is_empty() && s.grips.is_empty());
        if limbs || !(s.dials.is_empty() && s.bones.is_empty() && s.sockets.is_empty()) {
            out.push("a piece of a detail has no dials, bones, limbs or sockets of its own".into());
        }
        let fixed = s
            .parts
            .iter()
            .all(|p| p.bone.text.is_empty() && p.toward.is_none() && p.and.is_none());
        if !fixed
            || s.marks
                .iter()
                .any(|m| !m.bone.text.is_empty() || m.on.is_some())
        {
            out.push("all of a piece of a detail is where the piece is".into());
        }
        s.problems(out);
    }
}

/// The colors of a species: which ramps play which part. Few, one of them loud.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Coat {
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// By part played, one of several to draw from.
    pub ramps: Vec<(Word, Vec<Ref<Ramp>>)>,
    /// Is not worn, but gives what others leave out.
    #[serde(default)]
    pub base: bool,
}
impl Kind for Coat {
    const FOLDER: &'static str = "coats";
}

/// The cover of a species: fur, scales, slime.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Hide {
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// By part played, as in coats.
    pub skins: Vec<(Word, SkinSketch)>,
    #[serde(default)]
    pub base: bool,
}
impl Kind for Hide {
    const FOLDER: &'static str = "hides";
}

/// One motion of all bones with a role, of the whole (`root`), or of every bone by itself (`*`). Values are worked out for each of them: `side` is 1 on the left, -1 on
/// the right and 0 between, `i` its number and `n` how many there are, `phase` when its foot is set down.
/// Turns about y and z and moves along x are mirrored on the right by themselves.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TrackSketch {
    pub role: Word,
    pub of: Motion,
    #[serde(default)]
    pub waves: Vec<WaveSketch>,
    /// Time, value. Eased between.
    #[serde(default)]
    pub keys: Vec<(f32, N3)>,
    /// Comes this much later, for what is dragged along.
    #[serde(default)]
    pub late: Num,
    #[serde(default)]
    pub when: Option<Num>,
}

/// Where all bones with a role should be, over what tracks do: see [`crate::limb::Goal`]. Numbers are worked out as in tracks,
/// and what is written for the left is mirrored on the right.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GoalSketch {
    pub role: Word,
    pub aim: Wish,
    /// The role of the bone it is seen from, or that is held. The root when not said.
    #[serde(default)]
    pub on: Option<Word>,
    /// Time, place or way.
    #[serde(default)]
    pub keys: Vec<(f32, N3)>,
    /// Time, and how much of it, 0 to 1.
    #[serde(default)]
    pub share: Vec<(f32, Num)>,
    #[serde(default)]
    pub when: Option<Num>,
    /// Of what comes down only the bones for which this is more than 0.
    #[serde(default)]
    pub which: Option<Num>,
}

/// The kinds of [`crate::limb::Aim`]. Where something is held is said by what is held: see [`GripSketch`].
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Reach,
    At,
    Way,
    Edge,
    Hold,
    Level,
    /// It is where all the bones `on` come down at the time of the one key, which also has the place on the ground it was
    /// made around: what flies up is where the hammer hits.
    Lands,
    /// Its front looks there. An arm that has its hand right on it points there with that.
    Look,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct WaveSketch {
    pub amount: N3,
    #[serde(default = "one")]
    pub turns: Num,
    #[serde(default)]
    pub phase: Num,
}

/// How it gets about.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Gait {
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    pub moves: Moves,
    pub seconds: Num,
    pub frames: u16,
    /// Tiles its body goes in one round of the clip.
    pub stride: Num,
    /// Share of a round that a foot is on the ground.
    #[serde(default = "most")]
    pub stands: f32,
    /// How high feet are lifted.
    #[serde(default)]
    pub lift: Num,
    /// Degrees a foot tips on its way, at the end of a leg with joints: toes down as it leaves, up before it lands.
    #[serde(default)]
    pub rolls: Num,
    /// How fast it goes at `t` of a round, for those that go by leaps. Even when not said.
    #[serde(default)]
    pub pace: Option<Num>,
    /// Nothing below the ground is drawn while it goes: swims or burrows.
    #[serde(default)]
    pub sunk: bool,
    #[serde(default)]
    pub tracks: Vec<TrackSketch>,
    #[serde(default)]
    pub goals: Vec<GoalSketch>,
}
impl Kind for Gait {
    const FOLDER: &'static str = "gaits";
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Moves {
    Walks,
    Hops,
    Slithers,
    Flies,
    Floats,
    Swims,
    Burrows,
    /// Stays where it grew.
    Rooted,
}

impl Moves {
    /// The word habits know it by.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Walks => "walks",
            Self::Hops => "hops",
            Self::Slithers => "slithers",
            Self::Flies => "flies",
            Self::Floats => "floats",
            Self::Swims => "swims",
            Self::Burrows => "burrows",
            Self::Rooted => "rooted",
        }
    }
}

/// A clip everybody has, or a layer on one: blinking, a tail that sways, a scratch behind the ear.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Act {
    /// Clips it is, or lies over. `attack` lies over all attacks, in their time from 0 to 3, and `shot` over
    /// what they send flying.
    #[serde(default)]
    pub clips: Vec<Word>,
    /// Attacks a layer lies over, by their names or words, in the same time. What it wants of hands and weapons counts
    /// more than what `attack` layers and the attacks themselves want. When it is `sunk`, so are they.
    #[serde(default)]
    pub over: Vec<Word>,
    #[serde(default)]
    pub fit: Fit,
    /// Laid over the clip rather than being it. Its weight is how likely.
    #[serde(default)]
    pub layer: bool,
    #[serde(default = "fone")]
    pub seconds: f32,
    #[serde(default = "eight")]
    pub frames: u16,
    #[serde(default)]
    pub once: bool,
    #[serde(default)]
    pub sunk: bool,
    /// What it brings along, hidden until shown: a cloud, stars, a mark over its head. It knows how `tall` and
    /// `wide` its owner is.
    #[serde(default)]
    pub adds: Sketch,
    pub tracks: Vec<TrackSketch>,
    #[serde(default)]
    pub goals: Vec<GoalSketch>,
}
impl Kind for Act {
    const FOLDER: &'static str = "acts";
    fn problems(&self, out: &mut Vec<String>) {
        self.adds.problems(out);
        if self.clips.is_empty() && self.over.is_empty() {
            out.push("an act is a clip, or lies over something".into());
        }
        if !self.over.is_empty() && !(self.layer && self.adds.bones.is_empty()) {
            out.push("what lies over single attacks is a layer and adds nothing".into());
        }
    }
}

/// A way to hurt, from the first sign of it to being ready again. Its tracks go from 0 to 1 while it winds
/// up, to 2 while it strikes and to 3 while it recovers.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Attack {
    pub name: String,
    #[serde(default)]
    pub fit: Fit,
    /// What sort it is and what it does to the ground. A phase of a fight can ask for it by these, and whoever has it
    /// is known by them: a room shows what its lord does.
    #[serde(default)]
    pub words: Vec<Word>,
    /// Bones with one of these roles are what it is done with.
    #[serde(default)]
    pub with: Vec<Word>,
    pub strikes: Strikes,
    /// Seconds of the three parts.
    pub seconds: (f32, f32, f32),
    pub frames: (u16, u16, u16),
    /// Seconds before it is done again.
    #[serde(default = "fone")]
    pub rests: f32,
    /// Hearts it costs, in quarters, for an ordinary enemy.
    #[serde(default = "two")]
    pub hurts: u8,
    #[serde(default)]
    pub adds: Sketch,
    /// What flies, when something does. Its own model, with an idle.
    #[serde(default)]
    pub shot: Option<Sketch>,
    pub tracks: Vec<TrackSketch>,
    #[serde(default)]
    pub goals: Vec<GoalSketch>,
    /// For those with one of these words the joints of limbs are only where its tracks put them.
    #[serde(default)]
    pub loose: Vec<Word>,
}
impl Kind for Attack {
    const FOLDER: &'static str = "attacks";
    fn problems(&self, out: &mut Vec<String>) {
        self.adds.problems(out);
        if let Some(s) = &self.shot {
            s.problems(out);
        }
        if self.frames.0 < 2 || self.frames.1 < 2 || self.frames.2 < 2 {
            out.push("each part of an attack has 2 drawings or more".into());
        }
    }
}

/// Where it hits, in tiles.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Strikes {
    /// In front of it.
    Reach { far: f32, wide: f32 },
    /// Throws itself this far.
    Lunge { far: f32 },
    /// Runs until something stops it.
    Charge { far: f32, speed: f32 },
    /// All around.
    Ring { far: f32 },
    /// Something flies: how many, over what angle, how fast. Lobbed ones land where aimed.
    Shot {
        far: f32,
        count: u8,
        angle: f32,
        speed: f32,
        #[serde(default)]
        lobbed: bool,
    },
    /// Comes up elsewhere.
    Surface { far: f32 },
    /// Calls others.
    Call { count: u8 },
    /// Pulls or holds who is this near.
    Grab { far: f32 },
}

/// A sort of relative in the same region: of the snow, of magma, armored, old.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub names: Vec<String>,
    /// Those who live where this magic lies become so.
    #[serde(default)]
    pub of: Option<Ref<crate::Magic>>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// Instead of what its species has for these parts.
    #[serde(default)]
    pub ramps: Vec<(Word, Vec<Ref<Ramp>>)>,
    #[serde(default)]
    pub skins: Vec<(Word, SkinSketch)>,
    /// Added to where its species is on these dials.
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    #[serde(default = "fone")]
    pub size: f32,
    #[serde(default = "fone")]
    pub speed: f32,
    /// Added to its threat.
    #[serde(default)]
    pub threat: f32,
    /// Slots that take one of these instead of what its species has there.
    #[serde(default)]
    pub wears: Vec<(Word, Vec<Ref<Feature>>)>,
}
impl Kind for Variant {
    const FOLDER: &'static str = "variants";
}

/// Clothes, tools and habits that go together: of a baker, a guard, a goblin with a spear.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Kit {
    /// An empty name keeps the breed name alone.
    pub name: String,
    /// Attacks learned with this kit, before the remaining attacks are drawn.
    #[serde(default)]
    pub attacks: Vec<Ref<Attack>>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// By slot, one of these. None of them leaves the socket empty.
    #[serde(default)]
    pub wears: Vec<(Word, Vec<Ref<Feature>>)>,
    #[serde(default)]
    pub ramps: Vec<(Word, Vec<Ref<Ramp>>)>,
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    #[serde(default = "fone")]
    pub size: f32,
    #[serde(default)]
    pub says: Vec<String>,
}
impl Kind for Kit {
    const FOLDER: &'static str = "kits";
}

/// A second body used for one or more outings in a window of the day.
/// The source is still the same individual, even while the clock is scrubbed.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    pub into: Ref<Breed>,
    pub mist: Ref<Model>,
    pub chance: f32,
    pub hours: (f32, f32),
    pub outings: u8,
}

/// A creature someone thought out: a plan with some of the choices made. What is not said is still drawn.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Breed {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub fit: Fit,
    pub ranks: Vec<Role>,
    #[serde(default)]
    pub shift: Option<Shift>,
    pub plan: Ref<Plan>,
    #[serde(default)]
    pub way: Option<Ref<Way>>,
    #[serde(default)]
    pub coats: Vec<Ref<Coat>>,
    #[serde(default)]
    pub hides: Vec<Ref<Hide>>,
    #[serde(default)]
    pub gait: Option<Ref<Gait>>,
    #[serde(default)]
    pub words: Vec<Word>,
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    /// By name of a socket or slot, one of these. An empty list leaves it empty.
    #[serde(default)]
    pub wears: Vec<(Word, Vec<Ref<Feature>>)>,
    #[serde(default)]
    pub ramps: Vec<(Word, Vec<Ref<Ramp>>)>,
    #[serde(default)]
    pub skins: Vec<(Word, SkinSketch)>,
    /// Gets one of the kits that fit.
    #[serde(default)]
    pub kits: bool,
    /// No two are alike: each member makes all choices anew.
    #[serde(default)]
    pub mixed: bool,
    #[serde(default)]
    pub attacks: Vec<Ref<Attack>>,
    #[serde(default)]
    pub showdowns: Vec<Ref<Showdown>>,
    #[serde(default = "same")]
    pub size: (f32, f32),
    #[serde(default)]
    pub drops: Vec<Wanted>,
    #[serde(default)]
    pub says: Vec<String>,
}
impl Kind for Breed {
    const FOLDER: &'static str = "breeds";
    fn problems(&self, out: &mut Vec<String>) {
        if let Some(s) = &self.shift {
            let (start, end) = s.hours;
            if !(0.0..=1.0).contains(&s.chance)
                || s.outings == 0
                || !(0.0..24.0).contains(&start)
                || !(0.0..24.0).contains(&end)
                || start == end
            {
                out.push("A change of shape needs a probability, distinct hours and at least one outing.".into());
            }
        }
    }
}

/// The one idea a miniboss or boss is about, and the place it needs for it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Showdown {
    pub about: String,
    #[serde(default)]
    pub titles: Vec<String>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// How tall a boss is drawn, in tiles. A miniboss is a little more than half of that.
    pub tall: (f32, f32),
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    #[serde(default)]
    pub wears: Vec<(Word, Vec<Ref<Feature>>)>,
    #[serde(default)]
    pub skins: Vec<(Word, SkinSketch)>,
    pub phases: Vec<Phase>,
    pub arena: Arena,
}
impl Kind for Showdown {
    const FOLDER: &'static str = "showdowns";
    fn problems(&self, out: &mut Vec<String>) {
        if self.phases.is_empty() {
            out.push("a showdown has a phase or more".into());
        }
    }
}

/// A stretch of a fight. It looks like the form of the model with this name.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub name: String,
    /// What must be understood to end it.
    pub about: String,
    /// Bones with these roles or names are gone from now on, and what hangs on them: torn off, burnt away,
    /// broken.
    #[serde(default)]
    pub loses: Vec<Word>,
    /// Bones with these roles are to be seen only in this phase and later.
    #[serde(default)]
    pub bares: Vec<Word>,
    /// Where it can be hurt.
    #[serde(default)]
    pub weak: Vec<Word>,
    /// Abilities that end it, the best first.
    #[serde(default)]
    pub opens: Vec<Ref<Ability>>,
    /// Share of its hearts this phase takes.
    #[serde(default = "fone")]
    pub hearts: f32,
    #[serde(default = "fone")]
    pub speed: f32,
    /// Attacks of these names or words come first.
    #[serde(default)]
    pub attacks: Vec<Word>,
}

/// What a place must have for the fight.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Arena {
    /// Free tiles, across and down.
    pub size: (u8, u8),
    #[serde(default)]
    pub round: bool,
    /// How many, and tags of what may stand there.
    #[serde(default)]
    pub pillars: u8,
    /// Share of the floor.
    #[serde(default)]
    pub water: f32,
    /// It can be driven over an edge.
    #[serde(default)]
    pub void_rim: bool,
    #[serde(default)]
    pub dark: bool,
    /// Tags of things, mechanisms and ground that must be there: any that carries one will do.
    #[serde(default)]
    pub holds: Vec<Wanted>,
}

impl Sketch {
    /// Whether some of it is covered in what one of these names stands for.
    pub fn wears(&self, skins: &[Word]) -> bool {
        self.worn(skins).next().is_some()
    }

    /// What decides whether each part and mark is there that is covered in what one of these names stands for.
    pub fn worn<'a>(&'a self, skins: &'a [Word]) -> impl Iterator<Item = Option<&'a Num>> {
        let asked = move |w: &Word| skins.iter().any(|s| s.key == w.key);
        let shown = move |w: &Word| match self.skins.iter().find(|s| s.0.key == w.key) {
            Some((_, own)) => own.like.as_ref().is_some_and(asked),
            None => asked(w),
        };
        let parts = self.parts.iter().map(|p| (&p.skin, p.when.as_ref()));
        let marks = self.marks.iter().map(|m| (&m.skin, m.when.as_ref()));
        let all = parts.chain(marks).filter(move |(skin, _)| shown(skin));
        all.map(|(_, when)| when)
    }

    /// Every number in it.
    pub fn numbers<'a>(&'a self, each: &mut impl FnMut(&'a Num)) {
        self.lets.iter().for_each(|l| each(&l.1));
        for b in &self.bones {
            b.at.iter()
                .chain(&b.turn)
                .chain(&b.swell)
                .for_each(&mut *each);
            b.times.iter().chain(&b.phase).for_each(&mut *each);
            b.name.numbers().for_each(&mut *each);
        }
        for l in &self.limbs {
            l.bends.iter().chain(&l.times).for_each(&mut *each);
            l.gives.iter().for_each(|g| each(&g.1));
            let names = l.bones.iter().chain(l.gives.iter().map(|g| &g.0));
            names.flat_map(Name::numbers).for_each(&mut *each);
        }
        for g in &self.grips {
            let more = g.second.iter().chain(&g.to).flatten();
            g.first.iter().chain(more).for_each(&mut *each);
        }
        for p in &self.parts {
            p.at.iter().chain(&p.turn).for_each(&mut *each);
            (p.times.iter().chain(&p.when).chain(&p.horn)).for_each(&mut *each);
            p.shape.each(each);
        }
        for m in &self.marks {
            m.at.iter().chain(&m.turn).for_each(&mut *each);
            m.times.iter().chain(&m.when).for_each(&mut *each);
            m.shape.each(each);
        }
        for s in &self.sockets {
            s.at.iter()
                .chain(&s.turn)
                .chain(&s.dims)
                .for_each(&mut *each);
            [&s.size, &s.chance].into_iter().for_each(&mut *each);
            s.times.iter().for_each(&mut *each);
        }
    }

    pub(crate) fn problems(&self, out: &mut Vec<String>) {
        for (name, (a, b)) in &self.dials {
            if a > b {
                out.push(format!("dial {name} goes from more to less"));
            }
        }
        let known: Vec<_> = self.bones.iter().map(|b| b.name.text.as_str()).collect();
        // Numbers in names are not looked at: that is what growing checks.
        let ok = |n: &Name| {
            n.numbers().next().is_some()
                || matches!(n.text.as_str(), "" | "@" | "root")
                || n.text.starts_with('^')
                || known.contains(&n.text.as_str())
                || known.iter().any(|k| n.text.starts_with(k))
        };
        let used = self.parts.iter().map(|p| &p.bone);
        let used = used.chain(
            self.parts
                .iter()
                .flat_map(|p| p.toward.iter().chain(&p.and)),
        );
        let used = used.chain(self.marks.iter().map(|m| &m.bone));
        let used = used.chain(self.marks.iter().filter_map(|m| m.on.as_ref()));
        let used = used.chain(self.bones.iter().filter_map(|b| b.parent.as_ref()));
        let limbs = self.limbs.iter();
        let limbs = limbs.flat_map(|l| l.bones.iter().chain(l.gives.iter().map(|g| &g.0)));
        let used = used.chain(limbs).chain(self.grips.iter().map(|g| &g.bone));
        for n in used.chain(self.sockets.iter().map(|s| &s.bone)) {
            if !ok(n) {
                out.push(format!("no bone {}", n.text));
            }
        }
    }
}

impl<N> Shape<N> {
    pub fn each<'a>(&'a self, each: &mut impl FnMut(&'a N)) {
        match self {
            Self::Ball(r) => each(r),
            Self::Egg(h) => h.iter().for_each(each),
            Self::Box(h, r) => h.iter().chain([r]).for_each(each),
            Self::Limb { to, from_r, to_r } => to.iter().chain([from_r, to_r]).for_each(each),
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => (to.iter().chain(bow).chain(sway))
                .chain([from_r, to_r])
                .for_each(each),
            Self::Drum { r, half, round } => [r, half, round].into_iter().for_each(each),
            Self::Cone { base, tip, height } => [base, tip, height].into_iter().for_each(each),
            Self::Ring { r, tube } => [r, tube].into_iter().for_each(each),
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => [half, length, thick, bend].into_iter().for_each(each),
            Self::Crystal {
                sides,
                foot,
                wide,
                at,
                height,
                tip,
                cut,
                uneven,
            } => [sides, foot, wide, at, height]
                .into_iter()
                .chain(tip)
                .chain([cut, uneven])
                .for_each(each),
            Self::Web { a, b, thick, sag } => {
                a.iter().chain(b).chain([thick, sag]).for_each(each);
            }
        }
    }

    /// The same shape with other numbers.
    pub fn map<M>(&self, mut f: impl FnMut(&N) -> M) -> Shape<M> {
        let mut three = |h: &[N; 3]| [f(&h[0]), f(&h[1]), f(&h[2])];
        match self {
            Self::Egg(h) => Shape::Egg(three(h)),
            Self::Box(h, r) => {
                let h = three(h);
                Shape::Box(h, f(r))
            }
            Self::Limb { to, from_r, to_r } => {
                let to = three(to);
                Shape::Limb {
                    to,
                    from_r: f(from_r),
                    to_r: f(to_r),
                }
            }
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => {
                let (to, bow, sway) = (three(to), three(bow), three(sway));
                Shape::Bough {
                    to,
                    bow,
                    sway,
                    from_r: f(from_r),
                    to_r: f(to_r),
                }
            }
            Self::Ball(r) => Shape::Ball(f(r)),
            Self::Drum { r, half, round } => Shape::Drum {
                r: f(r),
                half: f(half),
                round: f(round),
            },
            Self::Cone { base, tip, height } => Shape::Cone {
                base: f(base),
                tip: f(tip),
                height: f(height),
            },
            Self::Ring { r, tube } => Shape::Ring {
                r: f(r),
                tube: f(tube),
            },
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => Shape::Blade {
                half: f(half),
                length: f(length),
                thick: f(thick),
                bend: f(bend),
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
            } => Shape::Crystal {
                sides: f(sides),
                foot: f(foot),
                wide: f(wide),
                at: f(at),
                height: f(height),
                tip: [f(&tip[0]), f(&tip[1])],
                cut: f(cut),
                uneven: f(uneven),
            },
            Self::Web { a, b, thick, sag } => {
                let (a, b) = (three(a), three(b));
                Shape::Web {
                    a,
                    b,
                    thick: f(thick),
                    sag: f(sag),
                }
            }
        }
    }
}

fn trunk() -> Name {
    Name::new("body")
}
const fn one() -> Num {
    Num::Is(1.0)
}
const fn fone() -> f32 {
    1.0
}
const fn same() -> (f32, f32) {
    (1.0, 1.0)
}
const fn single() -> (u8, u8) {
    (1, 1)
}
const fn plain() -> u8 {
    2
}
const fn two() -> u8 {
    2
}
const fn five() -> u8 {
    5
}
const fn wide() -> f32 {
    120.0
}
const fn most() -> f32 {
    0.5
}
const fn eight() -> u16 {
    8
}
