//! What holds for every creature, whatever is put into the content.

use art::{Baker, Bitmap, Cover};
use content::creature::{Moves, Plan, Sketch};
use content::formula::Word;
use content::model::{Bone, Part, Shape};
use content::{Content, Kind, Role};
use core_::Rng;
use core_::geom::Dir8;
use pa_life::{Circumstances, Creature, Species, judge, region};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

const LANDS: [&[&str]; 11] = [
    &["open", "settled"],
    &["forest", "trees"],
    &["dry", "hot", "open"],
    &["cold", "open"],
    &["wet", "bog"],
    &["high", "cold", "rocky"],
    &["shore", "hot", "beach"],
    &["hot", "rocky", "fire"],
    &["cave", "dark", "rocky"],
    &["wet", "open", "water"],
    &["ruin", "dungeon", "dark"],
];
const NEEDED: [&str; 9] = [
    "idle", "walk", "alert", "hurt", "stunned", "defeat", "sleep", "spawn", "windup",
];

fn circumstances(land: usize, rank: Role, threat: f32) -> Circumstances {
    Circumstances {
        tags: LANDS[land].iter().map(|t| (*t).to_owned()).collect(),
        rank,
        threat,
        ..Circumstances::default()
    }
}

/// A crowd that more than one test looks at.
static SOME: LazyLock<Vec<(String, Creature)>> = LazyLock::new(|| crowd(6));

/// A crowd: `many` of each plan and rank, in countries where they can live, and all breeds.
fn crowd(many: u64) -> Vec<(String, Creature)> {
    let c = &*CONTENT;
    let mut out: Vec<_> = c
        .plans
        .iter()
        .collect::<Vec<_>>()
        .into_par_iter()
        .flat_map_iter(|(plan, name, p)| {
            let ranks = [Role::Critter, Role::Enemy, Role::Miniboss, Role::Boss];
            (0..many * 4).filter_map(move |i| {
                let mut rng = Rng::new(7).fork(name).nth(i);
                let rank = ranks[i as usize % 4];
                let some =
                    (0..12).map(|_| circumstances(rng.below(LANDS.len()), rank, rng.unit() as f32));
                let at = some.into_iter().collect::<Vec<_>>();
                let at = at.into_iter().find(|a| a.words().weigh(&p.fit) > 0.0)?;
                let mut s = Species::new(plan, &at, i, c);
                let kin = s.variants(c);
                if i % 3 == 0 && !kin.is_empty() {
                    s = kin[rng.below(kin.len())].clone();
                }
                Some((format!("{name} {rank:?} {i}"), s.member(i, c)))
            })
        })
        .collect();
    for (r, name, b) in c.breeds.iter() {
        for rank in &b.ranks {
            for i in 0..many {
                let at = circumstances(i as usize % LANDS.len(), *rank, 0.5);
                let s = Species::of_breed(r, &at, i, c);
                out.push((format!("{name} {rank:?} {i}"), s.member(i, c)));
            }
        }
    }
    out
}

fn full(b: &Bitmap) -> usize {
    b.texels.iter().filter(|t| t.cover == Cover::Full).count()
}

/// The lowest row of the figure, counted from the ground it stands on.
fn lowest(b: &Bitmap) -> Option<i32> {
    (0..i32::from(b.h)).rev().find_map(|y| {
        let any = (0..i32::from(b.w)).any(|x| b.get(x, y).is_some_and(|t| t.cover == Cover::Full));
        any.then_some(y - b.pivot.y)
    })
}

#[test]
fn hundreds_are_sound() {
    let all = crowd(core_::trials(30));
    assert!(
        all.len() as u64 > core_::trials(800),
        "only {} creatures",
        all.len()
    );
    for (who, m) in &all {
        let mut wrong = Vec::new();
        m.model.problems(&mut wrong);
        assert!(wrong.is_empty(), "{who}: {wrong:?}");
        for clip in NEEDED {
            let needed = clip != "windup" || !m.strikes.is_empty();
            assert!(
                !needed || m.model.clips.contains_key(clip),
                "{who} has no {clip}"
            );
        }
        for s in &m.strikes {
            for clip in [&s.windup, &s.clip, &s.recover] {
                assert!(m.model.clips.contains_key(clip), "{who} has no {clip}");
            }
            if let Some(shot) = &s.shot {
                shot.problems(&mut wrong);
                assert!(wrong.is_empty(), "{who}, {}: {wrong:?}", s.name);
            }
        }
        let gentle = matches!(m.rank, Role::Folk | Role::Critter);
        assert!(
            gentle || !m.strikes.is_empty() || !m.drops.is_empty(),
            "{who} does nothing"
        );
        assert!(
            !m.name.trim().is_empty() && !m.name.contains("  "),
            "{who} is called {:?}",
            m.name
        );
        assert!(
            m.going.speed.is_finite() && m.going.speed < 8.0,
            "{who}: {}",
            m.going.speed
        );
        assert!(
            (m.going.pace.iter().sum::<f32>() - 1.0).abs() < 1e-3,
            "{who}"
        );
        if m.rank == Role::Boss {
            let s = m
                .stage
                .as_ref()
                .unwrap_or_else(|| panic!("{who} has no stage"));
            assert!(
                s.phases.len() >= 2 && s.phases.len() == s.forms.len(),
                "{who}"
            );
            for f in s.forms.iter().flatten() {
                assert!(m.model.formed(f).is_some(), "{who} has no form {f}");
            }
        }
    }
}

