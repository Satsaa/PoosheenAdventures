//! Many of one kind from one file. Any measure of a model may be a formula, and what it is made of may come a
//! number of times or not at all, so that a file draws a whole family: tall trees and stunted ones, a pot with a
//! broken rim, rocks alone and in heaps. The family has a set size, `kinds`, for each of its members is baked.
//!
//! What a formula knows besides its own `dials` and `lets`:
//! - `who`: which member it is, from 0, and `kinds`: of how many;
//! - `i` and `n` within `times`: which one, from 1, and of how many;
//! - `roll(a, b, k)`: somewhere from a to b, another for each member, `i` and `k`;
//! - `lot(j, k)`: 0 to 1, another for each member, `j` and `k`: for what several parts must agree on.
//!
//! A dial is spread evenly over the family, so that there are always small and large ones.

use crate::creature::N3;
use crate::formula::{Name, Num, Scope, Word};
use crate::limb::{Goal, Limb};
use crate::model::{
    Bone, Clip, Form, Gaze, Grain, Grip, Join, LINK, Mark, Model, Motion, Part, Shape, Signs, Skin,
    State, Track, V3, Wave,
};
use crate::{Ramp, Ref};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

/// More would fill the card with pictures of one thing.
const MOST: u8 = 16;

/// A model as a file has it. What is not explained here is under the same name in [`Model`] and its parts.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// How many members its family has.
    #[serde(default = "one")]
    kinds: u8,
    /// For what is made of a [`crate::Nature`]: its number among its kin, and the measures all of its family share.
    #[serde(default)]
    strain: Option<(u16, Vec<(String, f32)>)>,
    /// Where something may be put on it that is no part of its build.
    #[serde(default)]
    places: Vec<PlaceDraft>,
    /// What is put there, by the name of the place: once in each that has it.
    #[serde(default)]
    pieces: Vec<(String, Piece)>,
    /// What has become of it, one after the other.
    #[serde(default)]
    wear: Vec<Wear>,
    /// Measures in which they differ, from and to.
    #[serde(default)]
    dials: Vec<(String, (f32, f32))>,
    /// Worked out in this order.
    #[serde(default)]
    lets: Vec<(String, Num)>,
    skins: Vec<Skin>,
    /// Skins that are one of these ramps, by turns.
    #[serde(default)]
    dyes: Vec<(usize, Vec<Ref<Ramp>>)>,
    #[serde(default)]
    local: Vec<usize>,
    #[serde(default)]
    bones: Vec<BoneDraft>,
    #[serde(default)]
    limbs: Vec<Limb>,
    parts: Vec<PartDraft>,
    #[serde(default)]
    marks: Vec<MarkDraft>,
    #[serde(default)]
    clips: BTreeMap<String, ClipDraft>,
    #[serde(default = "eight")]
    views: u8,
    #[serde(default)]
    front: f32,
    #[serde(default = "whole")]
    size: Num,
    /// How crooked what grows is. Its limbs are no straight pieces then but smooth boughs, each bent in its own way, that
    /// stray about so far from the straight one, as a share of their length: see `gnarl`.
    #[serde(default)]
    gnarl: Num,
    /// All of it turned about its foot, in degrees.
    #[serde(default)]
    turn: N3,
    /// All of it made wider, deeper and higher. The shapes are, not their pictures; for what stands upright.
    #[serde(default = "same")]
    stretch: N3,
    /// Its mirror image when more than 0.
    #[serde(default)]
    flip: Num,
    #[serde(default)]
    forms: BTreeMap<String, Form>,
    #[serde(default)]
    grip: Grip,
    #[serde(default)]
    states: BTreeMap<String, State>,
    #[serde(default)]
    signs: Option<Signs>,
    /// Each member has others.
    #[serde(default)]
    runes: Vec<crate::script::Rune>,
    #[serde(default)]
    square: bool,
    #[serde(default)]
    runs: bool,
    #[serde(default)]
    sunk: bool,
    #[serde(default)]
    ground: bool,
    #[serde(default)]
    ground_skins: Vec<usize>,
    #[serde(default)]
    snow: Option<f32>,
    #[serde(default)]
    underside: Option<bool>,
}

