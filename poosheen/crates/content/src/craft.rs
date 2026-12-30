//! Puts items together from their craft, pieces and stuffs: see [`crate::item`].
//!
//! It happens while content is read, and what comes of it are models like any other, so nothing that draws, wears or
//! lists things has to know. The same name gives the same looks. The looks of one item are dealt, not drawn: what
//! one has already is less likely for the next, and dials are spread, so that they differ.

use crate::creature::{Fit, MarkSketch, PartSketch, Sketch, SkinSketch, Socket};
use crate::formula::{Name, Num, Scope, Word};
use crate::item::{Craft, Make, Piece, Stuff, Trait, Used};
use crate::model::{Bone, Clip, Flow, Form, Grip, Join, Mark, Model, Motion, Part, Shape, Skin};
use crate::model::{Track, V3};
use crate::words::Words;
use crate::{Content, Kind, Light, Ramp, Ref, Set, Thing};
use core_::Rng;
use std::collections::BTreeMap;

/// Before the names of grown models. No file name begins with it, and it sorts behind all that do.
const GROWN: char = '~';
/// The bone that is the whole item, turned as it lies.
const ITEM: &str = "item";
const GLINT: &str = "glint";
/// An item lies still, and light catches on it once in this many seconds.
const SECONDS: f32 = 5.0;
const FRAMES: u16 = 20;
const LOOKS: u8 = 3;
/// How much of its likelihood an entry keeps for the next look.
const DEALT: f64 = 0.15;
/// A stone in a setting on a guard is as deep as it goes.
const DEEP: usize = 4;

impl Content {
    /// Gives looks to every item without a model.
    pub(crate) fn craft(&mut self, problems: &mut Vec<String>) {
        let all: Vec<Ref<Thing>> = self.things.iter().map(|(r, ..)| r).collect();
        for r in all {
            let thing = &self.things[r];
            let Some(item) = thing.item.as_ref() else {
                continue;
            };
            if !thing.models.is_empty() && item.make.is_none() {
                continue;
            }
            let name = self.things.name(r).to_owned();
            let made = looks(self, &name, thing);
            let mut own = Vec::new();
            let mut of = Vec::new();
            let (mut light, mut craft) = (None, None);
            for (i, look) in made.into_iter().enumerate() {
                match look {
                    Ok(l) => {
                        l.model.problems(&mut own);
                        light = light.or(l.light);
                        craft = Some(l.craft);
                        let m = self.models.push(format!("{GROWN}{name}-{i:02}"), l.model);
                        self.things[r].models.push((m, 1.0));
                        of.push((m, l.used));
                    }
                    Err(e) => own.push(e),
                }
            }
            own.sort();
            own.dedup();
            problems.extend(
                own.into_iter()
                    .map(|p| format!("things/{name}.ron, made: {p}")),
            );
            let thing = &mut self.things[r];
            thing.light = thing.light.or(light);
            if let Some(item) = &mut thing.item {
                let make = item.make.get_or_insert_default();
                make.craft = craft;
                make.of = of;
            }
        }
    }

