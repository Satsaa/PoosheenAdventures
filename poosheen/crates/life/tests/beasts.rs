//! Bodies put together from two, things that are not what they seem, and the greatest of all.

use art::{Baker, Bitmap, Cover};
use content::model::Clip;
use content::{Content, Role};
use core_::Rng;
use core_::geom::Dir8;
use pa_life::{Circumstances, Creature, Species, plan_for};
use rayon::prelude::*;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

const LANDS: [&[&str]; 8] = [
    &["open", "settled"],
    &["forest", "trees"],
    &["dry", "hot", "open"],
    &["wet", "bog"],
    &["high", "cold", "rocky"],
    &["shore", "hot", "beach"],
    &["cave", "dark", "rocky"],
    &["ruin", "dungeon", "dark"],
];
const RANKS: [Role; 3] = [Role::Enemy, Role::Miniboss, Role::Boss];

/// Nothing moves.
const STILL: Clip = Clip {
    seconds: 1.0,
    frames: 1,
    once: false,
    above: None,
    tracks: Vec::new(),
    goals: Vec::new(),
    loose: false,
};

fn at(land: usize, rank: Role) -> Circumstances {
    Circumstances {
        tags: LANDS[land].iter().map(|t| (*t).to_owned()).collect(),
        rank,
        threat: 0.6,
        ..Circumstances::default()
    }
}

/// Whether something is drawn there. A line is as good as a surface: arms and belts before a waist have them.
fn covered(b: &Bitmap, x: i32, y: i32) -> bool {
    b.get(x + b.pivot.x, y + b.pivot.y)
        .is_some_and(|t| t.cover != Cover::None)
}

/// Every upper body there is goes on every lower one, at every rank.
fn pairs() -> Vec<(String, Creature)> {
    let c = &*CONTENT;
    let mut out = Vec::new();
    for (plan, name, _) in c.plans.iter().filter(|p| p.2.joined.is_some()) {
        for (upper, above, _) in c.plans.iter().filter(|p| p.2.above.is_some()) {
            for (i, rank) in RANKS.into_iter().enumerate() {
                let at = at(i * 3 % LANDS.len(), rank);
                let s = (0..500).map(|seed| Species::new(plan, &at, seed, c));
                let s = s.filter(|s| s.upper(c) == Some(upper)).nth(i);
                let s = s.unwrap_or_else(|| panic!("no {rank:?} {above} on a {name}"));
                out.push((format!("{above} on {name} {rank:?}"), s.member(0, c)));
            }
        }
    }
    out
}

/// Whatever the two halves do, there is one body: the upper one never leaves its waist, and one never sees the
/// ground between them.
#[test]
fn a_waist_holds_in_every_drawing() {
    let all = pairs();
    assert!(all.len() >= 27, "only {} joined bodies", all.len());
    let wrong: Vec<String> = all
        .par_iter()
        .flat_map_iter(|(who, m)| {
            let mut wrong = Vec::new();
            let trunk = m
                .model
                .bones
                .iter()
                .find(|b| b.parent.as_deref() == Some("seat"));
            let trunk = &trunk
                .unwrap_or_else(|| panic!("{who} has no upper body"))
                .name;
            let baker = Baker::new(&m.model, 32);
            for (name, clip) in &m.model.clips {
                // In these it is out of sight for a while, or comes apart.
                if ["defeat", "spawn", "burrow", "tunnel"].contains(&name.as_str()) {
                    continue;
                }
                for view in [Dir8::S, Dir8::E, Dir8::N] {
                    for f in 0..clip.frames {
                        let spot = |b: &str| baker.spot(name, f, view, b).expect("a bone").0;
                        let (a, b) = (spot("waist"), spot(trunk));
                        let apart = (((a.x - b.x).pow(2) + (a.y - b.y).pow(2)) as f32).sqrt();
                        if apart > m.tall * 32.0 * 0.45 {
                            wrong.push(format!("{who}: {apart} apart in {name} {f} {view:?}"));
                        }
                        let picture = baker.bake(name, f, view);
                        for part in 0..=4 {
                            let x = a.x + (b.x - a.x) * part / 4;
                            let y = a.y + (b.y - a.y) * part / 4;
                            if !covered(&picture, x, y) {
                                wrong.push(format!("{who}: open at {part} in {name} {f} {view:?}"));
                            }
                        }
                    }
                }
            }
            wrong
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{}: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(40)]
    );
}

/// Both halves have a say: what the lower one is brings its legs, what the upper one is brings its arms and head.
#[test]
fn both_halves_are_there() {
    for (who, m) in pairs() {
        let has = |start: &str| m.model.bones.iter().any(|b| b.name.starts_with(start));
        assert!(
            has("upper.arm") && has("upper.head"),
            "{who} has nothing to fight with"
        );
        let below = m
            .model
            .bones
            .iter()
            .filter(|b| b.parent.is_none() && !b.name.contains('.'));
        assert!(below.count() > 3, "{who} has nothing to stand on");
        assert!(!m.strikes.is_empty(), "{who} does nothing");
    }
}

