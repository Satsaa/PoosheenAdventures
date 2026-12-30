//! Between a finished world and its tale: reads [`Facts`] out of what `world` tells, and gives the people back.

use crate::Tale;
use crate::calendar::{Story, Time};
use crate::facts::{Facts, Lies, Place, PlaceId, Proven, Region, Spot, Way};
use crate::notes::{self, Notes, Pet};
use crate::people::Person;
use crate::posts;
use content::naming::{Namer, Unnamed};
use content::tale::Looks;
use content::{Content, Ref, Role};
use core_::wire::write;
use core_::{Area, Dir8, Form, Placed, Point, Rng};
use graph::plan::{Bar, Gift};
use life::{Circumstances, Species};
use pact::{Fact, Made, TaleAsk, TaleGive, What};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// When the world is first seen: the morning of the first day, with most people about.
pub const MORNING: Time = 9.0;

/// How close, in tiles, something must be to say what a spot is.
const CLOSE: i32 = 3;

/// Tiles between places that only the country makes.
const APART: f64 = 24.0;

/// How far from its middle, in tiles, a thing still belongs to a town.
const AROUND: i32 = 20;

/// How far from where one comes in, in tiles, something in a house still belongs to it: all of it does.
const INDOORS: i32 = 99;

/// Such places looked for in a region.
const FOUND: usize = 6;

/// Everybody at their place on the first morning.
pub fn tell(ask: &TaleAsk) -> TaleGive {
    let mut reading = Reading::new(ask);
    let tale = Tale::tell(reading.read(), ask.content);
    let story = Story::default();
    let on = tale.around(MORNING, &story);
    let moment = tale.moment(&on, &story);
    let mut out = TaleGive::default();
    let mut cast = Vec::new();
    let mut many: BTreeMap<u32, u32> = BTreeMap::new();
    for (i, p) in tale.people.iter().enumerate() {
        let w = moment.whereabouts(i as u32, MORNING);
        let Some(spot) = tale.facts.spot(w.place, w.stand) else {
            cast.push(None);
            continue;
        };
        let put = many.entry(spot.area).or_default();
        let there = ask.world.areas[spot.area as usize].things.len() as u32;
        cast.push(Some((spot.area, there + *put)));
        *put += 1;
        let thing = match p.looks {
            Looks::Thing(t) => t.index,
            Looks::Breed(b) => {
                let k = ask.world.grown.len() + out.grown.len();
                let species = Species::of_breed(b, &wearing(p, ask.content), p.seed, ask.content);
                out.grown.push(species.grown(0));
                ask.content.grown(k)
            }
        };
        let level = ask.world.areas[spot.area as usize]
            .tile(spot.at)
            .map_or(0, |t| t.cells[0].level);
        out.things.push((
            spot.area,
            Placed {
                thing,
                at: spot.at,
                level,
                facing: Dir8::S,
                span: (1, 1),
                seed: p.seed,
                role: None,
            },
        ));
    }
    let pets = reading.pets(&tale, &cast, &mut out);
    let guests = (ask.world.grown.len() + out.grown.len()) as u32;
    out.grown.extend(notes::guests(ask.seed, ask.content));
    out.notes = write(&Notes {
        facts: tale.facts,
        cast,
        pets,
        guests,
    });
    out
}

/// The words that bring about the clothes of somebody's trade.
fn wearing(p: &Person, content: &Content) -> Circumstances {
    let fit = p.kit.map(|k| &content.kits[k].fit);
    let words = fit.into_iter().flat_map(|f| {
        let suits = f.suits.iter().filter(|s| s.1 > 1.0).map(|s| &s.0);
        f.needs.iter().chain(&f.only).chain(suits)
    });
    Circumstances {
        tags: words.map(|w| w.text.clone()).collect(),
        rank: Role::Folk,
        threat: 0.0,
        ..Circumstances::default()
    }
}

/// An area with what can be walked on.
pub(crate) struct Ground<'a> {
    area: &'a Area,
    /// By tile, the level of whole free floor.
    free: Vec<Option<i8>>,
    /// Where somebody has a tile already.
    pub(crate) kept: BTreeSet<Point>,
    /// Where one goes in or out, and the step before it: nobody stays there.
    doors: BTreeSet<Point>,
    /// Where a building hides them: only what is to be done there brings somebody.
    behind: BTreeSet<Point>,
}

