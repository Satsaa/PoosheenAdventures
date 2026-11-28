//! JavaScript `Map` / `Set` iteration order, and `Array.prototype.sort` semantics.
//!
//! `JsMap`/`JsSet` iterate in insertion order. Setting an existing key keeps its position;
//! deleting a key and setting it again moves it to the end (as in JS). Entries live in a `Vec`
//! with tombstones plus a `HashMap` index (never iterated, so its order does not matter);
//! tombstones are compacted when they outnumber live entries, so every operation is O(1)
//! amortized.
//!
//! Sorting: `slice::sort_by` is stable, like V8's TimSort (`Array.prototype.sort` is stable since
//! ES2019), so `arr.sort(cmp)` ports to `v.sort_by(|a, b| cmp(a, b))` with the same comparator
//! (a comparator returning a number: negative -> `Less`, positive -> `Greater`, 0 or NaN ->
//! `Equal`; see [`ordering`]). A bare `arr.sort()` compares the elements as strings:
//! [`sort_default`].

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// A number used as a `Map`/`Set` key with JS SameValueZero semantics: `-0` and `+0` are the same
/// key (stored as `+0`, as JS does), and NaN equals NaN.
#[derive(Clone, Copy, Debug)]
pub struct NumKey(f64);

impl NumKey {
    /// Normalises `-0` to `+0` and every NaN to one NaN, like JS `Map.prototype.set`.
    pub fn new(x: f64) -> Self {
        if x == 0.0 {
            NumKey(0.0)
        } else if x.is_nan() {
            NumKey(f64::NAN)
        } else {
            NumKey(x)
        }
    }

    /// The key as a number.
    pub fn get(self) -> f64 {
        self.0
    }
}

impl From<f64> for NumKey {
    fn from(x: f64) -> Self {
        NumKey::new(x)
    }
}

impl PartialEq for NumKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for NumKey {}

impl Hash for NumKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// JS `Map` with insertion-order iteration.
#[derive(Clone, Debug)]
pub struct JsMap<K, V> {
    entries: Vec<Option<(K, V)>>,
    index: HashMap<K, usize>,
}

impl<K, V> Default for JsMap<K, V> {
    fn default() -> Self {
        JsMap {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<K: Hash + Eq + Clone, V> JsMap<K, V> {
    /// `new Map()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `map.size`.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// `map.size === 0`.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// `map.has(k)`.
    pub fn has<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.index.contains_key(k)
    }

    /// `map.get(k)`.
    pub fn get<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let &i = self.index.get(k)?;
        self.entries[i].as_ref().map(|(_, v)| v)
    }

    /// Mutable `map.get(k)` (the entry keeps its position).
    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let &i = self.index.get(k)?;
        self.entries[i].as_mut().map(|(_, v)| v)
    }

    /// `map.set(k, v)`: an existing key keeps its position; a new key goes to the end. Returns the
    /// previous value.
    pub fn set(&mut self, k: K, v: V) -> Option<V> {
        if let Some(&i) = self.index.get(&k) {
            let slot = self.entries[i].as_mut().expect("indexed entry is live");
            return Some(std::mem::replace(&mut slot.1, v));
        }
        self.index.insert(k.clone(), self.entries.len());
        self.entries.push(Some((k, v)));
        None
    }

    /// `map.get(k) ?? (map.set(k, f()), map.get(k))`: the value for `k`, inserted at the end if
    /// absent.
    pub fn get_or_insert_with(&mut self, k: K, f: impl FnOnce() -> V) -> &mut V {
        let i = match self.index.get(&k) {
            Some(&i) => i,
            None => {
                let i = self.entries.len();
                self.index.insert(k.clone(), i);
                self.entries.push(Some((k, f())));
                i
            }
        };
        &mut self.entries[i].as_mut().expect("indexed entry is live").1
    }