#[test]
fn every_clip_moves() {
    crowd(core_::trials(3)).par_iter().for_each(|(who, m)| {
        let baker = Baker::new(&m.model, 32);
        for (name, clip) in &m.model.clips {
            let first = baker.bake(name, 0, Dir8::S);
            let moved = (1..clip.frames).any(|f| {
                let b = baker.bake(name, f, Dir8::S);
                b.texels != first.texels || b.pivot != first.pivot
            });
            let what: Vec<_> = m.strikes.iter().map(|s| &s.name).collect();
            assert!(moved, "{who} stands still in {name}, {what:?}");
        }
    });
}

#[test]
fn planted_feet_stay_planted() {
    let walk = |(who, m): &(String, Creature)| {
        let mut feet = 0;
        let baker = Baker::new(&m.model, 32);
        let clip = &m.model.clips["walk"];
        let along = m.going.stride / f32::from(clip.frames) * 32.0;
        for bone in m.model.bones.iter().filter(|b| b.parent.is_none()) {
            let foot = ["foot", "hind", "fore"]
                .iter()
                .any(|n| bone.name.starts_with(n));
            if !foot {
                continue;
            }
            feet += 1;
            // Seen from the side, the ground passes by whole pixels, and a foot on it goes along.
            let at: Vec<_> = (0..clip.frames)
                .filter_map(|f| baker.spot("walk", f, Dir8::E, &bone.name))
                .map(|p| p.0)
                .collect();
            let down = at.iter().map(|p| p.y).max().unwrap_or(0);
            let mut held = 0;
            for f in 0..at.len() {
                let (a, b) = (at[f], at[(f + 1) % at.len()]);
                if a.y == down && b.y == down && b.x < a.x {
                    held += 1;
                    let slip = ((a.x - b.x) as f32 - along).abs();
                    assert!(slip < 0.5, "{who}: {} slides by {slip} at {f}", bone.name);
                }
            }
            assert!(held >= 2, "{who}: {} is never set down: {at:?}", bone.name);
        }
        feet
    };
    let feet: usize = crowd(core_::trials(8))
        .par_iter()
        .filter(|(_, m)| m.going.moves == Moves::Walks)
        .map(walk)
        .sum();
    assert!(feet > 100, "only {feet} feet");
}

/// `many` foes of a plan, in any country.
fn foes(plan: &str, many: u64) -> Vec<Creature> {
    let c = &*CONTENT;
    let (r, ..) = c.plans.iter().find(|p| p.1 == plan).expect("the plan");
    (0..many)
        .into_par_iter()
        .map(|i| {
            let at = circumstances(i as usize % LANDS.len(), Role::Enemy, 0.5);
            Species::new(r, &at, i, c).member(0, c)
        })
        .collect()
}

/// A wave goes back along a body as fast as the body goes on, so each part of it comes to where another was.
#[test]
fn a_winding_body_does_not_slide() {
    let mut seen = 0;
    for (who, m) in crowd(6)
        .iter()
        .filter(|(_, m)| m.going.moves == Moves::Slithers)
    {
        let baker = Baker::new(&m.model, 32);
        let clip = &m.model.clips["walk"];
        let later = clip.frames / 3;
        let on = m.going.stride / m.model.size * f32::from(later) / f32::from(clip.frames);
        // From the neck to the tail: how far back each is, and how far aside in a drawing. The first few swing less.
        let segs: Vec<_> = (2..)
            .map_while(|i| {
                let name = format!("seg{i}");
                m.model.bones.iter().find(|b| b.name == name)
            })
            .collect();
        let aside = |f: u16, name: &str| {
            let (at, _) = baker.spot("walk", f, Dir8::S, name).expect("a bone");
            at.x as f32
        };
        for b in &segs {
            let y = b.at[1] + on;
            for w in segs.windows(2) {
                let (front, back) = (w[0].at[1], w[1].at[1]);
                if y > front || y <= back {
                    continue;
                }
                seen += 1;
                let (x0, x1) = (aside(0, &w[0].name), aside(0, &w[1].name));
                let was = x0 + (x1 - x0) * (front - y) / (front - back);
                let off = (aside(later, &b.name) - was).abs();
                assert!(off < 3.5, "{who}: {} slides aside by {off}", b.name);
            }
        }
    }
    assert!(seen > 20, "only {seen} looked at");
}

/// However far a head is thrown forward to bite, something joins it to the body.
#[test]
fn a_bite_does_not_tear_the_head_off() {
    let c = &*CONTENT;
    let mut bites = 0;
    for (who, m) in crowd(core_::trials(8)) {
        let head = m.model.bones.iter().find(|b| b.name == "head");
        if head.and_then(|h| h.parent.as_deref()) != Some("body") {
            continue;
        }
        let baker = Baker::new(&m.model, 32);
        for s in m.strikes.iter().filter(|s| c.attacks[s.of].name == "Bite") {
            bites += 1;
            for f in 0..m.model.clips[&s.clip].frames {
                let spot = |b: &str| baker.spot(&s.clip, f, Dir8::E, b).expect("a bone").0;
                let (a, b) = (spot("body"), spot("head"));
                let picture = baker.bake(&s.clip, f, Dir8::E);
                for part in 0..=8 {
                    let x = a.x + (b.x - a.x) * part / 8 + picture.pivot.x;
                    let y = a.y + (b.y - a.y) * part / 8 + picture.pivot.y;
                    let there = picture.get(x, y).is_some_and(|t| t.cover != Cover::None);
                    assert!(there, "{who}: open at {part} in {} {f}", s.clip);
                }
            }
        }
    }
    assert!(bites > 10, "only {bites} bites");
}

