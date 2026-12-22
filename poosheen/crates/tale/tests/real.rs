//! The same rules in worlds as they are really made.

use content::Content;
use core_::Form;
use pa_tale as tale;
use pact::{TaleAsk, TaleGive};
use std::cell::RefCell;
use std::collections::BTreeSet;
use tale::{Facts, Tale};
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

/// Takes away everything that events may shut, all at once and for good, and has the map walked again by the
/// prover that knows nothing of tales: everybody still gets everywhere, and as early.
fn shuts_nothing_needed(seed: u64, made: &Made, t: &Tale) {
    let mut world = made.world.clone();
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

#[test]
fn tales_fit_real_worlds() {
    let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let seen = std::sync::Mutex::new((0, 0, 0, 0, 0));
    over(0..8, |seed| {
        let (made, facts, give) = real(seed, &c);
        assert_eq!(facts.flaws(), Vec::<String>::new(), "seed {seed}");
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
        shuts_nothing_needed(seed, &made, &t);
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
        n.3 += t.facts.places.iter().filter(|p| p.within.is_some()).count();
    });
    let n = seen.into_inner().unwrap();
    println!("places, people, quests, places in towns, ways that may shut: {n:?}");
    assert!(n.0 > 80 && n.1 > 80 && n.2 > 8 && n.4 > 0, "{n:?}");
}