    /// Items nobody has, each of another craft, to show an entry that no item is made with: a craft, a piece, a stuff,
    /// or what a word does to all of them. Their name is that of the craft.
    pub fn samples(&self, folder: &str, entry: u16, many: usize) -> Vec<(Ref<Craft>, Model)> {
        let mut make = Make::default();
        let mut words = Words::default();
        let mut leans: Vec<(u64, f32)> = Vec::new();
        let mut lent = Vec::new();
        let suit = |words: &mut Words, fit: &Fit| {
            words.all(&fit.needs);
            words.all(&fit.only[..fit.only.len().min(1)]);
        };
        // Pieces that show it, should no craft come to it by itself.
        let mut shown: Vec<Ref<Piece>> = Vec::new();
        match folder {
            Craft::FOLDER => lent.push((Craft::FOLDER, entry)),
            Piece::FOLDER => {
                let r = Ref::new(entry);
                suit(&mut words, &self.pieces[r].fit);
                make.pieces.push((self.pieces[r].slot.clone(), vec![r]));
            }
            Stuff::FOLDER => {
                let r = Ref::new(entry);
                suit(&mut words, &self.stuffs[r].fit);
                let plays = &self.stuffs[r].plays;
                make.stuffs
                    .extend(plays.iter().map(|w| (w.clone(), vec![r])));
                let pieces = self.pieces.iter();
                shown.extend(pieces.filter(|p| p.2.sketch.wears(plays)).map(|p| p.0));
            }
            Trait::FOLDER => {
                let t = &self.traits[Ref::new(entry)];
                words.all(&t.words);
                leans.extend(t.leans.iter().map(|l| (l.0.key, l.1)));
                lent.push((Trait::FOLDER, entry));
            }
            _ => return Vec::new(),
        }
        let mut makes = vec![(make, words)];
        for r in shown {
            let (mut make, mut words) = makes[0].clone();
            let (piece, stuff) = (&self.pieces[r], &self.stuffs[Ref::new(entry)]);
            suit(&mut words, &piece.fit);
            make.pieces.push((piece.slot.clone(), vec![r]));
            makes.push((make.clone(), words.clone()));
            // It may be there only on what has a word: verdigris on copper.
            let whens = piece.sketch.worn(&stuff.plays).flatten();
            for name in whens.flat_map(Num::names) {
                let shuns = |f: &Fit| f.never.iter().any(|w| w.text == *name);
                let dial = piece.sketch.dials.iter().any(|d| d.0 == *name);
                if dial || shuns(&stuff.fit) || shuns(&piece.fit) {
                    continue;
                }
                let mut words = words.clone();
                words.add(name);
                makes.push((make.clone(), words));
            }
        }
        let mut out: Vec<(Ref<Craft>, Model)> = Vec::new();
        for (make, words) in &makes {
            if !out.is_empty() {
                break;
            }
            for (r, name, craft) in self.crafts.iter() {
                if out.len() >= many {
                    break;
                }
                if folder == Craft::FOLDER && r.index != entry {
                    continue;
                }
                let mut words = words.clone();
                words.all(&craft.fit.needs);
                words.all(&craft.words);
                let rng = Rng::new(0x5a3e).fork(name);
                let look = |words: &Words| {
                    let mut dealt = Dealt::new();
                    // What hangs on something else may need another try.
                    (0..LOOKS).find_map(|look| {
                        let of = (look, LOOKS);
                        let made = bench(self, craft, make, words, &leans, rng, of, &mut dealt);
                        let (model, used) = made.ok()?;
                        let mut used = used.iter().chain(&lent);
                        used.any(|u| *u == (folder, entry)).then_some(model)
                    })
                };
                // A cake is made as a pie is, but of other things.
                let found = match craft.fit.only.is_empty() {
                    true => look(&words),
                    false => craft.fit.only.iter().find_map(|w| {
                        let mut words = words.clone();
                        words.put(w.key);
                        look(&words)
                    }),
                };
                out.extend(found.map(|m| (r, m)));
            }
        }
        out
    }
}

struct Look {
    craft: Ref<Craft>,
    model: Model,
    light: Option<Light>,
    used: Used,
}

/// What looks of one item have used up so far.
type Dealt = BTreeMap<(String, u16), u32>;