/// What is held to stab with is used, and goes forward, on long arms too, though the body leans into it.
#[test]
fn a_thrust_goes_forward() {
    let c = &*CONTENT;
    let mut seen = 0;
    for (who, m) in crowd(core_::trials(12)) {
        if m.words.has(&Word::new("stabs")) {
            let claws = m.strikes.iter().any(|s| c.attacks[s.of].name == "Rake");
            assert!(!claws, "{who} claws with a spear in its hand");
        }
        let baker = Baker::new(&m.model, 32);
        for s in m
            .strikes
            .iter()
            .filter(|s| c.attacks[s.of].name == "Thrust")
        {
            let Some(hand) = (m.model.bones.iter()).find(|b| b.name.ends_with("hand-right")) else {
                continue;
            };
            seen += 1;
            let last = |clip: &str| {
                let f = m.model.clips[clip].frames - 1;
                let (at, _) = baker.spot(clip, f, Dir8::E, &hand.name).expect("a bone");
                at.x
            };
            let by = last(&s.clip) - last(&s.windup);
            assert!(by as f32 >= 0.45 * 32.0, "{who}: only {by} forward");
        }
    }
    assert!(seen > 2, "only {seen} thrusts");
}

/// A body that bends to one side has its legs with it: each segment is in the middle of its two feet.
#[test]
fn feet_stand_on_both_sides_of_their_segment() {
    let mut seen = 0;
    for m in foes("crawler", 12) {
        let x = |name: String| {
            m.model
                .bones
                .iter()
                .find(|b| b.name == name)
                .map(|b| b.at[0])
        };
        for i in 1.. {
            let Some(mid) = x(format!("seg{i}")) else {
                break;
            };
            let foot = |end: &str| x(format!("foot{i}-{end}")).expect("a foot");
            let off = (foot("left") + foot("right")) / 2.0 - mid;
            assert!(off.abs() < 0.01, "the feet of segment {i} are {off} aside");
            seen += 1;
        }
    }
    assert!(seen > 50, "only {seen} segments");
}

/// What breaks the ground behind a worm is one body, which goes off to one side.
#[test]
fn a_worm_lies_on_one_side() {
    for m in foes("worm", 12) {
        let humps = m.model.bones.iter().filter(|b| b.name.starts_with("hump"));
        let sides: BTreeSet<bool> = humps.map(|b| b.at[0] > 0.0).collect();
        assert_eq!(sides.len(), 1, "it has two tails");
    }
}

/// Plans whose looks hang on a part of their own have more than one kind of it.
#[test]
fn looks_of_one_plan_differ() {
    let kinds = |plan: &str, of: &dyn Fn(&Creature) -> usize| {
        foes(plan, 40).iter().map(of).collect::<BTreeSet<_>>().len()
    };
    let webs = |m: &Creature| {
        let web = |p: &&Part| p.bone == "body" && matches!(p.shape, Shape::Web { .. });
        m.model.parts.iter().filter(web).count()
    };
    let stalks = |m: &Creature| {
        let stalk = |b: &&Bone| b.name.starts_with("stalk");
        m.model.bones.iter().filter(stalk).count()
    };
    assert!(kinds("fish", &webs) > 1, "all fish have one kind of fin");
    let arms = |m: &Creature| {
        let arm = |p: &&Part| p.bone == "arm-left";
        m.model.parts.iter().filter(arm).count()
    };
    assert!(kinds("strider", &arms) > 1, "all have the same arms");
    assert!(
        kinds("watcher", &stalks) > 3,
        "all watchers have the same stalks"
    );
}

#[test]
fn nothing_floats_or_sinks() {
    SOME.par_iter().for_each(|(who, m)| {
        let b = Baker::new(&m.model, 32).bake("idle", 0, Dir8::S);
        let low = lowest(&b).unwrap_or_else(|| panic!("{who} is not to be seen"));
        let up = matches!(m.going.moves, Moves::Flies | Moves::Floats);
        // What stands reaches down to about where it stands, toes a little before it.
        let reach = (m.tall.max(m.girth * 2.0) * 32.0 * 0.45) as i32 + 6;
        assert!(low <= reach, "{who} sinks: {low}");
        assert!(up || low >= -3, "{who} floats: {low}");
        assert!(full(&b) > 40, "{who} is a speck");
    });
}

/// How many patches of light its eyes make from the front. Only they glow.
fn lights(m: &content::Model, px: u16) -> usize {
    let mut m = m.clone();
    for s in &mut m.skins {
        s.glow = 0.0;
    }
    let eyes: Vec<_> = m.marks.iter().filter_map(|k| Some(k.look?.1)).collect();
    for k in &mut m.marks {
        if k.look.is_some() && !eyes.contains(&k.skin) {
            m.skins[k.skin].glow = 1.0;
        }
    }
    let b = Baker::new(&m, px).bake("idle", 0, Dir8::S);
    let all = (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (x, y)));
    let mut left: BTreeSet<_> = all
        .filter(|&(x, y)| b.get(x, y).is_some_and(|t| t.glow > 0))
        .collect();
    let mut patches = 0;
    while let Some(first) = left.pop_first() {
        patches += 1;
        let mut next = vec![first];
        while let Some((x, y)) = next.pop() {
            for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (x + a, y + b))) {
                if left.remove(&(a, b)) {
                    next.push((a, b));
                }
            }
        }
    }
    patches
}

