//! The determinism check (`parity/determinism.mjs`): the hash of everything the engine makes for a
//! list of cases, which must be the same natively (`cli hashes`, on any number of threads) and in
//! wasm (this crate built for `wasm32-unknown-unknown` with wasm-bindgen, run under node).
//!
//! The cases are `{"gen": [{id, seed, small, settings}], "bake": [scale, ...]}`, as in
//! `parity/cases/<tier>.json`. Each world and each atlas is hashed as the parity dump hashes a
//! stage: the SHA-256 of its canonical text (`canon::write`, big arrays by their own SHA-256).

use canon::serde_json::{self, Value};
use canon::CV;

fn sha(v: &CV) -> String {
    canon::sha256_hex(canon::write(v, &mut |_, _| {}).as_bytes())
}

/// `<id>\t<stage>\t<sha256>` per line: a `world` per gen case, a `sheet` per bake scale.
pub fn hashes(cases_json: &str) -> Result<String, String> {
    let cases: Value = serde_json::from_str(cases_json).map_err(|e| format!("cases: {e}"))?;
    let gen_cases = cases["gen"].as_array().ok_or("cases: no gen list")?;
    let scales = cases["bake"].as_array().ok_or("cases: no bake list")?;
    // The small settings defaults, once set, stay set on their thread: in wasm everything runs on
    // one thread, so the small cases go last and the bakes after them; natively each piece runs on
    // a fresh thread that sets up the same state.
    let order: Vec<&Value> = gen_cases
        .iter()
        .filter(|c| c["small"] != true)
        .chain(gen_cases.iter().filter(|c| c["small"] == true))
        .collect();
    let any_small = order.iter().any(|c| c["small"] == true);
    let worlds = pcore::par::jobs(order.len(), |i| {
        let c = order[i];
        let small = c["small"] == true;
        if small {
            pcore::settings::use_small_defaults();
        }
        let v = gen::parity_generate(c["seed"].as_str().unwrap_or(""), &c["settings"], small)
            .expect("a world or its error");
        format!("{}\tworld\t{}\n", c["id"].as_str().unwrap_or(""), sha(&v))
    });
    let mut out = worlds.concat();
    for s in scales {
        let scale = s
            .as_u64()
            .ok_or("cases: a bake scale is not a whole number")? as u32;
        let sheet = pcore::par::solo(move || {
            if any_small {
                pcore::settings::use_small_defaults();
            }
            bake::parity_bake(scale).expect("a sheet")
        });
        out.push_str(&format!("bake/{scale}\tsheet\t{}\n", sha(&sheet)));
    }
    Ok(out)
}

/// `hashes` for node (`parity/determinism.mjs`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn determinism_hashes(cases_json: &str) -> Result<String, String> {
    hashes(cases_json)
}
