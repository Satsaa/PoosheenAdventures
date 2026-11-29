//! Port of `demo/src/content/items.ts`.
//!
//! THE ITEM REGISTRY: items and the gates they open. Seeds pick order and variations. The registry
//! itself is `pcore::items` (the settings need it, and `pcore` sits below this crate); this module
//! is where the rest of the engine finds it, beside the other registries.

pub use pcore::items::*;
