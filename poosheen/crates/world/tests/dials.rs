//! What one can say about how a world is made: that the usual is the usual, and that each does what it says and leaves
//! a world that can be played to its end. `cargo run --release -p pa_world --example dials` measures more of them.

use content::dial::Knob;
use content::{Content, Recipe};
use pa_world::{Made, Neighbours, Settings, make};
use std::sync::{Arc, LazyLock};

#[path = "shared/knobs.rs"]
mod knobs;

static CONTENT: LazyLock<Arc<Content>> =
    LazyLock::new(|| Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")))));

/// So a world of before stays the same by its seed alone.
#[test]
fn what_is_usual_changes_nothing() {
    for (_, name, d) in CONTENT.dials.iter() {
        let mut all = Settings::default();
        for (knob, to) in &d.turns {
            all.turn(*knob, to[d.middle()]);
            assert!(to.is_sorted(), "{name} goes back and forth");
            assert!(to[0] < to[to.len() - 1], "{name} does nothing");
        }
        assert_eq!(all, Settings::default(), "{name} has another middle");
    }
}

fn world(seed: u64, (w, h): (i32, i32), turns: &[(Knob, f32)]) -> Made<'static> {
    let mut s = Settings {
        land: land::Settings::sized(w, h),
        ..Settings::default()
    };
    for (knob, to) in turns {
        s.turn(*knob, *to);
    }
    make(seed, s, &CONTENT, &Neighbours::default(), &mut |_, _| true).expect("nobody said to stop")
}

#[test]
fn each_does_what_it_says_and_leaves_a_whole_world() {
    let mut wrong = Vec::new();
    for (_, name, d) in CONTENT.dials.iter() {
        // The size itself would only take long; small and large worlds are looked at elsewhere.
        if d.turns.iter().any(|t| t.0 == Knob::Wide) {
            continue;
        }
        let end =
            |i: usize| -> Vec<(Knob, f32)> { d.turns.iter().map(|t| (t.0, t.1[i])).collect() };
        let (least, most) = std::thread::scope(|s| {
            let least = s.spawn(|| world(3, (220, 160), &end(0)));
            let most = world(3, (220, 160), &end(d.choices.len() - 1));
            (least.join().expect("a world"), most)
        });
        for (made, choice) in [(&least, 0), (&most, d.choices.len() - 1)] {
            let of = made.proof.troubles.iter().take(3);
            wrong.extend(of.map(|t| format!("{name}={}: {t}", d.choices[choice])));
        }
        for (knob, _) in &d.turns {
            let of = |m: &Made| knobs::measure(*knob, m, &CONTENT);
            let (a, b) = (of(&least), of(&most));
            if a >= b {
                wrong.push(format!("{name}: {knob:?} went from {a} to {b}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_recipe_makes_the_same_world_again() {
    let recipe = Recipe::read("5 forest=wild towns=few").expect("a recipe");
    let base = Settings {
        land: land::Settings::sized(140, 110),
        ..Settings::default()
    };
    let settings = base.by(&recipe, &CONTENT);
    assert!(settings.woods > 1.0 && settings.towns < 1.0 && settings.land.w == 140);
    let made = || {
        let none = Neighbours::default();
        let made = make(recipe.seed, settings, &CONTENT, &none, &mut |_, _| true);
        core_::wire::write(&made.expect("nobody said to stop").world)
    };
    assert!(made() == made());
}

/// In both of these a tree once stood where the only way on, or out, was to land from a glide.
#[test]
fn nothing_grows_where_one_has_to_land() {
    for islands in [0.0, 0.9] {
        let made = world(10, (480, 360), &[(Knob::Islands, islands)]);
        assert_eq!(made.proof.troubles, Vec::<String>::new(), "{islands}");
    }
}

#[test]
fn danger_is_felt_in_dungeons_too() {
    let strong = |threat: f32| {
        let made = world(3, (220, 160), &[(Knob::Threat, threat)]);
        let all: Vec<f32> = made.deep.slots.iter().map(|s| s.1.strength).collect();
        (all.len(), all.iter().sum::<f32>() / all.len().max(1) as f32)
    };
    let (calm, usual, deadly) = (strong(0.5), strong(1.0), strong(1.5));
    assert!(
        calm.0 < usual.0 && usual.0 < deadly.0,
        "{calm:?} {usual:?} {deadly:?}"
    );
    assert!(
        calm.1 < usual.1 && usual.1 < deadly.1,
        "{calm:?} {usual:?} {deadly:?}"
    );
}
