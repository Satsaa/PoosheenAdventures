//! The same rules in worlds as they are really made.

use content::creature::Moves;
use content::formula::Word;
use content::{Content, Ref};
use core_::{Dir8, Form, Point, World};
use pa_tale as tale;
use pact::stage::{Clock, Pose, Stage as _, Whose};
use pact::{TaleAsk, TaleGive};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tale::{Facts, Play, Story, Tale};
use world::{Made, Neighbours, Settings, make};

thread_local!(static TOLD: RefCell<Option<(Facts, TaleGive)>> = const { RefCell::new(None) });

fn tell(ask: &TaleAsk) -> TaleGive {
    let give = tale::real::tell(ask);
    TOLD.set(Some((tale::real::facts(ask), give.clone())));
    give
}

fn real<'c>(seed: u64, content: &'c Content) -> (Made<'c>, Facts, TaleGive) {
    let settings = Settings {
        land: land::Settings::sized(300, 220),
        ..Settings::default()
    };
    let neighbours = Neighbours {
        tale: Some(tell),
        ..Neighbours::default()
    };
    let made =
        make(seed, settings, content, &neighbours, &mut |_, _| true).expect("nobody said to stop");
    let (facts, give) = TOLD.take().expect("tales were asked for");
    (made, facts, give)
}

fn over(seeds: std::ops::Range<u64>, check: impl Fn(u64) + Sync) {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    && i < seeds.end
                {
                    check(i);
                }
            });
        }
    });
}

/// Takes away everything that events may shut and puts under water all that a flood may take, all at once and for good, and has the map walked again by the
/// prover that knows nothing of tales: everybody still gets everywhere, and as early.
fn shuts_nothing_needed(seed: u64, made: &Made, play: &Play) {
    let t = play.tale();
    let open = made.plan.fields.len();
    let shut: Vec<(u32, u32)> = (t.facts.ways.iter().zip(&t.harmless.shuts))
        .filter(|w| *w.1)
        .map(|(w, _)| {
            let area = w.at.expect("only what is somewhere can shut").0.area;
            (area, w.span.expect("only what is walked over can shut"))
        })
        .collect();
    // What more is wrong with some of it shut, and with the floods or without.
    let look = |shut: &[(u32, u32)], floods: bool| {
        let mut world = made.world.clone();
        for (p, tile) in play.floods().filter(|_| floods) {
            *world.areas[0].tile_mut(p).expect("on the map") = tile;
        }
        let mut gone = shut.to_vec();
        gone.sort_unstable();
        for (area, thing) in gone.iter().rev() {
            world.areas[*area as usize].things.remove(*thing as usize);
        }
        let proof = world::prove::prove(
            &world,
            open,
            &made.deep.built,
            &made.deep.treasures,
            t.content,
        );
        let news = proof.troubles.iter();
        let news = news.filter(|x| !made.proof.troubles.contains(x)).cloned();
        let news: Vec<String> = news.collect();
        (world, proof, news)
    };
    let (world, proof, news) = look(&shut, true);
    if !news.is_empty() {
        let mut by = Vec::new();
        if !look(&[], true).2.is_empty() {
            by.push("the floods alone".to_owned());
        }
        if !look(&shut, false).2.is_empty() {
            by.push("the shut ways without floods".to_owned());
        }
        // The fewest of the shut ways that still do it.
        let mut few = shut.clone();
        for w in &shut {
            let less: Vec<_> = few.iter().copied().filter(|x| x != w).collect();
            if !look(&less, false).2.is_empty() {
                few = less;
            }
        }
        for w in few {
            let thing = &made.world.areas[w.0 as usize].things[w.1 as usize];
            let name = t.content.things.name(content::Ref::new(thing.thing));
            by.push(format!("{name} at {:?} of area {}", thing.at, w.0));
        }
        panic!(
            "seed {seed}: {by:?} did this: {:?}",
            &news[..news.len().min(4)]
        );
    }
    for f in made.facts.iter().filter(|f| (f.area as usize) < open) {
        let area = f.area as usize;
        let round = |p: &world::Proof| p.at(area, world.areas[area].w, f.at).map(|x| p.round(x));
        assert_eq!(
            round(&proof),
            round(&made.proof),
            "seed {seed}, with {} ways shut: {f:?}",
            shut.len()
        );
    }
}

