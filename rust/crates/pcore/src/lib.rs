//! Port of `demo/src/core`. See rust/PLAN.md and rust/PORTING.md.
pub mod density;
pub mod env;
pub mod golden;
pub mod ids;
pub mod items;
pub mod par;
pub mod record;
pub mod req;
pub mod rng;
pub mod settings;
mod settings_defs;
pub mod solver;
pub mod trace;
pub mod types;
pub mod view;

pub use record::Record;
