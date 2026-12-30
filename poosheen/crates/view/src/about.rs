//! What there is to tell about whatever is pointed at. All of it is read from the content and from the world, so that
//! whatever is added there has its card without another word here.

use crate::atlas::Beat;
use crate::book::hearts;
use crate::frame::{Dot, DotShape, Strip, StripId};
use crate::guide::Guide;
use crate::scene::Who;
use art::Cover;
use content::creature::{Strikes, Temper};
use content::{Content, Hour, Item, Need, Ref, Role, Stands, Uses};
use core_::{Area, Form, Point, World};
use pact::stage::{Stage, Time};
use serde::Serialize;

/// Something in the picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    Who(Who),
    /// A way to another place, from its tile here.
    Way(Point, (u32, Point)),
    /// One of the area's buildings.
    Building(usize),
    /// A gate in a town wall. Its state distinguishes the two cached hover labels.
    Gate {
        wall: usize,
        at: Point,
        closed: bool,
    },
    Ground(Point),
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Card {
    /// A resident with a conversation in the current world.
    pub speaker: Option<u32>,
    pub name: String,
    /// "Boss", "baker".
    pub kind: String,
    pub about: String,
    /// What is told, and what there is to tell.
    pub facts: Vec<(&'static str, String)>,
    pub says: Vec<content::tale::Phrase>,
    /// What is in it or on it. None for what is not made for that.
    pub holds: Option<Vec<Held>>,
    /// Whether it gets about, so that one may want to follow it.
    pub roams: bool,
    /// Its page in the [book](crate::book).
    pub entry: String,
}

/// Some of the same item in something.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Held {
    pub name: String,
    pub kind: String,
    pub many: usize,
    pub entry: String,
}

impl Card {
    /// What it holds, in one line.
    pub fn held(&self) -> Option<String> {
        let all: Vec<String> = self
            .holds
            .as_ref()?
            .iter()
            .map(|h| match h.many {
                1 => h.name.clone(),
                n => format!("{} \u{d7}{n}", h.name),
            })
            .collect();
        Some(if all.is_empty() {
            "Empty".into()
        } else {
            all.join(", ")
        })
    }
}

/// Which pixels of the drawings of a strip are there.
pub struct Mask {
    rate: f32,
    frames: Vec<Bits>,
}

struct Bits {
    wide: i32,
    high: i32,
    pivot: Point,
    bits: Vec<u64>,
}

impl Bits {
    fn has(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.wide || y >= self.high {
            return false;
        }
        let i = (y * self.wide + x) as usize;
        self.bits[i / 64] >> (i % 64) & 1 != 0
    }
}

impl Mask {
    pub fn of(strip: &Strip) -> Self {
        let bits = |b: &art::Bitmap| {
            let mut bits = vec![0u64; b.texels.len().div_ceil(64)];
            for (i, t) in b.texels.iter().enumerate() {
                if t.cover != Cover::None {
                    bits[i / 64] |= 1 << (i % 64);
                }
            }
            Bits {
                wide: i32::from(b.w),
                high: i32::from(b.h),
                pivot: b.pivot,
                bits,
            }
        };
        Self {
            rate: strip.rate,
            frames: strip.frames.iter().map(|f| bits(f)).collect(),
        }
    }

    /// The drawing seen at a moment, as the card picks it.
    fn at(&self, seconds: f64, ahead: f32, hold: Option<u16>) -> Option<&Bits> {
        if self.frames.is_empty() {
            return None;
        }
        let i = Beat::index(self.frames.len(), self.rate, seconds, ahead, hold);
        self.frames.get(i)
    }

    /// Whether a pixel is seen, from the spot the picture stands on. A miss by a pixel or two still counts, as much is
    /// thin.
    pub fn covers(&self, p: Point, seconds: f64, hold: Option<u16>) -> bool {
        self.covers_at(p, seconds, 0.0, hold)
    }

