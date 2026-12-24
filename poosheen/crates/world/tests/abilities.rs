//! What is found in a world is worth finding, and nothing there is to find is left out of every world.

use content::{Ability, Content, Lay, Need, Reach, Ref, Uses};
use core_::{Dir8, Point};
use graph::moves::{Ground, Land, Stand, reach};
use pa_world::field::NONE;
use pa_world::{Settings, lay_out};
use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex};

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

/// All that some item lets one do.
fn granted() -> BTreeSet<Ref<Ability>> {
    let items = CONTENT.things.iter().filter_map(|t| t.2.item.as_ref());
    items.flat_map(|i| i.grants.iter().copied()).collect()
}

#[test]
fn the_open_can_ask_for_every_ability() {
    let gate = |t: &Ref<content::Thing>, a| {
        let gate = CONTENT.things[*t].gate.as_ref();
        gate.is_some_and(|g| g.needs == Need::Can(a))
    };
    for a in granted() {
        let of = &CONTENT.abilities[a];
        // What moves one over the land needs nothing built for it.
        let asked = !of.moves.is_empty()
            || CONTENT.crossings.iter().any(|(_, _, c)| {
                c.lay.iter().any(|l| match l {
                    Lay::Bar(of) => of.iter().any(|(t, _)| gate(t, a)),
                    Lay::Ends(t, _) => gate(t, a),
                    _ => false,
                })
            });
        assert!(asked, "no crossing asks for {}", of.name);
    }
}

#[test]
fn no_ability_is_left_out_of_every_world_and_none_is_found_twice() {
    let settings = Settings {
        land: land::Settings::sized(240, 180),
        ..Settings::default()
    };
    let (found, wrong) = (Mutex::new(BTreeSet::new()), Mutex::new(Vec::new()));
    let next = std::sync::atomic::AtomicU64::new(1);
    // So many that none is missed by bad luck alone.
    let last = core_::trials(96);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed > last {
                        return;
                    }
                    let (_, plan) = lay_out(seed, &settings, &CONTENT, &mut |_, _| true)
                        .expect("nobody said to stop");
                    let keys: BTreeSet<_> = plan.keys.iter().map(|k| k.0).collect();
                    let mut items: Vec<_> = plan.keys.iter().map(|k| k.1).collect();
                    // One that lets one do two things counts once.
                    items.dedup();
                    let all: BTreeSet<_> = items.iter().copied().collect();
                    // Arrows come after their bow, and nothing one needs is ever gone or beyond what magic there is.
                    let sound = plan.keys.iter().enumerate().all(|(n, k)| {
                        let i = CONTENT.things[k.1].item.as_ref().expect("an item");
                        let had = |b| plan.keys[..n].iter().any(|k| k.1 == b);
                        i.with.is_none_or(had)
                            && match i.uses {
                                Uses::Once | Uses::Breaks(_) => false,
                                Uses::Magic(n) => n <= content::WELLS_UP,
                                Uses::Kept | Uses::Refills | Uses::Spends(_) => true,
                            }
                    });
                    if !sound || keys.len() < plan.keys.len() || all.len() < items.len() {
                        let names = items.iter().map(|t| &CONTENT.things[*t].name);
                        let names: Vec<_> = names.collect();
                        wrong.lock().expect("no panic").push((seed, names));
                    }
                    found.lock().expect("no panic").extend(keys);
                }
            });
        }
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(
        wrong.is_empty(),
        "found twice, too early or not for good: {wrong:?}"
    );
    let found = found.into_inner().expect("no panic");
    let never: Vec<_> = granted().difference(&found).copied().collect();
    let never: Vec<_> = never.iter().map(|a| &CONTENT.abilities[*a].name).collect();
    assert!(
        last < 96 || never.is_empty(),
        "in none of {last} worlds: {never:?}"
    );
}

/// A post holds whoever aims at it, so it must be out of reach from ground it was not put up for.
#[test]
fn hooks_bite_only_where_a_way_was_planned() {
    // The large one had such a post when this was written.
    let mut worlds = vec![(3, 480, 360)];
    worlds.extend((1..=15).map(|seed| (seed, 300, 220)));
    let holding: Vec<_> = (CONTENT.abilities.iter())
        .flat_map(|(a, _, of)| of.moves.iter().map(move |m| (a, &CONTENT.moves[*m])))
        .filter_map(|(a, m)| match m.reach {
            Reach::Cross(r) if !m.to.is_empty() => Some((a, m, r as i32)),
            _ => None,
        })
        .collect();
    let look = &|(seed, w, h): (u64, i32, i32)| {
        let mut wrong = Vec::new();
        let mut posts = 0;
        let settings = Settings {
            land: land::Settings::sized(w, h),
            ..Settings::default()
        };
        let laid = lay_out(seed, &settings, &CONTENT, &mut |_, _| true);
        let mut plan = laid.expect("nobody said to stop").1;
        // Ways to ledges come after the plan.
        plan.shorten();
        plan.bridge();
        plan.ledges();
        for f in &plan.fields {
            let ground = Land::new(&f.area, &CONTENT);
            for (a, m, far) in &holding {
                let held = (f.area.things.iter()).filter(|t| ground.holds(t.at, m));
                for t in held {
                    posts += 1;
                    let from = Dir8::CARDINAL.iter().flat_map(|d| {
                        let (x, y) = d.delta();
                        (1..=*far).map(move |n| Point::new(t.at.x + x * n, t.at.y + y * n))
                    });
                    for q in from.filter(|q| f.zone_at(*q) != NONE) {
                        for l in reach(&ground, m, Stand::on(q, f.level(q))) {
                            let (y, z) = (f.zone_at(q), f.zone_at(l.at));
                            let planned = |w: &pa_world::plan::Way| {
                                w.needs.contains(a) && [(y, z), (z, y)].contains(&(w.from, w.to))
                            };
                            if y != z && z != NONE && !plan.ways.iter().any(planned) {
                                wrong.push(format!("seed {seed}: from {q:?} to {:?}", l.at));
                            }
                        }
                    }
                }
            }
        }
        (posts, wrong)
    };
    let found: Vec<_> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..4)
            .map(|h| {
                let mine = worlds.iter().skip(h).step_by(4);
                s.spawn(move || mine.map(|w| look(*w)).collect::<Vec<_>>())
            })
            .collect();
        let all = hands.into_iter();
        all.flat_map(|h| h.join().expect("a plan came out"))
            .collect()
    });
    let wrong: Vec<_> = found.iter().flat_map(|f| f.1.iter().cloned()).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let posts: usize = found.iter().map(|f| f.0).sum();
    println!("{posts} posts");
    assert!(posts > 0, "no post anywhere, so this shows nothing");
}