fn split(t: &str) -> Vec<String> {
    let parts = t.split(|c: char| !c.is_alphanumeric());
    parts
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The words of its name and of its file's, each by itself, the last first: that says what it is.
pub fn names(name: &str, thing: &Thing) -> Vec<Words> {
    let named = split(&thing.name).into_iter().rev();
    let named = named.chain(split(name).into_iter().rev()).map(|w| {
        let mut one = Words::default();
        one.add(&w);
        one
    });
    named.collect()
}

/// All words an item has, and the traits they bring.
pub fn gather(content: &Content, name: &str, thing: &Thing) -> (Words, Vec<Ref<Trait>>) {
    let mut words = Words::default();
    let item = thing.item.as_ref();
    let grants = item.iter().flat_map(|i| &i.grants);
    let said = thing.tags.iter().map(|t| t.0.as_str());
    let said = said.chain(grants.map(|a| content.abilities.name(*a)));
    for w in said.chain([name, &thing.name]) {
        words.add(w);
        split(w).iter().for_each(|w| words.add(w));
    }
    if let Some(make) = item.and_then(|i| i.make.as_ref()) {
        words.all(&make.words);
    }
    let mut told: Vec<Ref<Trait>> = Vec::new();
    // What one adds may bring another.
    while let Some((r, _, t)) = content
        .traits
        .iter()
        .find(|(r, _, t)| !told.contains(r) && t.of.iter().any(|w| words.has(w)))
    {
        words.all(&t.words);
        told.push(r);
    }
    (words, told)
}

fn looks(content: &Content, name: &str, thing: &Thing) -> Vec<Result<Look, String>> {
    let none = Make::default();
    let item = thing.item.as_ref();
    let make = item.and_then(|i| i.make.as_ref()).unwrap_or(&none);
    let (mut words, told) = gather(content, name, thing);
    let traits: Vec<_> = told.iter().map(|t| (Trait::FOLDER, t.index)).collect();
    let told = told.iter().map(|t| &content.traits[*t]);
    let light = told.clone().find_map(|t| t.light);
    let mut leans: Vec<_> = told
        .flat_map(|t| t.leans.iter().map(|l| (l.0.key, l.1)))
        .collect();
    leans.extend(make.leans.iter().map(|l| (l.0.key, l.1)));

    let rng = Rng::new(0x17e3).fork(name);
    let mut dealt = Dealt::new();
    // What a thing is, its name says last: a cherry pie is a pie, and a pot of hot soup is soup. Then its other words.
    let named = names(name, thing);
    let last = named.len();
    let named = named.into_iter();
    let craft = make.craft.or_else(|| {
        named
            .chain([words.clone()])
            .enumerate()
            .find_map(|(i, words)| {
                let mut rng = rng.fork("craft");
                let mut none = Dealt::new();
                deal(&content.crafts, &words, &mut rng, "", &mut none, |_, c| {
                    // One that takes anything waits until all has been said.
                    (i == last || !c.fit.only.is_empty()).then_some(&c.fit)
                })
            })
    });
    let Some(chosen) = craft else {
        return vec![Err("no craft suits it".into())];
    };
    let craft = &content.crafts[chosen];
    words.all(&craft.words);
    let many = if make.looks == 0 { LOOKS } else { make.looks };
    (0..many)
        .map(|look| {
            let of = (look, many);
            let made = bench(content, craft, make, &words, &leans, rng, of, &mut dealt);
            made.map(|(model, mut used)| {
                used.push((Craft::FOLDER, chosen.index));
                used.extend(&traits);
                Look {
                    craft: chosen,
                    model,
                    light,
                    used,
                }
            })
        })
        .collect()
}

type Made = (Model, Used);

/// One look of so many, with the pieces and stuffs that went into it.
fn bench(
    content: &Content,
    craft: &Craft,
    make: &Make,
    words: &Words,
    leans: &[(u64, f32)],
    rng: Rng,
    (look, looks): (u8, u8),
    dealt: &mut Dealt,
) -> Result<Made, String> {
    let mut bench = Bench {
        content,
        make,
        words: words.clone(),
        leans,
        rng,
        look: u64::from(look),
        looks: u64::from(looks),
        dealt,
        scope: Scope::default(),
        model: Model {
            front: craft.front,
            views: 1,
            ..Model::default()
        },
        skins: Vec::new(),
        roles: Vec::new(),
        tracks: Vec::new(),
        used: Vec::new(),
        missing: None,
    };
    bench.build(craft);
    match bench.missing {
        Some(m) => Err(m),
        None => Ok((bench.model, bench.used)),
    }
}

/// One of a set by how well it fits, and by how often it was dealt in this place before.
fn deal<T: Kind>(
    set: &Set<T>,
    words: &Words,
    rng: &mut Rng,
    place: &str,
    dealt: &mut Dealt,
    fit: impl Fn(Ref<T>, &T) -> Option<&crate::creature::Fit>,
) -> Option<Ref<T>> {
    let all: Vec<(Ref<T>, f64)> = set
        .iter()
        .filter_map(|(r, _, e)| {
            let had = dealt.get(&(place.to_owned(), r.index)).copied();
            let left = libm::pow(DEALT, f64::from(had.unwrap_or(0)));
            Some((r, words.weigh(fit(r, e)?) * left))
        })
        .collect();
    let r = all[rng.weighted(all.iter().map(|w| w.1))?].0;
    *dealt.entry((place.to_owned(), r.index)).or_default() += 1;
    Some(r)
}

/// Where a sketch goes.
#[derive(Clone, Copy)]
struct Place<'p> {
    prefix: &'p str,
    /// The bone it is fixed to, and its own.
    on: &'p str,
    joint: &'p str,
    /// Where its joint is on that bone.
    at: V3,
    scale: f32,
}