impl<'a> Ground<'a> {
    pub(crate) fn new(area: &'a Area, content: &Content) -> Self {
        let level = |t: &core_::Tile| t.whole().filter(|c| c.form == Form::Floor).map(|c| c.level);
        let mut free: Vec<_> = area.tiles.iter().map(level).collect();
        let mut block = |x: i32, y: i32| {
            let p = Point::new(x, y);
            if area.has(p) {
                free[area.index(p)] = None;
            }
        };
        for t in &area.things {
            let (mut w, mut h) = (i32::from(t.span.0), i32::from(t.span.1));
            if let Some(thing) = content.things.iter().nth(usize::from(t.thing)) {
                w = w.max(i32::from(thing.2.size.0));
                h = h.max(i32::from(thing.2.size.1));
            }
            for y in 0..h {
                for x in 0..w {
                    block(t.at.x + x, t.at.y + y);
                }
            }
        }
        for b in &area.buildings {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    if b.cell(x, y) != 0 {
                        block(b.at.x + x, b.at.y + y);
                    }
                }
            }
        }
        Self {
            area,
            free,
            kept: BTreeSet::new(),
            doors: BTreeSet::new(),
            behind: (area.buildings.iter())
                .flat_map(|b| content.veiled(b))
                .collect(),
        }
    }

    /// One goes in or out here. Under the sky doors look south, and beside them is where one sits before the house.
    fn door(&mut self, p: Point, outside: bool) {
        self.doors.insert(p);
        let sides = Dir8::ALL.into_iter().step_by(2);
        let before = sides.filter(|d| !outside || *d == Dir8::S);
        self.doors.extend(before.map(|d| p.step(d)));
    }

    /// Whether nobody just stands here: in a door, behind a building, or between two walls, as in any doorway.
    fn is_shunned(&self, p: Point) -> bool {
        let floor = |d: Dir8| {
            let tile = self.area.tile(p.step(d)).and_then(core_::Tile::whole);
            tile.is_some_and(|c| c.form == Form::Floor)
        };
        let between = |a, b| !floor(a) && !floor(b);
        self.doors.contains(&p)
            || self.behind.contains(&p)
            || between(Dir8::W, Dir8::E)
            || between(Dir8::N, Dir8::S)
    }

    pub(crate) fn level(&self, p: Point) -> Option<i8> {
        self.area.has(p).then(|| self.free[self.area.index(p)])?
    }

    /// Whether somebody may just stand here.
    pub(crate) fn suits(&self, p: Point) -> bool {
        !self.is_shunned(p) && self.leaves_way(p)
    }

    /// Whether everybody still gets by with somebody standing here: the tiles around hang together without it.
    fn leaves_way(&self, p: Point) -> bool {
        let level = self.level(p);
        if level.is_none() {
            return false;
        }
        let ring = Dir8::ALL.map(|d| {
            let q = p.step(d);
            self.level(q) == level && !self.kept.contains(&q)
        });
        // Runs of free tiles around it that touch one of its four sides. With one of them there is no other side.
        let straight = |i: usize| matches!(Dir8::ALL[i], Dir8::N | Dir8::E | Dir8::S | Dir8::W);
        let Some(first) = ring.iter().position(|f| !f) else {
            return true;
        };
        let (mut runs, mut inside) = (0, false);
        for k in 1..=8 {
            let i = (first + k) % 8;
            if !ring[i] {
                inside = false;
            } else if straight(i) && !inside {
                runs += 1;
                inside = true;
            }
        }
        runs == 1
    }

    /// Whether nobody has a tile beside it.
    pub(crate) fn is_lone(&self, p: Point) -> bool {
        !self.kept.contains(&p) && Dir8::ALL.iter().all(|d| !self.kept.contains(&p.step(*d)))
    }

    /// Keeps a tile for somebody at a thing, if there is one. `seat`: it is on the thing, and one gets on it from
    /// whichever side is free: before a chair stands its table.
    pub(crate) fn takes(&mut self, p: Point, seat: bool) -> bool {
        let fits = if self.kept.contains(&p) || self.doors.contains(&p) {
            false
        } else if seat {
            let whole = self.area.tile(p).and_then(core_::Tile::whole);
            let floor = whole.filter(|c| c.form == Form::Floor).map(|c| c.level);
            let beside = |d: &Dir8| self.level(p.step(*d)) == floor;
            floor.is_some() && Dir8::CARDINAL.iter().any(beside)
        } else {
            self.leaves_way(p)
        };
        fits && self.kept.insert(p)
    }

    /// Tiles one walks to from another, nearest first, and how far each is.
    pub(crate) fn around(&self, near: Point, far: usize) -> Vec<(Point, usize)> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::from([near]);
        let mut next = VecDeque::from([(near, 0)]);
        // The tile itself may be a door or stand under something.
        let level = self
            .level(near)
            .or_else(|| Dir8::ALL.iter().find_map(|d| self.level(near.step(*d))));
        while let Some((p, d)) = next.pop_front() {
            out.push((p, d));
            if d == far {
                continue;
            }
            for dir in Dir8::ALL.into_iter().step_by(2) {
                let q = p.step(dir);
                if self.level(q).is_some() && self.level(q) == level && seen.insert(q) {
                    next.push_back((q, d + 1));
                }
            }
        }
        out
    }

    /// Tiles to stand on near one, nearest first, never beside each other.
    fn take(&mut self, near: Point, many: usize, far: usize) -> Vec<Point> {
        let mut out = Vec::new();
        for (p, d) in self.around(near, far) {
            if d > 1 && self.is_lone(p) && self.suits(p) {
                self.kept.insert(p);
                out.push(p);
                if out.len() == many {
                    break;
                }
            }
        }
        out
    }
}

/// What the world is to a story.
pub fn facts(ask: &TaleAsk) -> Facts {
    Reading::new(ask).read()
}

