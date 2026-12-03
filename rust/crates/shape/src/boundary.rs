//! Every boundary on a map, as the transition table (`content::transitions`) names them.
//!
//! A boundary is where a tile meets a neighbour that is something else. Each one is a [`Relation`]
//! (two grounds on one level, a step down, liquid meeting land, nothing beyond, the edge of the map),
//! seen from one tile: the upper side of a step, the land side of a shore, the ground beside the
//! void, the tile at the map's edge, either side of a blend. Around that tile the neighbours in the
//! same relation make a [`Shape`] (a straight edge, an outer or inner corner, a neck, ...), which is
//! what a drawn treatment has to cover. [`boundaries`] lists them for one map, in tile order; the
//! coverage check (`cli test edges`) reads them against the table and the composed terrain.

use content::{tile, Relation, Shape, T};
use pcore::types::Dimension;

/// One tile's boundary in one relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boundary {
    /// the tile (index into the map)
    pub i: usize,
    pub relation: Relation,
    /// the tile's own ground
    pub ground: u8,
    /// the ground on the other side (the first neighbour met, N E S W then the diagonals);
    /// VOID for the void and the map's edge
    pub other: u8,
    /// which of the 8 neighbours are in this relation: bit k for `N8[k]`
    pub mask: u8,
    pub shape: Shape,
}

/// The 8 neighbours, as the bits of [`Boundary::mask`]: N, E, S, W, then NE, SE, SW, NW.
pub const N8: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];

/// How tile `i` relates to its neighbour at (x, y), on the levels the map is drawn at (`level`, per
/// tile: a step is where it is lower) (None: no boundary there, or one the neighbour
/// owns: the lower side of a step, the liquid side of a shore). Off the map is the map's edge.
pub fn relation(dim: &Dimension, level: &[i32], i: usize, x: i32, y: i32) -> Option<(Relation, u8)> {
    let g = dim.ground[i];
    if x < 0 || y < 0 || x >= dim.w as i32 || y >= dim.h as i32 {
        return Some((Relation::MapEdge, T::VOID));
    }
    let j = y as usize * dim.w + x as usize;
    let n = dim.ground[j];
    if content::is_drop(n) {
        return Some((Relation::Void, n));
    }
    let (a, b) = (tile(g), tile(n));
    let (ea, eb) = (level[i], level[j]);
    if eb < ea {
        return Some((Relation::Step, n));
    }
    if eb > ea {
        return None;
    }
    if a.liquid != b.liquid {
        return (!a.liquid).then_some((Relation::Shore, n));
    }
    (n != g).then_some((Relation::Blend, n))
}

/// Every boundary of the map: per tile that is not void, one per relation it has with any of its
/// 8 neighbours, in tile order and then in the order of [`Relation::ALL`].
pub fn boundaries(dim: &Dimension, level: &[i32]) -> Vec<Boundary> {
    let mut out = Vec::new();
    for i in 0..dim.w * dim.h {
        let g = dim.ground[i];
        if content::is_drop(g) {
            continue;
        }
        let (x, y) = ((i % dim.w) as i32, (i / dim.w) as i32);
        let mut masks = [0u8; Relation::ALL.len()];
        let mut others = [T::VOID; Relation::ALL.len()];
        for (k, (dx, dy)) in N8.iter().enumerate() {
            if let Some((r, n)) = relation(dim, level, i, x + dx, y + dy) {
                let ri = r as usize;
                if masks[ri] == 0 {
                    others[ri] = n;
                }
                masks[ri] |= 1 << k;
            }
        }
        for r in Relation::ALL {
            let m = masks[r as usize];
            if m != 0 {
                out.push(Boundary { i, relation: r, ground: g, other: others[r as usize], mask: m, shape: Shape::of(m) });
            }
        }
    }
    out
}
