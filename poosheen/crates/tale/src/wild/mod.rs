//! Animals and foes at any moment: where they are, and what they do.
//!
//! Each pack has ground of its own ([`land`]) and lives by turns ([`pack`]), in each of which it takes up a habit of the
//! content ([`turn`]). A moment is worked out from its number alone, and only for those who are near enough to be seen.

mod body;
mod land;
mod pack;
mod turn;

use crate::facts::PlaceId;
use body::Body;
use content::formula::Word;
use content::{Content, Role};
use core_::{Dir8, Placed, Point, Rng, World};
use land::{Claim, Claims, Land, Range, Sort};
use life::Species;
pub use pack::Company;
use pack::{Lot, Member, Pack};
use pact::stage::{Clock, Pose, Whose};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Steps between two of a kind who still belong together.
const TOGETHER: u8 = 8;
/// Tiles somebody may be moved to stand on free ground.
const HOP: i32 = 3;
/// Tiles between the homes of those who hunt and of those who are hunted.
const HUNT: i32 = 14;

struct Field {
    land: Land,
    claims: Claims,
    companies: Vec<Company>,
}

/// Those an event brings to a place.
pub struct Guest {
    pub place: PlaceId,
    pub id: u64,
    pub placed: Placed,
    pub grown: usize,
}

pub struct Wild {
    world: Arc<World>,
    content: Arc<Content>,
    /// By area, tiles that are kept free of them, and things of the map that somebody else plays.
    kept: Vec<Vec<Point>>,
    played: BTreeSet<(u32, u32)>,
    /// The country of a tile of the surface.
    region: Box<dyn Fn(Point) -> Option<u32> + Send + Sync>,
    fields: Vec<OnceLock<Field>>,
    bodies: Mutex<BTreeMap<usize, Arc<Body>>>,
}

/// A creature on the map with the ground it needs.
#[derive(Clone)]
struct Found {
    member: Member,
    sort: Sort,
    key: (u64, bool),
}

impl Wild {
    pub fn new(
        world: Arc<World>,
        content: Arc<Content>,
        kept: Vec<Vec<Point>>,
        played: BTreeSet<(u32, u32)>,
        region: Box<dyn Fn(Point) -> Option<u32> + Send + Sync>,
    ) -> Self {
        Self {
            fields: world.areas.iter().map(|_| OnceLock::new()).collect(),
            world,
            content,
            kept,
            played,
            region,
            bodies: Mutex::default(),
        }
    }

    fn body(&self, grown: usize) -> Arc<Body> {
        let lock = || self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(b) = lock().get(&grown) {
            return b.clone();
        }
        // Growing takes a moment, and nobody else has to wait for it.
        let of = &self.world.grown[grown];
        let creature =
            life::creature(of, &self.content).expect("the world was made with this content");
        let made = Arc::new(Body::new(&creature));
        lock().entry(grown).or_insert(made).clone()
    }

    fn field(&self, area: u32) -> &Field {
        self.fields[area as usize].get_or_init(|| self.settle(area))
    }

    /// Finds the packs of an area and shares its ground out among them.
    fn settle(&self, area: u32) -> Field {
        let map = &self.world.areas[area as usize];
        let content = &*self.content;
        let land = Land::new(map, content, self.kept[area as usize].iter().copied());
        let mut taken: BTreeSet<Point> = BTreeSet::new();
        let mut found: Vec<Found> = Vec::new();
        for (i, t) in map.things.iter().enumerate() {
            let Some(grown) = content.grown_of(t.thing) else {
                continue;
            };
            let Some(g) = self.world.grown.get(grown) else {
                continue;
            };
            let great = g.rank == Role::Boss as u8 || g.rank == Role::Miniboss as u8;
            let common = g.rank == Role::Critter as u8 || g.rank == Role::Enemy as u8;
            if !(great || common) || self.played.contains(&(area, i as u32)) {
                continue;
            }
            // Those who were put on half a tile or before a door live right beside it.
            let wet = |p: Point| {
                let cell = map.tile(p).and_then(core_::Tile::whole)?;
                Some(matches!(cell.form, core_::Form::Liquid { .. }))
            };
            let own = wet(t.at);
            let burrows = life::burrows(&g.words);
            let near = land.near(t.at, t.level, HOP, |p| {
                !taken.contains(&p)
                    && (own.is_none() || own == wet(p))
                    && (!burrows || land.soil(p))
            });
            let home = near.unwrap_or(t.at);
            if burrows && !land.soil(home) || !taken.insert(home) {
                continue;
            }
            let wet = wet(home) == Some(true);
            // Below the ground nothing comes or goes by itself.
            let lot = if common && area == 0 {
                Lot::Usual(Rng::new(t.seed).fork("many").unit() as f32)
            } else {
                Lot::Always
            };
            found.push(Found {
                member: Member {
                    whose: Whose::Thing(i as u32),
                    thing: t.thing,
                    grown,
                    seed: t.seed,
                    home,
                    facing: t.facing,
                    lot,
                },
                sort: Sort {
                    wet,
                    level: t.level,
                    burrows,
                },
                key: (g.seed, great),
            });
        }
        // Where another of its kind can stand, when there are more of them.
        for i in 0..found.len() {
            let f = found[i].clone();
            let Lot::Usual(lot) = f.member.lot else {
                continue;
            };
            let at = f.member.home;
            let around = (2..5).flat_map(|r| {
                Dir8::ALL.map(|d| {
                    let (x, y) = d.delta();
                    Point::new(at.x + x * r, at.y + y * r)
                })
            });
            let free = around.filter(|p| land.allows(*p, f.sort, false) && !taken.contains(p));
            let one = free.min_by_key(|p| Rng::new(f.member.seed).at(p.x, p.y).next_u64());
            let (Some(home), Whose::Thing(thing)) = (one, f.member.whose) else {
                continue;
            };
            taken.insert(home);
            found.push(Found {
                member: Member {
                    whose: Whose::Actor(3 << 32 | u64::from(thing)),
                    seed: f.member.seed ^ 1,
                    home,
                    lot: Lot::More(lot),
                    ..f.member
                },
                sort: f.sort,
                key: f.key,
            });
        }
        let mut claims = Claims::new(&land);
        let packs = self.gather(area, &land, &mut claims, found, |_| false);
        Field {
            companies: self.accompany(packs, &land),
            land,
            claims,
        }
    }

