//! Port of `demo/src/content/items.ts`.
//!
//! THE ITEM REGISTRY: items and the gates they open. Seeds pick order and variations. The registry
//! itself is `pcore::items` (the settings need it, and `pcore` sits below this crate); this module
//! is where the rest of the engine finds it, beside the other registries.

pub use pcore::items::*;

/// The gate an item opens: the registry's, a dungeon big key's, or a quest flag's (`quests.rs`).
pub fn gate_for(item: &str) -> Option<GateSpec> {
    base_gate_for(item).or_else(|| crate::quests::quest_gate(item))
}
