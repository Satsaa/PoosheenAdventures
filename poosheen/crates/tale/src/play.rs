//! The tale on its stage: what is to be seen of it where and when, for a viewer that knows only [`pact::stage`].

use crate::calendar::{Scope, Story, day, place_weight};
use crate::dialogue::Preview;
use crate::facts::{PlaceId, Spot};
use crate::homes::Homes;
use crate::notes::{Notes, Pet, guest};
use crate::path::{Leg, Paths};
use crate::people::{Stand, Whereabouts};
use crate::posts::{TALK, has_posts};
use crate::real::countries;
use crate::wild::{Company, Guest, Wild};
use crate::{Happening, Now, Shows, Tale, wet};
use content::tale::{Change, Goes, Phase, SEASON, Season};
use content::{Content, Mood, Ref, Seat};
use core_::wire::read;
use core_::{Dir8, Placed, Point, Rng, Tile, World};
use pact::stage::{Act, Actor, Clock, Event, Person, Pose, Stage, Time, Walk};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// Tiles around a place in which what goes on there is felt fully, and in which it is felt at all.
const NEAR: f64 = 18.0;
const FAR: f64 = 34.0;

/// Days that an event is looked for around here before it may be anywhere.
const SOON: u32 = 14;

/// One animal per owner, numbered separately from people and event actors.
const PET: u64 = 6 << 32;

type Wet = Arc<Vec<(Point, Tile)>>;

/// What was worked out last, as the next question is mostly about the same.
#[derive(Default)]
struct Last {
    /// The last few days asked for, each with all that goes on from the day before to two days after. More than one,
    /// as snow asks what the weather was.
    days: Vec<(u32, Arc<Vec<Happening>>)>,
    /// The last moment asked for, as snow asks for the weather of thousands of places in the same one.
    now: Option<(Time, Arc<Now>)>,
    wet: Option<(Vec<(u8, u32)>, Wet)>,
    about: Vec<Arc<About>>,
}

/// Animals and foes in an area as what goes on changes them, for as long as nothing about that does.
struct About {
    area: u32,
    from: Time,
    until: Time,
    /// How many times as many there are as usual, by country and elsewhere.
    many: BTreeMap<u32, f32>,
    /// Those that were brought.
    guests: Vec<Company>,
}

pub struct Play {
    tale: Tale<'static>,
    world: Arc<World>,
    story: Story,
    preview: Mutex<Preview>,
    /// By person, their own number among things, and the thing on the map they play instead of.
    cast: Vec<Option<(u32, u32)>>,
    guests: u32,
    pets: Vec<Pet>,
    paths: Paths,
    homes: Homes,
    wild: Wild,
    /// The country of each region of the surface.
    region: Vec<u32>,
    /// Hours of the day at which somebody sets out.
    turns: Vec<f32>,
    /// By how far liquid rises, and by country.
    wet: BTreeMap<u8, BTreeMap<u32, Vec<(Point, Tile)>>>,
    last: Mutex<Last>,
    /// What stands on stones, once somebody reads one.
    written: OnceLock<BTreeMap<u32, String>>,
}