/// Two eyes are two lights, however small and close they are.
#[test]
fn eyes_do_not_run_into_each_other() {
    let one: Vec<String> = SOME
        .par_iter()
        .filter(|(_, m)| m.model.marks.iter().any(|k| k.look.is_some() && k.mirror))
        .flat_map_iter(|(who, m)| {
            let sizes = [16, 32].into_iter();
            let of = sizes.map(|px| (px, lights(&m.model, px)));
            of.filter(|(_, n)| *n < 2)
                .map(move |(px, n)| format!("{who} at {px}: {n} {}", m.name))
        })
        .collect();
    let share = one.len() as f32 / (SOME.len() * 2) as f32;
    println!("{share} run together: {one:#?}");
    // Horns, brows and hair may hide one.
    assert!(share < 0.03, "{share}: {one:#?}");
}

#[test]
fn faces_are_seen_from_the_front_and_the_sides() {
    let views = [Dir8::S, Dir8::SE, Dir8::SW, Dir8::E, Dir8::W];
    // Those without eyes are all mouth.
    let hidden: Vec<String> = SOME
        .par_iter()
        .filter(|(_, m)| m.model.marks.iter().any(|k| k.glint.is_some()))
        .flat_map_iter(|(who, m)| {
            let away = views
                .into_iter()
                .filter(move |v| judge::face(&m.model, 32, *v) == 0);
            away.map(move |v| format!("{who} {v:?} {}", m.name))
        })
        .collect();
    let share = hidden.len() as f32 / (SOME.len() * views.len()) as f32;
    println!("{share} hidden: {hidden:#?}");
    assert!(share < 0.01, "{share}: {hidden:#?}");
}

/// How many pixels of the front change when bones with a name that starts so are gone.
fn shown(model: &content::Model, start: &str) -> usize {
    let mut without = model.clone();
    for b in &mut without.bones {
        if judge::named(&b.name, start) {
            b.swell = [-3.0; 3];
        }
    }
    let [a, b] = [model, &without].map(|m| Baker::new(m, 32).bake("idle", 0, Dir8::S));
    let mut n = 0;
    for y in 0..i32::from(a.h) {
        for x in 0..i32::from(a.w) {
            let there = b.get(x - a.pivot.x + b.pivot.x, y - a.pivot.y + b.pivot.y);
            n += usize::from(a.get(x, y) != there && a.get(x, y).is_some());
        }
    }
    n
}

/// What a fight is about can be seen: the soft spot from the front, too, and the face behind a shroud.
#[test]
fn a_boss_shows_its_face_and_its_soft_spot() {
    let all = crowd(core_::trials(24));
    let great: Vec<_> = all.iter().filter(|(_, m)| m.stage.is_some()).collect();
    let wrong: Vec<String> = great
        .par_iter()
        .flat_map_iter(|(who, m)| {
            let mut wrong = Vec::new();
            let has = |start: &str| m.model.bones.iter().any(|b| judge::named(&b.name, start));
            if has("shroud") {
                let mut open = m.model.clone();
                for b in &mut open.bones {
                    if judge::named(&b.name, "shroud") {
                        b.swell = [-3.0; 3];
                    }
                }
                let (seen, all) = (
                    judge::face(&m.model, 32, Dir8::S),
                    judge::face(&open, 32, Dir8::S),
                );
                if seen * 10 < all * 9 {
                    wrong.push(format!(
                        "{who}: {seen} of {all} pixels of its eyes behind its shroud, {}",
                        m.name
                    ));
                }
            }
            let forms = m.stage.iter().flat_map(|s| s.phases.iter().zip(&s.forms));
            for (p, f) in forms.filter(|(p, _)| p.weak.iter().any(|w| w.text == "weakspot")) {
                let formed = f.as_ref().and_then(|f| m.model.formed(f));
                let model = formed.as_ref().unwrap_or(&m.model);
                let seen = shown(model, "weakspot");
                let least = (m.tall * m.tall * 12.0) as usize;
                if seen < least {
                    wrong.push(format!(
                        "{who}: {seen} of {least} pixels of its soft spot in {}, {}",
                        p.name, m.name
                    ));
                }
            }
            wrong
        })
        .collect();
    println!("{} of {}: {wrong:#?}", wrong.len(), great.len());
    // A tall horn or a deep coil may be in the way now and then.
    assert!(
        wrong.len() * 100 < great.len().max(101),
        "{} of {}: {wrong:#?}",
        wrong.len(),
        great.len()
    );
}

