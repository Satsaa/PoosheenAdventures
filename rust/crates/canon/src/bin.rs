//! An exact binary encoding of engine values, for handing a value to another wasm instance (the
//! page's generator worker). Unlike the canonical text it keeps everything: the insertion order of
//! maps, typed arrays of any size, every bit of a number. Both ends run the same build, so there is
//! no versioning: fields are written in declaration order, enums as their variant's index.
//!
//! Types implement [`Bin`] with `#[derive(Bin)]` (named or one-field tuple structs, enums); a
//! `#[canon(skip)]` field is not written and reads back as `Default`.

pub use canon_derive::Bin;

/// Reads what [`Bin::put`] wrote.
pub struct Reader<'a> {
    b: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Self { b }
    }
    pub fn take(&mut self, n: usize) -> crate::Result<&'a [u8]> {
        if n > self.b.len() {
            return Err("bin: unexpected end".into());
        }
        let (h, t) = self.b.split_at(n);
        self.b = t;
        Ok(h)
    }
    pub fn len(&mut self) -> crate::Result<usize> {
        Ok(u64::get(self)? as usize)
    }
    pub fn is_empty(&self) -> bool {
        self.b.is_empty()
    }
}

pub trait Bin: Sized {
    fn put(&self, o: &mut Vec<u8>);
    fn get(r: &mut Reader) -> crate::Result<Self>;
}

/// `v` as bytes.
pub fn to_bytes<T: Bin>(v: &T) -> Vec<u8> {
    let mut o = Vec::new();
    v.put(&mut o);
    o
}

/// The value [`to_bytes`] wrote (all of the bytes).
pub fn from_bytes<T: Bin>(b: &[u8]) -> crate::Result<T> {
    let mut r = Reader::new(b);
    let v = T::get(&mut r)?;
    if !r.is_empty() {
        return Err("bin: trailing bytes".into());
    }
    Ok(v)
}

/// a length (or a variant index)
pub fn put_len(n: usize, o: &mut Vec<u8>) {
    (n as u64).put(o);
}

macro_rules! num_bin {
    ($($t:ty),*) => {$(
        impl Bin for $t {
            fn put(&self, o: &mut Vec<u8>) {
                o.extend_from_slice(&self.to_le_bytes());
            }
            fn get(r: &mut Reader) -> crate::Result<Self> {
                Ok(<$t>::from_le_bytes(r.take(std::mem::size_of::<$t>())?.try_into().unwrap()))
            }
        }
    )*};
}
num_bin!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

impl Bin for usize {
    fn put(&self, o: &mut Vec<u8>) {
        (*self as u64).put(o)
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok(u64::get(r)? as usize)
    }
}

impl Bin for isize {
    fn put(&self, o: &mut Vec<u8>) {
        (*self as i64).put(o)
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok(i64::get(r)? as isize)
    }
}

impl Bin for bool {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self as u8)
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok(r.take(1)?[0] != 0)
    }
}

impl Bin for String {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        o.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        String::from_utf8(r.take(n)?.to_vec()).map_err(|e| e.to_string())
    }
}

impl<T: Bin> Bin for Option<T> {
    fn put(&self, o: &mut Vec<u8>) {
        match self {
            None => o.push(0),
            Some(x) => {
                o.push(1);
                x.put(o)
            }
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok(if bool::get(r)? { Some(T::get(r)?) } else { None })
    }
}

impl<T: Bin> Bin for Vec<T> {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        for x in self {
            x.put(o)
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        (0..n).map(|_| T::get(r)).collect()
    }
}

impl<T: Bin> Bin for Box<T> {
    fn put(&self, o: &mut Vec<u8>) {
        (**self).put(o)
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        T::get(r).map(Box::new)
    }
}

impl<A: Bin, B: Bin> Bin for (A, B) {
    fn put(&self, o: &mut Vec<u8>) {
        self.0.put(o);
        self.1.put(o);
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok((A::get(r)?, B::get(r)?))
    }
}

impl<A: Bin, B: Bin, C: Bin> Bin for (A, B, C) {
    fn put(&self, o: &mut Vec<u8>) {
        self.0.put(o);
        self.1.put(o);
        self.2.put(o);
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        Ok((A::get(r)?, B::get(r)?, C::get(r)?))
    }
}

impl<T: Bin, const N: usize> Bin for [T; N] {
    fn put(&self, o: &mut Vec<u8>) {
        for x in self {
            x.put(o)
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let v: Vec<T> = (0..N).map(|_| T::get(r)).collect::<crate::Result<_>>()?;
        v.try_into().map_err(|_| "bin: array length".into())
    }
}

/// A raw JSON value: its text (keys keep their order, numbers round-trip).
impl Bin for serde_json::Value {
    fn put(&self, o: &mut Vec<u8>) {
        serde_json::to_string(self).expect("a JSON value").put(o)
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        serde_json::from_str(&String::get(r)?).map_err(|e| e.to_string())
    }
}

/// `JsMap`: its entries in insertion order.
impl<K: Bin + std::hash::Hash + Eq + Clone, V: Bin> Bin for jsnum::JsMap<K, V> {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        for (k, v) in self.iter() {
            k.put(o);
            v.put(o);
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        let mut m = jsnum::JsMap::new();
        for _ in 0..n {
            let k = K::get(r)?;
            m.set(k, V::get(r)?);
        }
        Ok(m)
    }
}

/// `JsSet`: its values in insertion order.
impl<T: Bin + std::hash::Hash + Eq + Clone> Bin for jsnum::JsSet<T> {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        for x in self.iter() {
            x.put(o);
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        let mut s = jsnum::JsSet::new();
        for _ in 0..n {
            s.add(T::get(r)?);
        }
        Ok(s)
    }
}

/// `IndexMap`: its entries in order.
impl<K: Bin + std::hash::Hash + Eq, V: Bin> Bin for indexmap::IndexMap<K, V> {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        for (k, v) in self {
            k.put(o);
            v.put(o);
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        (0..n).map(|_| Ok((K::get(r)?, V::get(r)?))).collect()
    }
}

/// `IndexSet`: its values in order.
impl<T: Bin + std::hash::Hash + Eq> Bin for indexmap::IndexSet<T> {
    fn put(&self, o: &mut Vec<u8>) {
        put_len(self.len(), o);
        for x in self {
            x.put(o);
        }
    }
    fn get(r: &mut Reader) -> crate::Result<Self> {
        let n = r.len()?;
        (0..n).map(|_| T::get(r)).collect()
    }
}