impl Play {
    /// None for a world without a tale.
    pub fn of(world: &Arc<World>, content: &Arc<Content>) -> Option<Self> {
        let notes: Notes = read(&world.notes)?;
        // A tale borrows its content. That is the same for as long as the program runs, so holding on to it
        // for good costs nothing but this pointer.
        let shared = content.clone();
        let content: &'static Content = Box::leak(Box::new(content.clone()));
        let mut tale = Tale::tell(notes.facts, content);
        tale.hunts = crate::guidance::hunts(world, content);
        let surface = world.areas.first()?;
        let (region, _) = countries(surface);
        let places = &tale.facts.places;
        let pet_tiles = || notes.pets.iter().flat_map(Pet::tiles);
        let taken = || {
            places
                .iter()
                .flat_map(crate::Place::tiles)
                .chain(pet_tiles())
        };
        let ways = tale.facts.ways.iter().zip(&tale.harmless.shuts);
        let low = ways.filter_map(|(w, shuts)| Some((w.at?.0.area, w.span.filter(|_| *shuts)?)));
        let paths = Paths::new(world.clone(), taken().copied(), low);
        let (mut kept, solid) = kept(&tale, world);
        kept.extend(pet_tiles().filter(|s| s.area == 0).map(|s| s.at));
        let rises = content.events.iter().flat_map(|e| &e.2.changes);
        let rises: BTreeSet<u8> = rises
            .filter_map(|c| match c {
                Change::Rises(n) => Some(*n),
                _ => None,
            })
            .collect();
        // Not at a border, as beyond it may be no flood, and both floods are drawn alone.
        let part = |p: Point| {
            let own = country(surface, &region, p)?;
            let alike = |d: &Dir8| {
                let q = p.step(*d).step(*d);
                country(surface, &region, q).is_none_or(|o| o == own)
            };
            Dir8::ALL.iter().all(alike).then_some(own)
        };
        let wet: BTreeMap<u8, BTreeMap<u32, Vec<(Point, Tile)>>> = rises
            .into_iter()
            .map(|n| (n, wet::rise(surface, content, n, &kept, &solid, &part)))
            .collect();
        let mut own: Vec<Vec<Point>> = vec![Vec::new(); world.areas.len()];
        // Where people stand and walk in and out, and what any flood may take, is not for them.
        taken().for_each(|s| own[s.area as usize].push(s.at));
        let floods = wet.values().flat_map(BTreeMap::values).flatten();
        own[0].extend(floods.map(|w: &(Point, Tile)| w.0));
        own[0].extend(&kept);
        let square = |p: Point, r: i32| {
            (-r..=r).flat_map(move |y| (-r..=r).map(move |x| Point::new(p.x + x, p.y + y)))
        };
        let ends = tale.facts.ways.iter().filter_map(|w| w.at);
        let ends = ends.flat_map(|(a, b)| [(a.area, a.at), (b.area, b.at)]);
        let doors = world.links.iter().flat_map(|l| [l.from, l.to]);
        for (area, p) in ends.chain(doors).chain([(0, world.start)]) {
            own[area as usize].extend(square(p, 1));
        }
        let played = notes.cast.iter().flatten().copied().collect();
        let (land, of) = (world.clone(), region.clone());
        let wild = Wild::new(
            world.clone(),
            shared,
            own,
            played,
            Box::new(move |p| country(&land.areas[0], &of, p)),
        );
        let mut turns: Vec<f32> = tale
            .people
            .iter()
            .flat_map(|p| &p.round)
            .map(|s| s.from)
            .collect();
        turns.sort_by(f32::total_cmp);
        turns.dedup();
        let story = Story::default();
        Some(Self {
            cast: notes.cast,
            pets: notes.pets,
            guests: notes.guests,
            world: world.clone(),
            preview: Mutex::new(Preview::new(story.clone())),
            story,
            homes: Homes::new(world, &tale.facts, &tale.people),
            paths,
            wild,
            region,
            turns,
            wet,
            last: Mutex::default(),
            written: OnceLock::new(),
            tale,
        })
    }

