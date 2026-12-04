//! Every boundary on every map is drawn: the transition table (`content::transitions`) against what
//! generated worlds really have.
//!
//! Over many worlds (default settings and drawn settings), every boundary of every map
//! (`shape::boundary`) is looked up in the table: the map's edge in `map_edge`, a tile the landform art
//! draws in `art_draws`, anything else in its ground's `edges`. A boundary is uncovered where the
//! table says the generator never makes it, or where its treatment does not draw its shape. Each
//! treatment is then checked on the composed terrain (`edges_out`): the pieces it names are in the
//! sheet and not blank, and the tile it draws is covered. The table of occurrences is printed; any
//! uncovered or undrawn boundary fails the suite.

use super::edges_out::{check_drawn, Drawn};
use super::{generate, pad_end, per_seed, Log};
use content::{art_draws, map_edge, tile, Relation, Shape, Treatment};
use pcore::types::{DimKind, Dimension, World};
use render::compose::layout;
use render::terrain::compute_ve;
use render::terrain_art::{ArtMask, Drawn as ArtDrawn};
use shape::boundary::{boundaries, Boundary};
use std::collections::BTreeMap;
use std::ops::Range;

/// What a boundary is, for the table: kind of map, relation, the two grounds, its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub kind: u8,
    pub relation: Relation,
    pub ground: u8,
    pub other: u8,
    pub shape: Shape,
    /// drawn by the landform art
    pub art: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Tally {
    pub n: u64,
    /// boundaries whose treatment did not show in the composed terrain
    pub undrawn: u64,
    /// a place to look: (world seed, map name, x, y)
    pub example: Option<(String, String, usize, usize)>,
    pub undrawn_example: Option<(String, String, usize, usize)>,
}

fn kind_index(k: DimKind) -> u8 {
    match k {
        DimKind::Overworld => 0,
        DimKind::Underworld => 1,
        DimKind::Sky => 2,
        DimKind::Interior => 3,
    }
}
const KIND_NAMES: [&str; 4] = ["overworld", "underworld", "sky", "interior"];

/// The treatment the table gives a boundary.
pub fn treatment(dim: &Dimension, b: &Boundary, art: &ArtMask) -> Treatment {
    if b.relation == Relation::MapEdge {
        return map_edge(dim.kind);
    }
    if let Some(t) = art_draws(dim.kind).filter(|_| art.at(b.i) != ArtDrawn::All) {
        return t;
    }
    tile(b.ground).edges.of(b.relation).expect("every relation but the map's edge is the ground's")
}

/// One world's boundaries, tallied.
pub fn measure(seed: &str, world: &World, sheet: &bake::AssetSheet) -> BTreeMap<Key, Tally> {
    let mut out: BTreeMap<Key, Tally> = BTreeMap::new();
    for dim in &world.dims {
        let art = ArtMask::of(dim);
        let ve = compute_ve(dim);
        let lay = layout(dim, &ve.ve, ve.void_elev);
        // the levels the map is drawn at: a step is where the drawn lift drops
        let level: Vec<i32> = lay.lift_px.iter().map(|&l| i32::from(l)).collect();
        let bs = boundaries(dim, &level);
        let drawn = check_drawn(dim, &lay, sheet, &bs, &art);
        for (b, d) in bs.iter().zip(drawn) {
            let k = Key { kind: kind_index(dim.kind), relation: b.relation, ground: b.ground, other: b.other, shape: b.shape, art: art.at(b.i) != ArtDrawn::All };
            let t = out.entry(k).or_default();
            t.n += 1;
            let at = (seed.to_string(), dim.name.clone(), b.i % dim.w, b.i / dim.w);
            if t.example.is_none() {
                t.example = Some(at.clone());
            }
            if d == Drawn::No {
                t.undrawn += 1;
                if t.undrawn_example.is_none() {
                    t.undrawn_example = Some(at);
                }
            }
        }
    }
    out
}

/// The worlds the suite reads: default settings, then drawn settings.
fn world_of(s: usize) -> (String, World) {
    let seed = format!("edges{s}");
    let settings = if s % 3 == 2 { super::settings::draw_for(s as u32) } else { serde_json::json!({}) };
    let w = generate(&seed, &settings).unwrap_or_else(|e| panic!("{seed}: {e}"));
    (seed, w)
}

pub fn fold(worlds: Vec<BTreeMap<Key, Tally>>) -> BTreeMap<Key, Tally> {
    let mut all: BTreeMap<Key, Tally> = BTreeMap::new();
    for w in worlds {
        for (k, v) in w {
            let t = all.entry(k).or_default();
            t.n += v.n;
            t.undrawn += v.undrawn;
            if t.example.is_none() {
                t.example = v.example;
            }
            if t.undrawn_example.is_none() {
                t.undrawn_example = v.undrawn_example;
            }
        }
    }
    all
}

/// Is the boundary covered by the table? (its treatment, and why not)
pub fn covered(kind: DimKind, k: &Key) -> Result<Treatment, String> {
    let t = if k.relation == Relation::MapEdge {
        map_edge(kind)
    } else if let Some(t) = art_draws(kind).filter(|_| k.art) {
        t
    } else {
        tile(k.ground).edges.of(k.relation).expect("a ground relation")
    };
    if let Treatment::Never { why } = t {
        return Err(format!("never made: {why}"));
    }
    if !t.shapes().has(k.shape) {
        return Err(format!("{} do not draw a {}", t.name(), k.shape.name()));
    }
    Ok(t)
}