/// What a phase takes away is gone from then on. None of it may be fixed to the body, which stays.
#[test]
fn what_a_phase_takes_away_is_gone() {
    let c = &*CONTENT;
    let mut stays = Vec::new();
    for (_, name, s) in c.showdowns.iter() {
        for lost in s.phases.iter().flat_map(|p| &p.loses) {
            let own = s.wears.iter().find(|w| w.0.key == lost.key);
            for (r, feature, f) in c.features.iter() {
                if f.slot.key != lost.key || own.is_some_and(|w| !w.1.contains(&r)) {
                    continue;
                }
                let bones = f.sketch.bones.iter().filter_map(|b| b.parent.as_ref());
                let parts = f.sketch.parts.iter().map(|p| &p.bone);
                let marks = f.sketch.marks.iter().map(|m| &m.bone);
                let mut on = bones.chain(parts).chain(marks);
                if on.any(|b| b.text.starts_with(['@', '^'])) {
                    stays.push(format!("{feature} of {name}"));
                }
            }
        }
    }
    assert!(stays.is_empty(), "stays on the body: {}", stays.join(", "));

    // A socket may be called otherwise than what goes in.
    let called = |m: &Creature, lost: &Word| -> BTreeSet<&'static str> {
        let is = |plan: u16| {
            let mut from = m.from.iter();
            from.any(|f| f.folder == Plan::FOLDER && f.entry == plan)
        };
        let plans = c.plans.iter().filter(|p| is(p.0.index));
        let sockets = plans.flat_map(|p| &p.2.sketch.sockets);
        let takes = sockets.filter(|s| s.takes.first().is_some_and(|w| w.key == lost.key));
        let names = takes.filter_map(|s| s.name.text.split('{').next());
        names.collect()
    };
    let mut gone = 0;
    for (who, m) in crowd(core_::trials(12)) {
        let Some(stage) = &m.stage else { continue };
        let mut lost: BTreeSet<&str> = BTreeSet::new();
        for (p, form) in stage.phases.iter().zip(&stage.forms) {
            lost.extend(p.loses.iter().flat_map(|w| called(&m, w)));
            lost.extend(p.loses.iter().map(|w| w.text.as_str()));
            let formed = form.as_ref().and_then(|f| m.model.formed(f));
            let bones = &formed.as_ref().unwrap_or(&m.model).bones;
            for b in bones {
                if lost.iter().any(|l| judge::named(&b.name, l)) {
                    let hidden = b.swell.iter().all(|s| *s <= -1.0);
                    assert!(hidden, "{who} still has {} in {}", b.name, p.name);
                    gone += 1;
                }
            }
        }
    }
    assert!(gone > 50, "only {gone} are lost");
}

/// Every phase has something to fight with, and nobody swings what was taken from their hands.
#[test]
fn a_phase_fights_with_what_is_left() {
    let c = &*CONTENT;
    let mut empty = 0;
    for (who, m) in crowd(core_::trials(30)) {
        let Some(stage) = &m.stage else { continue };
        assert_eq!(stage.strikes.len(), stage.phases.len(), "{who}");
        let mut lost = false;
        for (p, strikes) in stage.phases.iter().zip(&stage.strikes) {
            assert!(
                !strikes.is_empty() || m.strikes.is_empty(),
                "{who}, {}",
                p.name
            );
            lost |= p.loses.iter().any(|w| w.text == "weapon");
            if !lost {
                continue;
            }
            for s in strikes {
                let name = c.attacks.name(m.strikes[*s].of);
                let attack = &c.attacks[m.strikes[*s].of];
                // A phase asks for an attack by its name or by a word that it says.
                let known = p
                    .attacks
                    .iter()
                    .any(|w| w.text == name || attack.words.contains(w));
                assert!(known, "{who} does {name} in {}", p.name);
                let held = attack.with.iter().any(|w| w.text == "held");
                assert!(!held, "{who} swings nothing in {}", p.name);
                empty += 1;
            }
        }
    }
    assert!(empty > 0, "nobody lost a weapon");
}

/// What is large is gone over once more, on every plan, and is otherwise who it would have been. What is small stays as
/// it is drawn.
#[test]
fn the_great_have_detail_and_the_small_have_none() {
    let mut files = Content::embedded_files();
    files.retain(|f| !f.0.starts_with("details/"));
    let bare = Content::from_files(&files).expect("details are only ever added");
    let c = &*CONTENT;
    let mut plain = Vec::new();
    for (plan, name, _) in c.plans.iter() {
        for rank in [Role::Critter, Role::Enemy, Role::Miniboss, Role::Boss] {
            for seed in 0..3 {
                let at = circumstances(seed as usize * 4 % LANDS.len(), rank, 0.5);
                let who = format!("{name} {rank:?} {seed}");
                let with = Species::new(plan, &at, seed, c).member(0, c);
                let without = Species::new(plan, &at, seed, &bare).member(0, &bare);
                assert_eq!(with.name, without.name, "{who}");
                let strikes =
                    |m: &Creature| m.strikes.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
                assert_eq!(strikes(&with), strikes(&without), "{who}");
                let more = with.model.parts.len() - without.model.parts.len();
                if matches!(rank, Role::Miniboss | Role::Boss) {
                    // A slight miniboss is hardly larger than an enemy, and has little room.
                    if more < if rank == Role::Boss { 24 } else { 10 } {
                        plain.push(format!("{who} has {more} pieces of detail"));
                    }
                } else {
                    assert_eq!(
                        format!("{:?}", with.model),
                        format!("{:?}", without.model),
                        "{who}"
                    );
                }
            }
        }
    }
    assert!(plain.is_empty(), "{plain:#?}");
}

