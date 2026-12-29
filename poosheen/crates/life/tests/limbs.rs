//! Limbs that hold: legs keep their length, feet their place, joints their limits, and hands what they hold.
//!
//! They do not yet. What is measured today is written down here with some room, so that nothing gets worse before limbs
//! are solved, and each number goes down with the step that sees to it, in the end to what `WANTED` says. Nothing is left
//! out with `#[ignore]`, as `check.py --all` runs those too. All numbers: `bestiary numbers --many 4`.

mod measure;

use content::Content;
use measure::{Survey, survey};
use std::sync::LazyLock;

/// Of each plan: percent a bone of a leg is off its length walking and in all else, pixels a standing foot slides, and
/// joints of 1000 beyond their limits and bent the wrong way.
const LEGS: &[(&str, [f32; 5])] = &[
    ("automaton", [0.0, 0.0, 19.0, 0.0, 0.0]),
    ("centaur", [20.0, 55.0, 21.0, 0.0, 58.0]),
    ("clockling", [17.0, 69.0, 40.0, 0.0, 0.0]),
    ("crawler", [20.0, 7.0, 6.0, 0.0, 0.0]),
    ("dragon", [42.0, 45.0, 53.0, 0.0, 7.0]),
    ("golem", [0.0, 0.0, 6.0, 0.0, 0.0]),
    ("hydra", [47.0, 76.0, 6.0, 0.0, 0.0]),
    ("idol", [0.0, 0.0, 42.0, 0.0, 0.0]),
    ("insect", [16.0, 72.0, 6.0, 0.0, 0.0]),
    ("mimic", [26.0, 43.0, 8.0, 0.0, 0.0]),
    ("minotaur", [37.0, 36.0, 27.0, 0.0, 27.0]),
    ("naga", [0.0, 2.0, 0.0, 0.0, 23.0]),
    ("quadruped", [39.0, 99.0, 35.0, 0.0, 0.0]),
    ("revenant", [0.0, 0.0, 13.0, 0.0, 0.0]),
    ("shelled", [0.0, 0.0, 29.0, 0.0, 0.0]),
    ("spiderfolk", [12.0, 22.0, 5.0, 0.0, 7.0]),
    ("squat", [0.0, 0.0, 6.0, 0.0, 0.0]),
    ("stalker", [44.0, 99.0, 18.0, 0.0, 29.0]),
    ("strider", [30.0, 62.0, 24.0, 0.0, 0.0]),
    ("walkingtree", [71.0, 72.0, 4.0, 8.0, 33.0]),
];
/// What a plan has to keep to that is not in the list, and all of them when limbs are solved.
const WANTED: [f32; 5] = [2.0, 2.0, 1.0, 0.0, 0.0];
/// Pixels from hands to what they hold, in the middle of all drawings and at most. Wanted: 1 and 4.
const HOLDS: &[(&str, f32, f32)] = &[
    ("great-axe", 61.0, 137.0),
    ("maul", 61.0, 137.0),
    ("spiked-beam", 64.0, 137.0),
    ("hurl-boulder", 35.0, 134.0),
    ("hurl-ice", 40.0, 104.0),
    ("hurl-pillar", 40.0, 114.0),
];

static TODAY: LazyLock<Survey> = LazyLock::new(|| {
    let content = Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    survey(&content, 4)
});

#[test]
fn legs_hold_no_worse_than_they_did() {
    let mut worse = Vec::new();
    for (plan, w) in &TODAY.plans {
        let own = LEGS.iter().find(|l| l.0 == plan);
        let most = own.map_or(WANTED, |l| l.1);
        let now = [w.walk * 100.0, w.blow * 100.0, w.slip, w.limits, w.wrong];
        let what = ["walk %", "else %", "slip", "limits", "wrong"];
        for ((what, now), most) in what.iter().zip(now).zip(most) {
            // Rounding is no reason to fail.
            if now > most + 0.5 {
                worse.push(format!("{plan}: {what} is {now:.1}, was at most {most:.1}"));
            }
        }
    }
    assert!(worse.is_empty(), "{}\n\n{}", worse.join("\n"), *TODAY);
    let known = |l: &&(&str, [f32; 5])| !TODAY.plans.contains_key(l.0);
    assert_eq!(LEGS.iter().find(known), None, "no such plan");
}

#[test]
fn hands_are_no_farther_from_what_they_hold_than_they_were() {
    for &(name, middle, most) in HOLDS {
        let gap = TODAY.shafts.get(name).or_else(|| TODAY.loads.get(name));
        let gap = gap.unwrap_or_else(|| panic!("{name} is not measured"));
        assert!(gap.drawings > 0, "nobody was seen with {name}");
        assert!(gap.middle <= middle && gap.most <= most, "{name}: {gap:?}");
    }
}