    pub const fn tale(&self) -> &Tale<'static> {
        &self.tale
    }

    /// All tiles that any flood ever takes.
    pub fn floods(&self) -> impl Iterator<Item = (Point, Tile)> {
        let all = self.wet.values().flat_map(BTreeMap::values);
        all.flatten().copied()
    }

    fn last(&self) -> MutexGuard<'_, Last> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything that goes on around a day.
    fn days(&self, t: Time) -> Arc<Vec<Happening>> {
        let today = day(t.max(0.0));
        if let Some((_, all)) = self.last().days.iter().find(|d| d.0 == today) {
            return all.clone();
        }
        let from = f64::from(today) * 24.0;
        let t = &self.tale;
        let all = t
            .calendar
            .during(from - 24.0, from + 72.0, &self.story, t.content);
        let all = Arc::new(all);
        let mut last = self.last();
        last.days.truncate(2);
        last.days.insert(0, (today, all.clone()));
        drop(last);
        all
    }

    /// What goes on at a time.
    pub fn now(&self, t: Time) -> Arc<Now> {
        if let Some((at, now)) = &self.last().now
            && at.to_bits() == t.to_bits()
        {
            return now.clone();
        }
        let all = self.days(t);
        let near = all.iter().filter(|h| h.from < t + 48.0 && h.to > t - 24.0);
        let now = Arc::new(self.tale.now_of(near.cloned(), t));
        self.last().now = Some((t, now.clone()));
        now
    }

    /// How strongly something with this scope is felt at a tile.
    fn felt(&self, scope: Scope, area: u32, at: Point) -> f32 {
        match scope {
            Scope::World => 1.0,
            _ if area != 0 => 0.0,
            Scope::Region(r) => {
                f32::from(country(&self.world.areas[0], &self.region, at) == Some(r))
            }
            Scope::Place(p) => {
                let facts = &self.tale.facts;
                let own = facts.places[facts.top(p) as usize].at;
                let far = libm::hypot(f64::from(own.x - at.x), f64::from(own.y - at.y));
                ((FAR - far) / (FAR - NEAR)).clamp(0.0, 1.0) as f32
            }
        }
    }

    fn placed(&self, thing: u16, spot: Spot, seed: u64) -> Placed {
        let tile = self.world.areas[spot.area as usize].tile(spot.at);
        Placed {
            thing,
            at: spot.at,
            level: tile.map_or(0, |t| t.cells[0].level),
            facing: Dir8::S,
            span: (1, 1),
            seed,
            role: None,
        }
    }

    /// The clip somebody shows where they stand, and which way they look.
    fn does(
        &self,
        w: &Whereabouts,
        seed: u64,
        there: &BTreeSet<(PlaceId, Stand)>,
    ) -> (Option<Arc<str>>, Dir8) {
        let post = self.tale.facts.post(w.place, w.stand);
        let own = post.map(|p| &p.acts[..]).filter(|a| !a.is_empty());
        let wish = w.acts.as_deref();
        let wish = wish.filter(|a| own == Some(a) || !has_posts(self.tale.content, a));
        let mate = post.and_then(|p| p.mate).map(Stand::Spot);
        let talks = mate.is_some_and(|m| there.contains(&(w.place, m)));
        let clip = own.or(wish).or(talks.then_some(TALK));
        let facing = match post {
            Some(p) if own.is_some() || talks => p.facing,
            // Whoever has nothing to look at looks about.
            _ => [Dir8::S, Dir8::SE, Dir8::S, Dir8::SW][(seed >> 7) as usize % 4],
        };
        (clip.map(Into::into), facing)
    }

    /// The people in an area, and when one of them next arrives somewhere.
    fn people(&self, area: u32, t: Time, all: &[Happening], out: &mut Act) -> Time {
        let moment = self.tale.moment(all, &self.story);
        let facts = &self.tale.facts;
        let mut until = f64::MAX;
        let folk: Vec<_> = (0..self.cast.len() as u32)
            .map(|i| moment.whereabouts(i, t))
            .collect();
        let here = folk.iter().filter(|w| w.walks.is_none() && !w.asleep);
        let there = here.map(|w| (w.place, w.stand)).collect();
        let stood = folk.iter().filter(|w| w.walks.is_none());
        let mut stood: BTreeSet<Spot> =
            stood.filter_map(|w| facts.spot(w.place, w.stand)).collect();
        let hour = crate::calendar::hour(t);
        out.homes = self.homes.awake(area, &self.world, &self.tale, &folk, hour);
        let out = &mut out.actors;
        for (i, cast) in self.cast.iter().enumerate() {
            let Some((home, thing)) = *cast else { continue };
            let own = &self.world.areas[home as usize].things[thing as usize];
            let w = &folk[i];
            let Some(to) = facts.spot(w.place, w.stand) else {
                continue;
            };
            let id = 1 << 32 | i as u64;
            let mut add = |at: Spot, walk: Option<Walk>| {
                let mut placed = self.placed(own.thing, at, own.seed);
                let mut clip = None;
                if walk.is_none() && w.walks.is_none() && !w.asleep {
                    (clip, placed.facing) = self.does(w, own.seed, &there);
                }
                out.push(Actor {
                    id,
                    placed,
                    holds: Vec::new(),
                    asleep: w.asleep,
                    clip,
                    walk,
                });
            };
            let from = w.coming.and_then(|(p, s, _)| facts.spot(p, s));
            let Some((from, (start, end))) = from.zip(w.walks) else {
                if to.area == area {
                    add(to, None);
                }
                continue;
            };
            until = until.min(end);
            let Some(legs) = self.paths.between(from, to, self.tale.content) else {
                // Whoever knows no way stays until it is time to be there, unless their tile is taken.
                if stood.insert(from) && from.area == area {
                    add(from, None);
                }
                continue;
            };
            for walk in walks(area, &legs, start, end) {
                add(to, Some(walk));
            }
        }
        for pet in &self.pets {
            let w = &folk[pet.owner as usize];
            let next = self.pet(pet, w, area, t, out);
            until = until.min(next);
        }
        until
    }

    /// A pet has a tile of its own beside the owner at selected stops. Its journey starts a pace later, using
    /// the same doors, stairs and bridges as everyone else. Between two stops it skips, it stays put at home.
    fn pet(&self, pet: &Pet, w: &Whereabouts, area: u32, t: Time, out: &mut Vec<Actor>) -> Time {
        let facts = &self.tale.facts;
        let to = pet.beside(facts.spot(w.place, w.stand));
        let mut add = |spot: Spot, walk: Option<Walk>| {
            let born = &self.world.grown[pet.grown as usize];
            let thing = self.tale.content.grown(pet.grown as usize);
            let mut placed = self.placed(thing, spot, born.seed);
            if let Some(owner) = facts.spot(w.place, w.stand).filter(|s| s.area == spot.area) {
                let delta = (
                    (owner.at.x - spot.at.x).signum(),
                    (owner.at.y - spot.at.y).signum(),
                );
                if let Some(dir) = Dir8::ALL.into_iter().find(|d| d.delta() == delta) {
                    placed.facing = dir;
                }
            }
            out.push(Actor {
                id: PET | u64::from(pet.owner),
                placed,
                holds: Vec::new(),
                asleep: walk.is_none() && w.asleep,
                walk,
                clip: None,
            });
        };
        let from = w.coming.map(|(p, s, _)| pet.beside(facts.spot(p, s)));
        if let Some((from, (start, end))) = from.zip(w.walks).filter(|(s, _)| *s != to) {
            let leaves = start + (1.0 / crate::people::STROLL).min((end - start) * 0.25);
            if t < leaves {
                if from.area == area {
                    add(from, None);
                }
                return leaves;
            }
            if let Some(legs) = self.paths.between(from, to, self.tale.content) {
                for walk in walks(area, &legs, leaves, end) {
                    add(to, Some(walk));
                }
            } else if from.area == area {
                add(from, None);
            }
            return end;
        }
        if to.area == area {
            add(to, None);
        }
        f64::MAX
    }

    /// When what goes on next changes after a time, by any of its edges.
    fn edge(&self, t: Time, all: &[Happening]) -> Time {
        let midnight = f64::from(day(t)) * 24.0;
        let edges = all.iter().flat_map(|h| [h.from, h.to]);
        let edges = edges.chain([midnight + 24.0]).filter(|e| *e > t);
        edges.fold(f64::MAX, f64::min)
    }

    /// Animals and foes as they are changed at a time.
    fn about(&self, area: u32, t: Time) -> Arc<About> {
        let holds = |a: &&Arc<About>| a.area == area && t >= a.from && t < a.until;
        if let Some(a) = self.last().about.iter().find(holds) {
            return a.clone();
        }
        let now = self.now(t);
        let content = self.tale.content;
        let mut many: BTreeMap<u32, f32> = BTreeMap::new();
        if area == 0 {
            let countries: BTreeSet<u32> = self.region.iter().copied().collect();
            for r in countries.into_iter().chain([u32::MAX]) {
                let felt = self.tale.changes(&now).filter(|(h, _)| match h.scope {
                    Scope::World => true,
                    Scope::Region(o) => o == r,
                    Scope::Place(_) => false,
                });
                let felt = felt.filter_map(|(_, c)| match c {
                    Change::Creatures { many, .. } => Some(*many),
                    _ => None,
                });
                many.insert(r, felt.product());
            }
        }
        let mut guests = Vec::new();
        for s in self.tale.shown(&now) {
            if let Shows::Creature(breed, rank, variant) = s.what
                && s.spot.area == area
                && let Some(g) = guest((breed, rank, variant), s.seed, content)
            {
                let grown = (self.guests + g) as usize;
                guests.push(Guest {
                    place: s.place,
                    id: 2 << 32 | s.seed >> 32,
                    placed: self.placed(content.grown(grown), s.spot, s.seed),
                    grown,
                });
            }
        }
        let places: BTreeSet<PlaceId> = guests.iter().map(|g| g.place).collect();
        let free = places
            .iter()
            .flat_map(|p| &self.tale.facts.places[*p as usize].free);
        let free = free.filter(|s| s.area == area).map(|s| s.at).collect();
        let made = Arc::new(About {
            area,
            from: t,
            until: self.edge(t, &self.days(t)),
            many,
            guests: self.wild.invite(area, guests, &free),
        });
        let mut last = self.last();
        if last.about.len() >= 4 {
            last.about.remove(0);
        }
        last.about.push(made.clone());
        made
    }

    /// What events hang on the doors of houses.
    fn doors(&self, now: &Now, area: u32, out: &mut Vec<Actor>) {
        let all = self.tale.changes(now).filter_map(|(h, c)| match c {
            Change::Doors { what, share } => Some((h, what, *share)),
            _ => None,
        });
        let things = &self.tale.content.things;
        for (n, (h, what, share)) in all.enumerate() {
            let fits = things
                .iter()
                .filter(|t| t.2.tags.iter().any(|t| t.0 == what.0));
            let fits: Vec<u16> = fits.map(|t| t.0.index).collect();
            let houses = self.world.areas[area as usize].buildings.iter();
            for (i, b) in houses.enumerate().filter(|(_, b)| b.ruin == 0) {
                for (k, (x, y)) in b.doors.iter().enumerate() {
                    let at = Point::new(b.at.x + i32::from(*x), b.at.y + i32::from(*y));
                    let mut own = Rng::new(h.seed).fork("doors").nth(n as u64).at(at.x, at.y);
                    if !own.chance(f64::from(share)) || self.felt(h.scope, area, at) < 0.5 {
                        continue;
                    }
                    let Some(thing) = own.pick(&fits) else {
                        continue;
                    };
                    out.push(Actor {
                        id: 5 << 32 | (n as u64) << 28 | (i as u64) << 4 | k as u64 & 15,
                        placed: Placed {
                            thing: *thing,
                            at,
                            level: b.level,
                            facing: Dir8::S,
                            span: (1, 1),
                            seed: own.next_u64(),
                            role: None,
                        },
                        holds: Vec::new(),
                        asleep: false,
                        walk: None,
                        clip: None,
                    });
                }
            }
        }
    }

    /// The tiles under water.
    fn flood(&self, now: &Now) -> Wet {
        let mut key: Vec<(u8, u32)> = Vec::new();
        for (h, c) in self.tale.changes(now) {
            let Change::Rises(n) = c else { continue };
            let regions = self.wet.get(n).into_iter().flat_map(BTreeMap::keys);
            key.extend(
                regions
                    .filter(|r| match h.scope {
                        Scope::World => true,
                        Scope::Region(o) => o == **r,
                        Scope::Place(_) => false,
                    })
                    .map(|r| (*n, *r)),
            );
        }
        key.sort_unstable();
        key.dedup();
        if let Some((k, wet)) = &self.last().wet
            && *k == key
        {
            return wet.clone();
        }
        let tiles = key.iter().flat_map(|(n, r)| &self.wet[n][r]);
        let wet: Wet = Arc::new(tiles.copied().collect());
        self.last().wet = Some((key, wet.clone()));
        wet
    }

    /// Where most of what an event brings is to be seen among some places, if it is anywhere.
    fn busiest(&self, h: &Happening, of: &dyn Fn(PlaceId) -> bool) -> Option<Point> {
        let (facts, content) = (&self.tale.facts, self.tale.content);
        // As many as gather there, and only the first place of a town that suits, as it is where all go.
        let gather = |p: PlaceId, words: &[content::Wanted]| {
            let suits = |q: PlaceId| {
                let place = &facts.places[q as usize];
                let has = words.iter().any(|w| facts.has(content, q, &w.0));
                has && place.beds == 0 && !place.spots.is_empty()
            };
            let town = facts.top(p);
            let mut all = 0..facts.places.len() as u32;
            if !suits(p) || all.find(|q| facts.top(*q) == town && suits(*q)) != Some(p) {
                return 0.0;
            }
            let people = self.tale.people.iter();
            let people = people.filter(|q| facts.top(q.home) == town).count();
            people.min(facts.places[p as usize].spots.len()) as f32
        };
        let mut found: BTreeMap<PlaceId, f32> = BTreeMap::new();
        for p in (0..facts.places.len() as u32).filter(|p| of(*p)) {
            let place = &facts.places[p as usize];
            if place.spots.iter().chain(&place.free).any(|s| s.area != 0) {
                continue;
            }
            for c in &content.events[h.event].changes {
                let much = match c {
                    Change::Folk {
                        goes: Goes::To(words),
                        ..
                    } => gather(p, words),
                    Change::Appear { many, at, .. } | Change::Shows { many, at, .. } => {
                        let room = place.free.len() as f32;
                        (many * place_weight(at, facts, content, p) as f32).min(room)
                    }
                    _ => 0.0,
                };
                *found.entry(p).or_default() += much;
            }
        }
        let start = self.world.start;
        let near = |p: PlaceId| {
            let at = facts.places[p as usize].at;
            -libm::hypot(f64::from(at.x - start.x), f64::from(at.y - start.y))
        };
        let best = found.into_iter().filter(|f| f.1 > 0.5);
        let best = best.max_by(|a, b| a.1.total_cmp(&b.1).then(near(a.0).total_cmp(&near(b.0))));
        best.map(|(p, _)| {
            // In the middle of those who stand there.
            let place = &facts.places[p as usize];
            let many = place.spots.len() as i32;
            let sum = |of: &dyn Fn(Point) -> i32| place.spots.iter().map(|s| of(s.at)).sum::<i32>();
            if many == 0 {
                place.at
            } else {
                Point::new(sum(&|p| p.x) / many, sum(&|p| p.y) / many)
            }
        })
    }

    /// Where to look when an event comes: at a flood, where most of it is seen, else at the first place of its country.
    fn sight(&self, h: &Happening) -> Point {
        let facts = &self.tale.facts;
        let first = |of: &dyn Fn(PlaceId) -> bool| {
            let mut all = 0..facts.places.len() as u32;
            all.find(|p| facts.places[*p as usize].within.is_none() && of(*p))
        };
        let changes = &self.tale.content.events[h.event].changes;
        let r = match h.scope {
            Scope::Place(p) => return facts.places[facts.top(p) as usize].at,
            Scope::World => {
                let busiest = self.busiest(h, &|_| true);
                return busiest.unwrap_or(self.world.start);
            }
            Scope::Region(r) => r,
        };
        let here = |p: PlaceId| facts.places[p as usize].region == r;
        let place = first(&here).map(|p| facts.places[p as usize].at);
        let wet = changes.iter().find_map(|c| match c {
            Change::Rises(n) => self.wet.get(n)?.get(&r),
            _ => None,
        });
        if let Some(wet) = wet.filter(|w| !w.is_empty()) {
            let by = place.unwrap_or(wet[wet.len() / 2].0);
            let near = wet.iter().map(|w| w.0);
            let near = near.min_by_key(|p| (p.x - by.x).pow(2) + (p.y - by.y).pow(2));
            return near.unwrap_or(by);
        }
        if let Some(at) = self.busiest(h, &here) {
            return at;
        }
        let label = || {
            let (_, tops) = countries(&self.world.areas[0]);
            tops.get(r as usize)
                .map(|t| self.world.areas[0].regions[*t].label)
        };
        place.or_else(label).unwrap_or(self.world.start)
    }
}

