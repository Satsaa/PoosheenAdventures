//! What must hold in every world, looked for in finished ones.

use content::{Content, Lay, Ref, Stands};
use core_::{Area, Form, Point};
use pa_world::{Made, Neighbours, Settings, make};
use std::collections::BTreeSet;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> = LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

fn world(seed: u64, w: i32, h: i32) -> Made<'static> {
    let settings = Settings { land: land::Settings::sized(w, h), ..Settings::default() };
    make(seed, settings, &CONTENT, &Neighbours::default(), &mut |_, _| true).expect("nobody said to stop")
}

/// Checks worlds of several seeds side by side and tells of all that is wrong at once.
fn all(check: impl Fn(u64, &Made, &mut Vec<String>) + Sync) {
    static WORLDS: LazyLock<Vec<(u64, Made<'static>)>> = LazyLock::new(|| {
        let sizes = [(200, 150), (300, 220), (140, 260)];
        std::thread::scope(|s| {
            let of = |seed: u64| {
                let (w, h) = sizes[seed as usize % 3];
                s.spawn(move || (seed, world(seed, w, h)))
            };
            let hands: Vec<_> = (1..=12).map(of).collect();
            hands.into_iter().map(|h| h.join().expect("a world came out")).collect()
        })
    });
    let mut wrong = Vec::new();
    for (seed, made) in WORLDS.iter() {
        let mut here = Vec::new();
        check(*seed, made, &mut here);
        wrong.extend(here.into_iter().take(6).map(|w| format!("seed {seed}: {w}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn all_that_is_promised_can_be_reached_and_no_step_strands_one() {
    all(|_, made, wrong| {
        wrong.extend(made.proof.troubles.iter().cloned());
        for (z, zone) in made.plan.zones.iter().enumerate() {
            let share = made.proof.share(zone.field, made.world.areas[zone.field].w, &zone.tiles);
            // Hollows too small for anything hold trees at most.
            let matters = zone.tiles.len() >= pa_world::plan::LEDGE || !made.plan.anchors[z].is_empty();
            if made.plan.stage[z].is_some() && matters && share < 0.95 {
                wrong.push(format!("{share} of zone {z} at {:?} reached", zone.heart));
            }
        }
        if made.deep.built.len() < made.plan.delves.len() {
            wrong.push("a place was planned and never dug".into());
        }
    });
}

#[test]
fn nothing_needed_lies_behind_a_secret() {
    all(|_, made, wrong| {
        for d in made.plan.delves.iter().filter(|d| d.secret) {
            for t in &d.holds {
                let grants = CONTENT.things[*t].item.as_ref().is_some_and(|i| !i.grants.is_empty());
                if d.end || grants {
                    wrong.push(format!("{} in a secret at {:?}", CONTENT.things[*t].name, d.sites[0].front));
                }
            }
        }
    });
}

#[test]
fn every_key_of_the_plan_lies_somewhere() {
    all(|_, made, wrong| {
        let found: BTreeSet<u16> = made.deep.treasures.iter().map(|t| t.item.index).collect();
        for k in &made.plan.keys {
            if !found.contains(&k.1.index) {
                wrong.push(format!("{} is nowhere", CONTENT.things[k.1].name));
            }
        }
    });
}

fn whole(area: &Area, p: Point) -> Option<(Form, i8)> {
    area.tile(p).and_then(pa_world::field::whole).map(|c| (c.form, c.level))
}

#[test]
fn nothing_stands_in_a_wall_the_water_or_a_house() {
    all(|_, made, wrong| {
        for (k, a) in made.world.areas.iter().enumerate().take(made.plan.fields.len()) {
            let mut solid: BTreeSet<Point> = BTreeSet::new();
            for t in &a.things {
                if CONTENT.grown_of(t.thing).is_some() {
                    let there = whole(a, t.at).map(|c| c.0);
                    let house = a.buildings.iter().any(|b| b.cell(t.at.x - b.at.x, t.at.y - b.at.y) != 0);
                    if house || matches!(there, None | Some(Form::Wall { .. } | Form::Void | Form::Fall { .. })) {
                        wrong.push(format!("a creature in {there:?} at {:?} of area {k}, house {house}", t.at));
                    }
                    continue;
                }
                let kind = &CONTENT.things[Ref::new(t.thing)];
                if kind.stands != Stands::Floor || !kind.solid {
                    continue;
                }
                for y in 0..i32::from(t.span.1.max(1)) {
                    for x in 0..i32::from(t.span.0.max(1)) {
                        let p = Point::new(t.at.x + x, t.at.y + y);
                        // The half tiles along a wall may be filled up with rocks.
                        let floor = a.tile(p).is_some_and(|t| t.cells.iter().any(|c| c.form == Form::Floor));
                        let house = a.buildings.iter().any(|b| b.cell(p.x - b.at.x, p.y - b.at.y) == 15);
                        if !floor || house {
                            wrong.push(format!("{} at {p:?} of area {k}, house {house}", kind.name));
                        }
                        if !solid.insert(p) {
                            wrong.push(format!("{} in something else at {p:?} of area {k}", kind.name));
                        }
                    }
                }
            }
        }
    });
}

#[test]
fn ways_in_are_free() {
    all(|_, made, wrong| {
        for d in &made.plan.delves {
            for s in d.sites.iter().filter(|s| s.needs.is_empty()) {
                let a = &made.world.areas[s.field];
                let on = |t: &&core_::Placed| {
                    let q = Point::new(s.front.x - t.at.x, s.front.y - t.at.y);
                    let within = (0..i32::from(t.span.0.max(1))).contains(&q.x) && (0..i32::from(t.span.1.max(1))).contains(&q.y);
                    within && CONTENT.grown_of(t.thing).is_none() && CONTENT.things[Ref::new(t.thing)].solid
                };
                if let Some(t) = a.things.iter().find(on) {
                    wrong.push(format!("{} before the door at {:?}", CONTENT.things[Ref::new(t.thing)].name, s.front));
                }
            }
        }
    });
}

#[test]
fn somebody_lives_near_the_start() {
    all(|_, made, wrong| {
        if !made.facts.iter().any(|f| matches!(f.what, pact::What::Town(_)) && f.round == 0) {
            wrong.push("no town one can walk to at once".into());
        }
    });
}

#[test]
fn what_bars_a_way_can_be_undone() {
    for (_, name, c) in CONTENT.crossings.iter() {
        for lay in &c.lay {
            let Lay::Bar(of) = lay else { continue };
            for (t, _) in of {
                let t = &CONTENT.things[*t];
                let known = t.gate.is_some() || t.tags.iter().any(|t| t.0 == "one-way");
                assert!(known, "{name}: {} has no gate", t.name);
            }
        }
    }
}

#[test]
fn a_seed_gives_one_world_on_any_number_of_threads() {
    let on = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let made = pool.install(|| world(5, 220, 160));
        format!("{:?} {:?} {:?}", made.world, made.facts, made.plan.start)
    };
    let (one, many) = (on(1), on(7));
    assert!(one == many, "it depends on how the work was spread");
}

#[test]
fn it_stops_when_told() {
    let settings = Settings { land: land::Settings::sized(140, 110), ..Settings::default() };
    let mut asked = 0;
    make(3, settings, &CONTENT, &Neighbours::default(), &mut |_, _| {
        asked += 1;
        true
    });
    assert!(asked > 15);
    for stop in [1, asked / 3, asked / 2, asked - 1] {
        let mut n = 0;
        let made = make(3, settings, &CONTENT, &Neighbours::default(), &mut |_, _| {
            n += 1;
            n < stop
        });
        assert!(made.is_none() && n == stop, "told to stop at {stop}, went on to {n}");
    }
}

#[test]
fn people_meet_where_the_towns_have_room_for_it() {
    use pact::{TaleAsk, TaleGive};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static MET: AtomicUsize = AtomicUsize::new(0);
    fn tell(ask: &TaleAsk) -> TaleGive {
        let meet: BTreeSet<Point> = ask.spots.iter().filter(|s| s.1.what == "middle").map(|s| s.1.at).collect();
        let area = &ask.world.areas[0];
        for p in &meet {
            let taken = area.things.iter().any(|t| {
                CONTENT.grown_of(t.thing).is_none() && t.at == *p && CONTENT.things[Ref::new(t.thing)].solid
            });
            assert!(!taken && matches!(whole(area, *p), Some((Form::Floor, _))), "nobody can stand at {p:?}");
        }
        let facts = tale::real::facts(ask);
        let square = |p: &&tale::Place| p.sorts.iter().any(|s| CONTENT.sites[*s].tags.iter().any(|t| t.0 == "square"));
        let there = facts.places.iter().filter(square).filter(|p| p.spots.iter().any(|s| meet.contains(&s.at)));
        assert!(meet.is_empty() || there.count() > 0, "tale has its squares somewhere else");
        MET.fetch_add(usize::from(!meet.is_empty()), Ordering::Relaxed);
        tale::real::tell(ask)
    }
    let settings = Settings { land: land::Settings::sized(300, 220), ..Settings::default() };
    for seed in [3, 11, 41] {
        make(seed, settings, &CONTENT, &Neighbours { tale: Some(tell), ..Neighbours::default() }, &mut |_, _| true);
    }
    assert!(MET.load(Ordering::Relaxed) > 0, "no town of any world has a place to meet");
}

/// Whole countries of the size worlds usually have: small ones hold too few bridges to show what is wrong.
#[test]
fn bridges_and_stairs_of_large_worlds_rest_on_ground() {
    let seeds: Vec<u64> = (1..=16).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let look = |seed: u64| {
        let made = world(seed, 480, 360);
        let a = &made.world.areas[0];
        let mut wrong = Vec::new();
        let known = |t: &&core_::Placed| CONTENT.grown_of(t.thing).is_none();
        let spans: Vec<_> = a
            .things
            .iter()
            .filter(known)
            .map(|t| (t, &CONTENT.things[Ref::new(t.thing)]))
            .filter(|(_, k)| matches!(k.stands, Stands::Across | Stands::Up))
            .collect();
        let bits = |of: Vec<(i32, i32, u8)>| {
            of.into_iter().flat_map(|(x, y, m)| (0..4u8).filter(move |t| m >> t & 1 == 1).map(move |t| (x, y, t)))
        };
        // Stairs up several walls stand on each other.
        let covered: BTreeSet<(i32, i32, u8)> =
            spans.iter().filter(|s| s.1.stands == Stands::Up).flat_map(|s| bits(town::Strip::of(s.0).tiles())).collect();
        for (t, k) in &spans {
            let rests = town::Strip::of(t).ends().map(|e| {
                bits(e).all(|(x, y, t)| {
                    let c = a.cell(Point::new(x, y), core_::Tri::ALL[usize::from(t)]);
                    c.is_some_and(|c| c.form == Form::Floor) || covered.contains(&(x, y, t))
                })
            });
            let dock = k.tags.iter().any(|t| t.0 == "dock");
            if !(rests[0] && rests[1]) && !(dock && rests[0]) {
                wrong.push(format!("seed {seed}: {} at {:?} has no ground at an end: {rests:?}", k.name, t.at));
            }
        }
        wrong.extend(made.proof.troubles.iter().map(|t| format!("seed {seed}: {t}")));
        wrong
    };
    let wrong: Vec<String> = std::thread::scope(|s| {
        let work = || {
            let mut wrong = Vec::new();
            while let Some(seed) = seeds.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                wrong.extend(look(*seed));
            }
            wrong
        };
        let hands: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().expect("a world came out")).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