    pub(crate) fn covers_at(&self, p: Point, seconds: f64, ahead: f32, hold: Option<u16>) -> bool {
        const NEAR: [(i32, i32); 5] = [(0, 0), (-2, 0), (2, 0), (0, -2), (0, 2)];
        self.at(seconds, ahead, hold).is_some_and(|b| {
            NEAR.iter()
                .any(|(x, y)| b.has(p.x + b.pivot.x + x, p.y + b.pivot.y + y))
        })
    }

    /// A thin line round it, over everything.
    pub fn outline(&self, spot: Point, seconds: f64, hold: Option<u16>, out: &mut Vec<Dot>) {
        self.outline_at(spot, seconds, 0.0, hold, out);
    }

    pub(crate) fn outline_at(
        &self,
        spot: Point,
        seconds: f64,
        ahead: f32,
        hold: Option<u16>,
        out: &mut Vec<Dot>,
    ) {
        let Some(b) = self.at(seconds, ahead, hold) else {
            return;
        };
        for y in -1..=b.high {
            for x in -1..=b.wide {
                let beside = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(dx, dy)| b.has(x + dx, y + dy));
                if b.has(x, y) || !beside {
                    continue;
                }
                out.push(Dot {
                    at: Point::new(spot.x + x - b.pivot.x, spot.y + y - b.pivot.y),
                    z: 8000,
                    up: 0,
                    color: [255, 226, 150],
                    cover: 1.0,
                    glow: 0.0,
                    emits: 0.15,
                    shape: DotShape::Row(1),
                });
            }
        }
    }
}

/// Strips that are not of things have none.
pub fn has_mask(id: StripId) -> bool {
    id.0 < crate::things::Things::IDS && !id.is_mirrored()
}

/// All that is known where the card is asked for.
pub struct Telling<'a> {
    pub content: &'a Content,
    pub world: &'a World,
    pub guide: &'a Guide,
    pub stage: Option<&'a dyn Stage>,
    pub area: usize,
    pub time: Time,
}

pub(crate) fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// "a, b and c".
fn listed(all: &[String], last: &str) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}

/// What an item is good for and what it costs: words, each with the entry it leads to, if any.
pub fn of_item(i: &Item, content: &Content) -> Vec<(&'static str, Vec<(String, String)>)> {
    let word = |s: String| vec![(s, String::new())];
    let thing = |t: Ref<content::Thing>| {
        let id = format!("things/{}", content.things.name(t));
        (content.things[t].name.clone(), id)
    };
    let can = |all: &[Ref<content::Ability>]| {
        let one = |a: &Ref<content::Ability>| {
            let id = format!("abilities/{}", content.abilities.name(*a));
            (content.abilities[*a].name.clone(), id)
        };
        all.iter().map(one).collect::<Vec<_>>()
    };
    let sort = |a: Ref<content::Arm>| {
        let name = content.arms.name(a);
        (format!("any {name}"), format!("arms/{name}"))
    };
    let costs = match i.uses {
        Uses::Kept if i.strength.is_some() => word("nothing".into()),
        Uses::Kept => Vec::new(),
        Uses::Refills => word("used up, and found again and again".into()),
        Uses::Once => word("used up for good".into()),
        Uses::Magic(n) => word(format!("{n} magic each time")),
        Uses::Breaks(n) => word(format!("breaks after {n} uses")),
        Uses::Spends(t) => vec![thing(t)],
    };
    let label = if matches!(i.uses, Uses::Spends(_)) {
        "Uses up"
    } else {
        "Costs"
    };
    let number =
        |n: Option<f32>, unit: &str| n.map_or_else(Vec::new, |n| word(format!("{n} {unit}")));
    let hits = i.strength.filter(|s| *s > 0.0);
    let mut out = vec![
        ("Teaches", can(&i.grants)),
        ("Also does", can(&i.does)),
        ("Works with", i.with.map(sort).into_iter().collect()),
        (label, costs),
        ("Reach", number(i.reach, "tiles")),
        ("Speed", number(i.speed, "a second")),
        ("Strength", hits.map_or_else(Vec::new, |h| word(hearts(h)))),
    ];
    out.retain(|f| !f.1.is_empty());
    out
}

