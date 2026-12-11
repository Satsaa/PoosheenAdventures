//! Port of `demo/src/content` (see rust/PLAN.md section 3 and rust/PORTING.md).
//!
//! Everything in the world, as data: one registry per kind of thing. Code outside this crate asks the
//! registries about a thing (`tile(g).liquid`, `prop(d).is_some_and(|p| p.solid)`, `biome(id)`); it never
//! matches on an id.
pub mod biomes;
pub mod creatures;
pub mod dead_ends;
pub mod enemies;
pub mod furnishings;
pub mod grottos;
pub mod ids;
pub mod interior_themes;
pub mod items;
pub mod motifs;
pub mod moves;
pub mod names;
pub mod naming;
pub mod places;
pub mod props;
pub mod quests;
pub mod tiles;
pub mod transitions;
pub mod stairs;
pub mod waters;

pub use biomes::*;
pub use creatures::*;
pub use dead_ends::*;
pub use enemies::*;
pub use grottos::*;
pub use ids::*;
pub use items::*;
pub use motifs::*;
pub use moves::*;
pub use names::*;
pub use naming::*;
pub use places::*;
pub use props::*;
pub use quests::*;
pub use tiles::*;
pub use transitions::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_indexed_by_id() {
        for (i, t) in TILES.iter().enumerate() {
            assert_eq!(usize::from(t.id), i, "TILES[{i}] is {}", t.name);
        }
        assert_eq!(TILES.len(), T::ENTRIES.len());
        assert_eq!(PROPS.len(), D::ENTRIES.len() - 1);
        for &(_, d) in D::ENTRIES {
            assert_eq!(prop(d).map(|p| p.id), (d != D::NONE).then_some(d));
        }
    }
}
