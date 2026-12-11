//! Slots: dead ends across many worlds. Every dead end of the logic graph must hold something
//! (the `slots` lint); this reports how the dungeons and regions came out: rooms per dungeon,
//! empty dead ends, dead-end regions, checks per world and the generator's attempts. No walkable
//! ground of a tile map may lead nowhere and hold nothing either (`gen::dead_ends`): those are
//! counted by kind, and any one fails the suite.

use super::{fixed_num, generate, json_obj, per_seed, Log, Why};
use indexmap::{IndexMap, IndexSet};
use gen::cul_de_sacs;
use pcore::types::{DimKind, HKind, HNode, ObjKind, PlaceStyle};
use std::ops::Range;

#[derive(Default)]
struct Seed {
    attempts: f64,
    ok: bool,
    dungeons: f64,
    rooms: f64,
    dead_rooms: f64,
    empty_rooms: f64,
    dead_regions: f64,
    empty_regions: f64,
    empty_other: Vec<String>,
    checks: f64,
    /// water surfaces (ponds, seas) with one shore: not counted as dead ends
    water_dead: f64,
    /// one-tile-wide passages that lead nowhere, at least `NOTABLE` long, on the outdoor maps
    sacs: f64,
    empty_sacs: f64,
    /// holes on the outdoor maps that drop into an interior (`gen::grottos`)
    grottos: f64,
    /// islands in lakes that are places of the logic, and those of them that are filled dead ends
    islets: f64,
    islet_slots: f64,
    /// the kinds of the dead ends left on the tile maps, holding nothing (`gen::dead_ends::kind`)
    left: Vec<String>,
}

/// the zones of every island in a lake (`gen::tiles_water::add_islets`)
fn islets(n: &HNode, out: &mut IndexSet<String>) {
    if n.meta.place_kind.as_deref() == Some("islet") {
        out.extend(n.locs.iter().cloned());
    }
    for c in &n.children {
        islets(c, out);
    }
}

/// the zones of every dungeon (one entry per dungeon) and of every region
fn zones(n: &HNode, dungeons: &mut Vec<IndexSet<String>>, regions: &mut IndexSet<String>) {
    if n.meta.place_kind.as_deref() == Some("dungeon") {
        dungeons.push(n.children.iter().filter(|c| c.kind == HKind::Room).flat_map(|c| c.locs.iter().cloned()).collect());
        return;
    }
    if n.kind == HKind::Region {
        regions.extend(n.locs.iter().cloned());
    }
    for c in &n.children {
        zones(c, dungeons, regions);
    }
}