    /// Puts those together who belong together, and gives each pack its ground.
    fn gather(
        &self,
        area: u32,
        land: &Land,
        claims: &mut Claims,
        found: Vec<Found>,
        also: impl Fn(Point) -> bool,
    ) -> Vec<Pack> {
        let at: BTreeMap<Point, usize> = found
            .iter()
            .enumerate()
            .map(|(i, f)| (f.member.home, i))
            .collect();
        let mut group: Vec<Option<usize>> = vec![None; found.len()];
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..found.len() {
            if group[i].is_some() {
                continue;
            }
            let n = groups.len();
            let mut own = Vec::new();
            land.around(found[i].member.home, found[i].sort, TOGETHER, |p| {
                for q in [p].into_iter().chain(Dir8::CARDINAL.map(|d| p.step(d))) {
                    if let Some(&j) = at.get(&q)
                        && group[j].is_none()
                        && found[j].key == found[i].key
                        && found[j].sort == found[i].sort
                    {
                        group[j] = Some(n);
                        own.push(j);
                    }
                }
            });
            own.sort_unstable();
            groups.push(own);
        }
        let way = |i: usize| self.world.grown[found[i].member.grown].way;
        let range = |i: usize| {
            let ways = &self.content.ways;
            let own = ways[content::Ref::new(way(i))].range;
            // The great have a hall to themselves, and use it.
            if found[i].key.1 {
                own.saturating_mul(2)
            } else {
                own
            }
        };
        let asks: Vec<Claim> = groups
            .iter()
            .map(|g| Claim {
                homes: g.iter().map(|i| found[*i].member.home).collect(),
                sort: found[g[0]].sort,
                // Without ground to go on it stays where it is.
                steps: {
                    let f = &found[g[0]];
                    let home = f.member.home;
                    let goes = land.allows(home, f.sort, also(home));
                    if goes { range(g[0]) } else { 0 }
                },
            })
            .collect();
        claims.stake(land, &asks, also);
        let mut out = Vec::new();
        for mut left in groups {
            // Others may have come between them. Then they are packs of their own.
            while let Some(&first) = left.first() {
                let tiles = claims.piece(land, found[first].member.home);
                let has: BTreeSet<Point> = tiles.iter().copied().collect();
                let (own, rest): (Vec<usize>, Vec<usize>) = left
                    .into_iter()
                    .partition(|i| has.contains(&found[*i].member.home));
                left = rest;
                let f = &found[first];
                let g = &self.world.grown[f.member.grown];
                let species =
                    Species::of(g, &self.content).expect("the world was made with this content");
                let mut words = species.words;
                words.add(self.content.ways[species.way].temper.word());
                if f.sort.wet {
                    words.add("wades");
                }
                if self.world.areas[area as usize].dim.is_some() {
                    words.add("below");
                }
                out.push(Pack {
                    level: f.sort.level,
                    region: (area == 0).then(|| (self.region)(f.member.home)).flatten(),
                    rng: Rng::new(f.member.seed).fork("life"),
                    way: species.way,
                    words,
                    range: Range::new(tiles),
                    members: own.iter().map(|i| found[*i].member.clone()).collect(),
                });
            }
        }
        out
    }

