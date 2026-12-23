//! What is found in a world is worth finding, and nothing there is to find is left out of every world.

use content::{Ability, Content, Lay, Need, Ref};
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
    let last = core_::trials(32);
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
                    if keys.len() < plan.keys.len() || all.len() < items.len() {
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
    assert!(wrong.is_empty(), "found twice: {wrong:?}");
    let found = found.into_inner().expect("no panic");
    let never: Vec<_> = granted().difference(&found).copied().collect();
    let never: Vec<_> = never.iter().map(|a| &CONTENT.abilities[*a].name).collect();
    assert!(
        last < 32 || never.is_empty(),
        "in none of {last} worlds: {never:?}"
    );
}