/// Looks at the stage over some days: nobody stands on another's tile, and whoever walks sets one foot before the
/// other. Answers how many were seen and how many of them walked.
fn plays_well(seed: u64, world: &World, play: &Play) -> (usize, usize) {
    let mut out = (0, 0);
    for step in 0..60 {
        let t = f64::from(step) * 1.37;
        for area in 0..world.areas.len() as u32 {
            let act = play.act(area, t);
            assert!(act.from <= t && act.until > t, "seed {seed}, hour {t}");
            assert_eq!(act, play.act(area, t), "seed {seed}, hour {t}");
            assert!(act.hides.is_sorted());
            let mut stood = BTreeSet::new();
            for a in &act.actors {
                out.0 += 1;
                let Some(w) = &a.walk else {
                    let new = stood.insert(a.placed.at);
                    assert!(new, "seed {seed}, hour {t}: two at {:?}", a.placed.at);
                    let wet = act.ground.iter().any(|g| g.0 == a.placed.at);
                    assert!(!wet, "seed {seed}, hour {t}: {a:?} stands in the flood");
                    continue;
                };
                out.1 += 1;
                assert!(w.from <= w.to && w.to > t - 2.0);
                for s in w.tiles.windows(2) {
                    let (a, b) = (s[0].0, s[1].0);
                    assert!((a.x - b.x).abs().max((a.y - b.y).abs()) == 1);
                }
            }
        }
    }
    out
}

/// Whoever is about is somewhere: at home, at work or on their way. One who knows no way waits for the time to be there,
/// unless somebody took their tile. And nobody jumps.
fn nobody_is_lost(seed: u64, world: &World, play: &Play) {
    let (t, story) = (play.tale(), Story::default());
    let look = |hour: f64| {
        let mut at: BTreeMap<u64, Vec<(u32, Point, bool)>> = BTreeMap::new();
        for area in 0..world.areas.len() as u32 {
            for a in play.act(area, hour).actors {
                let own = at.entry(a.id).or_default();
                match &a.walk {
                    None => own.push((area, a.placed.at, true)),
                    Some(w) => own.extend(w.tiles.first().map(|s| (area, s.0, false))),
                }
            }
        }
        at
    };
    for step in 0..40 {
        let hour = 30.0 + f64::from(step) * 1.37;
        let at = look(hour);
        let on = t.around(hour, &story);
        let moment = t.moment(&on, &story);
        let all: Vec<_> = (0..t.people.len() as u32)
            .map(|p| moment.whereabouts(p, hour))
            .collect();
        for (p, w) in all.iter().enumerate() {
            // A bed without a tile of its own is not seen.
            let Some(spot) = t.facts.spot(w.place, w.stand) else {
                continue;
            };
            let Some(own) = at.get(&(1 << 32 | p as u64)) else {
                let from = w.coming.and_then(|c| t.facts.spot(c.0, c.1));
                let from = from.expect("only who has no way is not seen");
                let stood = at.values().flatten();
                let taken = stood
                    .filter(|s| s.2)
                    .any(|s| (s.0, s.1) == (from.area, from.at));
                assert!(taken, "seed {seed}, hour {hour}: {p} is nowhere, {w:?}");
                continue;
            };
            if w.walks.is_none() {
                assert_eq!(own[..], [(spot.area, spot.at, true)], "seed {seed}");
            }
        }
    }
}