/// A line of the printed table: (kind of map, relation, the grounds, the treatment)
type Row = (u8, Relation, String, String);
/// What a line counts: boundaries, undrawn ones, the shapes with their counts, a place to look
type RowTally = (u64, u64, Vec<String>, Option<String>);

fn kind_of(i: u8) -> DimKind {
    [DimKind::Overworld, DimKind::Underworld, DimKind::Sky, DimKind::Interior][i as usize]
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let sheet = bake::bake_atlas(1.0);
    let n = seeds.len();
    let worlds = per_seed(seeds, |s| {
        let (seed, w) = world_of(s);
        measure(&seed, &w, &sheet)
    });
    let all = fold(worlds);
    let total: u64 = all.values().map(|t| t.n).sum();
    log.line(format!("boundaries of {n} worlds: {total} in {} configurations (kind of map, relation, grounds, shape)", all.len()));
    // the table, grouped by kind of map and relation, with the treatment of each
    let mut uncovered = 0u64;
    let mut undrawn = 0u64;
    let mut lines: Vec<String> = Vec::new();
    let mut by_rel: BTreeMap<Row, RowTally> = BTreeMap::new();
    for (k, t) in &all {
        let kind = kind_of(k.kind);
        let other = if matches!(k.relation, Relation::Void | Relation::MapEdge) { String::new() } else { format!(" / {}", tile(k.other).name) };
        let (treat, bad) = match covered(kind, k) {
            Ok(tr) => (tr.name(), None),
            Err(why) => (String::from("UNCOVERED"), Some(why)),
        };
        let e = by_rel.entry((k.kind, k.relation, format!("{}{other}{}", tile(k.ground).name, if k.art { " (art)" } else { "" }), treat)).or_default();
        e.0 += t.n;
        e.1 += t.undrawn;
        e.2.push(format!("{} {}", k.shape.name(), t.n));
        if let Some(why) = bad {
            uncovered += t.n;
            let (s, m, x, y) = t.example.clone().unwrap_or_default();
            lines.push(format!("UNCOVERED: {} {} {}{other} {} ({}x, e.g. {s} {m} at {x},{y}): {why}", KIND_NAMES[k.kind as usize], k.relation.name(), tile(k.ground).name, k.shape.name(), t.n));
        }
        if t.undrawn > 0 {
            undrawn += t.undrawn;
            let (s, m, x, y) = t.undrawn_example.clone().unwrap_or_default();
            lines.push(format!("UNDRAWN: {} {} {}{other} {} ({} of {}, e.g. {s} {m} at {x},{y})", KIND_NAMES[k.kind as usize], k.relation.name(), tile(k.ground).name, k.shape.name(), t.undrawn, t.n));
            if e.3.is_none() {
                e.3 = Some(format!("{s} {m} {x},{y}"));
            }
        }
    }
    let mut last: Option<(u8, Relation)> = None;
    for ((kind, rel, what, treat), (cnt, und, shapes, _)) in &by_rel {
        if last != Some((*kind, *rel)) {
            log.line(format!("  {} / {}", KIND_NAMES[*kind as usize], rel.name()));
            last = Some((*kind, *rel));
        }
        let drawn = if *und > 0 { format!(", undrawn {und}") } else { String::new() };
        log.line(format!("    {} {cnt:>8}  {treat}{drawn}  [{}]", pad_end(what, 34), shapes.join(", ")));
    }
    for l in &lines {
        log.line(l.clone());
    }
    log.line(format!("uncovered boundaries: {uncovered}; boundaries a treatment does not draw: {undrawn}"));
    let failed = uncovered > 0 || undrawn > 0;
    log.line(if failed { "EDGES failed".to_string() } else { "EDGES ok".to_string() });
    if failed {
        log.fail();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (uncovered, undrawn) boundaries over the worlds of `seeds`, with this sheet
    fn faults(seeds: Range<usize>, sheet: &bake::AssetSheet) -> (u64, u64) {
        let all = fold(seeds.map(|s| {
            let (seed, w) = world_of(s);
            measure(&seed, &w, sheet)
        }).collect());
        let uncovered = all.iter().filter(|(k, _)| covered(kind_of(k.kind), k).is_err()).map(|(_, t)| t.n).sum();
        (uncovered, all.values().map(|t| t.undrawn).sum())
    }

    #[test]
    fn every_boundary_of_a_few_worlds_is_covered_and_drawn() {
        let sheet = bake::bake_atlas(1.0);
        // default settings, and drawn settings (seed 2)
        assert_eq!(faults(0..3, &sheet), (0, 0));
    }

    /// The check sees a piece set missing from the sheet: without the cloud edge pieces every cloud
    /// border over open sky is undrawn.
    #[test]
    fn a_missing_piece_set_is_undrawn() {
        let mut sheet = bake::bake_atlas(1.0);
        sheet.frames.shift_remove(bake::drops::CLOUD_EDGE);
        let (uncovered, undrawn) = faults(0..1, &sheet);
        assert_eq!(uncovered, 0);
        assert!(undrawn > 0, "the cloud borders are seen undrawn");
    }

    #[test]
    fn a_missing_doorway_family_is_undrawn() {
        let mut sheet = bake::bake_atlas(1.0);
        let family = content::tile(content::T::CAVEWALL).doorway.expect("a cave wall has doorways");
        sheet.frames.retain(|k, _| !k.starts_with(&format!("{family}:")));
        let (uncovered, undrawn) = faults(0..1, &sheet);
        assert_eq!(uncovered, 0);
        assert!(undrawn > 0, "the cave doorways are seen undrawn");
    }
}