/// The parts of a journey visible here, timed at an even pace over the whole route.
fn walks(area: u32, legs: &[Leg], from: Time, to: Time) -> impl Iterator<Item = Walk> + '_ {
    let all: usize = legs.iter().map(|l| l.tiles.len()).sum();
    let pace = (to - from) / all.max(1) as f64;
    let mut gone = 0usize;
    legs.iter().enumerate().filter_map(move |(n, leg)| {
        let start = gone;
        gone += leg.tiles.len();
        if leg.area != area {
            return None;
        }
        Some(Walk {
            from: from + pace * start as f64,
            to: from + pace * gone as f64,
            tiles: leg.tiles.clone(),
            passes: n + 1 < legs.len(),
        })
    })
}

fn country(surface: &core_::Area, region: &[u32], p: Point) -> Option<u32> {
    if !surface.has(p) {
        return None;
    }
    // Half of a tile on the shore is nobody's.
    let own = surface.owner.get(surface.index(p))?;
    own.iter()
        .find_map(|o| region.get(usize::from(*o)).copied())
}

/// Tiles of the surface that no flood takes: where somebody stands or something does, and where ways end. And those
/// that nobody gets by over.
fn kept(tale: &Tale, world: &World) -> (BTreeSet<Point>, BTreeSet<Point>) {
    let (mut out, mut solid) = (BTreeSet::new(), BTreeSet::new());
    let mut near = |p: Point, r: i32| {
        for (y, x) in (-r..=r).flat_map(|y| (-r..=r).map(move |x| (y, x))) {
            out.insert(Point::new(p.x + x, p.y + y));
        }
    };
    for p in &tale.facts.places {
        let own = p.tiles().filter(|s| s.area == 0);
        own.for_each(|s| near(s.at, 0));
        near(p.at, 1);
    }
    let ways = tale.facts.ways.iter().filter_map(|w| w.at);
    for s in ways.flat_map(|(a, b)| [a, b]).filter(|s| s.area == 0) {
        near(s.at, 1);
    }
    for (_, p) in world
        .links
        .iter()
        .flat_map(|l| [l.from, l.to])
        .filter(|e| e.0 == 0)
    {
        near(p, 2);
    }
    near(world.start, 1);
    let surface = &world.areas[0];
    for t in &surface.things {
        let of = tale.content.things.iter().nth(usize::from(t.thing));
        let size = of.map_or((1, 1), |t| t.2.size);
        // Bridges and gates are ways too.
        let way = of.is_some_and(|t| t.2.span.is_some() || t.2.gate.is_some());
        if way && t.facing.diagonal() {
            // It covers no rectangle: `span` says how long and wide it is that way.
            let mut p = t.at;
            for _ in 0..=t.span.0 {
                near(p, 1 + i32::from(t.span.1));
                p = p.step(t.facing);
            }
        }
        let bars = of.is_some_and(|t| t.2.solid);
        for y in 0..i32::from(t.span.1).max(i32::from(size.1)) {
            for x in 0..i32::from(t.span.0).max(i32::from(size.0)) {
                let p = Point::new(t.at.x + x, t.at.y + y);
                near(p, i32::from(way));
                if bars {
                    solid.insert(p);
                }
            }
        }
    }
    for b in &surface.buildings {
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                let p = Point::new(b.at.x + x, b.at.y + y);
                near(p, 1);
                if b.cell(x, y) != 0 {
                    solid.insert(p);
                }
            }
        }
    }
    (out, solid)
}

