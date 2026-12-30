//! What is known of a world beside its map: where to go, and how the parts of its puzzles belong together.

use crate::inspect::Nets;
use content::{Content, Effect, Kind, Ref, Role};
use core_::{Point, wire, wire::Wire};
use std::collections::BTreeMap;
use world::Made;
use world::deep::purpose;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Sort {
    Town,
    Dungeon,
    Cave,
    Boss,
    Landmark,
    City,
}

impl Sort {
    pub const ALL: [Self; 6] = [
        Self::Town,
        Self::Dungeon,
        Self::Cave,
        Self::Boss,
        Self::Landmark,
        Self::City,
    ];

    pub const fn settlement(self) -> bool {
        matches!(self, Self::Town | Self::City)
    }

    pub fn town(tags: &[String]) -> Self {
        if tags.iter().any(|tag| tag == "town") {
            Self::City
        } else {
            Self::Town
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Town => "town",
            Self::City => "city",
            Self::Dungeon => "dungeon",
            Self::Cave => "cave",
            Self::Boss => "boss",
            Self::Landmark => "landmark",
        }
    }
}

impl Wire for Sort {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Self::ALL.get(usize::from(u8::get(from)?)).copied()
    }
}

/// Somewhere worth going.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    pub name: String,
    pub sort: Sort,
    /// What it is there for, or whose place it is. May be empty.
    pub about: String,
    /// Where one goes to see it.
    pub at: (u32, Point),
    /// Where its way in is, for what lies below.
    pub door: Option<(u32, Point)>,
    /// The first area inside it, and how many there are. None for what lies open.
    pub inside: (u32, u32),
}

/// Where an entry of the content was put to use, for what the map itself does not say: the plan of a place, a scene,
/// what lies in a chest or on a pedestal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spot {
    pub folder: String,
    pub entry: u16,
    pub at: (u32, Point),
    /// The number of the thing it lies in.
    pub thing: Option<u32>,
}

/// A thing that takes part in a puzzle or a lock.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Part {
    /// Its own tile, where that is not the north-west one of all it covers.
    pub at: Option<Point>,
    /// The tiles it acts on. Empty for its own.
    pub tiles: Vec<Point>,
    /// The signs it shows, by their numbers in the content, counted on from its end.
    pub signs: Vec<u8>,
    /// The signal it answers, and whether to that being on.
    pub hears: Option<(u32, bool)>,
    /// The signal it is a source of.
    pub tells: Option<u32>,
    /// Its turn among those that have an order.
    pub turn: u8,
    /// Looks like floor that gives way, and does not.
    pub firm: bool,
    pub set: bool,
}

/// The parts of an area, by the numbers of their things.
pub type Parts = BTreeMap<u32, Part>;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Guide {
    pub marks: Vec<Mark>,
    /// By area.
    pub parts: BTreeMap<u32, Parts>,
    pub spots: Vec<Spot>,
    /// How it all hangs together.
    pub nets: Nets,
}

wire! {
    Mark { name, sort, about, at, door, inside }
    Spot { folder, entry, at, thing }
    Part { at, tiles, signs, hears, tells, turn, firm, set }
    Guide { marks, parts, spots, nets }
}

impl Guide {
    pub fn of(made: &Made, content: &Content) -> Self {
        let marks = marks(made, content);
        Self {
            nets: Nets::of(made, content, &marks),
            marks,
            parts: parts(made, content),
            spots: spots(made, content),
        }
    }

    pub fn parts(&self, area: usize) -> &Parts {
        static NONE: Parts = Parts::new();
        self.parts.get(&(area as u32)).unwrap_or(&NONE)
    }
}

fn marks(made: &Made, content: &Content) -> Vec<Mark> {
    use pact::What;
    let mut out = Vec::new();
    for f in &made.facts {
        let sort = match f.what {
            What::Town(_) => Sort::town(&f.tags),
            What::Landmark => Sort::Landmark,
            _ => continue,
        };
        out.push(Mark {
            name: f.name.clone(),
            sort,
            about: String::new(),
            at: (f.area, f.at),
            door: None,
            inside: (0, 0),
        });
    }
    let homes: Vec<usize> = made.plan.homes.iter().map(|h| h.0).collect();
    let mut lairs = Vec::new();
    for b in made.deep.built.iter().filter(|b| !homes.contains(&b.delve)) {
        let d = &made.plan.delves[b.delve];
        let below = content.places[d.place]
            .tags
            .iter()
            .any(|t| t.0 == "dungeon");
        let door = d.sites.first().map(|s| (s.field as u32, s.front));
        for area in b.area..b.area + b.areas {
            for t in &made.world.areas[area as usize].things {
                let grown = content.grown_of(t.thing);
                let Some(g) = grown.and_then(|i| made.world.grown.get(i)) else {
                    continue;
                };
                if ![Role::Boss as u8, Role::Miniboss as u8].contains(&g.rank) {
                    continue;
                }
                let name = life::creature(g, content).map(|c| c.name);
                lairs.push((
                    g.rank != Role::Boss as u8,
                    Mark {
                        name: name.unwrap_or_else(|| b.name.clone()),
                        sort: Sort::Boss,
                        about: b.name.clone(),
                        at: (area, t.at),
                        door,
                        inside: (0, 0),
                    },
                ));
            }
        }
        out.push(Mark {
            name: b.name.clone(),
            sort: if below { Sort::Dungeon } else { Sort::Cave },
            about: purpose(d).into(),
            at: b
                .doors
                .first()
                .map_or((b.area, Point::new(0, 0)), |d| (d.0, d.1)),
            door,
            inside: (b.area, b.areas),
        });
    }
    // Bosses before their lesser kin.
    lairs.sort_by_key(|l| l.0);
    out.extend(lairs.into_iter().map(|l| l.1));
    out.sort_by_key(|m| m.sort);
    out
}