/// An item in the making.
struct Bench<'a> {
    content: &'a Content,
    make: &'a Make,
    words: Words,
    leans: &'a [(u64, f32)],
    rng: Rng,
    look: u64,
    looks: u64,
    dealt: &'a mut Dealt,
    scope: Scope,
    model: Model,
    /// By where it is written and its name.
    skins: Vec<(usize, u64, usize)>,
    /// What plays each part.
    roles: Vec<(u64, &'a Stuff)>,
    tracks: Vec<Track>,
    used: Used,
    missing: Option<String>,
}

fn three(n: &[Num; 3], s: &Scope) -> V3 {
    [n[0].of(s), n[1].of(s), n[2].of(s)]
}

fn count(n: Option<&Num>, scope: &Scope) -> usize {
    n.map_or(1, |n| n.of(scope).round().clamp(0.0, 64.0) as usize)
}

impl<'a> Bench<'a> {
    fn stream(&self, what: &str) -> Rng {
        self.rng.fork(what).nth(self.look)
    }

    fn build(&mut self, craft: &'a Craft) {
        for name in ["fine", "age"] {
            let v = self.dial(name, (0.0, 1.0), "");
            self.scope.set(name, v.clamp(0.0, 1.0));
            let word = match (name, v) {
                ("fine", v) if v > 0.66 => "fine",
                ("fine", v) if v < 0.25 => "poor",
                ("age", v) if v > 0.66 => "old",
                ("age", v) if v < 0.25 => "new",
                _ => continue,
            };
            // `fine` is a dial first, and stays one in formulas.
            self.words.add(word);
        }
        self.known();
        self.model.size = self.dial("size", craft.size, "");
        self.model.bones.push(Bone {
            name: ITEM.into(),
            turn: craft.lies,
            ..Bone::default()
        });
        let place = Place {
            prefix: "",
            on: ITEM,
            joint: ITEM,
            at: [0.0; 3],
            scale: 1.0,
        };
        self.sketch(&craft.sketch, place, "", 0);
        self.tracks(&craft.tracks, place);
        self.rest();
        self.glint(craft);
        let (fine, age) = (self.scope.get(FINE), self.scope.get(AGE));
        self.weather(fine.unwrap_or(0.5), age.unwrap_or(0.5));
        self.model.grip = Grip {
            at: three(&craft.hold.at, &self.scope),
            turn: craft.hold.turn,
            upright: craft.hold.upright,
            floats: Some(ITEM.into()),
        };
        if craft.hold.size != 1.0 {
            let form = Form {
                size: craft.hold.size,
                bones: Vec::new(),
            };
            self.model.forms.insert("worn".into(), form);
        }
        let idle = Clip {
            seconds: SECONDS,
            frames: FRAMES,
            once: false,
            above: None,
            tracks: std::mem::take(&mut self.tracks),
            goals: Vec::new(),
            loose: false,
        };
        self.model.clips.insert("idle".into(), idle);
    }

    /// Words count as 1 in formulas.
    fn known(&mut self) {
        for k in self.words.keys() {
            if *k != FINE && *k != AGE {
                self.scope.put(*k, 1.0);
            }
        }
    }

