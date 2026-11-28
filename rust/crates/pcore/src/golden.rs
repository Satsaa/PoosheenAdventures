//! Reading TS dumps back ("golden in"): a kept dump (`parity/run.mjs ... --keep`) writes typed
//! arrays over `canon::BIG` bytes as their SHA-256 only, with the bytes in `<tier dir>/big/<sha>.bin`.
//! [`load`] puts those bytes back in, so the value parses with `canon::parse`/`Canon::from_cv`.

use canon::serde_json::{self, Value};
use std::path::Path;

/// Read a kept dump and fill its big typed arrays in from `big_dir`.
pub fn load(file: &Path, big_dir: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    fill_big(&mut v, big_dir)?;
    Ok(v)
}

/// Replace every `{"$ta", "n", "sha256"}` in `v` by `{"$ta", "n", "b64"}` read from `big_dir`.
pub fn fill_big(v: &mut Value, big_dir: &Path) -> Result<(), String> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| fill_big(x, big_dir)),
        Value::Object(o) => {
            if o.contains_key("$ta") {
                if let Some(sha) = o.get("sha256").and_then(Value::as_str).map(str::to_owned) {
                    use base64::Engine;
                    let f = big_dir.join(format!("{sha}.bin"));
                    let bytes = std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?;
                    o.remove("sha256");
                    o.insert("b64".into(), Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)));
                }
                return Ok(());
            }
            o.values_mut().try_for_each(|x| fill_big(x, big_dir))
        }
        _ => Ok(()),
    }
}
