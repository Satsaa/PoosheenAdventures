//! Port of `demo/src/gen`. See rust/PLAN.md and rust/PORTING.md.

/// Parity entry: generate the world for a case and return its canonical value (or `{error}` if
/// generation throws, as the TS dump writes it), with checkpoints traced through `pcore::trace`.
/// `small`: the case runs with the small defaults switched on (`useSmallDefaults`), which stays on
/// for the rest of the run, as in the TS. `None` until the generator is ported.
pub fn parity_generate(_seed: &str, _settings: &canon::serde_json::Value, _small: bool) -> Option<canon::CV> {
    None
}
