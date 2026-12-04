//! Motifs: the room features and puzzles across many worlds (`gen::motif_audit`). Every room with
//! a motif must be one place from each way in and close no floor off; a puzzle room must need
//! exactly the move it crosses by. Reports each motif's share of the rooms, the puzzles by what they
//! need, and the generator's attempts.

use super::{fixed_num, generate, json_obj, per_seed, Log, Why};
use content::{MotifId, MOTIFS};
use gen::index::attempt_blueprint;
use gen::interior_tiles::realise_interior_with;
use gen::motif_audit::{audit, room_faults, Puzzle};
use gen::motifs::RoomLogic;
use pcore::settings::normalize_settings;
use indexmap::IndexMap;
use std::ops::Range;

/// The suites' small defaults, and a world of more and bigger dungeons (fewer seeds).
const KINDS: [(&str, &str, usize); 2] = [("small", "{}", 1), ("big", r#"{"dungeons":4,"dungeonRooms":20,"smallKeys":4,"dungeonFloors":3}"#, 3)];

struct Seed {
    attempts: u32,
    ok: bool,
    rooms: Vec<MotifId>,
    puzzles: Vec<Puzzle>,
    problems: Vec<String>,
    /// rooms of the first attempt's interiors, and the motifs they failed their check with first
    built: usize,
    failed: Vec<MotifId>,
}

fn one(i: usize, settings: &serde_json::Value) -> Seed {
    let w = generate(&format!("motif{i}"), settings).unwrap_or_else(|e| panic!("motif{i}: {e}"));
    let a = audit(&w);
    let mut problems = a.problems;
    let (mut built, mut failed) = (0, Vec::new());
    // the interiors of the first attempt as their motifs left them, before the zone pass: what is
    // still at fault once every failed motif gave way (plain rooms at fault)
    if let Ok((seed, bp)) = attempt_blueprint(&format!("motif{i}"), &normalize_settings(Some(settings)), 0) {
        let logic = RoomLogic::of(&bp.ctx, &bp.graph());
        for ib in &bp.ctx.interiors {
            let it = realise_interior_with(ib, seed, &logic);
            built += it.motifs.iter().flatten().count();
            failed.extend(it.failed.iter().map(|&(_, m)| m));
            problems.extend(room_faults(ib, &it, &logic).into_iter().map(|(_, p)| p));
        }
    }
    Seed { attempts: w.stats.attempts, ok: w.ok, rooms: a.rooms.into_iter().map(|(_, m)| m).collect(), puzzles: a.puzzles, problems, built, failed }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    for (kind, settings, every) in KINDS {
        let settings: serde_json::Value = serde_json::from_str(settings).expect("settings json");
        let picked: Vec<usize> = seeds.clone().step_by(every).collect();
        let n = picked.len() as f64;
        let (mut attempts, mut bad, mut first, mut rooms) = (0.0, 0, 0, 0.0);
        let mut share: IndexMap<&str, f64> = MOTIFS.iter().map(|m| (m.id.name(), 0.0)).collect();
        let mut needs: IndexMap<String, f64> = IndexMap::new();
        let mut why = Why::default();
        let (mut built, mut gave_way) = (0.0, IndexMap::<&str, f64>::new());
        for s in per_seed(0..picked.len(), |k| one(picked[k], &settings)) {
            attempts += f64::from(s.attempts);
            bad += usize::from(!s.ok);
            first += usize::from(s.attempts == 1);
            rooms += s.rooms.len() as f64;
            for m in s.rooms {
                *share.entry(m.name()).or_default() += 1.0;
            }
            for p in s.puzzles {
                *needs.entry(format!("{}:{}", p.motif.name(), p.needs.map_or("free", |mv| mv.name()))).or_default() += 1.0;
            }
            for p in s.problems {
                why.add(super::hash_ids(&p));
            }
            built += s.built as f64;
            for m in s.failed {
                *gave_way.entry(m.name()).or_default() += 1.0;
            }
        }
        let problems = why.0.values().sum::<f64>() as usize;
        if problems > 0 {
            log.line(why.top(8));
        }
        let pct = |x: f64| fixed_num(100.0 * x / rooms.max(1.0), 1);
        log.line(format!(
            "MOTIFS {kind} {}",
            json_obj(&[
                ("N", n.to_string()),
                ("bad", bad.to_string()),
                ("firstTry", first.to_string()),
                ("avgAttempts", fixed_num(attempts / n, 2)),
                ("rooms", rooms.to_string()),
                ("problems", problems.to_string()),
            ])
        ));
        log.line(format!("  share % {}", share.iter().map(|(k, v)| format!("{k} {}", pct(*v))).collect::<Vec<_>>().join(", ")));
        log.line(format!("  puzzles {}", needs.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")));
        // the ladder on the first attempt: motifs a room failed its check with, so it took the next
        gave_way.sort_by(|_, a, _, b| b.total_cmp(a));
        let failed: f64 = gave_way.values().fold(0.0, |a, b| a + b);
        log.line(format!(
            "  gave way {failed} of {built} rooms ({}%): {}",
            fixed_num(100.0 * failed / built.max(1.0), 2),
            gave_way.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
        ));
        // every motif room holds together and every puzzle needs what it says, in every world;
        // both new puzzles occur, each in both its forms, over the full run
        let both = [MotifId::IslandChest, MotifId::SplitRoom].iter().all(|m| ["free", "hookshot"].iter().all(|v| needs.contains_key(&format!("{}:{v}", m.name()))));
        if problems > 0 || bad as f64 > n * 0.02 || (kind == "small" && n >= 100.0 && !both) {
            log.fail();
        }
    }
}