    /// Brings those who hunt together with those they hunt.
    fn accompany(&self, packs: Vec<Pack>, land: &Land) -> Vec<Company> {
        let mut packs: Vec<Option<Pack>> = packs.into_iter().map(Some).collect();
        let mut out = Vec::new();
        for i in 0..packs.len() {
            let Some(own) = packs[i].take() else { continue };
            let far = |p: &Pack| {
                let (a, b) = (p.members[0].home, own.members[0].home);
                (a.x - b.x).abs().max((a.y - b.y).abs())
            };
            let suits = |p: &Option<Pack>| {
                let p = p.as_ref()?;
                // A shore ends every hunt.
                let wades = |p: &Pack| p.words.keys().contains(&Word::key("wades"));
                let near = far(p) <= HUNT && p.level == own.level && wades(p) == wades(&own);
                // A hunt pools the two ranges. A tunneller must be able to
                // use the other pack's ground as well as its own.
                let can_share = |a: &Pack, b: &Pack| {
                    !life::burrows(a.words.keys()) || b.range.tiles.iter().all(|q| land.soil(*q))
                };
                let one = near
                    && can_share(&own, p)
                    && can_share(p, &own)
                    && (pack::hunts(&own.words, &p.words, &self.content)
                        || pack::hunts(&p.words, &own.words, &self.content))
                    && pack::touch(&own.range, &p.range);
                one.then(|| far(p))
            };
            let other = (i + 1..packs.len())
                .filter_map(|j| Some((suits(&packs[j])?, j)))
                .min();
            let mut both = vec![own];
            both.extend(other.and_then(|(_, j)| packs[j].take()));
            // Who hunts is the first.
            if both.len() == 2 && !pack::hunts(&both[0].words, &both[1].words, &self.content) {
                both.swap(0, 1);
            }
            out.push(Company::new(both));
        }
        out
    }

    /// Those an event has brought, on what ground is left. `free`: tiles of theirs that are otherwise kept free.
    pub fn invite(&self, area: u32, guests: Vec<Guest>, free: &BTreeSet<Point>) -> Vec<Company> {
        if guests.is_empty() {
            return Vec::new();
        }
        let field = self.field(area);
        let mut claims = field.claims.clone();
        let mut left = guests;
        let mut packs = Vec::new();
        while let Some(place) = left.first().map(|g| g.place) {
            let (own, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|g| g.place == place);
            left = rest;
            let found = own.into_iter().filter_map(|g| {
                let burrows = life::burrows(&self.world.grown.get(g.grown)?.words);
                if burrows && !field.land.soil(g.placed.at) {
                    return None;
                }
                Some(Found {
                    sort: Sort {
                        wet: false,
                        level: g.placed.level,
                        burrows,
                    },
                    // All of one place are together, whatever they are.
                    key: (u64::from(place), false),
                    member: Member {
                        whose: Whose::Actor(g.id),
                        thing: g.placed.thing,
                        grown: g.grown,
                        seed: g.placed.seed,
                        home: g.placed.at,
                        facing: g.placed.facing,
                        lot: Lot::Always,
                    },
                })
            });
            let found = found.collect();
            packs.extend(self.gather(area, &field.land, &mut claims, found, |p| free.contains(&p)));
        }
        packs.into_iter().map(|p| Company::new(vec![p])).collect()
    }