    /// Puts it on the ground, its middle over the middle of the tile.
    fn rest(&mut self) {
        let down = reach(&self.model, [0.0, 0.0, -1.0]);
        let (left, right) = (
            reach(&self.model, [-1.0, 0.0, 0.0]),
            reach(&self.model, [1.0, 0.0, 0.0]),
        );
        self.model.bones[0].at = [(left - right) * 0.5, 0.0, down];
    }

    fn glint(&mut self, craft: &'a Craft) {
        let skin = self.skin(&craft.sketch, &Word::new(GLINT));
        let mut at = three(&craft.glint, &self.scope);
        // Before all of it, however thick it came out.
        at[1] += 0.12;
        self.model.bones.push(Bone {
            name: GLINT.into(),
            parent: Some(ITEM.into()),
            at,
            swell: [-1.0; 3],
            upright: true,
            ..Bone::default()
        });
        let ray = 0.09 / self.model.size;
        let thin = 0.012 / self.model.size;
        for way in [[ray, 0.0, 0.0], [0.0, 0.0, ray]] {
            self.model.parts.push(Part {
                bone: GLINT.into(),
                skin,
                shape: Shape::Limb {
                    to: way.map(|v| v * 2.0),
                    from_r: thin,
                    to_r: thin,
                },
                at: way.map(|v| -v),
                turn: [0.0; 3],
                mirror: false,
                join: Join::Hard,
                toward: None,
                and: None,
                link: false,
            });
        }
        // Not all of a shop at once.
        let when = 0.2 + 0.6 * self.stream(GLINT).unit() as f32;
        let key = |t: f32, v: f32| (when + t, [v; 3]);
        self.tracks.push(Track {
            bone: GLINT.into(),
            of: Motion::Swell,
            waves: Vec::new(),
            keys: vec![
                key(-0.1, 0.0),
                key(-0.05, 0.6),
                key(0.0, 1.0),
                key(0.05, 0.6),
                key(0.1, 0.0),
            ],
        });
    }

    /// Shine goes with years, and comes with care.
    fn weather(&mut self, fine: f32, age: f32) {
        let clean = (0.75 + 0.5 * fine) * (1.15 - 0.6 * age);
        for s in self.model.skins.iter_mut().filter(|s| s.glow <= 0.0) {
            s.shine = (s.shine * clean).clamp(0.0, 1.0);
        }
    }

    fn dial(&mut self, name: &str, (lo, hi): (f32, f32), path: &str) -> f32 {
        let base = self.rng.fork(path).fork(name);
        // Every look has a stretch of the dial to itself, in an order of its own.
        let order = |i: u64| base.nth(i).next_u64();
        let mine = order(self.look);
        let before = (0..self.looks).filter(|i| order(*i) < mine).count();
        let mut own = base.fork("own").nth(self.look);
        let mut q = ((before as f64 + own.unit()) / self.looks as f64) as f32;
        let key = Word::key(name);
        for (_, to) in self.leans.iter().filter(|l| l.0 == key) {
            q += (to - q) * 0.8;
        }
        lo + (hi - lo) * q
    }

    fn sketch(&mut self, sketch: &'a Sketch, p: Place, path: &str, depth: usize) {
        for (name, range) in &sketch.dials {
            let v = self.dial(name, *range, path);
            self.scope.set(name, v);
        }
        for (name, n) in &sketch.lets {
            let v = n.of(&self.scope);
            self.scope.set(name, v);
        }
        for b in &sketch.bones {
            self.repeat(b.times.as_ref(), |s| {
                let name = format!("{}{}", p.prefix, b.name.of(&s.scope));
                let parent = b.parent.as_ref();
                let parent = parent.map_or_else(|| p.joint.to_owned(), |q| s.bone(q, p));
                s.model.bones.push(Bone {
                    name,
                    parent: Some(parent),
                    at: three(&b.at, &s.scope).map(|v| v * p.scale),
                    turn: three(&b.turn, &s.scope),
                    swell: three(&b.swell, &s.scope),
                    ..Bone::default()
                });
            });
        }
        for part in &sketch.parts {
            self.repeat(part.times.as_ref(), |s| s.part(sketch, part, p));
        }
        for mark in &sketch.marks {
            self.repeat(mark.times.as_ref(), |s| s.mark(sketch, mark, p));
        }
        for socket in &sketch.sockets {
            self.repeat(socket.times.as_ref(), |s| s.socket(socket, p, path, depth));
        }
    }