fn spots(made: &Made, content: &Content) -> Vec<Spot> {
    fn spot<T: Kind>(entry: Ref<T>, at: (u32, Point)) -> Spot {
        Spot {
            folder: T::FOLDER.into(),
            entry: entry.index,
            at,
            thing: None,
        }
    }
    let mut out = Vec::new();
    for s in &made.staged {
        out.push(spot(s.scene, (s.field as u32, s.at)));
    }
    for b in made.plan.ways.iter().filter_map(|w| w.built.as_ref()) {
        out.push(spot(b.kind, (b.field as u32, b.at)));
    }
    for b in &made.deep.built {
        let d = &made.plan.delves[b.delve];
        let sites = d.sites.iter();
        out.extend(sites.map(|s| spot(s.look, (s.field as u32, s.door))));
        if let Some(door) = b.doors.first() {
            let at = (door.0, door.1);
            out.extend([spot(d.place, at), spot(b.idea, at), spot(b.theme, at)]);
        }
        out.extend(b.rooms.iter().map(|r| spot(r.0, r.1)));
    }
    let within = made.deep.built.iter().flat_map(|b| &b.stood);
    out.extend(within.chain(&made.stood).map(|s| Spot {
        folder: s.folder.into(),
        entry: s.entry,
        at: s.at,
        thing: None,
    }));
    for r in &made.deep.riddles {
        let (room, from) = (&r.puzzle.room, r.corner);
        let middle = Point::new(from.x + room.w / 2, from.y + room.h / 2);
        let at = (r.area, middle);
        let twists = content.twists.iter();
        let grown = twists.filter(|t| r.puzzle.twists.contains(&t.2.name));
        out.extend(grown.map(|t| spot(t.0, at)));
    }
    for t in made.deep.treasures.iter().chain(&made.stock) {
        let things = &made.world.areas[t.area as usize].things;
        if let Some(inside) = things.get(t.inside as usize) {
            out.push(Spot {
                thing: Some(t.inside),
                ..spot(t.item, (t.area, inside.at))
            });
        }
    }
    out
}

fn parts(made: &Made, content: &Content) -> BTreeMap<u32, Parts> {
    let mut out: BTreeMap<u32, Parts> = BTreeMap::new();
    for (n, s) in made.deep.signals.iter().enumerate() {
        for (area, thing) in &s.sources {
            let p = out.entry(*area).or_default().entry(*thing).or_default();
            p.tells = Some(n as u32);
        }
        for (area, thing) in &s.hearers {
            let p = out.entry(*area).or_default().entry(*thing).or_default();
            p.hears = Some((n as u32, true));
        }
    }
    for r in &made.deep.riddles {
        let own = |p: &Point| Point::new(p.x + r.corner.x, p.y + r.corner.y);
        let things = &made.world.areas[r.area as usize].things;
        let here = out.entry(r.area).or_default();
        let mut taken = Vec::new();
        for part in &r.puzzle.parts {
            let lies = own(&part.lies().0);
            let found = things.iter().enumerate().position(|(i, t)| {
                t.thing == part.thing.index && t.at == lies && !taken.contains(&i)
            });
            let Some(i) = found else { continue };
            taken.push(i);
            let does = content.things[part.thing]
                .mechanism
                .iter()
                .flat_map(|m| &m.does);
            // Where a drain is and what it drains are two things; steps are where they rise.
            let apart = !does.clone().any(|e| *e == Effect::Spans);
            *here.entry(i as u32).or_default() = Part {
                at: apart.then(|| own(&part.at)),
                tiles: part.tiles.iter().map(own).collect(),
                signs: if part.shows.is_empty() {
                    vec![part.mark]
                } else {
                    part.shows.clone()
                },
                hears: part.hears.map(|(s, on)| (r.signal + u32::from(s), on)),
                tells: part.tells.map(|s| r.signal + u32::from(s)),
                turn: part.turn,
                firm: part.firm,
                set: part.set,
            };
        }
    }
    out
}