/// Animals that live in water are made for it. Answers how many there are.
fn swims_well(seed: u64, world: &World, content: &Content) -> usize {
    let mut many = 0;
    for area in &world.areas {
        for t in &area.things {
            let grown = content.grown_of(t.thing).and_then(|g| world.grown.get(g));
            let animal = |g: &&core_::Grown| g.rank == content::Role::Critter as u8;
            let Some(g) = grown
                .filter(animal)
                .filter(|_| is_wet(area, t.at) == Some(true))
            else {
                continue;
            };
            let own = life::creature(g, content).expect("the world was made with this content");
            let swims = matches!(
                own.going.moves,
                Moves::Swims | Moves::Floats | Moves::Flies | Moves::Slithers
            );
            let shelled = own.words.has(&Word::new("shelled"));
            assert!(swims || shelled, "seed {seed}: {} at {:?}", own.name, t.at);
            many += 1;
        }
    }
    many
}

/// Whether a tile is water or the like. Nothing for one of two halves.
fn is_wet(area: &core_::Area, p: Point) -> Option<bool> {
    let cell = area.tile(p).and_then(core_::Tile::whole)?;
    Some(matches!(cell.form, Form::Liquid { .. }))
}

/// Nobody has their place in a door, right before one, or in the passage between two rooms.
fn keeps_out_of_doors(seed: u64, world: &World, facts: &Facts) {
    let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    let ends = world.links.iter().flat_map(|l| [l.from, l.to]);
    let doors: BTreeSet<(u32, Point)> = ends
        .flat_map(|(area, p)| {
            // Under the sky a door looks south, and beside it there may be a bench.
            let before = sides.into_iter().filter(move |s| area != 0 || *s == (0, 1));
            let before = before.map(move |(x, y)| (area, Point::new(p.x + x, p.y + y)));
            before.chain([(area, p)])
        })
        .collect();
    for place in &facts.places {
        for s in place.tiles() {
            assert!(
                !doors.contains(&(s.area, s.at)),
                "seed {seed}: {s:?} is in a door"
            );
            // Something to do there may be in a narrow nook.
            let mut posts = place.posts.keys();
            if posts.any(|n| place.spots.get(usize::from(*n)) == Some(s)) {
                continue;
            }
            let area = &world.areas[s.area as usize];
            let [n, e, south, w] = sides.map(|(x, y)| {
                let tile = area.tile(Point::new(s.at.x + x, s.at.y + y));
                let whole = tile.and_then(core_::Tile::whole);
                whole.is_some_and(|c| c.form == Form::Floor)
            });
            assert!(
                (n || south) && (e || w),
                "seed {seed}: {s:?} is in a passage"
            );
        }
    }
}

/// What burns in the towns: houses, those with any light at 23, and how many are up in the evening and at night.
#[derive(Default, Debug)]
struct Lights {
    whole: usize,
    lit: usize,
    evening: f32,
    night: f32,
}

/// Windows tell who is home, and people do things where there is room for them. Answers what is seen of that.
fn is_lively(seed: u64, world: &World, play: &Play) -> (BTreeSet<String>, Lights) {
    let mut lights = Lights::default();
    let mut clips: BTreeSet<String> = BTreeSet::new();
    for day in 0..4 {
        for half in 0..48 {
            let hour = f64::from(half) / 2.0;
            let act = play.act(0, f64::from(day) * 24.0 + hour);
            assert_eq!(act.homes.len(), world.areas[0].buildings.len());
            assert!(act.homes.iter().all(|h| (0.0..=1.0).contains(h)));
            let up: f32 = act.homes.iter().sum();
            if half == 46 {
                // Dark towns are dead ones.
                let whole = |b: &&core_::Building| b.ruin == 0;
                let whole = world.areas[0].buildings.iter().filter(whole).count();
                let lit = act.homes.iter().filter(|h| **h > 0.0).count();
                lights.whole += whole;
                lights.lit += lit;
            }
            match half {
                4..8 => lights.night += up,
                40..44 => lights.evening += up,
                _ => {}
            }
            clips.extend(
                act.actors
                    .iter()
                    .filter_map(|a| a.clip.as_deref().map(Into::into)),
            );
        }
    }
    // Where somebody can keep a stall, it is a post of the square, where sellers look for one.
    let tale = play.tale();
    let mut bench = false;
    for p in &tale.facts.places {
        let sells = p.posts.values().any(|q| q.acts == "sell");
        let square = p.sorts.iter().any(|s| {
            let tags = &tale.content.sites[*s].tags;
            tags.iter().any(|t| t.0 == "square")
        });
        assert!(!sells || square, "seed {seed}: a stall no seller finds");
        let town = tale.facts.top(p.within.unwrap_or(0));
        let folk = tale
            .people
            .iter()
            .filter(|q| tale.facts.top(q.home) == town);
        // A hamlet may have nobody who sits about.
        let lives = p.within.is_some() && folk.count() > 12;
        bench |= square && lives && p.posts.values().any(|q| q.acts == "sit");
    }
    assert!(
        clips.contains("talk"),
        "seed {seed}: nobody talks: {clips:?}"
    );
    // Not every square has one.
    assert!(
        !bench || clips.contains("sit"),
        "seed {seed}: nobody sits: {clips:?}"
    );
    (clips, lights)
}