/// How often something comes, and whether at all.
macro_rules! drafts {
    ($($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident: $of:ty,)* })*) => {$(
        $(#[$doc])*
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name {
            $($(#[$attr])* $field: $of,)*
            /// So many of it, with `i` from 1 to `n`.
            #[serde(default)]
            times: Option<Num>,
            /// Left out unless more than 0, and with it all that is on it.
            #[serde(default)]
            when: Option<Num>,
        }
        impl Comes for $name {
            fn comes(&self) -> (Option<&Num>, Option<&Num>) {
                (self.times.as_ref(), self.when.as_ref())
            }
        }
    )*};
}

trait Comes {
    fn comes(&self) -> (Option<&Num>, Option<&Num>);
}

drafts! {
    /// A place on it: the middle of a front, the foot, a bough. y leads out of it, toward the one who looks.
    PlaceDraft {
        name: String,
        #[serde(default)]
        bone: Name,
        #[serde(default)]
        at: N3,
        #[serde(default)]
        turn: N3,
        /// Half the width there is: `r` in the formulas of what is put there.
        size: Num,
        /// The bone whose parts marks are painted on, if it is not the same.
        #[serde(default)]
        on: Option<Name>,
    }
    BoneDraft {
        name: Name,
        #[serde(default)]
        parent: Option<Name>,
        #[serde(default)]
        at: N3,
        #[serde(default)]
        turn: N3,
        #[serde(default)]
        swell: N3,
        #[serde(default)]
        cheat: f32,
        #[serde(default)]
        upright: bool,
        #[serde(default)]
        ends: Option<f32>,
    }
    PartDraft {
        #[serde(default)]
        bone: Name,
        skin: Num,
        shape: Shape<Num>,
        #[serde(default)]
        at: N3,
        #[serde(default)]
        turn: N3,
        #[serde(default)]
        mirror: bool,
        #[serde(default)]
        join: Join,
        #[serde(default)]
        toward: Option<Name>,
        #[serde(default)]
        and: Option<Name>,
        #[serde(default)]
        link: bool,
    }
    MarkDraft {
        #[serde(default)]
        bone: Name,
        skin: Num,
        shape: Shape<Num>,
        #[serde(default)]
        at: N3,
        #[serde(default)]
        turn: N3,
        #[serde(default)]
        mirror: bool,
        #[serde(default)]
        keep: bool,
        #[serde(default)]
        on: Option<Name>,
        #[serde(default)]
        from: u16,
        #[serde(default)]
        glint: Option<usize>,
        #[serde(default)]
        look: Option<(Gaze, usize)>,
    }
    TrackDraft {
        bone: Name,
        of: Motion,
        #[serde(default)]
        waves: Vec<WaveDraft>,
        #[serde(default)]
        keys: Vec<(f32, N3)>,
    }
}

/// Something made once for all models with a place for it. Its measures go by `r`, half the width of the place, and are
/// from the middle of it. What it is made of is its own.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Piece {
    #[serde(default)]
    lets: Vec<(String, Num)>,
    /// Its own, counted from 0. What it is put on is made of the skin `main`.
    skins: Vec<Skin>,
    #[serde(default)]
    parts: Vec<PartDraft>,
    /// Painted on whatever is at the place, or with `on: Some("own")` on the piece itself.
    #[serde(default)]
    marks: Vec<MarkDraft>,
}

/// What has become of a model, whatever it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Wear {
    /// Other colors for what has the grain of leaves, by turns,
    leaves: Vec<Ref<Ramp>>,
    /// for what has that of wood,
    wood: Vec<Ref<Ramp>>,
    /// and for all else.
    rest: Vec<Ref<Ramp>>,
    /// Nothing glows any more.
    dark: bool,
    /// Lies on top of the leaves, or of everything where there are none.
    cover: Option<Ref<Ramp>>,
    size: Num,
    /// How much further it sways. What is made small goes less than a pixel otherwise.
    sways: Num,
}
impl Default for Wear {
    fn default() -> Self {
        Self {
            leaves: Vec::new(),
            wood: Vec::new(),
            rest: Vec::new(),
            dark: false,
            cover: None,
            size: whole(),
            sways: whole(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WaveDraft {
    amount: N3,
    #[serde(default = "one")]
    turns: u8,
    #[serde(default)]
    phase: Num,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipDraft {
    seconds: f32,
    frames: u16,
    #[serde(default)]
    once: bool,
    #[serde(default)]
    above: Option<f32>,
    tracks: Vec<TrackDraft>,
    #[serde(default)]
    goals: Vec<Goal>,
}

impl From<Draft> for Model {
    fn from(draft: Draft) -> Self {
        let mut faults = Vec::new();
        if !(1..=MOST).contains(&draft.kinds) {
            faults.push(format!("kinds is 1 to {MOST}"));
        }
        let mut all: Vec<Self> = (0..draft.kinds.clamp(1, MOST))
            .map(|who| draft.member(who, &mut faults))
            .collect();
        let mut first = all.remove(0);
        faults.sort_unstable();
        faults.dedup();
        first.kin = Arc::new(all);
        first.faults = faults;
        first
    }
}

/// Where a piece goes on one member.
struct Spot {
    /// The piece's own,
    bone: String,
    /// and the one its marks are painted on.
    on: Option<String>,
    /// Its first skin among those of the member.
    first: usize,
}

impl Wear {
    fn on(&self, skins: &mut Vec<Skin>, local: &mut Vec<usize>, parts: &mut Vec<Part>) {
        let leafy = |s: &Skin| matches!(s.grain, Some(Grain::Leaves(_)));
        for (k, s) in skins.iter_mut().enumerate() {
            let own = match s.grain {
                Some(Grain::Leaves(_)) => &self.leaves,
                Some(Grain::Wood(_)) => &self.wood,
                _ => &self.rest,
            };
            if self.dark {
                s.glow = 0.0;
                s.flow = None;
            }
            // What is drawn as particles or light has no color to change.
            if !own.is_empty() && s.sheds.is_none() && !s.beams {
                s.ramp = own[k % own.len()];
                local.retain(|l| *l != k);
            }
        }
        let Some(ramp) = self.cover else { return };
        let some = parts.iter().any(|p| skins.get(p.skin).is_some_and(leafy));
        let skin = skins.len();
        skins.push(Skin {
            ramp,
            shine: 0.0,
            polish: 0.0,
            glow: 0.0,
            grain: None,
            bare: false,
            pressed: false,
            sheds: None,
            beams: false,
            sheer: 0.0,
            flow: None,
        });
        let lies = |p: &Part| {
            let own = skins.get(p.skin);
            let up = p.join != Join::Cut && !p.link;
            up && own.is_some_and(|s| {
                if some {
                    leafy(s)
                } else {
                    s.sheds.is_none() && !s.beams
                }
            })
        };
        let on: Vec<Part> = (parts.iter().filter(|p| lies(p)))
            .filter_map(|p| {
                let (shape, up) = p.shape.topped()?;
                let at = [p.at[0], p.at[1], p.at[2] + up];
                Some(Part {
                    skin,
                    shape,
                    at,
                    join: Join::Hard,
                    ..p.clone()
                })
            })
            .collect();
        parts.extend(on);
    }
}

/// One member in the making.
struct Growing<'a> {
    scope: Scope,
    bones: Vec<Bone>,
    draft: &'a Draft,
    faults: &'a mut Vec<String>,
}

impl Growing<'_> {
    fn num(&mut self, n: &Num) -> f32 {
        for name in n.names() {
            if self.scope.get(Word::key(name)).is_none() {
                self.faults.push(format!("no measure is called \"{name}\""));
            }
        }
        n.of(&self.scope)
    }

    fn three(&mut self, n: &N3) -> V3 {
        [self.num(&n[0]), self.num(&n[1]), self.num(&n[2])]
    }

    /// Does something for each of its times.
    fn each<D: Comes>(&mut self, of: &D, mut each: impl FnMut(&mut Self, &D)) {
        let (times, when) = of.comes();
        let all = times.map_or(1, |t| self.num(t).round().clamp(0.0, 64.0) as usize);
        for i in 1..=all {
            let mark = self.scope.mark();
            if times.is_some() {
                self.scope.set("i", i as f32);
                self.scope.set("n", all as f32);
            }
            if when.is_none_or(|w| self.num(w) > 0.0) {
                each(self, of);
            }
            self.scope.back(mark);
        }
    }

    /// `main` is the first skin of what a piece is put on.
    fn skin(&mut self, skin: &Num, spot: Option<&Spot>) -> usize {
        let first = spot.map_or(0.0, |s| s.first as f32);
        self.scope.set("main", -first);
        (self.num(skin) + first).max(0.0) as usize
    }

    /// Parts of the draft, or of a piece at a spot.
    fn parts(&mut self, of: &[PartDraft], spot: Option<&Spot>, out: &mut Vec<Part>) {
        for p in of {
            self.each(p, |g, p| {
                let bone = match spot {
                    Some(s) => s.bone.clone(),
                    None => match g.on(&p.bone) {
                        Some(bone) => bone,
                        None => return,
                    },
                };
                let toward = match p.toward.as_ref().map(|t| g.on(t)) {
                    Some(None) => return,
                    t => t.flatten(),
                };
                let and = match p.and.as_ref().map(|t| g.on(t)) {
                    Some(None) => return,
                    t => t.flatten(),
                };
                out.push(Part {
                    bone,
                    skin: g.skin(&p.skin, spot),
                    shape: p.shape.map(|n| g.num(n)),
                    at: g.three(&p.at),
                    turn: g.three(&p.turn),
                    mirror: p.mirror,
                    join: p.join,
                    toward,
                    and,
                    link: p.link,
                });
            });
        }
    }

    fn marks(&mut self, of: &[MarkDraft], spot: Option<&Spot>, out: &mut Vec<Mark>) {
        for m in of {
            self.each(m, |g, m| {
                let (bone, on) = match spot {
                    Some(s) if m.on.is_some() => (s.bone.clone(), None),
                    Some(s) => (s.bone.clone(), s.on.clone()),
                    None => {
                        let Some(bone) = g.on(&m.bone) else { return };
                        match m.on.as_ref().map(|t| g.on(t)) {
                            Some(None) => return,
                            t => (bone, t.flatten()),
                        }
                    }
                };
                out.push(Mark {
                    bone,
                    skin: g.skin(&m.skin, spot),
                    shape: m.shape.map(|n| g.num(n)),
                    at: g.three(&m.at),
                    turn: g.three(&m.turn),
                    mirror: m.mirror,
                    keep: m.keep,
                    on,
                    from: m.from,
                    glint: m.glint,
                    look: m.look,
                });
            });
        }
    }

    /// The bone something is on. None if this member has none of it. A name that no bone of the file could have is
    /// kept, for [`Model`] to complain about.
    fn on(&mut self, name: &Name) -> Option<String> {
        name.numbers().for_each(|n| {
            self.num(n);
        });
        let full = name.of(&self.scope);
        if full.is_empty() || full == "root" {
            return Some("root".into());
        }
        let known = self.bones.iter().any(|b| b.name == full);
        let could = self.draft.bones.iter().any(|b| b.name.fits(&full));
        (known || !could).then_some(full)
    }
}

impl Draft {
    fn member(&self, who: u8, faults: &mut Vec<String>) -> Model {
        let mut scope = Scope::default();
        // The hero of `roll` as well: see `formula`.
        scope.set("who", f32::from(who));
        scope.set("kinds", f32::from(self.kinds));
        let mut luck = f32::from(who);
        if let Some((number, given)) = &self.strain {
            luck += f32::from(*number + 1) * f32::from(MOST);
            scope.put(crate::formula::LUCK, luck);
            given.iter().for_each(|(name, v)| scope.set(name, *v));
        }
        for (name, (from, to)) in &self.dials {
            let at = spread(name, luck - f32::from(who), who, self.kinds.max(1));
            scope.set(name, from + (to - from) * at);
        }
        let mut g = Growing {
            scope,
            bones: Vec::new(),
            draft: self,
            faults,
        };
        for (name, n) in &self.lets {
            let v = g.num(n);
            g.scope.set(name, v);
        }

        for b in &self.bones {
            g.each(b, |g, b| {
                let parent = match &b.parent {
                    None => None,
                    Some(p) => match g.on(p) {
                        Some(p) => Some(p),
                        None => return,
                    },
                };
                let bone = Bone {
                    name: b.name.of(&g.scope),
                    parent,
                    at: g.three(&b.at),
                    turn: g.three(&b.turn),
                    swell: g.three(&b.swell),
                    cheat: b.cheat,
                    upright: b.upright,
                    ends: b.ends,
                };
                g.bones.push(bone);
            });
        }
        let (mut parts, mut marks) = (Vec::new(), Vec::new());
        g.parts(&self.parts, None, &mut parts);
        g.marks(&self.marks, None, &mut marks);
        let mut skins = self.skins.clone();
        for (skin, ramps) in &self.dyes {
            match (skins.get_mut(*skin), ramps.len()) {
                (Some(s), 1..) => s.ramp = ramps[(usize::from(who) + skin) % ramps.len()],
                _ => g
                    .faults
                    .push(format!("dyes: no skin {skin}, or nothing to dye it")),
            }
        }
        let crooked = g.num(&self.gnarl);
        if crooked > 0.0 {
            crate::gnarl::gnarl(&g.bones, &skins, &mut parts, &mut marks, crooked, luck);
        }
        let mut local = self.local.clone();
        let (mut size, mut sways) = (g.num(&self.size), 1.0);
        for w in &self.wear {
            size *= g.num(&w.size);
            sways *= g.num(&w.sways);
            w.on(&mut skins, &mut local, &mut parts);
        }
        for (name, piece) in &self.pieces {
            let first = skins.len();
            skins.extend(piece.skins.iter().cloned());
            for place in self.places.iter().filter(|p| p.name == *name) {
                g.each(place, |g, place| {
                    let own = g.bones.len();
                    let at = Spot {
                        bone: format!("{name}-{own}"),
                        on: g.on(place.on.as_ref().unwrap_or(&place.bone)),
                        first,
                    };
                    let (Some(parent), Some(_)) = (g.on(&place.bone), &at.on) else {
                        return;
                    };
                    let bone = Bone {
                        name: at.bone.clone(),
                        parent: (parent != "root").then_some(parent),
                        at: g.three(&place.at),
                        turn: g.three(&place.turn),
                        ..Bone::default()
                    };
                    g.bones.push(bone);
                    let r = g.num(&place.size);
                    g.scope.set("r", r);
                    for (name, n) in &piece.lets {
                        let v = g.num(n);
                        g.scope.set(name, v);
                    }
                    g.parts(&piece.parts, Some(&at), &mut parts);
                    g.marks(&piece.marks, Some(&at), &mut marks);
                });
            }
        }
        let flows = self.skins.iter().any(|s| s.flow.is_some());
        let mut clips = BTreeMap::new();
        for (name, c) in &self.clips {
            let mut tracks = Vec::new();
            for t in &c.tracks {
                g.each(t, |g, t| {
                    let Some(bone) = g.on(&t.bone) else { return };
                    let far = if name == "idle" { sways } else { 1.0 };
                    let waves = t.waves.iter().map(|w| Wave {
                        amount: g.three(&w.amount).map(|a| a * far),
                        turns: w.turns,
                        phase: g.num(&w.phase),
                    });
                    let waves = waves.collect();
                    let keys = t.keys.iter().map(|(at, v)| (*at, g.three(v))).collect();
                    tracks.push(Track {
                        bone,
                        of: t.of,
                        waves,
                        keys,
                    });
                });
            }
            // One that has none of what a clip moves has no such clip: it stands still, or has no lid to open.
            if tracks.is_empty()
                && c.goals.is_empty()
                && !c.tracks.is_empty()
                && (name == "idle" || !flows)
            {
                continue;
            }
            clips.insert(
                name.clone(),
                Clip {
                    seconds: c.seconds,
                    frames: c.frames,
                    once: c.once,
                    above: c.above,
                    tracks,
                    goals: c.goals.clone(),
                    loose: false,
                },
            );
        }
        // Nor is it ever in a state that those clips show. A clip that no member has stays named, to be complained of.
        let lost = |c: &Option<String>| {
            let named = c.as_ref();
            named.is_some_and(|c| self.clips.contains_key(c) && !clips.contains_key(c))
        };
        let mut states = self.states.clone();
        states.retain(|_, s| !lost(&s.enters) && !lost(&s.stays));
        for s in states.values_mut().filter(|s| lost(&s.leaves)) {
            s.leaves = None;
        }
        // What does not move needs no clip to say so.
        clips.entry("idle".into()).or_insert_with(Clip::still);

        let turn = g.three(&self.turn);
        let (stretch, flip) = (g.three(&self.stretch), g.num(&self.flip) > 0.0);
        let mut model = Model {
            skins,
            local,
            bones: g.bones,
            limbs: self.limbs.clone(),
            parts,
            marks,
            clips,
            views: self.views,
            front: self.front,
            size,
            forms: self.forms.clone(),
            grip: self.grip.clone(),
            states,
            signs: self.signs.clone(),
            runes: self.runes.iter().map(|r| r.of_member(who)).collect(),
            square: self.square,
            runs: self.runs,
            sunk: self.sunk,
            ground: self.ground,
            ground_skins: self.ground_skins.clone(),
            snow: self.snow,
            underside: self.underside,
            kin: Arc::default(),
            faults: Vec::new(),
        };
        if !model.runes.is_empty() && (flip || stretch != [1.0; 3] || turn != [0.0; 3]) {
            faults.push("runes are for models that are not turned, stretched or flipped".into());
        }
        if stretch != [1.0; 3] {
            model.stretch(stretch);
        }
        if flip {
            model.mirror();
        }
        if turn != [0.0; 3] {
            model.turn(turn);
        }
        model
    }
}

/// Where on a dial a member is, 0 to 1: each has a stretch of it to itself, in another order for each dial.
fn spread(name: &str, strain: f32, who: u8, of: u8) -> f32 {
    let key = Word::key(name) as u32 as f32;
    let place = |w: u8| crate::formula::chance(strain + f32::from(w), key, 1.0);
    let own = place(who);
    let before = (0..of).filter(|w| (place(*w), *w) < (own, who)).count();
    let within = crate::formula::chance(strain + f32::from(who), key, 2.0);
    (before as f32 + within) / f32::from(of)
}

/// Degrees about x, then y, then z.
pub(crate) fn turned(v: V3, by: V3) -> V3 {
    let round = |a: f32, b: f32, d: f32| {
        let (s, c) = (libm::sinf(d.to_radians()), libm::cosf(d.to_radians()));
        (a * c - b * s, a * s + b * c)
    };
    let [mut x, mut y, mut z] = v;
    (y, z) = round(y, z, by[0]);
    (z, x) = round(z, x, by[1]);
    (x, y) = round(x, y, by[2]);
    [x, y, z]
}

impl Model {
    /// Its family: itself and its [`Model::kin`].
    pub fn family(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(self.kin.iter())
    }

    /// One of its family, by any number.
    pub fn member(&self, n: usize) -> &Self {
        n.checked_rem(self.kin.len() + 1)
            .and_then(|n| n.checked_sub(1))
            .map_or(self, |n| &self.kin[n])
    }

    /// Whether it stands still, and one drawing of it is enough.
    pub fn is_still(&self) -> bool {
        let still = |c: &Clip| !c.moves();
        self.clips.get("idle").is_none_or(still) && self.skins.iter().all(|s| s.flow.is_none())
    }

    fn stretch(&mut self, by: V3) {
        let far = |v: &mut V3| (0..3).for_each(|k| v[k] *= by[k]);
        // How much longer each side of a turned shape gets.
        let own = |turn: V3| -> V3 {
            std::array::from_fn(|k| {
                let mut side = [0.0; 3];
                side[k] = 1.0;
                let mut v = turned(side, turn);
                far(&mut v);
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
        };
        for b in &mut self.bones {
            far(&mut b.at);
        }
        for p in &mut self.parts {
            far(&mut p.at);
            p.shape = p.shape.stretched(own(p.turn));
        }
        for m in &mut self.marks {
            far(&mut m.at);
            m.shape = m.shape.stretched(own(m.turn));
        }
        for g in self.clips.values_mut().flat_map(|c| &mut c.goals) {
            g.places().for_each(far);
        }
        for t in self.clips.values_mut().flat_map(|c| &mut c.tracks) {
            if t.of == Motion::Move {
                t.waves.iter_mut().for_each(|w| far(&mut w.amount));
                t.keys.iter_mut().for_each(|k| far(&mut k.1));
            }
        }
    }

    fn mirror(&mut self) {
        let across = |v: &mut V3| v[0] = -v[0];
        let turn = |v: &mut V3| (v[1], v[2]) = (-v[1], -v[2]);
        for b in &mut self.bones {
            across(&mut b.at);
            turn(&mut b.turn);
        }
        for p in &mut self.parts {
            across(&mut p.at);
            turn(&mut p.turn);
            p.shape = p.shape.across();
        }
        for m in &mut self.marks {
            across(&mut m.at);
            turn(&mut m.turn);
            m.shape = m.shape.across();
        }
        self.limbs.iter_mut().for_each(Limb::mirror);
        for g in self.clips.values_mut().flat_map(|c| &mut c.goals) {
            g.mirror();
        }
        for t in self.clips.values_mut().flat_map(|c| &mut c.tracks) {
            // Waves stay as they are: the wind comes from the same side for all.
            match t.of {
                Motion::Move | Motion::Tread => t.keys.iter_mut().for_each(|k| across(&mut k.1)),
                Motion::Turn => t.keys.iter_mut().for_each(|k| turn(&mut k.1)),
                Motion::Swell => {}
            }
        }
    }

    /// Puts all of it on one more bone.
    fn turn(&mut self, turn: V3) {
        let below = |n: &mut String| {
            if n == "root" {
                WHOLE.clone_into(n);
            }
        };
        for b in &mut self.bones {
            below(b.parent.get_or_insert_with(|| "root".into()));
        }
        for p in self.parts.iter_mut().filter(|p| !p.link && p.bone != LINK) {
            below(&mut p.bone);
        }
        self.marks.iter_mut().for_each(|m| below(&mut m.bone));
        for t in self.clips.values_mut().flat_map(|c| &mut c.tracks) {
            below(&mut t.bone);
        }
        for g in self.clips.values_mut().flat_map(|c| &mut c.goals) {
            g.names().for_each(below);
        }
        self.bones.insert(
            0,
            Bone {
                name: WHOLE.into(),
                turn,
                ..Bone::default()
            },
        );
    }
}

/// The bone that turns all of a member.
const WHOLE: &str = "whole";

impl Shape {
    /// What lies on top of it, and how much higher that is. Nothing stays on a blade.
    fn topped(self) -> Option<(Self, f32)> {
        Some(match self {
            Self::Ball(r) => (Self::Egg([r * 0.88, r * 0.92, r * 0.6]), r * 0.5),
            Self::Egg([x, y, z]) => (Self::Egg([x * 0.88, y * 0.92, z * 0.6]), z * 0.5),
            Self::Box([x, y, z], round) => {
                let high = (z * 0.5).min(0.05);
                (
                    Self::Box([x * 0.96, y * 0.96, high], round.min(high)),
                    z - high * 0.4,
                )
            }
            Self::Drum { r, half, round } => {
                let high = (half * 0.5).min(0.05);
                let own = Self::Drum {
                    r: r * 0.96,
                    half: high,
                    round: round.min(high),
                };
                (own, half - high * 0.4)
            }
            Self::Limb { to, from_r, to_r } => (
                Self::Limb {
                    to,
                    from_r: from_r * 0.8,
                    to_r: to_r * 0.8,
                },
                from_r.min(to_r) * 0.5,
            ),
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => (
                Self::Bough {
                    to,
                    bow,
                    sway,
                    from_r: from_r * 0.8,
                    to_r: to_r * 0.8,
                },
                from_r.min(to_r) * 0.5,
            ),
            _ => return None,
        })
    }

    /// Longer along each of its own axes.
    fn stretched(self, by: V3) -> Self {
        let round = (by[0] + by[1]) * 0.5;
        let least = by[0].min(by[1]).min(by[2]);
        let far = |v: V3| std::array::from_fn(|k| v[k] * by[k]);
        // By the sides that a limb does not run along.
        let thicker = |to: V3| {
            let long = to.iter().map(|c| c * c).sum::<f32>().max(1e-9);
            let sides = (0..3).map(|k| by[k] * (1.0 - to[k] * to[k] / long));
            sides.sum::<f32>() * 0.5
        };
        match self {
            Self::Ball(r) => Self::Egg(far([r; 3])),
            Self::Egg(half) => Self::Egg(far(half)),
            Self::Box(half, r) => Self::Box(far(half), r * least),
            Self::Limb { to, from_r, to_r } => {
                let to = far(to);
                let thick = thicker(to);
                Self::Limb {
                    to,
                    from_r: from_r * thick,
                    to_r: to_r * thick,
                }
            }
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => {
                let to = far(to);
                let thick = thicker(to);
                Self::Bough {
                    to,
                    bow: far(bow),
                    sway: far(sway),
                    from_r: from_r * thick,
                    to_r: to_r * thick,
                }
            }
            Self::Drum { r, half, round: e } => Self::Drum {
                r: r * round,
                half: half * by[2],
                round: e * least,
            },
            Self::Cone { base, tip, height } => Self::Cone {
                base: base * round,
                tip: tip * round,
                height: height * by[2],
            },
            Self::Ring { r, tube } => Self::Ring {
                r: r * round,
                tube: tube * least,
            },
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => Self::Blade {
                half: half * by[0],
                length: length * by[2],
                thick,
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
                foot: foot * round,
                wide: wide * round,
                at,
                height: height * by[2],
                tip: [tip[0] * by[0], tip[1] * by[1]],
                cut,
                uneven,
            },
            Self::Web { a, b, thick, sag } => Self::Web {
                a: far(a),
                b: far(b),
                thick,
                sag,
            },
        }
    }
}

const fn one() -> u8 {
    1
}
const fn eight() -> u8 {
    8
}
const fn whole() -> Num {
    Num::Is(1.0)
}
const fn same() -> N3 {
    [Num::Is(1.0), Num::Is(1.0), Num::Is(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Model {
        ron::from_str(text).unwrap()
    }

    const TWIGS: &str = r#"(
        kinds: 6,
        dials: [("tall", (1, 2))],
        lets: [("many", "1 + who % 3")],
        skins: [], views: 1,
        bones: [
            (name: "stem", at: (0, 0, "tall")),
            (name: "twig{i}", parent: Some("stem"), times: Some("many"), at: ("roll(-1, 1, 1)", 0, 0)),
            (name: "bud", parent: Some("twig3")),
        ],
        parts: [
            (bone: "twig{i}", times: Some("3"), skin: 0, shape: Ball("0.1 * i")),
            (bone: "bud", skin: 0, shape: Ball(0.1)),
        ],
        flip: "who > 2",
    )"#;

    #[test]
    fn a_family_differs_and_is_the_same_each_time() {
        let (one, again) = (read(TWIGS), read(TWIGS));
        assert_eq!(one.family().count(), 6);
        assert!(one.faults.is_empty(), "{:?}", one.faults);
        let of = |m: &Model| m.family().map(|m| m.bones[0].at[2]).collect::<Vec<_>>();
        assert_eq!(of(&one), of(&again));
        let mut tall = of(&one);
        tall.sort_by(f32::total_cmp);
        // Each has its own sixth of the dial.
        for (k, t) in tall.iter().enumerate() {
            let from = 1.0 + k as f32 / 6.0;
            assert!((from..=from + 1.0 / 6.0).contains(t), "{tall:?}");
        }
        assert_eq!(one.member(6).bones[0].at, one.bones[0].at);
    }

    #[test]
    fn what_is_on_a_missing_bone_is_missing() {
        for m in read(TWIGS).family() {
            let twigs = m
                .bones
                .iter()
                .filter(|b| b.name.starts_with("twig"))
                .count();
            let bud = usize::from(twigs == 3);
            assert_eq!(m.bones.len(), 1 + twigs + bud);
            assert_eq!(m.parts.len(), twigs + bud);
        }
    }

    #[test]
    fn one_without_a_lid_cannot_be_opened() {
        let text = |state: &str| {
            format!(
                r#"(
                    kinds: 4, skins: [], parts: [], views: 1,
                    bones: [(name: "lid", when: Some("who % 2"))],
                    clips: {{"open": (seconds: 1, frames: 2, once: true, tracks: [
                        (bone: "lid", of: Turn, keys: [(0, (0, 0, 0)), (1, (90, 0, 0))]),
                    ])}},
                    states: {{"set": (enters: Some("{state}"))}},
                )"#
            )
        };
        for m in read(&text("open")).family() {
            let lid = !m.bones.is_empty();
            assert_eq!(m.clips.contains_key("open"), lid);
            assert_eq!(m.states.contains_key("set"), lid);
        }
        // A clip that nobody has is still named, for the model to complain about.
        let all = read(&text("opne"));
        assert!(all.family().all(|m| m.states.contains_key("set")));
    }

    #[test]
    fn what_no_measure_is_called_is_told() {
        let m = read(
            r#"(skins: [], views: 1, parts: [(skin: 0, shape: Ball("0.1 * tlal"))], size: "who + 1")"#,
        );
        assert_eq!(m.faults, ["no measure is called \"tlal\""]);
    }

    #[test]
    fn without_an_idle_it_is_still() {
        let still = read("(skins: [], parts: [])");
        assert!(still.is_still() && still.clips["idle"].frames == 1);
        let moves = read(
            r#"(skins: [], parts: [], clips: {"idle": (seconds: 1, frames: 4, tracks: [(bone: "root", of: Move)])})"#,
        );
        assert!(!moves.is_still());
    }

    #[test]
    fn a_stretched_shape_grows_along_the_way_it_lies() {
        let m = read(
            r#"(skins: [], stretch: (1, 1, 2), parts: [(skin: 0, shape: Egg((0.1, 0.1, 0.1)), at: (1, 0, 1), turn: (0, 90, 0))])"#,
        );
        assert_eq!(m.parts[0].at, [1.0, 0.0, 2.0]);
        let Shape::Egg(h) = m.parts[0].shape else {
            panic!()
        };
        assert!(
            (h[0] - 0.2).abs() < 1e-4 && (h[2] - 0.1).abs() < 1e-4,
            "{h:?}"
        );
    }

    #[test]
    fn a_crystal_needs_few_words_and_is_mirrored_whole() {
        let m = read(
            r#"(kinds: 2, skins: [], views: 1, flip: "who > 0", parts: [
                (skin: 0, times: Some("2"), shape: Crystal(sides: 6, foot: 0.1, wide: "0.1 * i", at: 0.5, height: 1, tip: (0.2, 0.1), uneven: 0.5)),
            ])"#,
        );
        assert!(m.faults.is_empty(), "{:?}", m.faults);
        let of = |who: usize| {
            m.member(who)
                .parts
                .iter()
                .map(|p| match p.shape {
                    Shape::Crystal {
                        wide,
                        tip,
                        cut,
                        uneven,
                        ..
                    } => (wide, tip, cut, uneven),
                    _ => panic!("still a crystal"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of(0),
            [(0.1, [0.2, 0.1], 0.0, 0.5), (0.2, [0.2, 0.1], 0.0, 0.5)]
        );
        assert_eq!(
            of(1),
            [(0.1, [-0.2, 0.1], 0.0, -0.5), (0.2, [-0.2, 0.1], 0.0, -0.5)]
        );
    }

    #[test]
    fn a_larger_crystal_has_the_same_sides_and_shares() {
        let small = Shape::Crystal {
            sides: 6.0,
            foot: 0.1,
            wide: 0.2,
            at: 0.5,
            height: 1.0,
            tip: [0.1, 0.0],
            cut: 0.25,
            uneven: 0.5,
        };
        let large = Shape::Crystal {
            sides: 6.0,
            foot: 0.2,
            wide: 0.4,
            at: 0.5,
            height: 2.0,
            tip: [0.2, 0.0],
            cut: 0.25,
            uneven: 0.5,
        };
        assert_eq!(format!("{:?}", small.times(2.0)), format!("{large:?}"));
    }

    #[test]
    fn what_no_crystal_can_be_is_told() {
        let told = |what: &str| {
            let m = read(&format!(
                "(skins: [], views: 1, parts: [(skin: 0, shape: Crystal({what}))])"
            ));
            let mut out = Vec::new();
            crate::Kind::problems(&m, &mut out);
            out.iter().filter(|p| p.contains("crystal")).count()
        };
        assert_eq!(
            told("sides: 6, foot: 0.1, wide: 0.2, at: 0.5, height: 1"),
            0
        );
        for bad in [
            "sides: 2, foot: 0.1, wide: 0.2, at: 0.5, height: 1",
            "sides: 6, foot: 0.1, wide: 0, at: 0.5, height: 1",
            "sides: 6, foot: 0.1, wide: 0.2, at: 1.5, height: 1",
            "sides: 6, foot: 0.1, wide: 0.2, at: 0.5, height: 1, cut: 1",
            "sides: 6, foot: 0.1, wide: 0.2, at: 0.5, height: 1, tip: (2, 0)",
        ] {
            assert_eq!(told(bad), 1, "{bad}");
        }
    }
}