/// What there is to tell of a creature, wherever it is.
pub fn of_creature(c: &life::Creature, content: &Content) -> Card {
    let kind = match c.rank {
        Role::Hero => "Hero",
        Role::Folk => "Villager",
        Role::Critter => "Animal",
        Role::Enemy => "Enemy",
        Role::Miniboss => "Miniboss",
        Role::Boss => "Boss",
    };
    let hostile = matches!(c.rank, Role::Enemy | Role::Miniboss | Role::Boss);
    let mut facts = Vec::new();
    if c.rank != Role::Folk {
        let temper = match c.temper {
            Temper::Timid => "Runs away",
            Temper::Calm => "Minds its own business until it is hit",
            Temper::Curious => "Comes to look",
            Temper::Watchful => "Attacks whoever comes too near",
            Temper::Lurking => "Waits unseen for whoever comes near",
            Temper::Fierce => "Hunts whatever it notices",
        };
        facts.push(("Behavior", temper.to_owned()));
    }
    if hostile {
        let strikes: Vec<String> = c
            .strikes
            .iter()
            .map(|s| {
                let how = match s.hits {
                    Strikes::Reach { .. } => "up close",
                    Strikes::Lunge { .. } => "a leap",
                    Strikes::Charge { .. } => "a charge",
                    Strikes::Ring { .. } => "all around",
                    Strikes::Shot { .. } => "from afar",
                    _ => return s.name.clone(),
                };
                format!("{} ({how})", s.name)
            })
            .collect();
        facts.push(("Attacks", strikes.join(", ")));
        let helps: Vec<String> = c
            .weakness
            .to
            .iter()
            .map(|a| content.abilities[*a].name.to_lowercase())
            .collect();
        facts.push(("Weakness", c.weakness.about.clone()));
        facts.push(("What helps", capital(&listed(&helps, "or"))));
        facts.push(("Hearts", format!("{}", f32::from(c.hearts) / 4.0)));
    }
    if let Some(s) = &c.stage {
        facts.push(("The fight", s.about.clone()));
    }
    Card {
        name: c.name.clone(),
        kind: kind.into(),
        about: c.about.clone(),
        facts,
        says: c.says.iter().take(1).cloned().map(Into::into).collect(),
        roams: true,
        ..Card::default()
    }
}

/// What sort of thing it is, by the parts it has. Nothing for what simply stands about.
pub fn sort_of(t: &content::Thing) -> &'static str {
    let has = |tag: &str| t.tags.iter().any(|t| t.0 == tag);
    if t.item.is_some() {
        "Item"
    } else if t.gate.is_some() {
        "Barrier"
    } else if t.mechanism.is_some() {
        "Puzzle part"
    } else if matches!(t.stands, Stands::Across | Stands::Up) {
        "Way across"
    } else if has("plant") && (t.habitat.is_some() || t.nature.is_some()) {
        "Plant"
    } else if has("rock") || t.nature.is_some() {
        "Rock"
    } else if t.actor.is_some() {
        "Somebody"
    } else {
        ""
    }
}

