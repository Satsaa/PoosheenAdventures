//! Motifs across many worlds: every room with a motif is one place from each way in and closes no
//! floor off, every puzzle needs exactly the move it crosses by, the island chest and the split room
//! each occur in both their forms, and a hookshot crossing stands only where no player gets without
//! the hookshot.
use canon::serde_json::{json, Value};
use content::{Intent, MotifId, MoveId, MOTIFS};
use gen::motif_audit::audit;
use pcore::solver::{solve, SolveOpts};
use pcore::types::ObjKind;
use std::collections::{HashMap, HashSet};

fn worlds(n: usize, settings: &Value) -> Vec<pcore::types::World> {
    pcore::settings::use_small_defaults();
    (0..n).map(|i| gen::index::generate_world(&format!("motif{i}"), Some(settings)).unwrap_or_else(|e| panic!("motif{i}: {e}"))).collect()
}

#[test]
fn motif_rooms_hold_together_and_puzzles_need_their_move() {
    let mut seen: HashMap<MotifId, usize> = HashMap::new();
    let mut forms: HashSet<(MotifId, Option<MoveId>)> = HashSet::new();
    for w in worlds(120, &json!({})) {
        let a = audit(&w);
        assert!(a.problems.is_empty(), "{}: {:?}", w.seed, a.problems);
        for (_, m) in &a.rooms {
            *seen.entry(*m).or_default() += 1;
        }
        let without = HashSet::from([MoveId::Hookshot.def().needs.expect("the hookshot is an item").key()]);
        let reached = solve(&w.graph, &w.items, &SolveOpts { without: Some(&without), ..Default::default() }).loc_sphere;
        for p in &a.puzzles {
            forms.insert((p.motif, p.needs));
            if p.needs == Some(MoveId::Hookshot) {
                assert!(reached.get(&p.room).is_none(), "{}: {} is reached without the hookshot", w.seed, p.room);
            }
            // a reward motif holds its reward: the chest stands in the room's dimension
            if p.motif.def().intent == Intent::Reward {
                let d = w.dims.iter().find(|d| d.id == p.dim).expect("the puzzle's dimension");
                assert!(d.objects.iter().any(|o| o.kind == ObjKind::Chest), "{}: {} lost its chest", w.seed, p.room);
            }
        }
        assert!(w.ok, "{}", w.seed);
    }
    for m in [MotifId::IslandChest, MotifId::SplitRoom] {
        for needs in [None, Some(MoveId::Hookshot)] {
            assert!(forms.contains(&(m, needs)), "{m:?} never built with {needs:?}");
        }
    }
    // every motif that dungeons draw shows up somewhere
    for m in MOTIFS.iter().filter(|m| m.id != MotifId::Plain) {
        assert!(seen.get(&m.id).copied().unwrap_or(0) > 0, "{:?} never chosen", m.id);
    }
}
