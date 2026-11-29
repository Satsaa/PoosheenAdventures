//! Canonical encoding of engine values, byte for byte the same as `parity/ts/canon.ts` writes for the
//! TS engine (read that file for the rules). Two dumps are equal exactly when the values are.
//!
//! Types implement [`Canon`] (usually `#[derive(Canon)]`): `to_cv` builds the canonical value, and
//! `from_cv` reads one back from a TS dump, so a stage can be fed the TS engine's output of the stage
//! before it ("golden in").
//!
//! Derive attributes (on fields): `#[canon(rename = "x")]` (default: the field name in camelCase),
//! `#[canon(skip)]`, `#[canon(null)]` (an `Option` written as `null` instead of left out, for TS
//! fields that are `null` rather than `undefined`), `#[canon(flag)]` (a `bool` for a TS `true | undefined`
//! flag: written only when true, read as false when absent), `#[canon(up = n)]` (a back-reference to the
//! object n containers above, written `{"$up":n}`; read back as `Default`). On enums:
//! `#[canon(rename_all = "lowercase" | "camelCase" | "kebab-case")]`, `#[canon(rename = "x")]` per
//! variant, and `#[canon(tag = "f")]` for unions of objects told apart by a field.

pub mod bin;

pub use canon_derive::Canon;
pub use serde_json;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Typed arrays over this many bytes are written as their SHA-256 (as the TS side does).
pub const BIG: usize = 1 << 20;

/// A canonical value.
#[derive(Clone, Debug, PartialEq)]
pub enum CV {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<CV>),
    /// fields in any order: they are sorted when written
    Obj(Vec<(String, CV)>),
    Map(Vec<(CV, CV)>),
    Set(Vec<CV>),
    /// a typed array: kind (`u8`, `u8c`, `i8`, `u16`, `i16`, `u32`, `i32`, `f32`, `f64`), length, little-endian bytes
    Ta(&'static str, usize, Vec<u8>),
    /// a back-reference to the object this many containers above
    Up(u32),
}

pub type Result<T> = std::result::Result<T, String>;

pub trait Canon {
    fn to_cv(&self) -> CV;
    fn from_cv(v: &Value) -> Result<Self>
    where
        Self: Sized;
}

// ---------------------------------------------------------------- writing

/// The canonical text of `v`; big typed arrays are handed to `big` (sha, bytes) if given.
pub fn write(v: &CV, big: &mut dyn FnMut(&str, &[u8])) -> String {
    let mut out = String::new();
    write_into(v, &mut out, big);
    out
}

/// The canonical text of a value.
pub fn to_string<T: Canon + ?Sized>(v: &T) -> String {
    write(&v.to_cv(), &mut |_, _| {})
}

/// SHA-256 (hex) of a text.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn num(x: f64, out: &mut String) {
    if x.is_nan() {
        out.push_str("\"NaN\"");
    } else if x == f64::INFINITY {
        out.push_str("\"Infinity\"");
    } else if x == f64::NEG_INFINITY {
        out.push_str("\"-Infinity\"");
    } else if x == 0.0 && x.is_sign_negative() {
        out.push_str("\"-0\"");
    } else {
        out.push_str(&jsnum::fmt::to_js_string(x));
    }
}

/// JSON.stringify of a string, as V8 writes it.
pub fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// JS default sort order of strings: by UTF-16 code units.
fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn write_into(v: &CV, out: &mut String, big: &mut dyn FnMut(&str, &[u8])) {
    match v {
        CV::Null => out.push_str("null"),
        CV::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        CV::Num(x) => num(*x, out),
        CV::Str(s) => json_str(s, out),
        CV::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_into(x, out, big);
            }
            out.push(']');
        }
        CV::Obj(fields) => {
            let mut f: Vec<&(String, CV)> = fields.iter().collect();
            f.sort_by(|a, b| utf16_cmp(&a.0, &b.0));
            out.push('{');
            for (i, (k, x)) in f.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_str(k, out);
                out.push(':');
                write_into(x, out, big);
            }
            out.push('}');
        }
        CV::Map(pairs) => {
            out.push_str("{\"$map\":[");
            for (i, (k, x)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('[');
                write_into(k, out, big);
                out.push(',');
                write_into(x, out, big);
                out.push(']');
            }
            out.push_str("]}");
        }
        CV::Set(items) => {
            out.push_str("{\"$set\":[");
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_into(x, out, big);
            }
            out.push_str("]}");
        }
        CV::Ta(kind, n, bytes) => {
            if bytes.len() > BIG {
                let sha = sha256_hex(bytes);
                big(&sha, bytes);
                out.push_str(&format!("{{\"$ta\":\"{kind}\",\"n\":{n},\"sha256\":\"{sha}\"}}"));
            } else {
                out.push_str(&format!("{{\"$ta\":\"{kind}\",\"n\":{n},\"b64\":\"{}\"}}", b64(bytes)));
            }
        }
        CV::Up(n) => out.push_str(&format!("{{\"$up\":{n}}}")),
    }
}

// ---------------------------------------------------------------- reading helpers