/// Group places for stories and local events. A part with a distinct biome
/// keeps its own name and tags so a vampire supper cannot bind to an ordinary
/// forest clearing elsewhere in the same country.
pub(crate) fn countries(surface: &Area) -> (Vec<u32>, Vec<usize>) {
    let (mut own, mut tops) = (Vec::new(), Vec::new());
    for i in 0..surface.regions.len() {
        // Nobody makes a circle of them, but if so it ends.
        let mut top = i;
        for _ in 0..8 {
            let here = &surface.regions[top];
            let Some(up) = here.parent.map(usize::from) else {
                break;
            };
            if surface
                .regions
                .get(up)
                .is_none_or(|parent| parent.biome != here.biome)
            {
                break;
            }
            top = up;
        }
        let n = tops.iter().position(|t| *t == top).unwrap_or_else(|| {
            tops.push(top);
            tops.len() - 1
        });
        own.push(n as u32);
    }
    (own, tops)
}

struct Reading<'a> {
    ask: &'a TaleAsk<'a>,
    rng: Rng,
    grounds: Vec<Option<Ground<'a>>>,
    /// Tiles of the surface by the time one first gets there, and their ground.
    reached: Vec<Option<(u16, u32)>>,
    /// Our own numbers for the grounds that somebody has spoken of.
    lands: BTreeMap<u32, u32>,
    /// Grounds nobody has a number for.
    lone: u32,
    /// Which region of the story a region of the surface belongs to.
    region: Vec<u32>,
    names: Namer<'a>,
    out: Facts,
    proven: Proven,
}

impl<'a> Reading<'a> {
    fn new(ask: &'a TaleAsk<'a>) -> Self {
        let mut out = Facts {
            seed: ask.seed,
            events: Some(ask.events),
            ..Facts::default()
        };
        let mut region = Vec::new();
        let mut names = Namer::new(ask.content);
        for a in ask.world.areas.iter().filter(|a| !a.regions.is_empty()) {
            a.regions.iter().for_each(|r| _ = names.know(&r.name));
        }
        ask.facts.iter().for_each(|f| _ = names.know(&f.name));
        if let Some(surface) = ask.world.areas.first() {
            let (own, tops) = countries(surface);
            region = own;
            for top in tops {
                let r = &surface.regions[top];
                let biome = ask.content.biomes.iter().nth(usize::from(r.biome));
                let tags = biome.iter().flat_map(|b| &b.2.tags);
                out.regions.push(Region {
                    name: r.name.clone(),
                    words: tags.map(|t| t.0.clone()).collect(),
                });
            }
        }
        if out.regions.is_empty() {
            out.regions.push(Region::default());
        }
        Self {
            ask,
            rng: Rng::new(ask.seed).fork("reading"),
            grounds: ask.world.areas.iter().map(|_| None).collect(),
            reached: Vec::new(),
            lands: BTreeMap::new(),
            lone: 0,
            region,
            names,
            out,
            proven: Proven::default(),
        }
    }

    fn read(&mut self) -> Facts {
        let ask = self.ask;
        self.flood();
        let start = ask.facts.iter().find(|f| f.what == What::Start);
        // The first town is home, if anybody has settled.
        let mut towns = BTreeMap::new();
        for f in ask.facts {
            if let What::Town(n) = f.what
                && !f.secret
            {
                if f.tags.iter().any(|t| t == "ruined") {
                    self.place(f, &["ruined"], None);
                } else if let Some(p) = self.place(f, &["town"], None) {
                    towns.insert(n, p);
                    if !f.tags.is_empty() {
                        self.out.customs.insert(p, f.tags.clone());
                    }
                    self.town(f, n, p);
                }
            }
        }
        let mut need: BTreeMap<usize, BTreeSet<_>> = BTreeMap::new();
        for f in ask.facts.iter().filter(|f| !f.secret) {
            match f.what {
                What::Home(n) => {
                    if let Some(town) = towns.get(&n) {
                        self.place(f, &["home"], Some(*town));
                    }
                }
                What::Dungeon => _ = self.place(f, &["dungeon"], None),
                What::Cave => _ = self.place(f, &["cave"], None),
                What::Landmark => _ = self.place(f, &["landmark"], None),
                What::Scene => _ = self.place(f, &["scene"], None),
                What::Start | What::Town(_) | What::Region | What::Lair(_) => {}
            }
            let land = self.land(f.ground) as usize;
            // Bushes and walls may part a ground: only what is true all over it is sure.
            if f.ground.is_some() {
                let own: BTreeSet<_> = f.need.iter().copied().collect();
                let all = need.entry(land).or_insert_with(|| own.clone());
                all.retain(|a| own.contains(a));
            }
            for a in &f.have {
                let had = self.proven.can.entry(*a).or_insert(f.round);
                *had = f.round.min(*had);
            }
        }
        for (land, all) in need {
            if self.proven.need.len() <= land {
                self.proven.need.resize(land + 1, BTreeSet::new());
            }
            self.proven.need[land] = all;
        }
        self.country();
        self.ways();
        self.out.start = start
            .and_then(|s| {
                let near = |p: &PlaceId| {
                    let at = self.out.places[*p as usize].at;
                    (at.x - s.at.x).pow(2) + (at.y - s.at.y).pow(2)
                };
                let open = (0..self.out.places.len() as u32)
                    .filter(|p| self.proven.round[*p as usize] == Some(0));
                open.min_by_key(near)
            })
            .map_or(0, |p| self.out.top(p));
        self.out.proven = Some(std::mem::take(&mut self.proven));
        std::mem::take(&mut self.out)
    }