/// What grows on a great one that passes for a thing comes out when it wakes, and until then shows nothing.
#[test]
fn details_do_not_give_away_what_feigns() {
    let c = &*CONTENT;
    let of = |b: &str| b.contains("-bristles");
    for (plan, name, _) in c.plans.iter().filter(|p| !p.2.things.is_empty()) {
        for seed in 0..6 {
            for rank in [Role::Miniboss, Role::Boss] {
                let model = Species::new(plan, &circumstances(10, rank, 0.5), seed, c)
                    .member(0, c)
                    .model;
                let last = model.clips["feign"].frames - 1;
                let mut without = model.clone();
                without.parts.retain(|p| !of(&p.bone));
                without.marks.retain(|m| !of(&m.bone));
                let who = format!("{name} {rank:?} {seed}");
                assert!(without.parts.len() < model.parts.len(), "{who} has none");
                let drawn = |m: &content::Model, clip: &str, frame| {
                    let b = Baker::new(m, 32).bake(clip, frame, Dir8::S);
                    let all = b.texels.iter().filter(|t| t.cover != Cover::None);
                    all.map(|t| (t.ramp, t.tone, t.cover)).collect::<Vec<_>>()
                };
                assert!(
                    drawn(&model, "feign", last) == drawn(&without, "feign", last),
                    "{who} can be told by what grows on it"
                );
                assert!(
                    drawn(&model, "idle", 0) != drawn(&without, "idle", 0),
                    "{who} never shows what grows on it"
                );
            }
        }
    }
}

/// A great one is no blob: wherever one looks there is an edge or a piece not far away.
#[test]
fn the_great_have_no_large_smooth_surface() {
    // Of all that is drawn. What is smaller than the other is a cheek or a horn, however small its owner.
    const SHARE: f32 = 0.05;
    const FAR: f32 = 5.0;
    let c = &*CONTENT;
    let plans: Vec<_> = c.plans.iter().collect();
    let smooth: Vec<String> = plans
        .into_par_iter()
        .flat_map_iter(|(plan, name, _)| {
            let of = move |rank: Role, seed: u64| {
                let at = circumstances(seed as usize * 4 % LANDS.len(), rank, 0.5);
                let m = Species::new(plan, &at, seed, c).member(0, c);
                let forms = m.stage.iter().flat_map(|s| &s.forms);
                let forms = forms.map(|f| f.as_ref().and_then(|f| m.model.formed(f)));
                let found = forms.enumerate().filter_map(|(k, form)| {
                    let model = form.unwrap_or_else(|| m.model.clone());
                    let bare = judge::bare(&model, 32, Dir8::S, &judge::SPARED);
                    let part = &model.parts[bare.part.min(model.parts.len() - 1)].bone;
                    (bare.share > SHARE && bare.far > FAR)
                        .then(|| format!("{name} {rank:?} {seed}, form {k}: {bare:?} on {part}"))
                });
                found.collect::<Vec<_>>()
            };
            [Role::Miniboss, Role::Boss]
                .into_iter()
                .flat_map(move |rank| (0..3).flat_map(move |seed| of(rank, seed)))
        })
        .collect();
    assert!(smooth.is_empty(), "{smooth:#?}");
}

#[test]
fn species_of_a_region_differ() {
    let c = &*CONTENT;
    let palette = art::Palette::new(&c.ramps);
    let apart: Vec<(usize, f32)> = (0..LANDS.len() * 3)
        .into_par_iter()
        .flat_map_iter(|i| {
            let at = circumstances(i % LANDS.len(), Role::Enemy, 0.4);
            let all = region(&at, 4.0, i as u64, c);
            let looks: Vec<_> = all
                .iter()
                .map(|s| judge::look(&s.member(0, c).model, &palette))
                .collect();
            let mut out = Vec::new();
            for a in 0..looks.len() {
                for b in 0..a {
                    out.push((i, looks[a].apart(&looks[b])));
                }
            }
            out
        })
        .collect();
    let mean = apart.iter().map(|a| a.1).sum::<f32>() / apart.len() as f32;
    let least = apart
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("some pairs");
    println!(
        "{} pairs, {mean} apart on average, {least:?} at least",
        apart.len()
    );
    assert!(mean > 0.4 && least.1 > 0.15, "{mean}, {least:?}");
}

#[test]
fn members_are_alike_and_not_the_same() {
    let c = &*CONTENT;
    for (plan, name, _) in c.plans.iter() {
        let s = Species::new(plan, &circumstances(0, Role::Enemy, 0.4), 11, c);
        let (a, b, again) = (s.member(0, c), s.member(1, c), s.member(0, c));
        let text = |m: &Creature| format!("{m:?}");
        assert_eq!(text(&a), text(&again), "{name} is not the same twice");
        assert_ne!(text(&a), text(&b), "{name}: two alike");
        assert_eq!(a.name, b.name, "{name}");
        assert_eq!(a.model.skins.len(), b.model.skins.len(), "{name}");
    }
}