impl Stage for Play {
    fn act(&self, area: u32, t: Time) -> Act {
        let all = self.days(t);
        let now = self.now(t);
        let mut out = Act {
            from: t,
            ..Act::default()
        };
        // What was put on the map for them is played by the people themselves.
        let mut hides: Vec<u32> = Vec::new();
        hides.extend(
            self.cast
                .iter()
                .flatten()
                .filter(|c| c.0 == area)
                .map(|c| c.1),
        );
        let arrives = self.people(area, t, &all, &mut out);
        let shown = self.tale.shown(&now).into_iter();
        for s in shown.filter(|s| s.spot.area == area) {
            // Creatures go about: see [`Stage::roam`].
            let Shows::Thing(thing) = s.what else {
                continue;
            };
            // An item is laid out on something, as it is there for all to see.
            let c = self.tale.content;
            let has = |w: &str| self.tale.facts.suits(c, s.place, w);
            let mut own = Rng::new(s.seed).fork("holder");
            let on = c.things[thing].item.is_some();
            let on = on.then(|| c.holder(thing, Seat::Shown, has, &mut own));
            let on = on.flatten();
            out.actors.push(Actor {
                id: 2 << 32 | s.seed >> 32,
                placed: self.placed(on.unwrap_or(thing).index, s.spot, s.seed),
                holds: on.map(|_| thing.index).into_iter().collect(),
                asleep: false,
                clip: None,
                walk: None,
            });
        }
        self.doors(&now, area, &mut out.actors);
        if area == 0 {
            out.ground = self.flood(&now);
        }
        for (i, w) in self.tale.facts.ways.iter().enumerate() {
            if let (Some((a, _)), Some(span)) = (w.at, w.span)
                && self.tale.harmless.shuts[i]
                && a.area == area
                && !self.tale.open(i, &now, &self.story)
            {
                hides.push(span);
            }
        }
        hides.sort_unstable();
        hides.dedup();
        out.hides = Arc::new(hides);
        let midnight = f64::from(day(t)) * 24.0;
        let turn = self.turns.iter().map(|h| midnight + f64::from(*h));
        // Houses nobody knows anything of keep to halves of an hour.
        let half = (t * 2.0).floor() / 2.0 + 0.5;
        out.until = turn
            .chain([self.edge(t, &all), arrives, half])
            .filter(|e| *e > t)
            .fold(f64::MAX, f64::min);
        out
    }