/// Whoever sits on something that stands turned looks where it does, at whatever hour. Answers the ways they look.
fn sits_as_the_seat_stands(seed: u64, world: &World, play: &Play, c: &Content) -> BTreeSet<Dir8> {
    let mut ways = BTreeSet::new();
    for (i, area) in world.areas.iter().enumerate() {
        let known = |t: &&core_::Placed| usize::from(t.thing) < c.things.len();
        let turned = |t: &&core_::Placed| c.things[Ref::new(t.thing)].turns;
        let seats = area.things.iter().filter(known).filter(turned);
        let seats: BTreeMap<Point, Dir8> = seats.map(|t| (t.at, t.facing)).collect();
        if seats.is_empty() {
            continue;
        }
        for hour in 6..24 {
            for a in play.act(i as u32, f64::from(hour)).actors {
                let sits = a.walk.is_none() && a.clip.as_deref() == Some("sit");
                if let Some(own) = seats.get(&a.placed.at).filter(|_| sits) {
                    assert_eq!(a.placed.facing, *own, "seed {seed}: at {:?}", a.placed.at);
                    ways.insert(*own);
                }
            }
        }
    }
    ways
}

/// Watches the wild for a while: everybody is on ground of one kind and height, goes without a jump, and is in the same
/// place whenever one asks for the same moment. Answers the clips that were seen, and how many got anywhere.
fn lives_well(
    seed: u64,
    world: &World,
    play: &Play,
    content: &Content,
) -> (BTreeSet<String>, usize) {
    let (mut clips, mut moved) = (BTreeSet::new(), 0);
    let mut look = |area: u32, (from, to): (Point, Point), hour: f64, start: f64| {
        let map = &world.areas[area as usize];
        let at = |seconds: f64| {
            let clock = Clock {
                hour,
                seconds,
                pace: 0.0,
            };
            let mut out = Vec::new();
            play.roam(area, &clock, from, to, &mut out);
            out
        };
        let mut old: BTreeMap<Whose, Pose> = BTreeMap::new();
        let first = at(start);
        for i in 0..400 {
            // Finely for a while, then at moments all over.
            let fine = i < 300;
            let seconds = start
                + if fine {
                    f64::from(i) * 0.05
                } else {
                    f64::from(i) * 7.3
                };
            let now = at(seconds);
            let mut seen = BTreeMap::new();
            for p in now {
                clips.insert(p.clip.to_string());
                assert!(p.part.is_none_or(|v| (0.0..=1.0).contains(&v)), "{p:?}");
                let flies = matches!(p.whose, Whose::Actor(id) if id >> 32 == 5);
                if flies {
                    continue;
                }
                // One without any ground to go on stays where it was put.
                if let Whose::Thing(i) = p.whose
                    && let home = map.things[i as usize].at
                    && (home.x as f32, home.y as f32) == p.at
                {
                    seen.insert(p.whose, p);
                    continue;
                }
                // Those of the water stay in it, and all others out of it.
                let wet = match p.whose {
                    Whose::Thing(i) => is_wet(map, map.things[i as usize].at),
                    Whose::Actor(_) => None,
                };
                // Between two tiles, both have to do.
                for x in [p.at.0.floor(), p.at.0.ceil()] {
                    for y in [p.at.1.floor(), p.at.1.ceil()] {
                        let q = Point::new(x as i32, y as i32);
                        let cell = map.tile(q).and_then(core_::Tile::whole);
                        let ok = cell.is_some_and(|c| {
                            c.level == p.level
                                && matches!(c.form, Form::Floor | Form::Liquid { .. })
                                && wet.is_none_or(|w| w == matches!(c.form, Form::Liquid { .. }))
                        });
                        assert!(
                            ok,
                            "seed {seed}, area {area}, {seconds} s: {p:?} on {cell:?}"
                        );
                    }
                }
                if let Some(o) = old.get(&p.whose).filter(|_| fine) {
                    let far = (p.at.0 - o.at.0).abs().max((p.at.1 - o.at.1).abs());
                    assert!(far < 1.0, "seed {seed}, {seconds} s: {o:?} jumps to {p:?}");
                    moved += usize::from(far > 0.0);
                }
                let twice = seen.insert(p.whose, p);
                assert!(twice.is_none(), "seed {seed}: {twice:?} is there twice");
            }
            if fine {
                old = seen;
            }
        }
        assert_eq!(first, at(start), "seed {seed}, area {area}");
    };
    let surface = &world.areas[0];
    let homes = surface.things.iter();
    let homes = homes.filter(|t| content.grown_of(t.thing).is_some());
    let homes: Vec<Point> = homes.map(|t| t.at).collect();
    for (i, hour) in [9.0, 17.0, 23.0].into_iter().enumerate() {
        let p = homes[(seed as usize * 31 + i * 97) % homes.len()];
        let by = |n: i32| Point::new(p.x + n, p.y + n);
        look(0, (by(-20), by(20)), hour, 1000.0 * i as f64);
    }
    // Whom one meets at a few spots is luck, so the look goes to where most are together too: a fight takes two.
    let near = |p: &Point, far: i32| {
        let close = |q: &&Point| (p.x - q.x).abs().max((p.y - q.y).abs()) <= far;
        homes.iter().filter(close).count()
    };
    let mut crowds: Vec<Point> = Vec::new();
    for i in 0..4 {
        let free = homes.iter().filter(|p| {
            let apart = |q: &Point| (p.x - q.x).abs().max((p.y - q.y).abs()) > 40;
            crowds.iter().all(apart)
        });
        let Some(p) = free.max_by_key(|p| near(p, 6)).copied() else {
            break;
        };
        crowds.push(p);
        let by = |n: i32| Point::new(p.x + n, p.y + n);
        look(0, (by(-10), by(10)), 11.0, 300.0 * f64::from(i));
    }
    for area in (1..world.areas.len()).step_by(world.areas.len() / 3 + 1) {
        let a = &world.areas[area];
        let whole = (Point::new(0, 0), Point::new(a.w.min(60), a.h.min(60)));
        look(area as u32, whole, 12.0, 50.0);
    }
    (clips, moved)
}

