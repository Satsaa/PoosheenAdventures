//! Quests over many worlds (small defaults): every quest's steps are collected in the solution, in
//! step order; quest NPCs pass the `npc` lint; a quest is there when its setting is on and gone,
//! with everything it made, when it is off or when a cramped world has no room for it.
use canon::serde_json::{json, Value};
use content::{Thing, QUESTS};
use pcore::req::{eval_req, Caps};
use pcore::types::{Req, World};

fn world(seed: &str, settings: &Value) -> World {
    pcore::settings::use_small_defaults();
    let w = gen::index::generate_world(seed, Some(settings)).unwrap_or_else(|e| panic!("{seed}: {e}"));
    let failed: Vec<String> = w.lints.iter().filter(|l| !l.ok && l.warn != Some(true)).map(|l| format!("{}: {}", l.id, l.detail)).collect();
    assert!(w.ok, "{seed} {settings}: {failed:?}");
    w
}

fn worlds(n: usize, settings: &Value) -> Vec<World> {
    pcore::par::jobs(n, |i| world(&format!("quest{i}"), settings))
}

/// The first sphere at whose start `req` holds.
fn sphere_of(w: &World, req: &Req) -> Option<usize> {
    w.solution.spheres.iter().position(|sp| {
        let caps = Caps { inv: sp.inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(), renewable: sp.renewable.iter().cloned().collect(), any_time: Some(w.graph.time_flows) };
        eval_req(req, &caps, &w.items)
    })
}

/// Every step is done in the solution. A step with a requirement is never done before any step
/// listed above it (steps without one, such as collectibles found in any order, may swap among themselves).
fn steps_in_order(w: &World) {
    for q in &w.quests {
        let mut latest = 0;
        for st in &q.steps {
            let k = match &st.check {
                Some(c) => *w.solution.check_sphere.get(c).unwrap_or_else(|| panic!("{} {}: '{}' is never collected", w.seed, q.id, st.text)),
                None => sphere_of(w, &st.req).unwrap_or_else(|| panic!("{} {}: '{}' never holds", w.seed, q.id, st.text)),
            };
            if st.req != Req::None {
                assert!(k >= latest, "{} {}: '{}' (sphere {k}) comes before an earlier step (sphere {latest})", w.seed, q.id, st.text);
            }
            latest = latest.max(k);
        }
    }
}

#[test]
fn quest_steps_are_collected_in_order_and_quest_npcs_never_strand_the_player() {
    for s in [json!({}), json!({ "timeFlows": false, "timeNpcs": 1 }), json!({ "timeNpcs": 1, "town": false })] {
        for w in worlds(24, &s) {
            steps_in_order(&w);
            let npc = w.lints.iter().find(|l| l.id == "npc").unwrap();
            assert!(npc.ok, "{}: {}", w.seed, npc.detail);
            for t in QUESTS.iter().filter(|t| w.settings.get(t.setting).bool()) {
                let q = w.quests.iter().find(|q| q.id == format!("q.{}", t.id)).unwrap_or_else(|| panic!("{}: no quest {}", w.seed, t.id));
                // one quest step per copy of each step, and one for an outcome that opens something
                let copies: usize = t.steps.iter().map(|s| if let content::Role::Scatter(n) = s.role { n as usize } else { 1 }).sum();
                let opens = usize::from(matches!(t.outcome, content::Outcome::Opens { .. }));
                assert_eq!(q.steps.len(), copies + opens, "{} {}", w.seed, t.id);
                // every NPC of the quest stands still: all its stages are in one place
                for n in w.npcs.iter().filter(|n| n.id == t.id || n.id.strip_prefix(t.id).is_some_and(|r| r.parse::<usize>().is_ok())) {
                    assert!(n.stages.iter().all(|st| st.loc == n.stages[0].loc), "{}: {} moves", w.seed, n.id);
                }
            }
        }
    }
}

/// Nothing of `t` is left in `w`, but a registry item only it gives is still there.
fn gone(w: &World, t: &content::QuestTemplate) {
    assert!(w.quests.iter().all(|q| q.id != format!("q.{}", t.id)), "{}: {} is still there", w.seed, t.id);
    assert!(w.npcs.iter().all(|n| n.id != t.id && !n.id.strip_prefix(t.id).is_some_and(|r| r.parse::<usize>().is_ok())), "{}: an NPC of {} is still there", w.seed, t.id);
    for it in t.items {
        assert!(w.items.get(it.id).is_none(), "{}: {} is still made", w.seed, it.id);
        assert!(w.graph.checks.iter().all(|c| c.item != it.id), "{}: {} is still placed", w.seed, it.id);
    }
    for st in t.steps {
        if let Thing::Item(id) = st.gives {
            if id.def().kind != pcore::types::ItemKind::Collectible {
                assert!(w.graph.checks.iter().any(|c| c.item == id.key()), "{}: the {} is gone with {}", w.seed, id.def().name, t.id);
            }
        }
    }
}

#[test]
fn a_quest_with_no_room_is_left_out_cleanly() {
    // cramped worlds: a few small regions, so an optional quest may find too few uncrowded ones
    let s = json!({ "worldW": 4, "worldH": 3, "regions": 4, "underworld": false, "sky": false, "dungeons": 1 });
    let mut left_out = 0;
    for w in worlds(24, &s) {
        steps_in_order(&w);
        for t in QUESTS.iter().filter(|t| !t.progression) {
            if !w.quests.iter().any(|q| q.id == format!("q.{}", t.id)) {
                left_out += 1;
                gone(&w, t);
            }
        }
    }
    assert!(left_out > 0, "no cramped world left a quest out, so this test proves nothing");
}

#[test]
fn a_quest_is_there_when_its_setting_is_on_and_gone_when_it_is_off() {
    for t in QUESTS {
        let off = json!({ t.setting.name(): false });
        for w in worlds(8, &off) {
            gone(&w, t);
            steps_in_order(&w);
        }
        for w in worlds(4, &json!({})) {
            assert!(w.quests.iter().any(|q| q.id == format!("q.{}", t.id)), "{}: {} is missing", w.seed, t.id);
        }
    }
}
