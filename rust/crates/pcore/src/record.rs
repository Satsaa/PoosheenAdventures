//! `Record<string, V>`: a plain JS object used as a dictionary (`items`, `locSphere`, `inv`, ...).
//!
//! Shared helper (not in the TS: it is what a JS object does). Iteration (`Object.keys/entries`,
//! `for...in`) follows JS own-property order: keys that are array indices (canonical `0` ..
//! `2^32 - 2`) first, ascending, then the other keys in insertion order. Deleting a key and setting
//! it again moves it to the end. The canonical encoding is an object (sorted keys), as canon.ts
//! writes it; reading one back from a dump inserts the keys in the dump's (sorted) order.

use canon::{Canon, CV};
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct Record<V> {
    map: IndexMap<String, V>,
}

impl<V> Default for Record<V> {
    fn default() -> Self {
        Self { map: IndexMap::new() }
    }
}

/// Is `k` an array index (`String(ToUint32(k)) === k` and not `2^32 - 1`)? Those come first.
fn array_index(k: &str) -> Option<u32> {
    if k.is_empty() || k.len() > 10 || (k.len() > 1 && k.starts_with('0')) || !k.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u64 = k.parse().ok()?;
    if n < u32::MAX as u64 {
        Some(n as u32)
    } else {
        None
    }
}

impl<V> Record<V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    /// `k in obj` (own keys only)
    pub fn has(&self, k: &str) -> bool {
        self.map.contains_key(k)
    }
    /// `obj[k]`
    pub fn get(&self, k: &str) -> Option<&V> {
        self.map.get(k)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut V> {
        self.map.get_mut(k)
    }
    /// `obj[k] = v`
    pub fn set(&mut self, k: impl Into<String>, v: V) {
        self.map.insert(k.into(), v);
    }
    /// `delete obj[k]` (the keys after it keep their order)
    pub fn delete(&mut self, k: &str) -> Option<V> {
        self.map.shift_remove(k)
    }
    /// `Object.entries(obj)`, in JS property order.
    pub fn entries(&self) -> Vec<(&String, &V)> {
        let mut idx: Vec<(u32, (&String, &V))> = Vec::new();
        let mut rest = Vec::new();
        for (k, v) in &self.map {
            match array_index(k) {
                Some(n) => idx.push((n, (k, v))),
                None => rest.push((k, v)),
            }
        }
        if idx.is_empty() {
            return rest;
        }
        idx.sort_by_key(|e| e.0);
        idx.into_iter().map(|e| e.1).chain(rest).collect()
    }
    /// `Object.keys(obj)`, in JS property order.
    pub fn keys(&self) -> Vec<&String> {
        self.entries().into_iter().map(|e| e.0).collect()
    }
    /// `Object.values(obj)`, in JS property order.
    pub fn values(&self) -> Vec<&V> {
        self.entries().into_iter().map(|e| e.1).collect()
    }
}

impl<V> FromIterator<(String, V)> for Record<V> {
    /// `Object.fromEntries(...)`
    fn from_iter<I: IntoIterator<Item = (String, V)>>(it: I) -> Self {
        let mut r = Self::new();
        for (k, v) in it {
            r.set(k, v);
        }
        r
    }
}

impl<V: PartialEq> PartialEq for Record<V> {
    fn eq(&self, other: &Self) -> bool {
        self.entries() == other.entries()
    }
}

impl<V: Canon> Canon for Record<V> {
    fn to_cv(&self) -> CV {
        CV::Obj(self.map.iter().map(|(k, v)| (k.clone(), v.to_cv())).collect())
    }
    fn from_cv(v: &canon::serde_json::Value) -> canon::Result<Self> {
        let o = canon::as_obj(v, "Record")?;
        let mut r = Self::new();
        for (k, x) in o {
            r.set(k.clone(), V::from_cv(x).map_err(|e| format!(".{k}: {e}"))?);
        }
        Ok(r)
    }
}

/// The map as it is: keys in insertion order (see `canon::bin`).
impl<V: canon::bin::Bin> canon::bin::Bin for Record<V> {
    fn put(&self, o: &mut Vec<u8>) {
        canon::bin::Bin::put(&self.map, o)
    }
    fn get(r: &mut canon::bin::Reader) -> canon::Result<Self> {
        Ok(Self { map: canon::bin::Bin::get(r)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_key_order() {
        let mut r = Record::new();
        for k in ["b", "10", "a", "2", "01", "4294967295", "4294967294"] {
            r.set(k, 0.0);
        }
        let keys: Vec<&str> = r.keys().into_iter().map(String::as_str).collect();
        assert_eq!(keys, ["2", "10", "4294967294", "b", "a", "01", "4294967295"]);
        r.delete("b");
        r.set("b", 1.0);
        let keys: Vec<&str> = r.keys().into_iter().map(String::as_str).collect();
        assert_eq!(keys, ["2", "10", "4294967294", "a", "01", "4294967295", "b"]);
    }
}