#[test]
fn tales_fit_real_worlds() {
    let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let c = Arc::new(c);
    let seen = std::sync::Mutex::new((0, 0, 0, 0, 0, 0, 0, 0));
    let done = std::sync::Mutex::new(BTreeSet::new());
    let lights = std::sync::Mutex::new(Lights::default());
    let swimmers = std::sync::Mutex::new(0);
    let bakers = std::sync::Mutex::new(0);
    let sat = std::sync::Mutex::new(BTreeSet::new());
    over(0..core_::trials(8), |seed| {
        let (made, facts, give) = real(seed, &c);
        assert_eq!(facts.flaws(), Vec::<String>::new(), "seed {seed}");
        keeps_out_of_doors(seed, &made.world, &facts);
        let again = real(seed, &c);
        assert_eq!(made.world.areas.len(), again.0.world.areas.len());
        assert!(
            made.world
                .areas
                .iter()
                .zip(&again.0.world.areas)
                .all(|(a, b)| a.things == b.things)
        );
        assert_eq!(made.world.grown, again.0.world.grown);
        let t = Tale::tell(facts, &c);
        assert!(t.harmless.holds(&t.facts, &c), "seed {seed}");
        let world = Arc::new(made.world.clone());
        let play = Play::of(&world, &c).expect("it has a tale");
        assert_eq!(play.tale().people.len(), t.people.len());
        // Snow asks for one moment at thousands of places, which is only worked out once.
        assert!(Arc::ptr_eq(&play.now(100.5), &play.now(100.5)));
        shuts_nothing_needed(seed, &made, &play);
        let (acts, own) = is_lively(seed, &world, &play);
        {
            let mut all = lights.lock().unwrap();
            all.whole += own.whole;
            all.lit += own.lit;
            all.evening += own.evening;
            all.night += own.night;
        }
        done.lock().unwrap().extend(acts);
        let trades = t.people.iter().filter_map(|p| p.trade);
        let bakes = trades.filter(|r| c.trades.name(*r) == "baker").count();
        *bakers.lock().unwrap() += bakes;
        let (acted, walked) = plays_well(seed, &world, &play);
        nobody_is_lost(seed, &world, &play);
        *swimmers.lock().unwrap() += swims_well(seed, &world, &c);
        for (p, own) in t.people.iter().enumerate() {
            let told = play.person(1 << 32 | p as u64, 21.0).expect("one of them");
            if let Some(bed) = t.facts.spot(own.home, own.bed) {
                assert_eq!(told.home, (bed.area, bed.at), "seed {seed}: {}", told.name);
            }
        }
        let ways = sits_as_the_seat_stands(seed, &world, &play, &c);
        sat.lock().unwrap().extend(ways);
        let (clips, moved) = lives_well(seed, &world, &play, &c);
        assert!(moved > 500, "seed {seed}: nobody moves");
        done.lock().unwrap().extend(clips);
        // Everybody was put in, on whole ground where nothing else is.
        let mut put = BTreeSet::new();
        for s in t.facts.places.iter().flat_map(tale::Place::tiles) {
            let a = &made.world.areas[s.area as usize];
            let cell = a
                .tile(s.at)
                .and_then(core_::Tile::whole)
                .expect("whole ground");
            assert_eq!(cell.form, Form::Floor);
            assert!(put.insert(*s));
        }
        assert_eq!(
            give.things.len(),
            t.people.len(),
            "seed {seed}: people are missing"
        );
        let mut stood = BTreeSet::new();
        for (area, p) in &give.things {
            assert!(made.world.areas[*area as usize].things.contains(p));
            assert!(stood.insert((*area, p.at)), "seed {seed}: two on one tile");
        }
        for (i, q) in t.quests.iter().enumerate() {
            for end in 0..q.ends.len() {
                t.walk(q, end, 0.0)
                    .unwrap_or_else(|e| panic!("seed {seed}, quest {i}: {e}"));
            }
        }
        let mut n = seen.lock().unwrap();
        n.0 += t.facts.places.len();
        n.1 += t.people.len();
        n.2 += t.quests.len();
        n.4 += t.harmless.shuts.iter().filter(|s| **s).count();
        n.5 += acted;
        n.6 += walked;
        n.7 += play.floods().count();
        n.3 += t.facts.places.iter().filter(|p| p.within.is_some()).count();
    });
    assert!(*swimmers.lock().unwrap() > 0, "nobody lives in water");
    let sat = sat.into_inner().unwrap();
    assert!(sat.len() > 2, "all sit alike: {sat:?}");
    // One small town may be up all together; the towns of the world are not.
    let lights = lights.into_inner().unwrap();
    println!("{lights:?}");
    let share = lights.lit as f32 / lights.whole as f32;
    assert!(
        (0.4..0.95).contains(&share),
        "too many or too few lit at 23: {lights:?}"
    );
    assert!(
        lights.evening > 4.0 * lights.night,
        "up at night: {lights:?}"
    );
    let done = done.into_inner().unwrap();
    let bakers = bakers.into_inner().unwrap();
    for clip in [
        "walk",
        "talk",
        "sit",
        "sleep",
        "graze",
        "alert",
        "windup",
        "attack",
        "recover",
        "hurt",
        "threat",
        "sell",
        "browse",
        "open-up",
        "carry-bread",
        "fetch-water",
    ] {
        // In a few small worlds there may be no baker.
        let nobody = clip == "carry-bread" && bakers == 0;
        assert!(
            nobody || done.contains(clip),
            "nobody is seen to {clip}: {done:?}"
        );
    }
    let n = seen.into_inner().unwrap();
    println!(
        "places, people, quests, places in towns, ways that may shut, actors seen, walking, floodable tiles: {n:?}"
    );
    assert!(
        n.0 > 80 && n.1 > 80 && n.2 > 8 && n.4 > 0 && n.6 > 50 && n.7 > 500,
        "{n:?}"
    );
}

