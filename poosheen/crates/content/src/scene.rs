//! Small scenes on the land: things that belong together and tell something. A scene has drawings by hand, or says by
//! what steps one is drawn ([`Stroke`]), and mostly several of either, so that no two of a sort look alike.

use crate::{Factors, Kind, Material, Ref, Shell, Tag, Thing};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// What sort of place it is.
    pub name: String,
    /// What each one of them may be called, by forms as in a [`Wordbook`](crate::Wordbook).
    #[serde(default)]
    pub names: Vec<(String, f32)>,
    /// What happened or happens here, or what it is good for.
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// More words: `"start"`, `"far"`, `"end"` for ground that leads nowhere else.
    #[serde(default)]
    pub at: Factors,
    #[serde(default)]
    pub only: Vec<String>,
    /// How many to a thousand tiles of such ground.
    pub often: f32,
    /// How likely another one is in the same world, by how likely the last one was.
    #[serde(default = "again")]
    pub again: f32,
    /// Seen from afar: keeps away from others like it, and paths lead to it.
    #[serde(default)]
    pub landmark: bool,
    /// Worth the way for what one sees there, with nothing to take home.
    #[serde(default)]
    pub story: bool,
    /// Rows of tiles, seen from above. `.` is free ground that stays free, a space may be anything, `_` is covered by
    /// something wide that is drawn at its north-west tile, and every other letter is explained in `key`.
    #[serde(default)]
    pub lay: Vec<String>,
    /// More such drawings, each as likely as the others.
    #[serde(default)]
    pub lays: Vec<Vec<String>>,
    /// And ways to draw one, each by its steps, as likely as each drawing times the number before it.
    #[serde(default)]
    pub grown: Vec<(f32, Vec<Stroke>)>,
    #[serde(default)]
    pub key: BTreeMap<char, Bit>,
    /// One of these stands wherever a drawing has a [`Bit::Keepsake`]. Each is in a world once at most.
    #[serde(default)]
    pub keepsakes: Vec<Ref<Thing>>,
    /// How far gone it is, 0 to 1, from and to: what is [`Bit::Worn`], how much of the ground is left, and how much of
    /// its houses has fallen in.
    #[serde(default)]
    pub decay: (f32, f32),
    /// Words its foes go by beside those of the country, as those of a theme. With none they are such as
    /// live around it.
    #[serde(default)]
    pub foes: Vec<String>,
    /// Ground under all of it but the spaces.
    #[serde(default)]
    pub ground: Option<Ref<Material>>,
    /// Or one of these.
    #[serde(default)]
    pub grounds: Vec<(Ref<Material>, f32)>,
    /// Only where it is drawn by hand.
    #[serde(default)]
    pub ruins: Vec<Ruin>,
    /// A line of these runs from its middle to another scene that has the same, or to the way that passes it.
    #[serde(default)]
    pub line: Option<Line>,
}

const fn again() -> f32 {
    0.35
}

/// A step of a drawing. They follow each other: what is drawn already stays, and only free ground is drawn on.
/// Lengths are in tiles, from and to, and the middle is 0, 0.
#[derive(Deserialize, Debug, Clone)]
pub enum Stroke {
    /// A round patch, `.` or anything else: half as wide, half as deep, and how ragged its rim is, 0 to 1.
    Patch {
        #[serde(default = "floor")]
        of: char,
        wide: (f32, f32),
        deep: (f32, f32),
        #[serde(default)]
        ragged: f32,
        #[serde(default)]
        at: (i8, i8),
    },
    /// Around the middle, so far apart, with some missing. `flat` makes it less deep than wide.
    Ring {
        of: char,
        far: (f32, f32),
        #[serde(default = "two")]
        every: (f32, f32),
        #[serde(default = "one")]
        flat: f32,
        #[serde(default)]
        gaps: f32,
    },
    /// So many in a row, so many rows, the tiles from one to the next, and how many are missing.
    Rows {
        of: char,
        many: (u8, u8),
        rows: (u8, u8),
        every: (u8, u8),
        #[serde(default)]
        gaps: f32,
        /// How likely each stands a tile off.
        #[serde(default)]
        off: f32,
    },
    /// Anywhere on free ground, between so far and so far from the middle.
    Strew {
        of: char,
        many: (u8, u8),
        #[serde(default)]
        far: (f32, f32),
    },
    /// Right there.
    At { of: char, at: (i8, i8) },
    /// Beside one of those there are already, to the south first, where one sees it.
    Beside { of: char, what: char },
    /// From the middle, or from one of what there is, outward to somewhere: tracks, a wall, a line of lamps. At its end
    /// is what one follows it for.
    Trail {
        of: char,
        #[serde(default)]
        from: Option<char>,
        long: (u8, u8),
        #[serde(default = "always")]
        every: u8,
        /// How likely it bends at each tile.
        #[serde(default)]
        winds: f32,
        #[serde(default)]
        to: Option<char>,
    },
    /// The step is taken this often.
    Maybe(f32, Box<Self>),
}

const fn floor() -> char {
    '.'
}
const fn two() -> (f32, f32) {
    (2.0, 2.0)
}
const fn always() -> u8 {
    1
}
const fn one() -> f32 {
    1.0
}

impl Stroke {
    fn letters(&self, out: &mut Vec<char>) {
        match self {
            Self::Patch { of, .. }
            | Self::Ring { of, .. }
            | Self::Rows { of, .. }
            | Self::Strew { of, .. }
            | Self::At { of, .. } => out.push(*of),
            Self::Beside { of, what } => out.extend([*of, *what]),
            Self::Trail { of, from, to, .. } => out.extend([*of].iter().chain(from).chain(to)),
            Self::Maybe(_, s) => s.letters(out),
        }
    }
}