    fn repeat(&mut self, n: Option<&Num>, mut each: impl FnMut(&mut Self)) {
        let all = count(n, &self.scope);
        for i in 1..=all {
            let mark = self.scope.mark();
            if n.is_some() {
                self.scope.set("i", i as f32);
                self.scope.set("n", all as f32);
            }
            each(self);
            self.scope.back(mark);
        }
    }

    /// The bone a sketch means by a name.
    fn bone(&self, name: &Name, p: Place) -> String {
        match name.text.as_str() {
            "" | "root" => p.joint.to_owned(),
            "@" => p.on.to_owned(),
            _ => format!("{}{}", p.prefix, name.of(&self.scope)),
        }
    }

    fn there(&self, when: Option<&Num>) -> bool {
        when.is_none_or(|w| w.of(&self.scope) > 0.0)
    }

    /// Where on its bone, which for what goes on `@` is not the sketch's own.
    fn spot(&self, at: &[Num; 3], bone: &Name, p: Place) -> V3 {
        let own = three(at, &self.scope).map(|v| v * p.scale);
        if bone.text == "@" {
            std::array::from_fn(|k| own[k] + p.at[k])
        } else {
            own
        }
    }

    fn part(&mut self, sketch: &'a Sketch, part: &'a PartSketch, p: Place) {
        if !self.there(part.when.as_ref()) {
            return;
        }
        let made = Part {
            bone: self.bone(&part.bone, p),
            skin: self.skin(sketch, &part.skin),
            shape: part.shape.map(|n| n.of(&self.scope)).times(p.scale),
            at: self.spot(&part.at, &part.bone, p),
            turn: three(&part.turn, &self.scope),
            mirror: part.mirror,
            join: match part.join {
                Join::Soft(k) => Join::Soft(k * p.scale),
                j => j,
            },
            toward: part.toward.as_ref().map(|t| self.bone(t, p)),
            and: part.and.as_ref().map(|t| self.bone(t, p)),
            link: false,
        };
        self.model.parts.push(made);
    }

    fn mark(&mut self, sketch: &'a Sketch, m: &'a MarkSketch, p: Place) {
        if !self.there(m.when.as_ref()) {
            return;
        }
        let made = Mark {
            bone: self.bone(&m.bone, p),
            skin: self.skin(sketch, &m.skin),
            shape: m.shape.map(|n| n.of(&self.scope)).times(p.scale),
            at: self.spot(&m.at, &m.bone, p),
            turn: three(&m.turn, &self.scope),
            mirror: m.mirror,
            keep: m.keep,
            on: m.on.as_ref().map(|t| self.bone(t, p)),
            from: m.from,
            glint: m.glint.as_ref().map(|g| self.skin(sketch, g)),
            look: m.look.as_ref().map(|(l, s)| (*l, self.skin(sketch, s))),
        };
        self.model.marks.push(made);
    }