    /// Everybody who may be seen in a box of tiles. `many`: how many times as many as usual live in a country.
    pub fn poses(
        &self,
        area: u32,
        guests: &[Company],
        clock: &Clock,
        (from, to): (Point, Point),
        many: impl Fn(Option<u32>) -> f32,
        out: &mut Vec<Pose>,
    ) {
        let field = self.field(area);
        let body = |i: usize| self.body(i);
        let all = field.companies.iter().chain(guests);
        for c in all.filter(|c| c.near(from, to)) {
            let [now, before] = c.now(clock, &self.content, &field.land, &body);
            let t = (clock.seconds - now.from) as f32;
            for (p, tracks) in c.packs.iter().zip(&now.tracks) {
                let many = many(p.region);
                for (m, track) in p.members.iter().zip(tracks) {
                    let mut s = track.at(t);
                    // The path belongs to the individual, not to the skin it is wearing.
                    if let Some(rule) = life::shift::rule(&self.world.grown[m.grown], &self.content)
                    {
                        use life::shift::Shape;
                        match life::shift::at(rule, m.seed, clock.hour) {
                            Shape::Usual => {}
                            Shape::Changing(portion) => {
                                s.clip = Arc::from("idle@mist");
                                s.part = Some(portion);
                            }
                            Shape::Other => {
                                // Only the first strike is shared across plans. A flier
                                // has its own wingbeat and keeps flying while at rest.
                                let base = s.clip.split(['-', '@']).next().unwrap_or("idle");
                                let index = match base {
                                    "walk" => 1,
                                    "alert" => 2,
                                    "hurt" => 3,
                                    "windup" => 4,
                                    "attack" => 5,
                                    "recover" => 6,
                                    _ => 0,
                                };
                                static CLIPS: std::sync::LazyLock<[Arc<str>; 7]> =
                                    std::sync::LazyLock::new(|| {
                                        [
                                            "idle", "walk", "alert", "hurt", "windup", "attack",
                                            "recover",
                                        ]
                                        .map(|name| Arc::from(format!("{name}@other")))
                                    });
                                if index < 2 {
                                    s.part = None;
                                }
                                s.clip = CLIPS[index].clone();
                            }
                        }
                    }
                    out.push(Pose {
                        whose: m.whose,
                        thing: m.thing,
                        seed: m.seed,
                        at: s.at,
                        level: p.level,
                        up: s.up,
                        facing: s.facing,
                        clip: s.clip,
                        part: s.part,
                        there: m.there(many),
                    });
                }
            }
            for turn in [&now, &before] {
                let t = (clock.seconds - turn.from) as f32;
                for (pack, f) in turn
                    .flights
                    .iter()
                    .filter(|(_, f)| (f.from..f.to).contains(&t))
                {
                    let p = &c.packs[*pack];
                    let m = &p.members[f.by];
                    let s = f.at(t);
                    let whose = Rng::new(m.seed).fork("shot").nth(f.nth).next_u64() >> 32;
                    out.push(Pose {
                        whose: Whose::Actor(5 << 32 | whose),
                        thing: m.thing,
                        seed: m.seed,
                        at: s.at,
                        level: p.level,
                        up: s.up,
                        facing: s.facing,
                        clip: s.clip,
                        part: s.part,
                        there: m.there(many(p.region)),
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::habit::{Between, Deed, Habit};
    use life::Circumstances;

    /// Whatever grows has something to do at any hour, and whoever has phases gets through them.
    #[test]
    fn nobody_is_without_habits() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let ranks = [Role::Critter, Role::Enemy, Role::Miniboss, Role::Boss];
        for (plan, name, _) in c.plans.iter() {
            for (seed, rank) in (0..12).flat_map(|s| ranks.map(|r| (s, r))) {
                let lives = Circumstances {
                    rank,
                    ..Circumstances::default()
                };
                let species = Species::new(plan, &lives, seed, &c);
                let mut words = species.words;
                words.add(c.ways[species.way].temper.word());
                let has = |between: Option<Between>, hour: f32| {
                    c.habits.iter().any(|(.., h)| {
                        h.between == between
                            && h.prey.is_none()
                            && h.many == 1
                            && h.hours.is_none_or(|h| crate::calendar::between(hour, h))
                            && words.weigh(&h.fit) > 0.0
                    })
                };
                for hour in 0..24 {
                    assert!(has(None, hour as f32), "a {rank:?} {name} at {hour}");
                }
                if matches!(rank, Role::Miniboss | Role::Boss) {
                    let all = [Between::Breaks, Between::Returns];
                    assert!(all.iter().all(|b| has(Some(*b), 12.0)), "{rank:?} {name}");
                }
            }
        }
    }

    /// What passes for a thing shows its front while it does, as most things have no other side. Then it goes on as it
    /// likes.
    #[test]
    fn who_passes_for_a_thing_shows_its_front() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let mut seen = 0;
        for (plan, name, _) in c.plans.iter().filter(|p| !p.2.things.is_empty()) {
            let own = Species::new(plan, &Circumstances::default(), 1, &c).member(0, &c);
            let body = Body::new(&own);
            let shows = |h: &Habit| {
                let mut all = h.beats.iter().filter_map(|b| b.all.as_ref());
                all.any(|d| matches!(d, Deed::Do { front: true, .. }))
            };
            let mut habits = c.habits.iter().map(|h| h.2);
            let habit = habits
                .find(|h| shows(h) && own.words.weigh(&h.fit) > 0.0)
                .unwrap_or_else(|| panic!("{name} never shows its front"));
            let part = turn::Part {
                body: &body,
                role: turn::Role::Other,
                phase: 0,
                before: 0,
                way: turn::Way::new((0..5).map(|x| Point::new(x, 0)).collect()),
                looks: (Dir8::N, Dir8::W),
            };
            let (tracks, _) = turn::play(&[part], habit, 60.0, &Rng::new(5), |_, _, far| far);
            let at = |t: f32| tracks[0].at(t).facing;
            assert_eq!(at(1.0), Dir8::S, "{name}");
            assert!((0..600).any(|t| at(t as f32 * 0.1) == Dir8::E), "{name}");
            assert_eq!(at(60.1), Dir8::W, "{name}");
            seen += 1;
        }
        assert!(seen > 0);
    }
}
