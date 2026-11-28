//! Port of `demo/src/gen/index.ts` (public entry point: seed string in, finished World out), as
//! far as the blueprint: the tile pass that follows it is not ported yet.

use canon::CV;
use pcore::rng::{child_seed, hash_str};
use pcore::settings::GenSettings;
use pcore::trace::trace;

use crate::encode::blueprint_cv;
use crate::logic::{build_blueprint, Blueprint};

/// The seed of attempt `n`: `childSeed(hashStr(seedStr), 'attempt' + n)`.
pub fn attempt_seed(seed_str: &str, n: f64) -> f64 {
    child_seed(hash_str(seed_str), &format!("attempt{}", jsnum::to_js_string(n)))
}

/// The start of `attempt(seedStr, S, n)`: the attempt's seed and its blueprint, traced as the TS
/// traces them (`attempt`, then `blueprint`). An `Err` is what `buildBlueprint` throws.
pub fn attempt_blueprint(seed_str: &str, s: &GenSettings, n: f64) -> Result<(f64, Blueprint), String> {
    let seed = attempt_seed(seed_str, n);
    trace("attempt", || CV::Obj(vec![("n".into(), CV::Num(n)), ("seed".into(), CV::Num(seed))]));
    let bp = build_blueprint(seed, s)?;
    trace("blueprint", || blueprint_cv(&bp));
    Ok((seed, bp))
}