    fn roam(&self, area: u32, now: &Clock, from: Point, to: Point, out: &mut Vec<Pose>) {
        let about = self.about(area, now.hour);
        let many = |r: Option<u32>| {
            let own = about.many.get(&r.unwrap_or(u32::MAX));
            own.copied().unwrap_or(1.0)
        };
        let guests = &about.guests;
        self.wild.poses(area, guests, now, (from, to), many, out);
    }

    fn person(&self, actor: u64, t: Time) -> Option<Person> {
        let animal = actor >> 32 == PET >> 32;
        let group = if animal { PET } else { 1 << 32 };
        let i = u32::try_from(actor ^ group).ok()?;
        let p = self.tale.people.get(i as usize)?;
        let c = self.tale.content;
        let all = self.days(t);
        let w = self.tale.moment(&all, &self.story).whereabouts(i, t);
        let about = match (p.trade, p.figure) {
            (_, Some(f)) => &c.figures[f].about,
            (Some(t), _) => &c.trades[t].about,
            _ => "",
        };
        let facts = &self.tale.facts;
        let pet = self
            .pets
            .binary_search_by_key(&i, |p| p.owner)
            .ok()
            .map(|n| &self.pets[n]);
        let mut about = about.to_owned();
        if let Some(pet) = pet {
            if animal {
                let to = pet.beside(facts.spot(w.place, w.stand));
                let follows = to != pet.home;
                let leaving = w.coming.map(|(p, s, _)| pet.beside(facts.spot(p, s)));
                let does = if w.asleep {
                    "sleeps".into()
                } else if leaving.is_some_and(|s| s != to) {
                    if follows {
                        format!("follows {}", p.given)
                    } else {
                        "heads home".into()
                    }
                } else if follows {
                    format!("keeps {} company", p.given)
                } else {
                    "rests at home".into()
                };
                let place = if follows { w.place } else { p.home };
                return Some(Person {
                    name: pet.name.clone(),
                    calling: "Pet".into(),
                    about: format!("Belongs to {}.", p.full()),
                    does,
                    at: facts.name(c, place).into(),
                    home: (pet.home.area, pet.home.at),
                    says: Vec::new(),
                });
            }
            let habit = if pet.visits.is_empty() {
                "stays at home"
            } else {
                "often comes along"
            };
            about = format!("{about} Their pet {} {habit}.", pet.name)
                .trim_start()
                .to_owned();
        } else if animal {
            return None;
        }
        let home = facts.spot(p.home, p.bed);
        let home = home.map_or((0, facts.places[p.home as usize].at), |s| (s.area, s.at));
        let calling = self.tale.calling(i);
        let mut letters = calling.chars();
        Some(Person {
            name: p.full(),
            calling: letters
                .next()
                .map_or_else(String::new, |l| l.to_uppercase().chain(letters).collect()),
            about,
            does: if w.asleep { "sleeps".into() } else { w.does },
            at: facts.name(c, w.place).into(),
            home,
            says: self
                .tale
                .says(i, t, &self.story)
                .into_iter()
                .take(2)
                .map(|s| s.text)
                .collect(),
        })
    }