/// The kinds of world measured: the suites' small defaults, a larger world with bigger dungeons
/// (fewer seeds), where pruning has more room to work, and a map of twice the standard size, where
/// lakes are large enough to hold islands (fewer still).
const KINDS: [(&str, &str, usize); 3] = [
    ("small", "{}", 1),
    ("big", r#"{"worldW":12,"worldH":9,"regions":12,"dungeons":4,"dungeonRooms":20,"smallKeys":4}"#, 3),
    ("lakes", r#"{"tileWidth":352,"tileHeight":264}"#, 15),
];

fn one(i: usize, settings: &serde_json::Value) -> Seed {
    let w = generate(&format!("slot{i}"), settings).unwrap_or_else(|e| panic!("slot{i}: {e}"));
    let (mut dungeons, mut regions) = (Vec::new(), IndexSet::new());
    zones(&w.tree, &mut dungeons, &mut regions);
    let dead: IndexSet<String> = gen::slots::final_leaves(&w.graph, &w.tree).into_iter().collect();
    let empty: IndexSet<String> = gen::slots::final_dead_ends(&w.graph, &w.npcs, &w.tree).into_iter().collect();
    let water = gen::slots::water_surfaces(&w.graph, &w.tree);
    let wet_dead = water.iter().filter(|z| {
        let n: IndexSet<&str> = w.graph.edges.iter().filter_map(|e| if &e.a == *z { Some(e.b.as_str()) } else if &e.b == *z { Some(e.a.as_str()) } else { None }).collect();
        n.len() == 1
    });
    let outdoors = w.dims.iter().filter(|d| d.kind != DimKind::Interior);
    let in_dungeon = |z: &String| dungeons.iter().any(|d| d.contains(z));
    let name = |z: &String| w.graph.locs.iter().find(|l| &l.id == z).map_or_else(String::new, |l| l.name.clone());
    let mut isles = IndexSet::new();
    islets(&w.tree, &mut isles);
    Seed {
        left: gen::dead_ends::of_world(&w.dims).iter().map(|(k, e)| gen::dead_ends::kind(&w.dims[*k], e)).collect(),
        islets: isles.len() as f64,
        islet_slots: isles.iter().filter(|z| dead.contains(*z) && !empty.contains(*z)).count() as f64,
        attempts: f64::from(w.stats.attempts),
        ok: w.ok,
        dungeons: dungeons.len() as f64,
        rooms: dungeons.iter().map(IndexSet::len).sum::<usize>() as f64,
        dead_rooms: dead.iter().filter(|z| in_dungeon(z)).count() as f64,
        empty_rooms: empty.iter().filter(|z| in_dungeon(z)).count() as f64,
        dead_regions: dead.iter().filter(|z| regions.contains(*z)).count() as f64,
        empty_regions: empty.iter().filter(|z| regions.contains(*z)).count() as f64,
        empty_other: empty.iter().filter(|z| !in_dungeon(z)).map(|z| super::hash_ids(&name(z))).collect(),
        checks: w.graph.checks.len() as f64,
        water_dead: wet_dead.count() as f64,
        sacs: outdoors.clone().map(|d| cul_de_sacs::of_dim(d).iter().filter(|c| c.len >= cul_de_sacs::NOTABLE).count()).sum::<usize>() as f64,
        empty_sacs: outdoors.clone().map(|d| cul_de_sacs::empty_notable(d).len()).sum::<usize>() as f64,
        grottos: outdoors.flat_map(|d| d.objects.iter()).filter(|o| {
            let free = o.style.as_deref().and_then(PlaceStyle::from_name).and_then(content::entrance).is_some_and(|e| e.free);
            let inside = o.to.as_ref().is_some_and(|to| w.dims.iter().any(|d| d.id == to.dim && d.kind == DimKind::Interior));
            o.kind == ObjKind::Entrance && free && inside
        }).count() as f64,
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    for (kind, settings, every) in KINDS {
        let settings: serde_json::Value = serde_json::from_str(settings).expect("settings json");
        let picked: Vec<usize> = seeds.clone().step_by(every).collect();
        let n = picked.len() as f64;
        let mut t = Seed::default();
        let (mut bad, mut first) = (0, 0);
        let mut other = Why::default();
        let mut left: IndexMap<String, usize> = IndexMap::new();
        for s in per_seed(0..picked.len(), |k| one(picked[k], &settings)) {
            t.attempts += s.attempts;
            bad += usize::from(!s.ok);
            first += usize::from(s.attempts == 1.0);
            t.dungeons += s.dungeons;
            t.rooms += s.rooms;
            t.dead_rooms += s.dead_rooms;
            t.empty_rooms += s.empty_rooms;
            t.dead_regions += s.dead_regions;
            t.empty_regions += s.empty_regions;
            t.checks += s.checks;
            t.water_dead += s.water_dead;
            t.sacs += s.sacs;
            t.empty_sacs += s.empty_sacs;
            t.grottos += s.grottos;
            t.islets += s.islets;
            t.islet_slots += s.islet_slots;
            for k in s.left {
                *left.entry(k).or_default() += 1;
            }
            for o in s.empty_other {
                other.add(o);
            }
        }
        let per_dungeon = |x: f64| fixed_num(x / t.dungeons.max(1.0), 2);
        let empty = t.empty_rooms + t.empty_regions + other.0.values().sum::<f64>();
        if empty > 0.0 {
            log.line(other.top(8));
        }
        log.line(format!(
            "SLOTS {kind} {}",
            json_obj(&[
                ("N", n.to_string()),
                ("bad", bad.to_string()),
                ("firstTry", first.to_string()),
                ("avgAttempts", fixed_num(t.attempts / n, 2)),
                ("dungeons", t.dungeons.to_string()),
                ("roomsPerDungeon", per_dungeon(t.rooms)),
                ("deadEndRoomsPerDungeon", per_dungeon(t.dead_rooms)),
                ("emptyDeadEndRoomsPerDungeon", per_dungeon(t.empty_rooms)),
                ("deadEndRegionsPerWorld", fixed_num(t.dead_regions / n, 2)),
                ("emptyDeadEndRegionsPerWorld", fixed_num(t.empty_regions / n, 2)),
                ("emptyDeadEnds", empty.to_string()),
                ("checksPerWorld", fixed_num(t.checks / n, 1)),
                ("oneShoreWatersPerWorld", fixed_num(t.water_dead / n, 2)),
                ("culDeSacsPerWorld", fixed_num(t.sacs / n, 2)),
                ("emptyCulDeSacsPerWorld", fixed_num(t.empty_sacs / n, 2)),
                ("grottosPerWorld", fixed_num(t.grottos / n, 2)),
                ("isletsPerWorld", fixed_num(t.islets / n, 2)),
                ("isletSlotsPerWorld", fixed_num(t.islet_slots / n, 2)),
            ])
        ));
        left.sort_keys();
        let total: usize = left.values().sum();
        let by_kind: Vec<(&str, String)> = left.iter().map(|(k, n)| (k.as_str(), n.to_string())).collect();
        log.line(format!("DEADENDS {kind} {}", json_obj(&[&[("N", n.to_string()), ("left", total.to_string())][..], &by_kind[..]].concat())));
        // every dead end holds something, in every world (the `slots` lint, counted here too), on the
        // tile maps as in the logic; every
        // island in a lake is a slot, filled, and lakes large enough to hold islands have some
        if empty > 0.0 || total > 0 || bad as f64 > n * 0.02 || t.islet_slots != t.islets || (kind == "lakes" && t.islets == 0.0) {
            log.fail();
        }
    }
}