/// One may meet a small one. Mostly it is what all the others are afraid of.
#[test]
fn dragons_are_mostly_great() {
    let c = &*CONTENT;
    let share = |rank: Role| {
        const TRIES: usize = 4000;
        let of = (0..TRIES).filter(|&i| {
            let mut rng = Rng::new(3).nth(i as u64);
            let plan = plan_for(&at(i % LANDS.len(), rank), &mut rng, c);
            plan.is_some_and(|p| c.plans[p].words.iter().any(|w| w.text == "dragon"))
        });
        of.count() as f32 / TRIES as f32
    };
    let [enemy, miniboss, boss] = RANKS.map(share);
    println!("dragons: {enemy} of enemies, {miniboss} of minibosses, {boss} of bosses");
    assert!(enemy < 0.03, "{enemy} of all enemies");
    assert!((0.05..0.4).contains(&miniboss), "{miniboss} of minibosses");
    assert!(
        (0.12..0.5).contains(&boss) && boss > miniboss,
        "{boss} of bosses"
    );
}

/// Until it wakes there is nothing to tell it by: pixel for pixel the thing it passes for. A thing with one view is
/// drawn from the front whichever way it stands, and what passes for it turns that way.
#[test]
fn what_feigns_looks_like_the_real_thing() {
    let c = &*CONTENT;
    let mut seen = 0;
    for (plan, name, p) in c.plans.iter() {
        if p.things.is_empty() {
            continue;
        }
        let mut had = std::collections::BTreeSet::new();
        for seed in 0..40 {
            let s = Species::new(plan, &at(7, Role::Enemy), seed, c);
            let thing = s.sham(c).expect("a thing it passes for").thing;
            had.insert(thing);
            let m = s.member(seed, c);
            let last = m.model.clips["feign"].frames - 1;
            let turned = (c.models[thing].views > 1).then_some(Dir8::E);
            for view in std::iter::once(Dir8::S).chain(turned) {
                let sham = Baker::new(&m.model, 32).bake("feign", last, view);
                let real = c.models[thing].family().any(|k| {
                    let mut still = k.clone();
                    still.clips.clear();
                    still.clips.insert("idle".into(), STILL);
                    alike(&Baker::new(&still, 32).bake("idle", 0, view), &sham)
                });
                assert!(real, "{name} {seed} can be told from a real one, {view:?}");
                seen += 1;
            }
        }
        assert_eq!(had.len(), p.things.len(), "{name} is never some of them");
    }
    assert!(seen > 40, "only {seen}");
}

/// The same picture, whatever empty room there is around it.
fn alike(a: &Bitmap, b: &Bitmap) -> bool {
    let all = |a: &Bitmap, b: &Bitmap| {
        (0..i32::from(a.h)).all(|y| {
            (0..i32::from(a.w)).all(|x| {
                let there = b.get(x - a.pivot.x + b.pivot.x, y - a.pivot.y + b.pivot.y);
                let here = a.get(x, y);
                let none = |t: Option<_>| t.is_none_or(|t: &art::Texel| t.cover == Cover::None);
                here == there || (none(here) && none(there))
            })
        })
    };
    all(a, b) && all(b, a)
}

#[test]
fn undead_mages_and_vampire_shifts() {
    use content::creature::Strikes;
    use pa_life::{Chosen, creature, shift};

    let c = &*CONTENT;
    let mage = Chosen::of(c.kits.find("undead-mage").unwrap());
    let cast = c.attacks.find("cast").unwrap();
    let wears =
        |m: &Creature, name: &str| m.from.contains(&Chosen::of(c.features.find(name).unwrap()));
    let fangs = ["little-fangs", "vampire-snarl"];
    let wings = ["wings-bat", "vesper-wings"];
    for name in ["mummy", "vampire"] {
        let breed = c.breeds.find(name).unwrap();
        let counts = [0.4, 0.85].map(|threat| {
            let mut here = at(7, Role::Enemy);
            here.threat = threat;
            let mut mages = 0;
            let mut teeth = [0; 2];
            let mut flight = [0; 2];
            let mut hats = 0;
            for seed in 0..24 {
                let species = Species::of_breed(breed, &here, seed, c);
                for member in 0..6 {
                    let m = species.member(member, c);
                    let who = format!("{name} {threat} {seed}/{member}");
                    let magic = m.from.contains(&mage);
                    assert_eq!(wears(&m, "staff"), magic, "{who}");
                    let bolt = m.strikes.iter().find(|s| s.of == cast);
                    assert_eq!(bolt.is_some(), magic, "{who}");
                    if let Some(s) = bolt {
                        assert!(matches!(s.hits, Strikes::Shot { count: 3, .. }), "{who}");
                        assert!(s.shot.is_some(), "{who}");
                        mages += 1;
                    }
                    if name == "vampire" {
                        hats += usize::from(wears(&m, "hat-top"));
                        let other = shift::other(&species.grown(member), c).unwrap();
                        let bat = creature(&other, c).unwrap();
                        let fang = fangs.iter().position(|f| wears(&m, f)).unwrap();
                        assert!(wears(&bat, fangs[fang]), "{who}");
                        teeth[fang] += 1;
                        flight[wings.iter().position(|w| wears(&bat, w)).unwrap()] += 1;
                    }
                }
            }
            println!("{name} threat {threat}: {mages}/144 mages");
            if name == "vampire" {
                println!("fangs {teeth:?}, wings {flight:?}, top hats {hats}/144");
                assert!(hats > 0 && hats < 36);
                assert!(teeth.into_iter().chain(flight).all(|n| n > 0));
            }
            mages
        });
        let [usual, dire] = counts;
        assert!(0 < usual && usual < dire && dire < 144, "{name} {counts:?}");
    }
}