pub fn as_obj<'a>(v: &'a Value, what: &str) -> Result<&'a serde_json::Map<String, Value>> {
    v.as_object().ok_or_else(|| format!("{what}: expected an object, got {}", short(v)))
}

pub fn field<'a>(o: &'a serde_json::Map<String, Value>, k: &str) -> Option<&'a Value> {
    o.get(k).filter(|v| !v.is_null())
}

pub fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.len() > 60 {
        format!("{}...", &s[..60])
    } else {
        s
    }
}

/// Read a field, with its name in the error.
pub fn req<T: Canon>(o: &serde_json::Map<String, Value>, k: &str, ty: &str) -> Result<T> {
    match o.get(k) {
        Some(v) => T::from_cv(v).map_err(|e| format!("{ty}.{k}: {e}")),
        None => T::from_cv(&Value::Null).map_err(|e| format!("{ty}.{k} missing: {e}")),
    }
}

// ---------------------------------------------------------------- primitives

fn f64_from(v: &Value) -> Result<f64> {
    match v {
        Value::Number(n) => n.as_f64().ok_or_else(|| format!("bad number {n}")),
        Value::String(s) => match s.as_str() {
            "NaN" => Ok(f64::NAN),
            "Infinity" => Ok(f64::INFINITY),
            "-Infinity" => Ok(f64::NEG_INFINITY),
            "-0" => Ok(-0.0),
            _ => Err(format!("expected a number, got {}", short(v))),
        },
        _ => Err(format!("expected a number, got {}", short(v))),
    }
}

impl Canon for f64 {
    fn to_cv(&self) -> CV {
        CV::Num(*self)
    }
    fn from_cv(v: &Value) -> Result<Self> {
        f64_from(v)
    }
}

macro_rules! int_canon {
    ($($t:ty),*) => {$(
        impl Canon for $t {
            fn to_cv(&self) -> CV { CV::Num(*self as f64) }
            fn from_cv(v: &Value) -> Result<Self> {
                let x = f64_from(v)?;
                if x.fract() != 0.0 || x < <$t>::MIN as f64 || x > <$t>::MAX as f64 {
                    return Err(format!("{x} is not a {}", stringify!($t)));
                }
                Ok(x as $t)
            }
        }
    )*};
}
int_canon!(u8, i8, u16, i16, u32, i32, u64, i64, usize, isize);

impl Canon for bool {
    fn to_cv(&self) -> CV {
        CV::Bool(*self)
    }
    fn from_cv(v: &Value) -> Result<Self> {
        v.as_bool().ok_or_else(|| format!("expected a boolean, got {}", short(v)))
    }
}

impl Canon for String {
    fn to_cv(&self) -> CV {
        CV::Str(self.clone())
    }
    fn from_cv(v: &Value) -> Result<Self> {
        v.as_str().map(str::to_owned).ok_or_else(|| format!("expected a string, got {}", short(v)))
    }
}

impl<T: Canon> Canon for Option<T> {
    fn to_cv(&self) -> CV {
        match self {
            Some(x) => x.to_cv(),
            None => CV::Null,
        }
    }
    fn from_cv(v: &Value) -> Result<Self> {
        if v.is_null() {
            Ok(None)
        } else {
            T::from_cv(v).map(Some)
        }
    }
}

impl<T: Canon> Canon for Vec<T> {
    fn to_cv(&self) -> CV {
        CV::Arr(self.iter().map(Canon::to_cv).collect())
    }
    fn from_cv(v: &Value) -> Result<Self> {
        let a = v.as_array().ok_or_else(|| format!("expected an array, got {}", short(v)))?;
        a.iter().enumerate().map(|(i, x)| T::from_cv(x).map_err(|e| format!("[{i}]: {e}"))).collect()
    }
}

/// A TS tuple (`[A, B]`): an array of two.
impl<A: Canon, B: Canon> Canon for (A, B) {
    fn to_cv(&self) -> CV {
        CV::Arr(vec![self.0.to_cv(), self.1.to_cv()])
    }
    fn from_cv(v: &Value) -> Result<Self> {
        match v.as_array().map(Vec::as_slice) {
            Some([a, b]) => Ok((A::from_cv(a).map_err(|e| format!("[0]: {e}"))?, B::from_cv(b).map_err(|e| format!("[1]: {e}"))?)),
            _ => Err(format!("expected a pair, got {}", short(v))),
        }
    }
}

/// A TS tuple (`[A, B, C]`): an array of three.
impl<A: Canon, B: Canon, C: Canon> Canon for (A, B, C) {
    fn to_cv(&self) -> CV {
        CV::Arr(vec![self.0.to_cv(), self.1.to_cv(), self.2.to_cv()])
    }
    fn from_cv(v: &Value) -> Result<Self> {
        match v.as_array().map(Vec::as_slice) {
            Some([a, b, c]) => Ok((A::from_cv(a)?, B::from_cv(b)?, C::from_cv(c)?)),
            _ => Err(format!("expected a triple, got {}", short(v))),
        }
    }
}

