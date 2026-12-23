//! What leads where, what it takes, and why.
//!
//! - [`grammar`] rewrites any graph by rules and remembers every decision.
//! - [`solve`] says what can be reached with what, what gates what, and whether one can get stuck.
//! - [`plan`] is the graph dungeons and the overworld share, grown by the rules in `content/rules`.
//! - [`moves`] says where a launch, hook or swim over a map can end.
//! - [`puzzle`] composes rooms from mechanisms and proves them.

pub mod grammar;
pub mod moves;
pub mod plan;
pub mod puzzle;
pub mod solve;

/// The content, read once for all tests, as nobody changes it.
#[cfg(test)]
pub(crate) fn known() -> std::sync::Arc<content::Content> {
    use std::sync::{Arc, LazyLock};
    static CONTENT: LazyLock<Arc<content::Content>> =
        LazyLock::new(|| Arc::new(content::Content::embedded().unwrap()));
    CONTENT.clone()
}