    fn written(&self, area: u32, thing: u32) -> Option<String> {
        let all = self.written.get_or_init(|| self.tale.written(&self.world));
        all.get(&thing).filter(|_| area == 0).cloned()
    }

    fn moods(&self, area: u32, at: Point, t: Time) -> Vec<(Ref<Mood>, f32)> {
        let now = self.now(t);
        let events = &self.tale.content.events;
        let on = now.on.iter().filter_map(|(h, s)| {
            let (m, by) = events[h.event].mood?;
            Some((m, by * s * self.felt(h.scope, area, at)))
        });
        let signs = now.signs.iter().filter_map(|(h, i)| {
            let (m, by) = events[h.event].signs[*i].mood?;
            Some((m, by * self.felt(h.scope, area, at)))
        });
        signs.chain(on).filter(|m| m.1 > 0.0).collect()
    }

    fn events(&self) -> Vec<Event> {
        let all = self.tale.content.events.iter();
        all.map(|(_, name, e)| Event {
            name: name.into(),
            title: e.name.clone(),
        })
        .collect()
    }

    fn on(&self, area: u32, at: Point, t: Time) -> Vec<usize> {
        let now = self.now(t);
        let felt = now
            .on
            .iter()
            .filter(|(h, _)| self.felt(h.scope, area, at) > 0.5);
        felt.map(|(h, _)| usize::from(h.event.index)).collect()
    }