    /// Reserve a spare tile within a few steps. These grounds already know every person, post, doorway
    /// and tile for events, including the seats on which somebody may stand only part of the day.
    fn beside(&mut self, spot: Spot) -> Option<Spot> {
        let start = self.ask.world.start;
        let ground = self.ground(spot.area);
        let near = ground.around(spot.at, 3);
        let (at, _) = near.into_iter().skip(1).find(|(p, _)| {
            (spot.area != 0 || *p != start) && !ground.kept.contains(p) && ground.suits(*p)
        })?;
        ground.kept.insert(at);
        Some(Spot { at, ..spot })
    }

    /// Companions use the same bodies and coats as wild animals. Only plans with a weight for pets take part.
    fn pets(&mut self, tale: &Tale, cast: &[Option<(u32, u32)>], out: &mut TaleGive) -> Vec<Pet> {
        let content = tale.content;
        let plans: Vec<_> = content
            .plans
            .iter()
            .filter(|(_, _, p)| p.fit.suits.iter().any(|(word, _)| word.text == "pet"))
            .collect();
        let mut pets = Vec::new();
        let mut homes = BTreeSet::new();
        let facts = &tale.facts;
        for (i, person) in tale.people.iter().enumerate() {
            let mut rng = Rng::new(person.seed).fork("pet");
            if cast[i].is_none() || homes.contains(&person.home) || !rng.chance(0.23) {
                continue;
            }
            let Some(bed) = facts.spot(person.home, person.bed) else {
                continue;
            };
            let region = facts.places[person.home as usize].region;
            let mut tags = facts.regions[region as usize].words.clone();
            tags.push("pet".into());
            let c = Circumstances {
                rank: Role::Critter,
                threat: 0.0,
                tags,
                ..Circumstances::default()
            };
            let words = c.words();
            let Some(k) = rng.weighted(plans.iter().map(|p| words.weigh(&p.2.fit))) else {
                continue;
            };
            let Some(home) = self.beside(bed) else {
                continue;
            };
            homes.insert(person.home);
            let mut visits = Vec::new();
            if rng.chance(0.65) {
                let mut seen = BTreeSet::from([bed]);
                for stop in &person.round {
                    let Some(spot) = facts.spot(stop.place, stop.stand) else {
                        continue;
                    };
                    if !stop.asleep
                        && (stop.place != person.home || spot.area != home.area)
                        && seen.insert(spot)
                        && let Some(place) = self.beside(spot)
                    {
                        visits.push((spot, place));
                    }
                }
            }
            let species = Species::new(plans[k].0, &c, rng.next_u64(), content);
            let grown = (self.ask.world.grown.len() + out.grown.len()) as u32;
            out.grown.push(species.grown(0));
            let of = Unnamed {
                sort: "Pet",
                kinds: vec!["pet"],
                ..Unnamed::default()
            };
            let name = self.names.name(&of, &mut rng);
            pets.push(Pet {
                owner: i as u32,
                grown,
                name,
                home,
                visits,
            });
        }
        pets
    }

