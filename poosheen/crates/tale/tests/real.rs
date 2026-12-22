//! The same rules in worlds as they are really made.

use content::{Content, Ref};
use core_::Form;
use pa_tale as tale;
use pact::{TaleAsk, TaleGive, TownAsk, TownGive};
use std::cell::RefCell;
use std::collections::BTreeSet;
use tale::{Facts, Tale};
use world::{Made, Neighbours, Settings, make};

mod hamlet;

thread_local!(static TOLD: RefCell<Option<Facts>> = const { RefCell::new(None) });

fn tell(ask: &TaleAsk) -> TaleGive {
    TOLD.set(Some(tale::real::facts(ask)));
    tale::real::tell(ask)
}

fn real<'c>(seed: u64, towns: bool, content: &'c Content) -> (Made<'c>, Facts) {
    let settings = Settings {
        land: land::Settings::sized(300, 220),
        ..Settings::default()
    };
    let town: Option<fn(&TownAsk) -> TownGive> = if towns { Some(hamlet::build) } else { None };
    let neighbours = Neighbours {
        town,
        tale: Some(tell),
    };
    let made =
        make(seed, settings, content, &neighbours, &mut |_, _| true).expect("nobody said to stop");
    (made, TOLD.take().expect("tales were asked for"))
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

#[test]
fn tales_fit_real_worlds() {
    let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let seen = std::sync::Mutex::new((0, 0, 0, 0));
    over(0..8, |seed| {
        let (made, facts) = real(seed, true, &c);
        assert_eq!(facts.flaws(), Vec::<String>::new(), "seed {seed}");
        let again = real(seed, true, &c);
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
        // Everybody was put in, on whole ground where nothing else is.
        let mut put = BTreeSet::new();
        for s in t
            .facts
            .places
            .iter()
            .flat_map(|p| p.spots.iter().chain(&p.free))
        {
            let a = &made.world.areas[s.area as usize];
            let cell = a
                .tile(s.at)
                .and_then(core_::Tile::whole)
                .expect("whole ground");
            assert_eq!(cell.form, Form::Floor);
            assert!(put.insert(*s));
        }
        let folk = made.world.areas.iter().map(|a| {
            let on = a.things.iter().filter(|t| {
                c.grown_of(t.thing).map_or_else(
                    || {
                        c.things[Ref::new(t.thing)]
                            .tags
                            .iter()
                            .any(|t| t.0 == "folk")
                    },
                    |g| {
                        made.world
                            .grown
                            .get(g)
                            .is_some_and(|g| g.rank == content::Role::Folk as u8)
                    },
                )
            });
            on.count()
        });
        assert!(
            folk.sum::<usize>() >= t.people.len() / 2,
            "seed {seed}: people are missing"
        );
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
        n.3 += t.facts.places.iter().filter(|p| p.within.is_some()).count();
    });
    let n = seen.into_inner().unwrap();
    println!("places, people, quests, places in towns: {n:?}");
    assert!(n.0 > 80 && n.1 > 80 && n.2 > 8, "{n:?}");
}

/// Without anybody to build towns there is still a tale, only a lonely one.
#[test]
fn a_world_without_towns_is_fine() {
    let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let (made, facts) = real(3, false, &c);
    let t = Tale::tell(facts, &c);
    println!(
        "{} places, {} people, {} quests",
        t.facts.places.len(),
        t.people.len(),
        t.quests.len()
    );
    assert!(made.proof.troubles.is_empty() || !t.facts.places.is_empty());
}
