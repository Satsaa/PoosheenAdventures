//! The same rules in worlds as they are really made.

use content::Content;
use core_::{Form, Point, World};
use pa_tale as tale;
use pact::stage::{Clock, Pose, Stage as _, Whose};
use pact::{TaleAsk, TaleGive};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tale::{Facts, Play, Tale};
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
    let mut world = made.world.clone();
    for (p, tile) in play.floods() {
        *world.areas[0].tile_mut(p).expect("on the map") = tile;
    }
    let open = made.plan.fields.len();
    let mut gone: Vec<(usize, u32)> = Vec::new();
    for (w, _) in t.facts.ways.iter().zip(&t.harmless.shuts).filter(|w| *w.1) {
        let area = w.at.expect("only what is somewhere can shut").0.area;
        gone.push((
            area as usize,
            w.span.expect("only what is walked over can shut"),
        ));
    }
    gone.sort_unstable();
    for (area, thing) in gone.iter().rev() {
        world.areas[*area].things.remove(*thing as usize);
    }
    let proof = world::prove::prove(
        &world,
        open,
        &made.deep.built,
        &made.deep.treasures,
        t.content,
    );
    let news: Vec<_> = proof
        .troubles
        .iter()
        .filter(|x| !made.proof.troubles.contains(x))
        .collect();
    assert!(news.is_empty(), "seed {seed}: {news:?}");
    for f in made.facts.iter().filter(|f| (f.area as usize) < open) {
        let area = f.area as usize;
        let round = |p: &world::Proof| p.at(area, world.areas[area].w, f.at).map(|x| p.round(x));
        assert_eq!(round(&proof), round(&made.proof), "seed {seed}: {f:?}");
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

/// Windows tell who is home, and people do things where there is room for them. Answers what is seen of that.
fn is_lively(seed: u64, world: &World, play: &Play) -> BTreeSet<String> {
    let (mut night, mut evening) = (0.0, 0.0);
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
                let share = lit as f32 / whole.max(1) as f32;
                assert!(
                    whole < 10 || (0.4..0.95).contains(&share),
                    "seed {seed}: {lit} of {whole} houses are lit at 23"
                );
            }
            match half {
                4..8 => night += up,
                40..44 => evening += up,
                _ => {}
            }
            clips.extend(
                act.actors
                    .iter()
                    .filter_map(|a| a.clip.as_deref().map(Into::into)),
            );
        }
    }
    assert!(
        evening > 4.0 * night,
        "seed {seed}: {evening} houses up in the evening, {night} at night"
    );
    // Where somebody can keep a stall, it is a post of the square, where sellers look for one.
    let tale = play.tale();
    for p in &tale.facts.places {
        let sells = p.posts.values().any(|q| q.acts == "sell");
        let square = p.sorts.iter().any(|s| {
            let tags = &tale.content.sites[*s].tags;
            tags.iter().any(|t| t.0 == "square")
        });
        assert!(!sells || square, "seed {seed}: a stall no seller finds");
    }
    for c in ["talk", "sit"] {
        assert!(clips.contains(c), "seed {seed}: nobody does {c}: {clips:?}");
    }
    clips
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
                // Between two tiles, both have to do.
                for x in [p.at.0.floor(), p.at.0.ceil()] {
                    for y in [p.at.1.floor(), p.at.1.ceil()] {
                        let q = Point::new(x as i32, y as i32);
                        let cell = map.tile(q).and_then(core_::Tile::whole);
                        let ok = cell.is_some_and(|c| {
                            c.level == p.level
                                && matches!(c.form, Form::Floor | Form::Liquid { .. })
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
        shuts_nothing_needed(seed, &made, &play);
        let acts = is_lively(seed, &world, &play);
        done.lock().unwrap().extend(acts);
        let (acted, walked) = plays_well(seed, &world, &play);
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
    let done = done.into_inner().unwrap();
    for clip in [
        "walk",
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
        assert!(done.contains(clip), "nobody is seen to {clip}: {done:?}");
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