/// Files refer to each other by words. One nobody else says is a slip of the pen.
#[test]
fn formulas_and_words_are_known() {
    let c = &*CONTENT;
    let given = [
        "rank", "threat", "side", "i", "n", "hx", "hy", "hz", "tall", "wide", "phase", "stride", "knees",
        "t", "j", "m", "px", "who",
    ];
    let mut known: BTreeSet<String> = given.iter().map(|s| (*s).to_owned()).collect();
    let own = |s: &Sketch| -> Vec<String> {
        let dials = s.dials.iter().map(|d| d.0.clone());
        dials.chain(s.lets.iter().map(|l| l.0.clone())).collect()
    };
    for (_, _, p) in c.plans.iter() {
        known.extend(own(&p.sketch));
        // The numbers of an upper half have a mark on them, and a thing says how large it is.
        if p.above.is_some() {
            let upper = own(&p.sketch);
            known.extend(upper.iter().map(|n| format!("up_{n}")));
            known.insert("up_size".to_owned());
        }
        if !p.things.is_empty() {
            known.extend(["thing_x", "thing_y", "thing_z"].map(str::to_owned));
        }
    }
    let mut wrong = Vec::new();
    let mut check = |who: String, s: &Sketch| {
        let mine = own(s);
        s.numbers(&mut |n| {
            for name in n.names() {
                if !known.contains(name) && !mine.iter().any(|m| m == name) {
                    wrong.push(format!("{who}: {name}"));
                }
            }
        });
    };
    c.plans
        .iter()
        .for_each(|(_, n, p)| check(format!("plan {n}"), &p.sketch));
    for (_, n, p) in c.plans.iter() {
        let more = p.above.iter().map(|a| &a.sketch);
        let more = more.chain(p.things.iter().map(|s| &s.sketch));
        more.for_each(|s| check(format!("plan {n}, on another"), s));
    }
    for (_, n, f) in c.features.iter() {
        check(format!("feature {n}"), &f.sketch);
        if let Some(shut) = &f.shut {
            // It knows what the feature worked out.
            let lets = [&f.sketch.lets[..], &shut.lets].concat();
            let dials = f.sketch.dials.clone();
            check(
                format!("feature {n}, shut"),
                &Sketch {
                    lets,
                    dials,
                    ..shut.clone()
                },
            );
        }
    }
    c.acts
        .iter()
        .for_each(|(_, n, a)| check(format!("act {n}"), &a.adds));
    c.attacks
        .iter()
        .for_each(|(_, n, a)| check(format!("attack {n}"), &a.adds));
    for (_, n, d) in c.details.iter() {
        let mut mine = own(&d.sketch);
        mine.extend(d.dials.iter().map(|d| d.0.clone()));
        mine.extend(d.lets.iter().map(|l| l.0.clone()));
        d.numbers(&mut |num| {
            for name in num.names() {
                if !given.iter().any(|g| *g == name) && !mine.iter().any(|m| m == name) {
                    wrong.push(format!("detail {n}: {name}"));
                }
            }
        });
        for on in &d.on {
            if !c.zones[*on].layers.iter().any(|l| l.0.key == d.layer.key) {
                wrong.push(format!("detail {n}: no {} there", d.layer.text));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // Slots.
    let mut taken: BTreeSet<&str> = BTreeSet::new();
    let sketches = c
        .plans
        .iter()
        .map(|p| &p.2.sketch)
        .chain(c.features.iter().map(|f| &f.2.sketch));
    for s in sketches.flat_map(|s| &s.sockets) {
        taken.extend(s.takes.iter().map(|w| w.text.as_str()));
    }
    for (_, n, f) in c.features.iter() {
        assert!(
            taken.contains(f.slot.text.as_str()),
            "no socket takes {n}, a {}",
            f.slot.text
        );
    }
    let worn = |w: &[(Word, _)]| {
        w.iter()
            .map(|(s, _): &(Word, Vec<_>)| s.text.clone())
            .collect::<Vec<_>>()
    };
    let names: BTreeSet<&str> = c
        .plans
        .iter()
        .flat_map(|p| &p.2.sketch.sockets)
        .map(|s| s.name.text.as_str())
        .collect();
    let mut all = Vec::new();
    c.kits.iter().for_each(|k| all.extend(worn(&k.2.wears)));
    c.breeds.iter().for_each(|k| all.extend(worn(&k.2.wears)));
    c.showdowns
        .iter()
        .for_each(|k| all.extend(worn(&k.2.wears)));
    c.variants.iter().for_each(|k| all.extend(worn(&k.2.wears)));
    for w in all {
        assert!(
            taken.contains(w.as_str()) || names.contains(w.as_str()),
            "nothing is worn at {w}"
        );
    }
}

/// What a fight asks of its place and of the hero exists, or nothing is loaded at all.
#[test]
fn what_nobody_has_is_an_error() {
    let fight = |opens: &str, holds: &str| {
        format!(
            "(about: \"\", tall: (3, 4), arena: (size: (9, 9), holds: [\"{holds}\"]), \
             phases: [(name: \"\", about: \"\", opens: [\"{opens}\"])])"
        )
    };
    let load = |file: &str, text: &str| Content::embedded_with(&[(file, text)]).err();
    let file = "showdowns/tried.ron";
    assert_eq!(load(file, &fight("grapple", "hookable")), None);
    let wrong = [
        (fight("grappel", "hookable"), "grappel"),
        (fight("grapple", "hook-pots"), "hook-pots"),
    ];
    for (text, word) in wrong {
        let e = load(file, &text).expect("an error").join(" ");
        assert!(e.contains(word) && e.contains(file), "{e}");
    }
    let way = |to: &str, drops: &str| {
        format!(
            "(about: \"\", temper: Calm, senses: (sight: 1), drops: [\"{drops}\"], \
             weakness: (about: \"\", to: [\"{to}\"]))"
        )
    };
    let file = "ways/tried.ron";
    assert_eq!(load(file, &way("strike", "money")), None);
    for (text, word) in [
        (way("strke", "money"), "strke"),
        (way("strike", "moneys"), "moneys"),
    ] {
        let e = load(file, &text).expect("an error").join(" ");
        assert!(e.contains(word) && e.contains(file), "{e}");
    }
}

#[test]
fn everything_shows_up_somewhere() {
    let c = &*CONTENT;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (_, m) in crowd(60) {
        seen.extend(m.strikes.iter().map(|s| s.name.clone()));
    }
    let missing: Vec<_> = c
        .attacks
        .iter()
        .filter(|a| !seen.contains(&a.2.name))
        .map(|a| a.1)
        .collect();
    assert!(missing.is_empty(), "nobody does {missing:?}");
}

/// The rule that makes adding a file enough: no entry is asked for by name.
#[test]
fn code_names_no_entry() {
    let c = &*CONTENT;
    let mut names: BTreeSet<String> = BTreeSet::new();
    fn all<T: Kind>(set: &content::Set<T>, names: &mut BTreeSet<String>) {
        names.extend(set.iter().map(|e| e.1.to_owned()));
    }
    all(&c.plans, &mut names);
    all(&c.features, &mut names);
    all(&c.attacks, &mut names);
    all(&c.breeds, &mut names);
    all(&c.kits, &mut names);
    all(&c.showdowns, &mut names);
    all(&c.variants, &mut names);
    all(&c.coats, &mut names);
    all(&c.ways, &mut names);
    all(&c.gaits, &mut names);
    // The zones are named after the roles in them, which the code does know.
    all(&c.details, &mut names);
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for f in std::fs::read_dir(src).expect("the sources") {
        let path = f.expect("a file").path();
        let text = std::fs::read_to_string(&path).expect("text");
        for n in &names {
            assert!(
                !text.contains(&format!("\"{n}\"")),
                "{} has the word \"{n}\", which is also the name of an entry. If the entry is new, give its file \
                 another name; if the code is, let it ask for a word that entries carry",
                path.display()
            );
        }
    }
}

/// Only some of a handful are looked at closely, and still it is the best that is taken.
#[test]
fn the_best_of_a_handful_is_the_best() {
    let c = &*CONTENT;
    let palette = art::Palette::new(&c.ramps);
    for (i, (plan, name, _)) in c.plans.iter().enumerate() {
        let at = circumstances(i % LANDS.len(), Role::Enemy, 0.4);
        let of = |seed| Species::new(plan, &at, seed, c);
        let beside = [judge::look(&of(3).member(0, c).model, &palette)];
        let (best, look) = pa_life::best_of(plan, &at, i as u64, 4, &beside, c);
        let score = |l: &judge::Look| l.score() + l.apart(&beside[0]).min(1.0);
        let root = Rng::new(i as u64).fork("handful");
        let all = (0..4).map(|k| {
            let seed = root.nth(k).next_u64();
            (
                seed,
                score(&judge::look(&of(seed).member(0, c).model, &palette)),
            )
        });
        let all: Vec<_> = all.collect();
        let most = all.iter().map(|a| a.1).fold(f32::MIN, f32::max);
        let first = all.iter().find(|a| a.1 == most).expect("one of them");
        assert_eq!((best.seed, score(&look)), *first, "{name}");
    }
}

/// Foes and bosses are darker the harder it is to get to them: mostly, and some are not.
#[test]
fn what_lives_far_along_is_darker_more_often() {
    let c = &*CONTENT;
    let light = |r: content::Ref<content::Ramp>| {
        let steps = &c.ramps[r].steps;
        let l = steps[steps.len() / 2];
        0.299 * (l >> 16 & 255) as f32 + 0.587 * (l >> 8 & 255) as f32 + 0.114 * (l & 255) as f32
    };
    // Coats of bodies that are near black.
    let dark: Vec<u16> = (c.coats.iter())
        .filter(|(.., t)| {
            let main = t.ramps.iter().find(|r| r.0.text == "main");
            main.is_some_and(|(_, of)| {
                of.iter().map(|r| light(*r)).sum::<f32>() < 62.0 * of.len() as f32
            })
        })
        .map(|t| t.0.index)
        .collect();
    for rank in [Role::Enemy, Role::Boss] {
        let shares = [0.0_f32, 0.5, 1.0].map(|hard| {
            let seen: Vec<bool> = (0..240_u64)
                .into_par_iter()
                .flat_map_iter(|seed| {
                    let mut tags = vec!["cave".to_owned(), "dungeon".to_owned()];
                    let tier = c.tier(hard, &mut Rng::new(seed));
                    tags.extend(tier.map(|t| c.tiers.name(t).to_owned()));
                    let around = Circumstances {
                        tags,
                        rank,
                        threat: 0.5,
                        ..Circumstances::default()
                    };
                    let all = region(&around, 1.0, seed, c).into_iter();
                    all.map(|s| {
                        let one = s.member(0, c);
                        let mut coats = one.from.iter().filter(|f| f.folder == "coats");
                        coats.any(|f| dark.contains(&f.entry))
                    })
                })
                .collect();
            seen.iter().filter(|d| **d).count() as f32 / seen.len() as f32
        });
        println!("{rank:?}: {shares:?} dark");
        assert!(
            shares.is_sorted() && shares[2] > shares[0] + 0.25,
            "{rank:?}: {shares:?} dark"
        );
        assert!(shares[0] > 0.0 && shares[2] < 0.95, "{rank:?}: {shares:?}");
    }
    let tier = |w: &str| c.tiers.iter().any(|t| t.1 == w);
    for (_, name, t) in c.coats.iter() {
        let never = t.fit.suits.iter().any(|(w, f)| tier(&w.text) && *f <= 0.0);
        assert!(
            !never,
            "coats/{name} is ruled out somewhere by how hard it is"
        );
    }
}
