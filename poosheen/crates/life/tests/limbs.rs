//! Limbs that hold: legs keep their length, feet their place, joints their limits, and hands what they hold.
//!
//! They do not yet. What is measured today is written down here with some room, so that nothing gets worse before limbs
//! are solved, and each number goes down with the step that sees to it, in the end to what `WANTED` says. Nothing is left
//! out with `#[ignore]`, as `check.py --all` runs those too. All numbers: `bestiary numbers --many 4`.

mod measure;

use art::vec::{len, sub};
use content::limb::Aim;
use content::{Content, Role};
use measure::{PX, Rig, Survey, poses, some, survey};
use pa_life::Asks;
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

/// What a pose takes, in millionths of a second.
fn micros(model: &content::Model) -> f64 {
    let start = std::time::Instant::now();
    let all = (0..20).flat_map(|_| model.clips.values());
    let poses: usize = all.map(|c| poses(model, c).len()).sum();
    start.elapsed().as_secs_f64() * 1e6 / poses.max(1) as f64
}

/// A minotaur whose files say what its limbs are and where its axe is held: it keeps its bones, and both hands their hold.
#[test]
fn files_can_say_what_limbs_do() {
    let mut files = Content::embedded_files();
    let mut say = |file: &str, before: &str, more: &str| {
        let own = files.iter_mut().find(|f| f.0.ends_with(file));
        let text = &mut own.unwrap_or_else(|| panic!("no {file}")).1;
        assert!(text.contains(before), "{file} has no {before}");
        *text = text.replacen(before, &format!("{more}\n{before}"), 1);
    };
    say(
        "plans/minotaur.ron",
        "        skins: [(\"ruff\"",
        "        limbs: [
            (bones: [\"hip\", \"knee\", \"hock\", \"foot\"], bends: (0, 1, 0.2), gives: (\"body\", 0.3)),
            (bones: [\"arm\", \"elbow\", \"hand\"], bends: (0.4, -1, -0.4)),
        ],",
    );
    say(
        "features/great-axe.ron",
        "        parts: [",
        "        grips: [(bone: \"weapon\", first: (0, 0.03, 0), second: (0, 0.03, -0.24), to: (0, 0.03, 0.3))],",
    );
    say(
        "attacks/swing.ron",
        "    tracks: [",
        "    goals: [
            (role: \"hand\", when: \"side < 0\", aim: Reach, on: \"body\",
                keys: [(0.7, (-0.6, 0.6, 0.2)), (1.35, (-0.5, 0.7, 0)), (1.7, (-0.5, 0.6, -0.4))],
                share: [(0, 0), (0.7, 1), (2.4, 1), (3, 0)]),
            (role: \"held\", aim: Way, on: \"body\", keys: [(0, (1, 0.3, 0.3))], share: [(0, 0), (0.7, 1), (2.4, 1), (3, 0)]),
            (role: \"head\", aim: Level),
        ],",
    );
    let content = Content::from_files(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let axe = content.features.find("great-axe").expect("an axe").index;
    let swing = content.attacks.find("swing").expect("a swing").index;
    let asks = Asks([Some(("features", axe)), Some(("attacks", swing))]);
    let (mut kept, mut held, mut free, mut led) = (0, 0, 0, 0);
    for rank in [Role::Enemy, Role::Boss] {
        for m in some(&content, "minotaur", rank, asks, 4) {
            assert_eq!(m.model.limbs.len(), 4, "{:?}", m.model.limbs);
            let mut loose = m.model.clone();
            loose.limbs.clear();
            loose.clips.values_mut().for_each(|c| c.goals.clear());
            let [with, without] = [&m.model, &loose].map(micros);
            println!("a pose takes {with:.1} us with its limbs and {without:.1} us without");
            let rig = Rig::new(&m, &content);
            let px = PX * m.model.size;
            for (name, clip) in &m.model.clips {
                led += clip.goals.iter().filter(|g| g.aim == Aim::Reach).count();
                for joints in poses(&m.model, clip) {
                    // One comes and goes in a cloud, and what is not to be seen is not bent.
                    let gone = |b: &usize| joints[*b].scale.iter().all(|s| *s < 0.02);
                    for limb in &rig.limbs {
                        if limb.joints.iter().any(gone) {
                            assert!(matches!(&**name, "defeat" | "spawn"), "{name}");
                            continue;
                        }
                        kept += 1;
                        let off = Rig::off(limb, &joints);
                        assert!(off.iter().all(|o| o.abs() < 2e-3), "{name}: {off:?}");
                    }
                    let (Some((hand, grip)), Some(shaft)) = (rig.grip(&joints), rig.shaft) else {
                        continue;
                    };
                    let arm = rig.limbs.iter().find(|l| l.joints[0] == shaft.3);
                    let arm = arm.expect("the arm of the other hand");
                    if arm.joints.iter().chain([&shaft.0]).any(gone) {
                        continue;
                    }
                    if len(sub(hand, grip)) * px < 1.0 {
                        held += 1;
                        continue;
                    }
                    // Too far away: then the arm is out as far as an elbow opens.
                    free += 1;
                    let [a, b] = [arm.long[0], arm.long[1]];
                    let open = art::limb::reach(
                        [a, b],
                        art::limb::Opens {
                            least: 25.0,
                            most: 172.0,
                        },
                    )[1];
                    let out = len(sub(hand, joints[arm.joints[2]].at));
                    assert!(
                        out > open * 0.995,
                        "{name}: it could reach, {out} of {open}"
                    );
                }
            }
        }
    }
    println!(
        "{kept} limbs kept their length, held in {held} drawings and out of reach in {free}, {led} goals for the first hand"
    );
    assert!(
        kept > 1000 && held > 50 && led > 0,
        "{kept} {held} {free} {led}"
    );
}