/// Items that events bring are laid out on something.
fn lays_out_items(seed: u64, play: &Play, content: &Content) -> usize {
    let mut many = 0;
    for i in 0..120 {
        for a in &play.act(0, f64::from(i) * 13.0).actors {
            let known = usize::from(a.placed.thing) < content.things.len();
            let Some(own) = known.then(|| &content.things[Ref::new(a.placed.thing)]) else {
                continue;
            };
            assert!(own.item.is_none(), "{} lies bare, seed {seed}", own.name);
            for item in &a.holds {
                assert!(own.holds.as_ref().is_some_and(|h| h.shown), "{}", own.name);
                assert!(content.things[Ref::new(*item)].item.is_some());
                many += 1;
            }
        }
    }
    many
}

#[test]
fn items_of_events_are_laid_out_on_something() {
    let c = Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));
    let many = std::sync::Mutex::new(0);
    over(0..3, |seed| {
        let world = Arc::new(real(seed, &c).0.world);
        let play = Play::of(&world, &c).expect("it has a tale");
        *many.lock().unwrap() += lays_out_items(seed, &play, &c);
    });
    assert!(*many.lock().unwrap() > 0, "events bring nothing");
}

#[test]
fn owners_talk_about_named_pets() {
    use pact::stage::JournalRequest;
    let c = Arc::new(Content::embedded().unwrap());
    let mut home = false;
    let mut outing = false;
    for seed in 0..6 {
        let world = Arc::new(real(seed, &c).0.world);
        let play = Play::of(&world, &c).unwrap();
        let tale = play.tale();
        let mut preview = tale::Preview::default();
        let people = preview.journal(tale, &JournalRequest::default()).people;
        for owner in people {
            let Some((_, name)) = owner.calling.split_once("Owner of ") else {
                continue;
            };
            for hour in 6..24 {
                let time = f64::from(hour);
                let at = tale.whereabouts(owner.id, time, &Story::default());
                if at.asleep || at.walks.is_some() {
                    continue;
                }
                let mut ask = |action| {
                    let req = JournalRequest {
                        time,
                        action,
                        ..JournalRequest::default()
                    };
                    preview.journal(tale, &req).turn.unwrap()
                };
                let mut turn = ask(format!("speak:{}", owner.id));
                if let Some(chat) = turn.replies.iter().find(|r| r.id.ends_with("-chat")) {
                    turn = ask(chat.id.clone());
                }
                let pet = turn.replies.iter().find(|r| r.id.ends_with("-pet")).unwrap();
                assert_eq!(&*pet.label, format!("Tell me about {name}."));
                let answer = ask(pet.id.clone());
                assert_eq!(answer.speaker, owner.name);
                assert!(answer.line.contains(name));
                let stays = answer.line.contains("stays home");
                let joins = answer.line.contains("come along");
                if (stays && !home) || (joins && !outing) {
                    println!("Seed {seed}, {hour}:00 — {}", pet.label);
                    println!("{} — {}", owner.name, answer.line);
                }
                home |= stays;
                outing |= joins;
                if home && outing {
                    return;
                }
                if stays || joins {
                    break;
                }
            }
        }
    }
    panic!("Missing pet conversations (home={home}, outing={outing})");
}