    fn socket(&mut self, s: &'a Socket, p: Place, path: &str, depth: usize) {
        if depth >= DEEP {
            return;
        }
        let path = format!("{path}/{}", s.name.text);
        let content = self.content;
        let given = self.make.pieces.iter();
        let given = given.filter(|g| s.takes.iter().any(|t| t.key == g.0.key));
        let given: Vec<Ref<Piece>> = given.flat_map(|g| g.1.iter().copied()).collect();
        let mut rng = self.stream(&path);
        let chance = s.chance.of(&self.scope);
        if !rng.chance(f64::from(chance)) && given.is_empty() {
            return;
        }
        let takes = |r: Ref<Piece>, q: &Piece| {
            s.takes.iter().any(|t| t.key == q.slot.key) && (given.is_empty() || given.contains(&r))
        };
        let words = &self.words;
        let piece = deal(
            &content.pieces,
            words,
            &mut rng,
            &path,
            self.dealt,
            |r, q| takes(r, q).then_some(&q.fit),
        );
        // One that was asked for goes in, suited or not.
        let Some(piece) = piece.or_else(|| rng.pick(&given).copied()) else {
            return;
        };
        self.used.push((Piece::FOLDER, piece.index));
        let piece = &content.pieces[piece];
        self.words.all(&piece.words);
        let mark = self.scope.mark();
        for w in &piece.words {
            self.scope.put(w.key, 1.0);
        }
        let name = format!("{}{}", p.prefix, s.name.of(&self.scope));
        let size = s.size.of(&self.scope);
        let at = self.spot(&s.at, &s.bone, p);
        let on = self.bone(&s.bone, p);
        self.model.bones.push(Bone {
            name: name.clone(),
            parent: Some(on.clone()),
            at,
            turn: three(&s.turn, &self.scope),
            ..Bone::default()
        });
        let dims = three(&s.dims, &self.scope).map(|d| d / size.max(0.01));
        for (axis, d) in ["hx", "hy", "hz"].into_iter().zip(dims) {
            self.scope.set(axis, d);
        }
        let inner = Place {
            prefix: &format!("{name}."),
            on: &on,
            joint: &name,
            at,
            scale: p.scale * size,
        };
        self.sketch(&piece.sketch, inner, &path, depth + 1);
        self.tracks(&piece.tracks, inner);
        self.scope.back(mark);
    }

    fn tracks(&mut self, tracks: &[Track], p: Place) {
        self.tracks.extend(tracks.iter().map(|t| {
            let mut t = t.clone();
            t.bone = match t.bone.as_str() {
                "root" => p.joint.to_owned(),
                b => format!("{}{b}", p.prefix),
            };
            if t.of == Motion::Move {
                let far = |v: V3| v.map(|c| c * p.scale);
                t.waves.iter_mut().for_each(|w| w.amount = far(w.amount));
                t.keys.iter_mut().for_each(|k| k.1 = far(k.1));
            }
            t
        }));
    }

