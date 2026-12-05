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
//!
//! The same composed terrain is checked against `content::WHOLE_TILE`: every px of the top of each
//! tile of ground is drawn by its own instances, so no edge treatment cuts into a tile that can be
//! walked on (what a boundary shows lies in the open space beside it). A tile with a px left undrawn
//! fails the suite.
//!
//! And against `content::FACE_BELOW`: where ground ends over a drop below it on the screen, the pieces
//! it falls away in (a face going down, the body hanging under a cloud) cover the whole of that edge
//! on the drop. An edge with a px of it left bare fails the suite.

use super::edges_out::{check_drawn, compose, undrawn_px, unfaced_px, whole, Drawn};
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

/// One world's tallies: its boundaries; its tiles of ground by (kind of map, ground), `undrawn`
/// counting the tiles whose top is not drawn whole; and its edges of ground over a drop below it by
/// (kind of map, ground), `undrawn` counting those not faced along their whole length.
#[derive(Clone, Debug, Default)]
pub struct Measured {
    pub bounds: BTreeMap<Key, Tally>,
    pub tiles: BTreeMap<(u8, u8), Tally>,
    pub faces: BTreeMap<(u8, u8), Tally>,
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
pub fn measure(seed: &str, world: &World, sheet: &bake::AssetSheet) -> Measured {
    let mut m = Measured::default();
    let out = &mut m.bounds;
    for dim in &world.dims {
        let art = ArtMask::of(dim);
        let ve = compute_ve(dim);
        let lay = layout(dim, &ve.ve, ve.void_elev);
        // the levels the map is drawn at: a step is where the drawn lift drops
        let level: Vec<i32> = lay.lift_px.iter().map(|&l| i32::from(l)).collect();
        let bs = boundaries(dim, &level);
        let st = compose(dim, &lay, sheet);
        let drawn = check_drawn(dim, &lay, sheet, &st, &bs, &art);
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
        let cut = undrawn_px(dim, &lay, sheet, &st, &art);
        for (i, &px) in cut.iter().enumerate() {
            if !whole(dim, &lay, &art, i) {
                continue;
            }
            let t = m.tiles.entry((kind_index(dim.kind), dim.ground[i])).or_default();
            t.n += 1;
            if px > 0 {
                t.undrawn += 1;
                if t.undrawn_example.is_none() {
                    t.undrawn_example = Some((seed.to_string(), format!("{} ({px} px)", dim.name), i % dim.w, i / dim.w));
                }
            }
        }
        for (i, f) in unfaced_px(dim, &lay, sheet, &st, &art).into_iter().enumerate() {
            let Some((g, px)) = f else { continue };
            let t = m.faces.entry((kind_index(dim.kind), g)).or_default();
            t.n += 1;
            if px > 0 {
                t.undrawn += 1;
                if t.undrawn_example.is_none() {
                    t.undrawn_example = Some((seed.to_string(), format!("{} ({px} px)", dim.name), i % dim.w, i / dim.w));
                }
            }
        }
    }
    m
}

/// The worlds the suite reads: default settings, then drawn settings.
fn world_of(s: usize) -> (String, World) {
    let seed = format!("edges{s}");
    let settings = if s % 3 == 2 { super::settings::draw_for(s as u32) } else { serde_json::json!({}) };
    let w = generate(&seed, &settings).unwrap_or_else(|e| panic!("{seed}: {e}"));
    (seed, w)
}

fn fold_into<K: Ord>(all: &mut BTreeMap<K, Tally>, w: BTreeMap<K, Tally>) {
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

pub fn fold(worlds: Vec<Measured>) -> Measured {
    let mut all = Measured::default();
    for w in worlds {
        fold_into(&mut all.bounds, w.bounds);
        fold_into(&mut all.tiles, w.tiles);
        fold_into(&mut all.faces, w.faces);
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
    let folded = fold(worlds);
    let all = &folded.bounds;
    let total: u64 = all.values().map(|t| t.n).sum();
    log.line(format!("boundaries of {n} worlds: {total} in {} configurations (kind of map, relation, grounds, shape)", all.len()));
    // the table, grouped by kind of map and relation, with the treatment of each
    let mut uncovered = 0u64;
    let mut undrawn = 0u64;
    let mut lines: Vec<String> = Vec::new();
    let mut by_rel: BTreeMap<Row, RowTally> = BTreeMap::new();
    for (k, t) in all {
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
    // the whole-tile rule
    let tiles: u64 = folded.tiles.values().map(|t| t.n).sum();
    let mut cut = 0u64;
    for ((kind, g), t) in &folded.tiles {
        if t.undrawn > 0 {
            cut += t.undrawn;
            let (s, m, x, y) = t.undrawn_example.clone().unwrap_or_default();
            log.line(format!("CUT: {} {} ({} of {}, e.g. {s} {m} at {x},{y})", KIND_NAMES[*kind as usize], tile(*g).name, t.undrawn, t.n));
        }
    }
    log.line(format!("tiles of ground drawn: {tiles}; tiles an edge cuts into ({}): {cut}", content::WHOLE_TILE));
    // the face below a drop edge
    let edges: u64 = folded.faces.values().map(|t| t.n).sum();
    let mut bare = 0u64;
    for ((kind, g), t) in &folded.faces {
        if t.undrawn > 0 {
            bare += t.undrawn;
            let (s, m, x, y) = t.undrawn_example.clone().unwrap_or_default();
            log.line(format!("BARE: {} {} ({} of {}, e.g. {s} {m} below it at {x},{y})", KIND_NAMES[*kind as usize], tile(*g).name, t.undrawn, t.n));
        }
    }
    log.line(format!("edges of ground over a drop below it: {edges}; edges left bare ({}): {bare}", content::FACE_BELOW));
    let failed = uncovered > 0 || undrawn > 0 || cut > 0 || bare > 0;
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
        let uncovered = all.bounds.iter().filter(|(k, _)| covered(kind_of(k.kind), k).is_err()).map(|(_, t)| t.n).sum();
        (uncovered, all.bounds.values().map(|t| t.undrawn).sum())
    }

    /// Tiles of ground cut into over the worlds of `seeds`
    fn cut(seeds: Range<usize>, sheet: &bake::AssetSheet) -> u64 {
        let all = fold(seeds.map(|s| {
            let (seed, w) = world_of(s);
            measure(&seed, &w, sheet)
        }).collect());
        all.tiles.values().map(|t| t.undrawn).sum()
    }

    /// A flat map of `rows` ('c' cloud, '~' open sky, '.' cave floor, '#' cave wall, ' ' a chasm) and
    /// its (edges of ground over a drop below it, those left bare) with this sheet.
    fn bare(kind: DimKind, rows: &[&str], sheet: &bake::AssetSheet) -> (usize, usize) {
        use content::T;
        let (w, h) = (rows[0].len(), rows.len());
        let mut dim = gen::tile_util::new_dim("t", "t", kind, w, h, 1, 1, None);
        for (i, c) in rows.concat().bytes().enumerate() {
            dim.ground[i] = match c {
                b'c' => T::CLOUD,
                b'~' => T::MIST,
                b'.' => T::CAVE,
                b'#' => T::CAVEWALL,
                _ => T::CHASM,
            };
        }
        let lay = layout(&dim, &vec![0.0; w * h], 0.0);
        let st = compose(&dim, &lay, sheet);
        let faces: Vec<u32> = unfaced_px(&dim, &lay, sheet, &st, &ArtMask::of(&dim)).into_iter().flatten().map(|(_, px)| px).collect();
        (faces.len(), faces.iter().filter(|&&px| px > 0).count())
    }

    const ISLAND: [&str; 5] = ["~~~~~~", "~cccc~", "~cc~~~", "~~~~~~", "~~~~~~"];
    const PIT: [&str; 6] = ["######", "#....#", "#.  .#", "#.  ##", "#....#", "######"];

    #[test]
    fn every_edge_over_a_drop_below_it_is_faced() {
        let sheet = bake::bake_atlas(1.0);
        // a cloud's south sides, its outer corners among them; a floor's and a wall's over a chasm
        assert_eq!(bare(DimKind::Sky, &ISLAND, &sheet), (4, 0));
        assert_eq!(bare(DimKind::Interior, &PIT, &sheet), (2, 0));
        let all = fold((0..3).map(|s| {
            let (seed, w) = world_of(s);
            measure(&seed, &w, &sheet)
        }).collect());
        assert!(all.faces.values().map(|t| t.n).sum::<u64>() > 0);
        assert_eq!(all.faces.values().map(|t| t.undrawn).sum::<u64>(), 0);
    }

    /// The check sees a bare edge: without the body under a cloud, or the face of a floor, the px of
    /// the edge they covered are left bare.
    #[test]
    fn a_missing_face_is_seen_bare() {
        let mut sheet = bake::bake_atlas(1.0);
        sheet.frames.shift_remove(&bake::drops::pit_key(content::T::CAVE));
        assert_eq!(bare(DimKind::Interior, &PIT, &sheet), (2, 2));
        sheet.frames.shift_remove(bake::drops::CLOUD_EDGE);
        sheet.frames.shift_remove(&bake::drops::cloud_billow_key(content::T::CLOUD));
        assert_eq!(bare(DimKind::Sky, &ISLAND, &sheet).0, 4);
        assert!(bare(DimKind::Sky, &ISLAND, &sheet).1 > 0);
    }

    #[test]
    fn no_tile_of_ground_is_cut_into() {
        let sheet = bake::bake_atlas(1.0);
        assert_eq!(cut(0..3, &sheet), 0);
    }

    /// The check sees a cut: the top of a tile of ground drawn through a mask that is blank leaves
    /// its px undrawn.
    #[test]
    fn a_masked_top_is_seen_cut() {
        use render::compose::FLOATS;
        let sheet = bake::bake_atlas(1.0);
        // a blank 16 px square of the sheet
        let blank = |x0: usize, y0: usize| (0..16).all(|y| (0..16).all(|x| sheet.albedo[((y0 + y) * sheet.w + x0 + x) * 4 + 3] == 0));
        let h = sheet.albedo.len() / 4 / sheet.w;
        let (bx, by) = (0..h / 16).flat_map(|y| (0..sheet.w / 16).map(move |x| (x * 16, y * 16))).find(|&(x, y)| blank(x, y)).expect("the sheet has blank space");
        let (_, w) = world_of(0);
        let dim = w.dims.iter().find(|d| d.kind == DimKind::Interior).expect("an interior");
        let art = ArtMask::of(dim);
        let ve = compute_ve(dim);
        let lay = layout(dim, &ve.ve, ve.void_elev);
        let mut st = compose(dim, &lay, &sheet);
        assert!(undrawn_px(dim, &lay, &sheet, &st, &art).iter().all(|&n| n == 0));
        // A ground top, not a furnishing decal or an overlapping blend with the same flags.
        let k = (0..st.inst.n).find(|&k| {
            let f = &st.inst.f[k * FLOATS..];
            let i = f[10] as usize * dim.w + f[9] as usize;
            f[9] >= 0.0 && f[10] >= 0.0 && f[11] == 0.0 && f[6] < 0.0 && whole(dim, &lay, &art, i)
                && sheet.frames.get(&format!("g:{}", dim.ground[i])).is_some_and(|frames| {
                    frames.iter().any(|frame| frame.x as f32 == f[4] && frame.y as f32 == f[5])
                })
        }).expect("a top");
        let o = k * FLOATS;
        let i = st.inst.f[o + 10] as usize * dim.w + st.inst.f[o + 9] as usize;
        st.inst.f[o + 6] = bx as f32;
        st.inst.f[o + 7] = by as f32;
        assert!(undrawn_px(dim, &lay, &sheet, &st, &art)[i] > 0, "the masked top is seen cut");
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