    /// `map.delete(k)`: returns the removed value (JS returns whether it was there).
    pub fn delete<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let i = self.index.remove(k)?;
        let (_, v) = self.entries[i].take().expect("indexed entry is live");
        self.maybe_compact();
        Some(v)
    }

    /// `map.clear()`.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }

    /// `map.entries()` / `for (const [k, v] of map)`, in insertion order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> + '_ {
        self.entries
            .iter()
            .filter_map(|e| e.as_ref().map(|(k, v)| (k, v)))
    }

    /// Like [`iter`](Self::iter) with mutable values.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> + '_ {
        self.entries
            .iter_mut()
            .filter_map(|e| e.as_mut().map(|(k, v)| (&*k, v)))
    }

    /// `map.keys()`, in insertion order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + '_ {
        self.iter().map(|(k, _)| k)
    }

    /// `map.values()`, in insertion order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> + '_ {
        self.iter().map(|(_, v)| v)
    }

    /// The first entry in iteration order (`map.entries().next().value`).
    pub fn first(&self) -> Option<(&K, &V)> {
        self.iter().next()
    }

    fn maybe_compact(&mut self) {
        let live = self.index.len();
        if self.entries.len() > 32 && self.entries.len() > 2 * live {
            self.entries.retain(|e| e.is_some());
            for (i, e) in self.entries.iter().enumerate() {
                let (k, _) = e.as_ref().expect("retained entries are live");
                *self.index.get_mut(k).expect("live key is indexed") = i;
            }
        }
    }
}

impl<K: Hash + Eq + Clone, V> FromIterator<(K, V)> for JsMap<K, V> {
    /// `new Map(entries)`: later duplicates overwrite the value but keep the first position.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut m = JsMap::new();
        for (k, v) in iter {
            m.set(k, v);
        }
        m
    }
}

impl<K: Hash + Eq + Clone, V: PartialEq> PartialEq for JsMap<K, V> {
    /// Same entries in the same iteration order.
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

/// JS `Set` with insertion-order iteration.
#[derive(Clone, Debug)]
pub struct JsSet<T> {
    map: JsMap<T, ()>,
}

impl<T> Default for JsSet<T> {
    fn default() -> Self {
        JsSet {
            map: JsMap::default(),
        }
    }
}

impl<T: Hash + Eq + Clone> JsSet<T> {
    /// `new Set()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set.size`.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// `set.size === 0`.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// `set.has(x)`.
    pub fn has<Q: Hash + Eq + ?Sized>(&self, x: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.has(x)
    }

    /// `set.add(x)`: an existing value keeps its position. Returns true if it was new.
    pub fn add(&mut self, x: T) -> bool {
        self.map.set(x, ()).is_none()
    }

    /// `set.delete(x)`: returns whether it was there.
    pub fn delete<Q: Hash + Eq + ?Sized>(&mut self, x: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.delete(x).is_some()
    }

    /// `set.clear()`.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// `for (const x of set)`, in insertion order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + '_ {
        self.map.keys()
    }

    /// The first value in iteration order.
    pub fn first(&self) -> Option<&T> {
        self.iter().next()
    }
}

impl<T: Hash + Eq + Clone> FromIterator<T> for JsSet<T> {
    /// `new Set(iterable)`: first occurrence wins the position.
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut s = JsSet::new();
        for x in iter {
            s.add(x);
        }
        s
    }
}

impl<T: Hash + Eq + Clone> PartialEq for JsSet<T> {
    /// Same values in the same iteration order.
    fn eq(&self, other: &Self) -> bool {
        self.map == other.map
    }
}

/// A JS comparator result (`cmp(a, b)` returning a number) as an `Ordering`, the way V8's sort
/// reads it: `< 0` -> `Less`, `> 0` -> `Greater`, `0`/`-0`/NaN -> `Equal`.
#[inline]
pub fn ordering(c: f64) -> Ordering {
    if c < 0.0 {
        Ordering::Less
    } else if c > 0.0 {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Compare two strings by UTF-16 code units, as JS `<` and the default sort do.
pub fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `arr.sort()` with no comparator on an array of numbers: stable sort by `String(x)` in UTF-16
/// code-unit order (so `[10, 9, 1]` becomes `[1, 10, 9]`).
pub fn sort_default(v: &mut [f64]) {
    let mut keyed: Vec<(String, f64)> = v
        .iter()
        .map(|&x| (crate::fmt::to_js_string(x), x))
        .collect();
    keyed.sort_by(|a, b| cmp_utf16(&a.0, &b.0));
    for (dst, (_, x)) in v.iter_mut().zip(keyed) {
        *dst = x;
    }
}

/// `arr.sort()` with no comparator on an array of strings (UTF-16 code-unit order, stable).
pub fn sort_default_str<S: AsRef<str>>(v: &mut [S]) {
    v.sort_by(|a, b| cmp_utf16(a.as_ref(), b.as_ref()));
}