    /// The ground of an area, with doors and ways out left alone.
    fn ground(&mut self, area: u32) -> &mut Ground<'a> {
        let ask = self.ask;
        self.grounds[area as usize].get_or_insert_with(|| {
            let mut g = Ground::new(&ask.world.areas[area as usize], ask.content);
            for l in &ask.world.links {
                for (_, p) in [l.from, l.to].into_iter().filter(|e| e.0 == area) {
                    g.door(p, area == 0);
                }
            }
            g
        })
    }

    /// Our number for a ground.
    fn land(&mut self, theirs: Option<u32>) -> u32 {
        let new = self.lands.len() as u32 + self.lone;
        match theirs {
            Some(g) => *self.lands.entry(g).or_insert(new),
            None => {
                self.lone += 1;
                new
            }
        }
    }

    /// From everywhere known to be reached on the surface, on over whole ground of one level.
    fn flood(&mut self) {
        if self.ask.world.areas.is_empty() {
            return;
        }
        let known = self.ask.facts.iter().filter(|f| f.area == 0);
        let mut from: Vec<_> = known.map(|f| (f.round, f.at, f.ground)).collect();
        from.sort();
        let from: Vec<_> = from
            .into_iter()
            .map(|(round, at, g)| (round, at, self.land(g)))
            .collect();
        let ground = self.ground(0);
        let mut reached = vec![None; ground.free.len()];
        for (round, p, land) in from {
            let mut next = vec![p];
            while let Some(p) = next.pop() {
                let Some(level) = ground.level(p) else {
                    continue;
                };
                let at = &mut reached[ground.area.index(p)];
                if at.is_some() {
                    continue;
                }
                *at = Some((round, land));
                let sides = Dir8::ALL.into_iter().step_by(2).map(|d| p.step(d));
                next.extend(sides.filter(|q| ground.level(*q) == Some(level)));
            }
        }
        self.reached = reached;
    }

    /// Where on the surface one goes in.
    fn outside(&self, area: u32, at: Point) -> Point {
        let mut seen = BTreeSet::from([area]);
        let mut next = VecDeque::from([(area, at)]);
        while let Some((a, p)) = next.pop_front() {
            if a == 0 {
                return p;
            }
            for l in &self.ask.world.links {
                for (from, to) in [(l.from, l.to), (l.to, l.from)] {
                    if from.0 == a && seen.insert(to.0) {
                        next.push_back(to);
                    }
                }
            }
        }
        Point::default()
    }

    fn region_at(&self, p: Point) -> u32 {
        let Some(surface) = self.ask.world.areas.first() else {
            return 0;
        };
        // On a border or a wall, whatever is nearest.
        let rings = (0..12).flat_map(|r| {
            let row = move |y| (-r..=r).map(move |x| Point::new(x, y));
            (-r..=r).flat_map(row)
        });
        rings
            .map(|d| Point::new(p.x + d.x, p.y + d.y))
            .filter(|q| surface.has(*q))
            .find_map(|q| {
                let own = surface.owner.get(surface.index(q))?;
                own.iter()
                    .find_map(|r| self.region.get(usize::from(*r)).copied())
            })
            .unwrap_or(0)
    }

    /// The sort that goes best with what is seen, if any does. Words of a name say more than what lies about.
    fn sort(
        &self,
        named: &[String],
        near: &[String],
        town: bool,
        region: u32,
        r: &mut Rng,
    ) -> Option<Ref<content::tale::Site>> {
        let sites: Vec<_> = self.ask.content.sites.iter().collect();
        let score = |s: &content::tale::Site| {
            // Nobody bakes in the wild.
            if !town && s.tags.iter().any(|t| t.0 == "in-town") {
                return 0;
            }
            let of = |sign: &String| {
                let all = |words: &[String]| sign.split(' ').all(|w| words.iter().any(|x| x == w));
                let long = sign.split(' ').count();
                if all(named) {
                    2 * long
                } else if all(near) {
                    long
                } else {
                    0
                }
            };
            s.seen.iter().map(of).max().unwrap_or(0)
        };
        let best = sites.iter().map(|s| score(s.2)).max().filter(|b| *b > 0)?;
        let weights = sites.iter().map(|(_, _, s)| {
            if score(s) < best {
                return 0.0;
            }
            // What is there is there, even if it goes badly with the country.
            let suits = s.suits.weigh(|w| self.out.region_has(region, w));
            f64::from(s.weight) * suits.max(0.01)
        });
        r.weighted(weights).map(|i| sites[i].0)
    }

    /// A name nobody else has, from the words of the country.
    fn name(&mut self, region: u32, sort: Ref<content::tale::Site>, r: &mut Rng) -> String {
        let site = &self.ask.content.sites[sort];
        let bare = crate::sketch::title(site.name.trim_start_matches("the "));
        let tags = self.ask.content.sites[sort].tags.iter();
        let country = &self.out.regions[region as usize].words;
        let biome = self.ask.content.biomes.iter().find(|b| {
            let own: Vec<_> = b.2.tags.iter().map(|t| &t.0).collect();
            own.iter()
                .copied()
                .eq(&self.out.regions[region as usize].words)
        });
        let of = Unnamed {
            sort: &bare,
            kinds: vec!["wild"],
            words: tags
                .map(|t| t.0.as_str())
                .chain(country.iter().map(String::as_str))
                .collect(),
            own: vec![("land", biome.map_or(&[][..], |b| &b.2.words[..]))],
            ..Unnamed::default()
        };
        self.names.name(&of, r)
    }

    /// The place on a ground that is nearest to somewhere, if there is any.
    fn nearest(&self, ground: u32, at: Point) -> Option<PlaceId> {
        let all = 0..self.out.places.len() as u32;
        all.filter(|p| {
            let p = &self.out.places[*p as usize];
            p.ground == ground && p.within.is_none()
        })
        .min_by_key(|p| off(self.out.places[*p as usize].at, at))
    }

    /// What joins the grounds, and what might.
    fn ways(&mut self) {
        let ask = self.ask;
        let rng = self.rng.fork("ways");
        for (i, w) in ask.ways.iter().enumerate() {
            let ends = (self.land(Some(w.grounds.0)), self.land(Some(w.grounds.1)));
            let at = w.at.map(|e| e.map(|(area, p)| self.outside(area, p)));
            let known = match at {
                Some([a, b]) => self.nearest(ends.0, a).zip(self.nearest(ends.1, b)),
                // Of ground that lies side by side, the two that are closest.
                None => {
                    let of = |g: u32| {
                        let all = self.out.places.iter().enumerate();
                        all.filter(move |(_, p)| p.ground == g && p.within.is_none())
                    };
                    of(ends.0)
                        .flat_map(|a| of(ends.1).map(move |b| (a, b)))
                        .min_by_key(|(a, b)| off(a.1.at, b.1.at))
                        .map(|(a, b)| (a.0 as u32, b.0 as u32))
                }
            };
            let mut words: Vec<String> = Vec::new();
            let mut named = |name: &str| words.extend(name.split(' ').map(str::to_lowercase));
            let span = match w.made {
                Made::Land => None,
                Made::Gap(_) => {
                    named("gap water");
                    None
                }
                Made::Built(kind, span) => {
                    let thing = span.and_then(|s| {
                        let area = w.at?[0].0;
                        ask.world.areas[area as usize].things.get(s as usize)
                    });
                    // What stands there in the end counts, whatever was planned.
                    match (thing, kind) {
                        (Some(t), _) => named(&ask.content.things[Ref::new(t.thing)].name),
                        (None, Some(k)) => named(&ask.content.crossings[k].name),
                        (None, None) => {}
                    }
                    span
                }
            };
            let latent = matches!(w.made, Made::Gap(_));
            let region = at.map_or(0, |e| self.region_at(e[0]));
            let mut r = rng.nth(i as u64);
            let mut sort = self.sort(&words, &[], false, region, &mut r);
            if sort.is_none() && !latent {
                sort = self.sort(&["way".into()], &[], false, region, &mut r);
            }
            if latent && sort.is_none() {
                continue;
            }
            let bar = match w.needs[..] {
                [] => Bar::Open,
                [a] => Bar::Can(a),
                _ => Bar::All(w.needs.iter().map(|a| Bar::Can(*a)).collect()),
            };
            let (from, to) = known.unwrap_or_default();
            self.out.ways.push(Way {
                ends,
                from,
                to,
                at: w.at.map(|[a, b]| {
                    let spot = |(area, at)| Spot { area, at };
                    (spot(a), spot(b))
                }),
                span,
                quiet: known.is_none(),
                bar,
                drop: !w.back,
                secret: false,
                sorts: sort.into_iter().collect(),
                latent,
            });
        }
        self.between(&mut rng.fork("between"));
    }

    /// Ways that no ground tells of: sorts that name nothing to be seen, only what they lead between.
    fn between(&mut self, rng: &mut Rng) {
        let content = self.ask.content;
        for (s, _, site) in content.sites.iter() {
            if !site.seen.is_empty() || !content_has(content, s, "latent") {
                continue;
            }
            let fits: Vec<u32> = (0..self.out.places.len() as u32)
                .filter(|p| {
                    let sorts = &self.out.places[*p as usize].sorts;
                    site.suits
                        .weigh(|w| crate::facts::carries(content, sorts, w))
                        > 0.0
                })
                .collect();
            for (i, a) in fits.iter().enumerate() {
                let here = |p: u32| self.out.places[p as usize].at;
                let next = fits[i + 1..]
                    .iter()
                    .min_by_key(|b| off(here(*a), here(**b)));
                let Some(b) = next.filter(|_| rng.chance(f64::from(site.weight))) else {
                    continue;
                };
                let of = |p: u32| &self.out.places[p as usize];
                let at = of(*a)
                    .spots
                    .first()
                    .copied()
                    .zip(of(*b).spots.first().copied());
                self.out.ways.push(Way {
                    ends: (of(*a).ground, of(*b).ground),
                    from: *a,
                    to: *b,
                    at,
                    span: None,
                    quiet: false,
                    bar: Bar::Open,
                    drop: false,
                    secret: false,
                    sorts: vec![s],
                    latent: true,
                });
            }
        }
    }

    fn push(&mut self, p: Place, round: u16) -> PlaceId {
        self.out.places.push(p);
        self.proven.round.push(Some(round));
        self.out.places.len() as u32 - 1
    }

    /// A place out of a fact. None if it is nothing stories know of, or if there is no room for anybody.
    fn place(&mut self, f: &Fact, kind: &[&str], within: Option<PlaceId>) -> Option<PlaceId> {
        let at = self.outside(f.area, f.at);
        let region = self.region_at(at);
        let mut r = self.rng.fork("place").at(at.x, at.y).nth(u64::from(f.area));
        let low = f.sort.to_lowercase();
        let named: Vec<String> = low.split([' ', '-']).map(str::to_owned).collect();
        // Whoever named a town may have called it anything.
        let named = if matches!(f.what, What::Town(_)) {
            Vec::new()
        } else {
            named
        };
        let mut near: Vec<String> = kind.iter().map(|k| (*k).to_owned()).collect();
        let named = if within.is_some() {
            // What a house is for says more than what sort of rooms it has.
            near.extend(f.tags.iter().cloned().chain(named));
            Vec::new()
        } else {
            named
        };
        let sort = self.sort(&named, &near, within.is_some(), region, &mut r)?;
        let given = matches!(f.what, What::Town(_)) && !f.name.is_empty();
        let name = if within.is_some() {
            String::new()
        } else if f.name.is_empty() {
            self.name(region, sort, &mut r)
        } else {
            // In the middle of a sentence.
            f.name
                .strip_prefix("The ")
                .map_or_else(|| f.name.clone(), |n| format!("the {n}"))
        };
        let own = self
            .ask
            .spots
            .iter()
            .filter(|(a, _)| within.is_some() && *a == f.area && f.area != 0);
        let own: Vec<Point> = own.map(|s| s.1.at).collect();
        let area = &self.ask.world.areas[f.area as usize];
        let content = self.ask.content;
        let ground = self.ground(f.area);
        let mut spots: Vec<Point> = own
            .into_iter()
            .filter(|p| ground.suits(*p) && ground.kept.insert(*p))
            .collect();
        // In a town, the square is where people stand.
        let (many, more) = if given {
            (4, 4)
        } else if within.is_some() {
            (5, 2)
        } else {
            (6, 8)
        };
        // Whoever just stands about leaves the tiles at stalls and benches to those who come for them.
        let things = &area.things;
        let mut posts = if f.area == 0 {
            posts::tiles(things, content, f.at, AROUND)
        } else {
            Vec::new()
        };
        posts.retain(|p| ground.kept.insert(*p));
        spots.extend(ground.take(f.at, many, 14));
        let free = ground.take(f.at, more, 18);
        for p in posts {
            ground.kept.remove(&p);
        }
        // Beds and what is meant for anybody come first, chairs and the like after them.
        let mut posts = BTreeMap::new();
        if within.is_some() && f.area != 0 && !spots.is_empty() {
            let ground = self.ground(f.area);
            let (more, own) = posts::lay(ground, things, content, f.at, INDOORS, 0, false);
            let first = spots.len() as u16;
            posts.extend(own.into_iter().map(|(n, p)| (first + n, p)));
            spots.extend(more);
        }
        if spots.is_empty() {
            return None;
        }
        let step = within.filter(|_| f.area != 0).and_then(|_| self.step(at));
        let tile = |at: Point| Spot { area: f.area, at };
        let home = content_has(self.ask.content, sort, "home");
        let beds = if home {
            1 + r.below((spots.len() - posts.len()).clamp(1, 5)) as u8
        } else {
            0
        };
        let ground = match within {
            Some(town) => self.out.places[town as usize].ground,
            None => self.land(f.ground),
        };
        let id = self.push(
            Place {
                name,
                sorts: vec![sort],
                region,
                ground,
                within,
                at,
                beds,
                spots: spots.into_iter().map(tile).collect(),
                free: free.into_iter().map(tile).collect(),
                posts,
                step,
            },
            f.round,
        );
        for t in &f.holds {
            self.out.gifts.push(Lies {
                what: Gift::Item(*t),
                at: id,
                sold: false,
            });
        }
        Some(id)
    }

    /// Keeps a tile on the surface beside a door for whoever stands there.
    fn step(&mut self, door: Point) -> Option<Spot> {
        let ground = self.ground(0);
        // One goes in from the first free tile south of it.
        let front = (0..3)
            .map(|k| Point::new(door.x, door.y + k))
            .find(|p| ground.level(*p).is_some())?;
        let beside = [
            (1, 0),
            (-1, 0),
            (2, 0),
            (-2, 0),
            (1, 1),
            (-1, 1),
            (2, 1),
            (-2, 1),
        ];
        let at = beside
            .map(|(x, y)| Point::new(front.x + x, front.y + y))
            .into_iter()
            .find(|p| {
                ground.level(*p) == ground.level(front)
                    && ground.suits(*p)
                    && ground.takes(*p, false)
            })?;
        Some(Spot { area: 0, at })
    }

    /// What there is in a town besides its houses: where people meet, and what the town says is done where.
    fn town(&mut self, f: &Fact, n: u32, town: PlaceId) {
        let Place { region, ground, .. } = self.out.places[town as usize];
        let lies = ground;
        let mut by: BTreeMap<Ref<content::tale::Site>, Vec<Point>> = BTreeMap::new();
        let mut r = self.rng.fork("town").nth(u64::from(n));
        let middle = self.sort(&["middle".into()], &[], true, region, &mut r);
        by.extend(middle.map(|m| (m, Vec::new())));
        let mut sorts: BTreeMap<&str, Option<Ref<content::tale::Site>>> = BTreeMap::new();
        for (area, s) in self.ask.spots {
            if s.town != n || *area != f.area {
                continue;
            }
            let sort = *sorts.entry(&s.what).or_insert_with(|| {
                self.sort(std::slice::from_ref(&s.what), &[], true, region, &mut r)
            });
            if let Some(sort) = sort {
                by.entry(sort).or_default().push(s.at);
            }
        }
        // What stands about in it may be a place as well: one meets at the well.
        let near = |t: &&Placed| (t.at.x - f.at.x).abs().max((t.at.y - f.at.y).abs()) <= AROUND;
        let area = &self.ask.world.areas[f.area as usize];
        for t in area.things.iter().filter(near) {
            let thing = self.ask.content.things.iter().nth(usize::from(t.thing));
            let words: Vec<String> = thing
                .iter()
                .flat_map(|t| t.2.name.split(' ').map(str::to_lowercase))
                .collect();
            if let Some(sort) = self.sort(&words, &[], true, region, &mut r)
                && content_has(self.ask.content, sort, "outdoors")
            {
                by.entry(sort).or_insert_with(|| vec![t.at]);
            }
        }
        // The middle first: what stands about there belongs to it rather than to the well.
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by_key(|(sort, _)| Some(*sort) != middle);
        for (sort, given) in by {
            let at = given.first().copied().unwrap_or(f.at);
            let (reach, pairs, wants) = if Some(sort) == middle {
                (AROUND - 4, 6, 14)
            } else {
                (4, 1, 4)
            };
            // A crowd stands about the middle, wherever the town knows a spot for it.
            let heart = if Some(sort) == middle { f.at } else { at };
            let things = &self.ask.world.areas[f.area as usize].things;
            let content = self.ask.content;
            let sells = content_has(content, sort, "square");
            let ground = self.ground(f.area);
            let (mut spots, posts) =
                posts::lay(ground, things, content, heart, reach, pairs, sells);
            // What is done at a thing is more than the place would hold otherwise.
            let wants = wants + posts.values().filter(|p| p.mate.is_none()).count();
            let given = given.into_iter();
            spots.extend(given.filter(|p| ground.suits(*p) && ground.kept.insert(*p)));
            spots.extend(ground.take(heart, wants.saturating_sub(spots.len()), 16));
            let free = ground.take(at, 6, 18);
            if spots.is_empty() {
                continue;
            }
            let tile = |at: Point| Spot { area: f.area, at };
            self.push(
                Place {
                    name: String::new(),
                    sorts: vec![sort],
                    region,
                    ground: lies,
                    within: Some(town),
                    at,
                    beds: 0,
                    spots: spots.into_iter().map(tile).collect(),
                    free: free.into_iter().map(tile).collect(),
                    posts,
                    step: None,
                },
                f.round,
            );
        }
    }

    /// Shores, groves and falls: places the country has without anybody having put them there.
    fn country(&mut self) {
        let Some(surface) = self.ask.world.areas.first() else {
            return;
        };
        let content = self.ask.content;
        let mut things: BTreeMap<(i32, i32), Vec<&content::Tag>> = BTreeMap::new();
        for t in &surface.things {
            if let Some(thing) = content.things.iter().nth(usize::from(t.thing)) {
                let at = (t.at.x.div_euclid(CLOSE), t.at.y.div_euclid(CLOSE));
                things.entry(at).or_default().extend(&thing.2.tags);
            }
        }
        let step = 4;
        let mut all: Vec<Point> = (0..surface.h / step)
            .flat_map(|y| (0..surface.w / step).map(move |x| Point::new(x * step, y * step)))
            .collect();
        let mut rng = self.rng.fork("country");
        shuffle(&mut all, &mut rng);
        let mut many = vec![0; self.out.regions.len()];
        for p in all {
            let Some((round, lies)) = self.reached.get(surface.index(p)).copied().flatten() else {
                continue;
            };
            let region = self.region_at(p);
            let far =
                |q: &Place| libm::hypot(f64::from(q.at.x - p.x), f64::from(q.at.y - p.y)) > APART;
            if many[region as usize] >= FOUND || !self.out.places.iter().all(far) {
                continue;
            }
            let mut near: BTreeMap<&str, usize> = BTreeMap::new();
            for y in -CLOSE..=CLOSE {
                for x in -CLOSE..=CLOSE {
                    let Some(t) = surface.tile(Point::new(p.x + x, p.y + y)) else {
                        continue;
                    };
                    let c = t.cells[0];
                    if matches!(c.form, Form::Fall { .. }) {
                        *near.entry("fall").or_default() += 8;
                    }
                    if let Some(m) = content.materials.iter().nth(usize::from(c.material))
                        && c.form != Form::Void
                    {
                        m.2.tags
                            .iter()
                            .for_each(|t| *near.entry(&t.0).or_default() += 1);
                    }
                }
            }
            let (cx, cy) = (p.x.div_euclid(CLOSE), p.y.div_euclid(CLOSE));
            for (y, x) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (y, x))) {
                for t in things.get(&(cx + x, cy + y)).into_iter().flatten() {
                    *near.entry(&t.0).or_default() += 4;
                }
            }
            // One stone does not make a place.
            let near: Vec<String> = near
                .into_iter()
                .filter(|n| n.1 >= 8)
                .map(|n| n.0.to_owned())
                .collect();
            let mut r = rng.at(p.x, p.y);
            let Some(sort) = self.sort(&[], &near, false, region, &mut r) else {
                continue;
            };
            let ground = self.ground(0);
            let (spots, free) = (ground.take(p, 5, 10), ground.take(p, 8, 14));
            if spots.is_empty() || free.is_empty() {
                continue;
            }
            many[region as usize] += 1;
            let name = self.name(region, sort, &mut r);
            let tile = |at: Point| Spot { area: 0, at };
            self.push(
                Place {
                    name,
                    sorts: vec![sort],
                    region,
                    ground: lies,
                    within: None,
                    at: p,
                    beds: 0,
                    spots: spots.into_iter().map(tile).collect(),
                    free: free.into_iter().map(tile).collect(),
                    posts: BTreeMap::new(),
                    step: None,
                },
                round,
            );
        }
    }
}

/// How far apart, squared.
const fn off(a: Point, b: Point) -> i32 {
    (a.x - b.x).pow(2) + (a.y - b.y).pow(2)
}

fn content_has(content: &Content, sort: Ref<content::tale::Site>, word: &str) -> bool {
    crate::facts::carries(content, &[sort], word)
}

fn shuffle<T>(all: &mut [T], r: &mut Rng) {
    for i in (1..all.len()).rev() {
        all.swap(i, r.below(i + 1));
    }
}
