//! test-render.ts: the terrain the renderer composes. Walls are baked pieces that take the fog of
//! the ground they face, raised corners are cut at 45 degrees (but not doorway jambs, nor where
//! that leaves no whole tile of top), shore corners are diagonal, water lies flush with its land.
//!
//! The TS composes the worlds one after another on one atlas, clearing its wall pieces between
//! them; here each world is composed on its own copy of the atlas, cleared the same way.

use super::render_world::{bump, measure, Tot, WorldTot};
use super::{per_seed, Log};
use bake::walls::WallStats;
use pcore::types::World;
use std::ops::Range;

fn pct(a: f64, b: f64) -> String {
    format!("{a} of {b} ({:.1}%)", if b != 0.0 { a / b * 100.0 } else { 100.0 })
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let base = bake::bake_atlas(1.0);
    let worlds: Vec<WorldTot> = per_seed(seeds, |s| {
        let w: World = super::generate(&format!("render{s}"), &serde_json::json!({})).unwrap_or_else(|e| panic!("render{s}: {e}"));
        measure(&w, &base)
    });
    let mut tot = Tot::default();
    let (mut all, mut uncut) = (Vec::new(), Vec::new());
    let mut walls = WallStats::default();
    for w in &worlds {
        tot.add(&w.tot);
        for (k, v) in &w.all {
            bump(&mut all, k, *v);
        }
        for (k, v) in &w.uncut {
            bump(&mut uncut, k, *v);
        }
        walls.baked += w.walls.baked;
        walls.full += w.walls.full;
    }
    let mut failed = 0;
    let mut fail = |log: &mut Log, m: &str| {
        failed += 1;
        log.line(format!("FAILED: {m}"));
    };
    let t = &tot;
    log.line(format!("composed the terrain of {} worlds", n));
    log.line(format!("  walls drawn the slow way (not from a baked piece): {} (wall pieces baked per world: {}; times the sheet was full: {})", t.wall_live, (f64::from(walls.baked) / n + 0.5).floor(), f64::from(walls.full)));
    log.line(format!("  wall pieces that take the fog of lower ground they face: {}", pct(t.face_fog_lower, t.face_fog_lower + t.face_fog_own)));
    log.line(format!("  outward corners of raised ground cut at 45 degrees: {}", pct(t.corners_cut, t.corners)));
    let kinds: Vec<String> = all.iter().map(|(k, v)| format!("{k} {} of {}", (v - uncut.iter().find(|e| e.0 == *k).map_or(0.0, |e| e.1)), (*v))).collect();
    log.line(format!("    by kind of map (cut of all): {} (a corner stays square only where an object, a gate or a building stands on or beside it)", kinds.join(", ")));
    log.line(format!("  doorway and gateway jambs (kept upright): {} | cut by mistake: {}", t.jambs, t.jambs_cut));
    if t.corners_cut / f64::max(1.0, t.corners) < 0.95 {
        fail(log, "outward corners are not cut at 45 degrees");
    }
    log.line(format!("  corners of raised ground too narrow for diagonals (kept square, so its top stays a whole tile): {} | cut by mistake: {}", t.narrow, t.narrow_cut));
    if t.jambs_cut != 0.0 {
        fail(log, "a doorway jamb was cut");
    }
    if t.narrow_cut != 0.0 {
        fail(log, "a corner was cut where that leaves no whole tile of top");
    }
    log.line(format!("  cut corners that show the lower ground on their cut half: {}", pct(t.cut_with_half, t.cut_tiles)));
    log.line(format!("  shore corners (water on two sides that meet) drawn as a 45 degree line: {}", pct(t.shore_diag, t.shore_corners)));
    log.line(format!("  rigid deck or floor corners beside water kept square: {}", pct(t.rigid_square, t.rigid_shores)));
    log.line(format!("  specks of top (smaller than a tile, among wall faces): {} in {} worlds; at the edge of the rock outside a cave: {}", t.specks, n, t.specks_void));
    if t.specks / n > 0.1 {
        fail(log, "walls leave specks of top");
    }
    log.line(format!("  bodies of water and lava with a shore flush with the land: {}", pct(t.bodies_flush, t.bodies)));
    log.line(format!("  shore, tile by tile: flush {} | under a wall of higher land {} | land below the water {}", pct(t.shore_flush, t.shore_pairs), t.shore_wall, (t.shore_pairs - t.shore_flush - t.shore_wall)));
    log.line(format!("  steps between two water tiles: {} (of which on a flowing river, a waterfall: {})", t.water_steps, t.waterfall_steps));
    log.line(format!("  steps that run along a river instead of across it (a wall in the water): {}", t.river_seams));
    log.line(format!("  water crossed from bank to bank with a wall on both sides (a canyon through a raised rim, a channel through a wall): {}", pct(t.trenches, t.crossings)));
    if t.river_seams / n > 0.5 {
        fail(log, "walls run along inside rivers");
    }
    if t.wall_live != 0.0 {
        fail(log, "some walls are drawn the slow way");
    }
    if t.face_fog_lower / f64::max(1.0, t.face_fog_lower + t.face_fog_own) < 0.97 {
        fail(log, "wall faces do not take the fog of the ground they face");
    }
    if t.cut_with_half / f64::max(1.0, t.cut_tiles) < 0.99 {
        fail(log, "cut corners do not show the lower ground on their cut half");
    }
    if t.rigid_square != t.rigid_shores {
        fail(log, "water cuts a rigid deck or floor corner");
    }
    if t.shore_diag != t.shore_corners {
        fail(log, "shore corners are not drawn as 45 degree lines");
    }
    if t.bodies_flush / f64::max(1.0, t.bodies) < 0.97 {
        fail(log, "water lies below the land around it");
    }
    if (t.shore_pairs - t.shore_flush - t.shore_wall) / f64::max(1.0, t.shore_pairs) > 0.001 {
        fail(log, "land lies below the water beside it");
    }
    log.line(if failed > 0 { format!("RENDER {failed} failed") } else { "RENDER ok".to_string() });
    if failed > 0 {
        log.fail();
    }
}
