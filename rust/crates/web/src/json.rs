//! JSON as the page's JS writes and reads it: `JSON.stringify` / `JSON.parse` of the browser (so
//! numbers, escapes, key order and indentation are the browser's own), over `serde_json` values.

use canon::serde_json::{Map, Number, Value};
use pcore::settings::{item_setting_defs, setting_defs, GenSettings, ItemHome, ItemOrder, ItemSetting};
use wasm_bindgen::JsValue;

/// `JSON.stringify(v, null, indent)`
pub fn stringify(v: &Value, indent: u32) -> String {
    let s = canon::serde_json::to_string(v).expect("to_string");
    let j = js_sys::JSON::parse(&s).expect("JSON.parse");
    let out = if indent > 0 { js_sys::JSON::stringify_with_replacer_and_space(&j, &JsValue::NULL, &JsValue::from(indent)) } else { js_sys::JSON::stringify(&j) };
    out.map(String::from).expect("JSON.stringify")
}

/// `JSON.parse(text)` (None where it throws)
pub fn parse(text: &str) -> Option<Value> {
    let j = js_sys::JSON::parse(text).ok()?;
    // back through the browser's own stringify, so what serde reads is exactly what JS holds
    let s: String = js_sys::JSON::stringify(&j).ok()?.into();
    if j.is_undefined() {
        return None;
    }
    canon::serde_json::from_str(&s).ok()
}

/// a number as a JSON value (`null` where it is not finite, as `JSON.stringify` writes it)
pub fn num(x: f64) -> Value {
    Number::from_f64(x).map_or(Value::Null, Value::Number)
}

/// `===` of two JSON values that hold JS primitives (numbers compare as numbers)
pub fn same_prim(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => !x.is_object() && !x.is_array() && x == y,
        _ => false,
    }
}

/// `JSON.stringify(a) === JSON.stringify(b)`
pub fn same(a: &Value, b: &Value) -> bool {
    stringify(a, 0) == stringify(b, 0)
}

pub fn order_str(o: ItemOrder) -> &'static str {
    match o {
        ItemOrder::Start => "start",
        ItemOrder::Early => "early",
        ItemOrder::Any => "any",
        ItemOrder::Late => "late",
    }
}
pub fn home_str(h: ItemHome) -> &'static str {
    match h {
        ItemHome::Any => "any",
        ItemHome::Overworld => "overworld",
        ItemHome::Dungeon => "dungeon",
    }
}

/// an ItemSetting as the JS object (`{ enabled, order, home, cap }`, the keys it has)
pub fn item_json(it: &ItemSetting) -> Value {
    let mut o = Map::new();
    if let Some(e) = it.enabled {
        o.insert("enabled".into(), Value::Bool(e));
    }
    if let Some(x) = it.order {
        o.insert("order".into(), Value::String(order_str(x).into()));
    }
    if let Some(x) = it.home {
        o.insert("home".into(), Value::String(home_str(x).into()));
    }
    if let Some(c) = it.cap {
        o.insert("cap".into(), num(f64::from(c)));
    }
    Value::Object(o)
}

/// GenSettings as the JS object `normalizeSettings` / `defaultSettings` build: `items` first, then
/// the flat settings in SETTING_DEFS order, each item's fields in its default's order.
pub fn settings_json(s: &GenSettings) -> Value {
    let mut o = Map::new();
    let mut items = Map::new();
    let defs = item_setting_defs();
    // the defaults' ids first (in ITEM_SETTING_DEFS order), as defaultSettings inserts them
    for d in &defs {
        if let Some(it) = s.items.get(d.id.name()) {
            items.insert(d.id.name().into(), item_json(it));
        }
    }
    for (k, it) in s.items.entries() {
        if !items.contains_key(k.as_str()) {
            items.insert(k.clone(), item_json(it));
        }
    }
    o.insert("items".into(), Value::Object(items));
    for d in setting_defs().iter() {
        o.insert(d.key.name().into(), s.get(d.key).to_json());
    }
    Value::Object(o)
}
