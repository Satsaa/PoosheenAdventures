//! What there is to tell about whatever is pointed at. All of it is read from the content and from the world, so that
//! whatever is added there has its card without another word here.

use crate::frame::{Dot, DotShape, Strip, StripId};
use crate::guide::Guide;
use crate::scene::Who;
use art::Cover;
use content::creature::{Strikes, Temper};
use content::{Content, Hour, Need, Ref, Role, Stands, Uses};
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
    Ground(Point),
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Card {
    pub name: String,
    /// "Boss", "baker".
    pub kind: String,
    pub about: String,
    /// What is told, and what there is to tell.
    pub facts: Vec<(&'static str, String)>,
    pub says: Vec<String>,
    /// Whether it gets about, so that one may want to follow it.
    pub roams: bool,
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
    fn at(&self, seconds: f64, hold: Option<u16>) -> Option<&Bits> {
        let last = self.frames.len().checked_sub(1)?;
        let i = match hold {
            Some(h) => usize::from(h).min(last),
            None => (seconds * f64::from(self.rate)) as usize % (last + 1),
        };
        self.frames.get(i)
    }

    /// Whether a pixel is seen, from the spot the picture stands on. A miss by a pixel or two still counts, as much is
    /// thin.
    pub fn covers(&self, p: Point, seconds: f64, hold: Option<u16>) -> bool {
        const NEAR: [(i32, i32); 5] = [(0, 0), (-2, 0), (2, 0), (0, -2), (0, 2)];
        self.at(seconds, hold).is_some_and(|b| {
            NEAR.iter()
                .any(|(x, y)| b.has(p.x + b.pivot.x + x, p.y + b.pivot.y + y))
        })
    }

    /// A thin line round it, over everything.
    pub fn outline(&self, spot: Point, seconds: f64, hold: Option<u16>, out: &mut Vec<Dot>) {
        let Some(b) = self.at(seconds, hold) else {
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
    id.0 < crate::things::Things::IDS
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

fn capital(s: &str) -> String {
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

impl Telling<'_> {
    fn here(&self) -> &Area {
        &self.world.areas[self.area]
    }

    pub fn card(&self, hit: Hit, who: Option<(u16, u64)>) -> Card {
        let mut card = match (hit, who) {
            (Hit::Who(w), Some((thing, seed))) => self.who(w, thing, seed),
            (Hit::Way(_, to), _) => self.way(to),
            (Hit::Building(i), _) => self.building(i),
            (Hit::Ground(p), _) => self.ground(p),
            _ => Card::default(),
        };
        card.facts.retain(|f| !f.1.is_empty());
        card
    }

    fn who(&self, who: Who, thing: u16, seed: u64) -> Card {
        if let (Who::Actor(id), Some(stage)) = (who, self.stage)
            && let Some(p) = stage.person(id, self.time)
        {
            return Card {
                name: p.name,
                kind: p.calling,
                about: p.about,
                facts: vec![("Now", capital(&p.does)), ("At", capital(&p.at))],
                says: p.says,
                roams: true,
            };
        }
        if let Some(i) = self.content.grown_of(thing) {
            return self.creature(i, seed);
        }
        if usize::from(thing) >= self.content.things.len() {
            let span = usize::from(thing) - self.content.things.len();
            let name = self.content.spans.iter().nth(span).map(|s| s.1);
            return Card {
                name: capital(&name.unwrap_or_default().replace(['-', '_'], " ")),
                ..Card::default()
            };
        }
        self.thing(Ref::new(thing))
    }

    fn creature(&self, i: usize, _seed: u64) -> Card {
        let found = self.world.grown.get(i);
        let Some(c) = found.and_then(|g| life::creature(g, self.content)) else {
            return Card::default();
        };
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
                .map(|a| self.content.abilities[*a].name.to_lowercase())
                .collect();
            facts.push(("Weakness", c.weakness.about.clone()));
            facts.push(("What helps", capital(&listed(&helps, "or"))));
            facts.push(("Hearts", format!("{}", f32::from(c.hearts) / 4.0)));
        }
        if let Some(s) = &c.stage {
            facts.push(("The fight", s.about.clone()));
        }
        Card {
            name: c.name,
            kind: kind.into(),
            about: c.about,
            facts,
            says: c.says.into_iter().take(1).collect(),
            roams: true,
        }
    }

    fn thing(&self, r: Ref<content::Thing>) -> Card {
        let t = &self.content.things[r];
        let kind = if t.item.is_some() {
            "Item"
        } else if t.gate.is_some() {
            "Barrier"
        } else if t.mechanism.is_some() {
            "Puzzle part"
        } else if matches!(t.stands, Stands::Across | Stands::Up) {
            "Way across"
        } else if t.habitat.is_some() {
            "Plant"
        } else if t.actor.is_some() {
            "Somebody"
        } else {
            ""
        };
        let mut facts = Vec::new();
        if let Some(g) = &t.gate {
            facts.push(("Needs", capital(&self.need(&g.needs))));
        }
        if let Some(i) = &t.item {
            let grants: Vec<String> = i
                .grants
                .iter()
                .map(|a| self.content.abilities[*a].name.to_lowercase())
                .collect();
            facts.push(("Teaches", capital(&listed(&grants, "and"))));
            let uses = match i.uses {
                Uses::Kept => "",
                Uses::Refills => "Used up, and found again and again",
                Uses::Once => "Used up for good",
            };
            facts.push(("Use", uses.into()));
        }
        Card {
            name: t.name.clone(),
            kind: kind.into(),
            about: t.about.clone(),
            facts,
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
        let mark = self
            .guide
            .marks
            .iter()
            .find(|m| area != 0 && m.at.0 == area && m.door.is_some());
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
            ..Card::default()
        }
    }

    fn building(&self, i: usize) -> Card {
        let b = &self.here().buildings[i];
        let name = self
            .content
            .shells
            .iter()
            .nth(usize::from(b.shell))
            .map(|s| s.2.name.clone());
        Card {
            name: name.unwrap_or_default(),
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
        let name = self
            .content
            .materials
            .iter()
            .nth(usize::from(c.material))
            .map(|m| m.2.name.clone())
            .unwrap_or_default();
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
            name,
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