    /// What plays a part on this item: always the same one.
    fn stuff(&mut self, role: &Word) -> Option<&'a Stuff> {
        if let Some(s) = self.roles.iter().find(|r| r.0 == role.key) {
            return Some(s.1);
        }
        let content = self.content;
        let given = self.make.stuffs.iter().filter(|g| g.0.key == role.key);
        let given: Vec<Ref<Stuff>> = given.flat_map(|g| g.1.iter().copied()).collect();
        let mut rng = self.stream(&role.text);
        let place = format!("stuff {}", role.text);
        let words = &self.words;
        let found = if given.is_empty() {
            deal(
                &content.stuffs,
                words,
                &mut rng,
                &place,
                self.dealt,
                |_, s| s.plays.iter().any(|w| w.key == role.key).then_some(&s.fit),
            )
        } else {
            given.get((self.look as usize) % given.len()).copied()
        };
        let found = found?;
        self.used.push((Stuff::FOLDER, found.index));
        let stuff = &content.stuffs[found];
        self.words.all(&stuff.words);
        self.roles.push((role.key, stuff));
        Some(stuff)
    }

    /// The number of a skin, made when it is first asked for. One a sketch has of its own may be `like` a part
    /// played, and then only says what is otherwise.
    fn skin(&mut self, sketch: &'a Sketch, name: &Word) -> usize {
        let own = sketch.skins.iter().find(|s| s.0.key == name.key);
        let own = own.map(|s| &s.1);
        let place = own.map_or(0, |s| std::ptr::from_ref(s) as usize);
        if let Some(s) = self.skins.iter().find(|s| (s.0, s.1) == (place, name.key)) {
            return s.2;
        }
        let plain = SkinSketch::default();
        let mine = own.unwrap_or(&plain);
        let said = mine.ramp.is_some() || !mine.any.is_empty();
        let role = mine.like.as_ref().or((!said).then_some(name));
        let stuff = role.and_then(|r| self.stuff(r));
        if stuff.is_none() && !said {
            self.missing = Some(format!(
                "nothing plays \"{}\" on it",
                role.unwrap_or(name).text
            ));
        }
        let cover = stuff.map_or(&plain, |s| &s.skin);
        // The same stuff has the same color wherever it is on an item.
        let ramp = |s: &SkinSketch, of: &str| -> Option<Ref<Ramp>> {
            s.ramp.or_else(|| {
                let turn = self.rng.fork(of).below(s.any.len().max(1)) + self.look as usize;
                s.any.get(turn % s.any.len().max(1)).copied()
            })
        };
        let of = role.map_or(name.text.as_str(), |r| r.text.as_str());
        let ramp = ramp(mine, &name.text).or_else(|| ramp(cover, of));
        let more = |a: f32, b: f32| if a > 0.0 { a } else { b };
        let flow = mine.flow.clone().or_else(|| cover.flow.clone());
        self.model.skins.push(Skin {
            ramp: ramp.unwrap_or(Ref::new(0)),
            shine: more(mine.shine, cover.shine),
            polish: more(mine.polish, cover.polish),
            glow: more(mine.glow, cover.glow),
            grain: mine.grain.or(cover.grain),
            bare: mine.bare || cover.bare,
            pressed: false,
            sheds: mine.sheds.clone().or_else(|| cover.sheds.clone()),
            beams: false,
            sheer: more(mine.sheer, cover.sheer),
            flow: flow.map(|(band, ramps)| Flow {
                ramps,
                band,
                turns: 1,
            }),
        });
        let i = self.model.skins.len() - 1;
        self.skins.push((place, name.key, i));
        i
    }
}

const FINE: u64 = Word::key("fine");
const AGE: u64 = Word::key("age");

type Turn = [V3; 3];

/// Degrees about x, then y, then z, as models are turned.
fn turning(degrees: V3) -> Turn {
    let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|d| {
        let r = d.to_radians();
        (libm::sinf(r), libm::cosf(r))
    });
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A direction of the outside as what is turned so sees it.
fn seen(turn: &Turn, way: V3) -> V3 {
    std::array::from_fn(|c| turn[0][c] * way[0] + turn[1][c] * way[1] + turn[2][c] * way[2])
}

/// How far a model at rest reaches one way from its origin. What is cut out, only a mark or hidden counts for nothing.
pub fn reach(model: &Model, way: V3) -> f32 {
    // For each bone: how far its joint is that way, and the way as the bone sees it. None is hidden.
    let mut bones: Vec<Option<(f32, V3)>> = Vec::with_capacity(model.bones.len());
    for b in &model.bones {
        let parent = b.parent.as_ref();
        let parent = parent.and_then(|p| model.bones.iter().position(|q| q.name == *p));
        let on = parent.map_or(Some((0.0, way)), |p| bones.get(p).copied().flatten());
        let there = b.swell.iter().all(|s| *s > -0.9);
        bones.push(
            on.filter(|_| there)
                .map(|(far, way)| (far + dot(way, b.at), seen(&turning(b.turn), way))),
        );
    }
    let part = |p: &Part| {
        if p.join == Join::Cut || model.skins[p.skin].is_mark() {
            return None;
        }
        let bone = model.bones.iter().position(|b| b.name == p.bone);
        let (far, way) = bone.map_or(Some((0.0, way)), |b| bones[b])?;
        let own = far + dot(way, p.at) + p.shape.reach(seen(&turning(p.turn), way));
        // Mirrored, it reaches as far as the thing itself does the mirrored way.
        let back = [-way[0], way[1], way[2]];
        let other = far + dot(back, p.at) + p.shape.reach(seen(&turning(p.turn), back));
        Some(if p.mirror { own.max(other) } else { own })
    };
    model
        .parts
        .iter()
        .filter_map(part)
        .reduce(f32::max)
        .unwrap_or(0.0)
}