impl<T: Canon> Canon for Box<T> {
    fn to_cv(&self) -> CV {
        (**self).to_cv()
    }
    fn from_cv(v: &Value) -> Result<Self> {
        T::from_cv(v).map(Box::new)
    }
}

/// A fixed-size TS tuple of one type (`[number, number, number]`): an array.
impl<T: Canon, const N: usize> Canon for [T; N] {
    fn to_cv(&self) -> CV {
        CV::Arr(self.iter().map(Canon::to_cv).collect())
    }
    fn from_cv(v: &Value) -> Result<Self> {
        let a: Vec<T> = Vec::from_cv(v)?;
        let n = a.len();
        a.try_into().map_err(|_| format!("expected an array of {N}, got {n}"))
    }
}

// Static data (the `content` registries) is written like owned data; it is never read back from a
// dump, so reading one is an error.

impl Canon for &'static str {
    fn to_cv(&self) -> CV {
        CV::Str((*self).to_owned())
    }
    fn from_cv(_: &Value) -> Result<Self> {
        Err("static data (&'static str) is not read from a dump".into())
    }
}

impl<T: Canon> Canon for &'static [T] {
    fn to_cv(&self) -> CV {
        CV::Arr(self.iter().map(Canon::to_cv).collect())
    }
    fn from_cv(_: &Value) -> Result<Self> {
        Err("static data (&'static [T]) is not read from a dump".into())
    }
}

/// A raw canonical value carried through as is (for data the port does not interpret).
impl Canon for Value {
    fn to_cv(&self) -> CV {
        fn conv(v: &Value) -> CV {
            match v {
                Value::Null => CV::Null,
                Value::Bool(b) => CV::Bool(*b),
                Value::Number(n) => CV::Num(n.as_f64().unwrap_or(f64::NAN)),
                Value::String(s) => CV::Str(s.clone()),
                Value::Array(a) => CV::Arr(a.iter().map(conv).collect()),
                Value::Object(o) => CV::Obj(o.iter().map(|(k, x)| (k.clone(), conv(x))).collect()),
            }
        }
        conv(self)
    }
    fn from_cv(v: &Value) -> Result<Self> {
        Ok(v.clone())
    }
}

// ---------------------------------------------------------------- typed arrays

macro_rules! typed_array {
    ($name:ident, $t:ty, $kind:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name(pub Vec<$t>);
        impl $name {
            pub fn new(n: usize) -> Self {
                Self(vec![<$t>::default(); n])
            }
        }
        impl std::ops::Deref for $name {
            type Target = Vec<$t>;
            fn deref(&self) -> &Vec<$t> {
                &self.0
            }
        }
        impl std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Vec<$t> {
                &mut self.0
            }
        }
        impl bin::Bin for $name {
            fn put(&self, o: &mut Vec<u8>) {
                bin::put_len(self.0.len(), o);
                for x in &self.0 {
                    o.extend_from_slice(&x.to_le_bytes());
                }
            }
            fn get(r: &mut bin::Reader) -> Result<Self> {
                let n = r.len()?;
                const W: usize = std::mem::size_of::<$t>();
                let b = r.take(n.checked_mul(W).ok_or("bin: length")?)?;
                Ok(Self(b.chunks_exact(W).map(|c| <$t>::from_le_bytes(c.try_into().unwrap())).collect()))
            }
        }
        impl Canon for $name {
            fn to_cv(&self) -> CV {
                let mut b = Vec::with_capacity(self.0.len() * std::mem::size_of::<$t>());
                for x in &self.0 {
                    b.extend_from_slice(&x.to_le_bytes());
                }
                CV::Ta($kind, self.0.len(), b)
            }
            fn from_cv(v: &Value) -> Result<Self> {
                use base64::Engine;
                let o = as_obj(v, $kind)?;
                let b64 = o.get("b64").and_then(Value::as_str).ok_or_else(|| {
                    format!("{}: no bytes (a big array only has its hash; dump with --keep and load the side file)", $kind)
                })?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
                const W: usize = std::mem::size_of::<$t>();
                Ok(Self(bytes.chunks_exact(W).map(|c| <$t>::from_le_bytes(c.try_into().unwrap())).collect()))
            }
        }
    };
}
typed_array!(U8a, u8, "u8", "`Uint8Array`");
typed_array!(U8c, u8, "u8c", "`Uint8ClampedArray` (store with `jsnum` clamped conversion)");
typed_array!(I8a, i8, "i8", "`Int8Array`");
typed_array!(U16a, u16, "u16", "`Uint16Array`");
typed_array!(I16a, i16, "i16", "`Int16Array`");
typed_array!(U32a, u32, "u32", "`Uint32Array`");
typed_array!(I32a, i32, "i32", "`Int32Array`");
typed_array!(F32a, f32, "f32", "`Float32Array`");
typed_array!(F64a, f64, "f64", "`Float64Array`");

/// Read a canonical text (a TS dump) into a value.
pub fn parse<T: Canon>(text: &str) -> Result<T> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    T::from_cv(&v)
}