impl Telling<'_> {
    fn here(&self) -> &Area {
        &self.world.areas[self.area]
    }

    /// `holds`: what is in it, if it is made to hold something.
    pub fn card(
        &self,
        hit: Hit,
        who: Option<(u16, u64)>,
        holds: Option<Vec<Ref<content::Thing>>>,
    ) -> Card {
        let mut card = match (hit, who) {
            (Hit::Who(w), Some((thing, _))) => self.who(w, thing),
            (Hit::Way(_, to), _) => self.way(to),
            (Hit::Building(i), _) => self.building(i),
            (Hit::Gate { closed, .. }, _) => Card {
                name: if closed { "Open gate" } else { "Close gate" }.into(),
                ..Card::default()
            },
            (Hit::Ground(p), _) => self.ground(p),
            _ => Card::default(),
        };
        card.facts.retain(|f| !f.1.is_empty());
        card.holds = holds.map(|all| self.held(&all));
        card
    }

    fn held(&self, items: &[Ref<content::Thing>]) -> Vec<Held> {
        let things = &self.content.things;
        let mut out: Vec<Held> = Vec::new();
        for r in items {
            let entry = format!("things/{}", things.name(*r));
            if let Some(h) = out.iter_mut().find(|h| h.entry == entry) {
                h.many += 1;
                continue;
            }
            let t = &things[*r];
            // The word that fewest others go by says most.
            let common = |tag: &str| {
                let all = things.iter().filter(|x| x.2.item.is_some());
                all.filter(|x| x.2.tags.iter().any(|o| o.0 == tag)).count()
            };
            let kind = t.tags.iter().min_by_key(|w| common(&w.0));
            out.push(Held {
                name: t.name.clone(),
                kind: kind.map_or_else(
                    || sort_of(t).to_owned(),
                    |w| capital(&w.0.replace(['-', '_'], " ")),
                ),
                many: 1,
                entry,
            });
        }
        out
    }

    fn who(&self, who: Who, thing: u16) -> Card {
        if let (Who::Actor(id), Some(stage)) = (who, self.stage)
            && let Some(p) = stage.person(id, self.time)
        {
            return Card {
                speaker: u32::try_from(id ^ (1 << 32)).ok(),
                name: p.name,
                kind: p.calling,
                about: p.about,
                facts: vec![("Now", capital(&p.does)), ("At", capital(&p.at))],
                says: p.says,
                holds: None,
                roams: true,
                entry: format!("person/{id}"),
            };
        }
        if let Some(i) = self.content.grown_of(thing) {
            let grown = self.world.grown.get(i);
            let creature = grown.and_then(|g| life::creature(g, self.content));
            return Card {
                entry: format!("creature/{i}"),
                ..creature.map_or_else(Card::default, |c| of_creature(&c, self.content))
            };
        }
        if usize::from(thing) >= self.content.things.len() {
            let span = usize::from(thing) - self.content.things.len();
            let name = self.content.spans.iter().nth(span).map(|s| s.1);
            return Card {
                name: capital(&name.unwrap_or_default().replace(['-', '_'], " ")),
                entry: format!("spans/{}", name.unwrap_or_default()),
                ..Card::default()
            };
        }
        let mut card = self.thing(Ref::new(thing));
        if let (Who::Thing(i), Some(stage)) = (who, self.stage)
            && let Some(text) = stage.written(self.area as u32, i as u32)
        {
            card.facts.push(("It reads", text));
        }
        card
    }

    fn thing(&self, r: Ref<content::Thing>) -> Card {
        let t = &self.content.things[r];
        let mut facts = Vec::new();
        if let Some(g) = &t.gate {
            facts.push(("Needs", capital(&self.need(&g.needs))));
        }
        if let Some(i) = &t.item {
            let words = |all: Vec<(String, String)>| {
                let all: Vec<_> = all.into_iter().map(|w| w.0.to_lowercase()).collect();
                capital(&listed(&all, "and"))
            };
            let told = of_item(i, self.content).into_iter();
            facts.extend(told.map(|(label, all)| (label, words(all))));
        }
        if let Some(n) = t.refills {
            facts.push(("Gives back", format!("{n} magic")));
        }
        Card {
            name: t.name.clone(),
            kind: sort_of(t).into(),
            about: t.about.clone(),
            facts,
            entry: format!("things/{}", self.content.things.name(r)),
            ..Card::default()
        }
    }

    fn need(&self, n: &Need) -> String {
        let all = |of: &[Need], last| {
            let mut each: Vec<String> = of.iter().map(|n| self.need(n)).collect();
            each.dedup();
            listed(&each, last)
        };
        match n {
            Need::Can(a) => self.content.abilities[*a].name.to_lowercase(),
            Need::Spend(tag) => tag.0.replace(['-', '_'], " "),
            Need::During(Hour::Day) => "daylight".into(),
            Need::During(Hour::Night) => "night".into(),
            Need::Signal => "something nearby that sets it off".into(),
            Need::All(of) => all(of, "and"),
            Need::Any(of) => all(of, "or"),
        }
    }

    fn way(&self, (area, at): (u32, Point)) -> Card {
        let to = &self.world.areas[area as usize];
        let marks = self.guide.marks.iter();
        let found = marks
            .enumerate()
            .find(|(_, m)| area != 0 && m.at.0 == area && m.door.is_some());
        let mark = found.map(|f| f.1);
        let place = place(to, at);
        let name = mark.map_or(&to.name, |m| &m.name).clone();
        Card {
            kind: mark.map_or_else(|| "Way".into(), |m| capital(m.sort.name())),
            about: mark.map_or_else(String::new, |m| capital(&m.about)),
            // Most houses are one room, which has said its name already.
            facts: (place != name)
                .then_some(("Leads to", place))
                .into_iter()
                .collect(),
            name,
            entry: found.map_or_else(String::new, |f| format!("mark/{}", f.0)),
            ..Card::default()
        }
    }

    fn building(&self, i: usize) -> Card {
        let b = &self.here().buildings[i];
        let shell = self.content.shells.iter().nth(usize::from(b.shell));
        Card {
            name: shell.map(|s| s.2.name.clone()).unwrap_or_default(),
            entry: shell.map_or_else(String::new, |s| format!("shells/{}", s.1)),
            kind: "Building".into(),
            facts: vec![
                ("Floors", b.floors.max(1).to_string()),
                ("Where", place(self.here(), b.at)),
            ],
            ..Card::default()
        }
    }

    fn ground(&self, p: Point) -> Card {
        let here = self.here();
        let Some(c) = here.tile(p).map(|t| t.cells[2]) else {
            return Card::default();
        };
        let material = self.content.materials.iter().nth(usize::from(c.material));
        let mut facts = Vec::new();
        let kind = match c.form {
            Form::Void => return Card::default(),
            Form::Floor => "Ground",
            Form::Wall { .. } => "Rock face",
            Form::Fall { .. } => "Waterfall",
            Form::Liquid { depth } => {
                facts.push((
                    "Depth",
                    if depth > 1 { "Deep" } else { "Shallow" }.to_owned(),
                ));
                "Water"
            }
        };
        facts.push(("Where", place(here, p)));
        Card {
            name: material.map(|m| m.2.name.clone()).unwrap_or_default(),
            entry: material.map_or_else(String::new, |m| format!("materials/{}", m.1)),
            kind: kind.into(),
            facts,
            ..Card::default()
        }
    }
}