    fn next(&self, event: usize, area: u32, at: Point, t: Time) -> Option<(Time, u32, Point)> {
        let content = self.tale.content;
        let e = content.events.iter().nth(event)?.0;
        if !self.tale.calendar.may_be(e) {
            return None;
        }
        let when = |h: &Happening| {
            // When it is there in full, but not yet over.
            let fades = f64::from(content.events[e].fades);
            h.from + (fades + 0.2).max((h.to - h.from) * 0.35)
        };
        let mut other: Option<Happening> = None;
        for week in 0..2 * content::tale::YEAR / 7 {
            let from = t + f64::from(week) * 7.0 * 24.0;
            let to = from + 7.0 * 24.0;
            let all = self.tale.calendar.during(from, to, &self.story, content);
            for h in all.into_iter().filter(|h| h.event == e && h.from > t) {
                if self.felt(h.scope, area, at) > 0.5 {
                    return Some((when(&h), area, at));
                }
                other.get_or_insert(h);
            }
            if week * 7 >= SOON && other.is_some() {
                break;
            }
        }
        let h = other?;
        Some((when(&h), 0, self.sight(&h)))
    }

    fn journal(&self, req: &pact::stage::JournalRequest) -> pact::stage::Journal {
        let mut preview = self.preview.lock().unwrap_or_else(PoisonError::into_inner);
        preview.journal(&self.tale, req)
    }

    fn errands(&self) -> Vec<pact::stage::Errand> {
        self.tale.threads()
    }

    fn date(&self, t: Time) -> String {
        let d = day(t.max(0.0));
        let season = match Season::of(d) {
            Season::Spring => "spring",
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Winter => "winter",
        };
        let moon = match Phase::of(d) {
            Phase::New => "new moon",
            Phase::Waxing => "waxing moon",
            Phase::Full => "full moon",
            Phase::Waning => "waning moon",
        };
        format!("day {} of {season}, {moon}", d % SEASON + 1)
    }
}