/// Something laid in a line through the country, so that one place leads to the next.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub of: Ref<Thing>,
    /// One in so many tiles.
    pub every: u8,
    /// Tiles it goes at most.
    pub far: u8,
}

impl Scene {
    /// Everything that may stand for a letter, whatever the ground.
    pub fn bits(&self, c: char) -> Vec<&Bit> {
        self.key.get(&c).map(Bit::each).unwrap_or_default()
    }

    /// Whether something is to be found in it.
    pub fn gives(&self) -> bool {
        let all = self.key.values().flat_map(Bit::each);
        all.into_iter().any(|b| matches!(b, Bit::Prize(_)))
    }

    /// The most tiles anything of a letter covers.
    pub fn size(&self, c: char, of: impl Fn(Ref<Thing>) -> (u8, u8)) -> (i32, i32) {
        let bits = self.bits(c);
        let things = bits.into_iter().flat_map(|b| b.things(&self.keepsakes));
        things.fold((1, 1), |(w, h), t| {
            let s = of(t);
            (w.max(i32::from(s.0)), h.max(i32::from(s.1)))
        })
    }
}

impl Kind for Scene {
    const FOLDER: &'static str = "scenes";
    fn together(all: &crate::Set<Self>, out: &mut Vec<(String, String)>) {
        for (r, name, s) in all.iter() {
            for k in &s.keepsakes {
                let drawn = |o: &Self| o.key.values().any(|b| b.things(&[]).contains(k));
                let other = |o: &(Ref<Self>, &str, &Self)| {
                    drawn(o.2) || o.0 != r && o.2.keepsakes.contains(k)
                };
                if let Some(o) = all.iter().find(other) {
                    let why = format!(
                        "a keepsake is found nowhere else, and one of these is in {}",
                        o.1
                    );
                    out.push((name.into(), why));
                }
            }
        }
    }
    fn problems(&self, out: &mut Vec<String>) {
        let drawn = [&self.lay].into_iter().chain(&self.lays);
        let mut letters: Vec<char> = drawn.flatten().flat_map(|r| r.chars()).collect();
        for s in self.grown.iter().flat_map(|g| &g.1) {
            s.letters(&mut letters);
        }
        for c in &letters {
            if !matches!(c, ' ' | '.' | '_') && !self.key.contains_key(c) {
                out.push(format!("'{c}' is not explained"));
            }
        }
        for c in self.key.keys().filter(|c| !letters.contains(c)) {
            out.push(format!("'{c}' is explained, but never drawn"));
        }
        if letters.is_empty() {
            out.push("a scene needs rows, or steps to draw them by".into());
        }
        let mut bits = self.key.values().flat_map(Bit::each);
        if self.keepsakes.is_empty() == bits.any(|b| matches!(b, Bit::Keepsake)) {
            out.push("keepsakes and the letter for them come together".into());
        }
        if self.decay.0 > self.decay.1 || self.decay.0 < 0.0 || self.decay.1 > 1.0 {
            out.push("decay goes from less to more, 0 to 1".into());
        }
        if !self.ruins.is_empty() && (!self.lays.is_empty() || !self.grown.is_empty()) {
            out.push("a scene with houses has one drawing, as they are placed in it".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
pub enum Bit {
    /// One of these, and how likely there is one at all.
    Any(
        #[serde(deserialize_with = "crate::picks")] Vec<(Ref<Thing>, f32)>,
        #[serde(default = "one")] f32,
    ),
    /// One of the first, or by the scene's decay one of the second, or nothing.
    Worn(
        #[serde(deserialize_with = "crate::picks")] Vec<(Ref<Thing>, f32)>,
        #[serde(deserialize_with = "crate::picks")] Vec<(Ref<Thing>, f32)>,
    ),
    /// The first whose word holds there: a tag of the country or the ground. The last may have `""`, for anywhere else.
    By(Vec<(String, Self)>),
    /// One of the scene's keepsakes.
    Keepsake,
    /// One of these with something worth finding in it.
    Prize(#[serde(deserialize_with = "crate::picks")] Vec<(Ref<Thing>, f32)>),
    /// A foe of this country, or its champion.
    Foe,
    Champion,
    /// One of its harmless animals.
    Critter,
    /// Water of this country, a tile deep.
    Pool,
}

impl Bit {
    /// Itself, or all it may be.
    pub fn each(&self) -> Vec<&Self> {
        match self {
            Self::By(all) => all.iter().flat_map(|b| b.1.each()).collect(),
            _ => vec![self],
        }
    }

    /// What it is where these words hold.
    pub fn here(&self, has: impl Fn(&str) -> bool + Copy) -> Option<&Self> {
        match self {
            Self::By(all) => all
                .iter()
                .find(|(w, _)| w.is_empty() || has(w))
                .and_then(|b| b.1.here(has)),
            _ => Some(self),
        }
    }

    /// Everything that may stand there.
    pub fn things<'a>(&'a self, keepsakes: &'a [Ref<Thing>]) -> Vec<Ref<Thing>> {
        match self {
            Self::Any(of, _) | Self::Prize(of) => of.iter().map(|o| o.0).collect(),
            Self::Worn(whole, broken) => whole.iter().chain(broken).map(|o| o.0).collect(),
            Self::Keepsake => keepsakes.to_vec(),
            Self::By(all) => all.iter().flat_map(|b| b.1.things(keepsakes)).collect(),
            Self::Foe | Self::Champion | Self::Critter | Self::Pool => Vec::new(),
        }
    }
}

/// A building of a scene: where in its rows, how large, and how much of it has fallen in, in percent.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Ruin {
    pub shells: Vec<(Ref<Shell>, f32)>,
    pub at: (u8, u8),
    pub size: (u8, u8),
    #[serde(default)]
    pub ruin: (u8, u8),
}