/// What people call the country there, with the larger one it is in.
fn place(area: &Area, p: Point) -> String {
    let own = area
        .has(p)
        .then(|| area.owner.get(area.index(p)))
        .flatten()
        .and_then(|o| area.regions.get(usize::from(o[2])));
    let Some(r) = own else {
        return area.name.clone();
    };
    let larger = r.parent.and_then(|i| area.regions.get(usize::from(i)));
    match larger.filter(|l| !l.name.is_empty() && l.name != r.name) {
        Some(l) => format!("{}, {}", r.name, l.name),
        None => r.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn outlines_and_hits_follow_the_rounded_strip_clock() {
        let frame = |x| {
            let mut b = art::Bitmap::new(9, 1, Point::new(0, 0));
            b.texels[x as usize].cover = Cover::Full;
            Arc::new(b)
        };
        let mask = Mask::of(&Strip {
            frames: vec![frame(0), frame(8)],
            // On the card this is exactly one drawing per second.
            rate: 1.003,
        });
        let (seconds, ahead) = (3600.99, 0.012);
        let origin = Point::new(0, 0);
        let mut out = Vec::new();
        mask.outline_at(origin, seconds, ahead, None, &mut out);
        assert!(out.iter().any(|d| d.at == Point::new(-1, 0)));
        assert!(mask.covers_at(origin, seconds, ahead, None));
        assert!(!mask.covers_at(origin, seconds, ahead, Some(1)));
    }
}
