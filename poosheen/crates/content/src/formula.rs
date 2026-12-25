//! Numbers in files that may be worked out: `0.3` or `"0.1 + 0.2 * bulk"`. What a name means is told by whoever
//! asks, so one drawing of a leg makes long legs and short ones.

use serde::de::{Error as _, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

/// A word compared by number, for things that are looked up often.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Word {
    pub key: u64,
    pub text: String,
}

impl Word {
    /// The number of a word (FNV-1a).
    pub const fn key(text: &str) -> u64 {
        let (bytes, mut h, mut i) = (text.as_bytes(), 0xcbf2_9ce4_8422_2325_u64, 0);
        while i < bytes.len() {
            h = (h ^ bytes[i] as u64).wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }
        h
    }

    pub fn new(text: &str) -> Self {
        Self {
            key: Self::key(text),
            text: text.to_owned(),
        }
    }
}

impl<'de> Deserialize<'de> for Word {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::new(&String::deserialize(d)?))
    }
}

/// What names stand for. The last one set counts.
#[derive(Clone, Debug, Default)]
pub struct Scope(Vec<(u64, f32)>);

impl Scope {
    pub fn set(&mut self, name: &str, value: f32) {
        self.put(Word::key(name), value);
    }

    pub fn put(&mut self, key: u64, value: f32) {
        self.0.push((key, value));
    }

    pub fn get(&self, key: u64) -> Option<f32> {
        self.0.iter().rev().find(|v| v.0 == key).map(|v| v.1)
    }

    /// How much is set, to go back to with [`Scope::back`].
    pub const fn mark(&self) -> usize {
        self.0.len()
    }

    /// All that was set since then.
    pub fn since(&self, mark: usize) -> Vec<(u64, f32)> {
        self.0[mark..].to_vec()
    }

    pub fn back(&mut self, mark: usize) {
        self.0.truncate(mark);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Put(f32),
    Get(u64),
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Less,
    More,
    Call(Known, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    Min,
    Max,
    Abs,
    Sqrt,
    Floor,
    Round,
    /// Of degrees.
    Sin,
    Cos,
    /// `mix(a, b, t)`
    Mix,
    /// `on(x, z, hx, hy, hz)`: how far south the surface of an egg with these half sizes is there.
    On,
    /// `if(c, a, b)`
    If,
    /// `roll(a, b, k)` and `lot(j, k)`: see [`crate::kin`].
    Roll,
    Lot,
}

const KNOWN: [(&str, Known, u8); 13] = [
    ("min", Known::Min, 2),
    ("max", Known::Max, 2),
    ("abs", Known::Abs, 1),
    ("sqrt", Known::Sqrt, 1),
    ("floor", Known::Floor, 1),
    ("round", Known::Round, 1),
    ("sin", Known::Sin, 1),
    ("cos", Known::Cos, 1),
    ("mix", Known::Mix, 3),
    ("on", Known::On, 5),
    ("if", Known::If, 3),
    ("roll", Known::Roll, 3),
    ("lot", Known::Lot, 2),
];

const WHO: u64 = Word::key("who");
/// Whom `roll` and `lot` ask for instead of `who`, if anybody is set: families that share a file do not share their luck.
pub const LUCK: u64 = Word::key("the luck of a strain");
const I: u64 = Word::key("i");

/// 0 to 1, always the same for the same three.
pub fn chance(who: f32, i: f32, k: f32) -> f32 {
    let mut h = 0x9e37_79b9_7f4a_7c15_u64;
    for v in [who, i, k] {
        // Steps of splitmix64.
        h = (h ^ u64::from((v + 0.0).to_bits())).wrapping_add(0x9e37_79b9_7f4a_7c15);
        h = (h ^ h >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ h >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    (h >> 40) as f32 / (1_u32 << 24) as f32
}

/// A number or a formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Num {
    Is(f32),
    Of(Formula),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    steps: Vec<Do>,
    pub names: Vec<String>,
}

impl Default for Num {
    fn default() -> Self {
        Self::Is(0.0)
    }
}

impl Num {
    /// # Errors
    /// What cannot be read in it.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut r = Reader {
            text,
            at: 0,
            steps: Vec::new(),
            names: Vec::new(),
        };
        r.compare()?;
        if r.peek().is_some() {
            return Err(format!("cannot read \"{}\" in \"{text}\"", &text[r.at..]));
        }
        Ok(Self::Of(Formula {
            steps: r.steps,
            names: r.names,
        }))
    }

    /// Unknown names count as 0; files are checked for them by the tests of who uses them.
    pub fn of(&self, scope: &Scope) -> f32 {
        let f = match self {
            Self::Is(v) => return *v,
            Self::Of(f) => f,
        };
        let mut stack = [0.0_f32; 24];
        let mut n = 0;
        for step in &f.steps {
            let two = |stack: &[f32; 24], n: usize| (stack[n - 2], stack[n - 1]);
            match *step {
                Do::Put(v) => {
                    stack[n] = v;
                    n += 1;
                    continue;
                }
                Do::Get(k) => {
                    stack[n] = scope.get(k).unwrap_or(0.0);
                    n += 1;
                    continue;
                }
                Do::Neg => {
                    stack[n - 1] = -stack[n - 1];
                    continue;
                }
                Do::Call(f, args) => {
                    n -= usize::from(args);
                    let who = scope.get(LUCK).or_else(|| scope.get(WHO)).unwrap_or(0.0);
                    let a = &stack[n..n + usize::from(args)];
                    stack[n] = match f {
                        Known::Lot => chance(who, a[0], a[1]),
                        Known::Roll => {
                            let i = scope.get(I).unwrap_or(0.0);
                            a[0] + (a[1] - a[0]) * chance(who, i, a[2])
                        }
                        _ => call(f, a),
                    };
                    n += 1;
                    continue;
                }
                _ => {}
            }
            let (a, b) = two(&stack, n);
            n -= 1;
            stack[n - 1] = match step {
                Do::Add => a + b,
                Do::Sub => a - b,
                Do::Mul => a * b,
                Do::Div => a / if b == 0.0 { 1.0 } else { b },
                Do::Rem => a.rem_euclid(if b == 0.0 { 1.0 } else { b }),
                Do::Less => f32::from(u8::from(a < b)),
                _ => f32::from(u8::from(a > b)),
            };
        }
        stack[0]
    }

    pub fn names(&self) -> &[String] {
        match self {
            Self::Is(_) => &[],
            Self::Of(f) => &f.names,
        }
    }
}

fn call(f: Known, a: &[f32]) -> f32 {
    match f {
        Known::Min => a[0].min(a[1]),
        Known::Max => a[0].max(a[1]),
        Known::Abs => a[0].abs(),
        Known::Sqrt => a[0].max(0.0).sqrt(),
        Known::Floor => a[0].floor(),
        Known::Round => a[0].round(),
        Known::Sin => libm::sinf(a[0].to_radians()),
        Known::Cos => libm::cosf(a[0].to_radians()),
        Known::Mix => a[0] + (a[1] - a[0]) * a[2],
        Known::On => {
            let (x, z) = (a[0] / a[2], a[1] / a[4]);
            a[3] * (1.0 - x * x - z * z).max(0.0).sqrt()
        }
        Known::If => {
            if a[0] > 0.0 {
                a[1]
            } else {
                a[2]
            }
        }
        // They ask who it is for, which is not among what they are given.
        Known::Roll | Known::Lot => 0.0,
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    steps: Vec<Do>,
    names: Vec<String>,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        let rest = &self.text[self.at..];
        let trimmed = rest.trim_start();
        self.at += rest.len() - trimmed.len();
        trimmed.chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        let is = self.peek() == Some(c);
        if is {
            self.at += c.len_utf8();
        }
        is
    }

    fn compare(&mut self) -> Result<(), String> {
        self.sum()?;
        loop {
            let step = match self.peek() {
                Some('<') => Do::Less,
                Some('>') => Do::More,
                _ => return Ok(()),
            };
            self.at += 1;
            self.sum()?;
            self.steps.push(step);
        }
    }

    fn sum(&mut self) -> Result<(), String> {
        self.product()?;
        loop {
            let step = match self.peek() {
                Some('+') => Do::Add,
                Some('-') => Do::Sub,
                _ => return Ok(()),
            };
            self.at += 1;
            self.product()?;
            self.steps.push(step);
        }
    }

    fn product(&mut self) -> Result<(), String> {
        self.one()?;
        loop {
            let step = match self.peek() {
                Some('*') => Do::Mul,
                Some('/') => Do::Div,
                Some('%') => Do::Rem,
                _ => return Ok(()),
            };
            self.at += 1;
            self.one()?;
            self.steps.push(step);
        }
    }

    fn one(&mut self) -> Result<(), String> {
        if self.eat('-') {
            self.one()?;
            self.steps.push(Do::Neg);
            return Ok(());
        }
        if self.eat('(') {
            self.compare()?;
            return self.close();
        }
        self.peek();
        let rest = &self.text[self.at..];
        let len = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
            .unwrap_or(rest.len());
        let word = &rest[..len];
        self.at += len;
        if let Ok(v) = word.parse::<f32>() {
            self.steps.push(Do::Put(v));
            return Ok(());
        }
        if !word.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Err(format!("expected a number or a name before \"{rest}\""));
        }
        if !self.eat('(') {
            self.names.push(word.to_owned());
            self.steps.push(Do::Get(Word::key(word)));
            return Ok(());
        }
        let Some(&(_, f, args)) = KNOWN.iter().find(|k| k.0 == word) else {
            return Err(format!("no function {word}"));
        };
        for i in 0..args {
            if i > 0 && !self.eat(',') {
                return Err(format!("{word} takes {args} values"));
            }
            self.compare()?;
        }
        self.steps.push(Do::Call(f, args));
        self.close()
    }

    fn close(&mut self) -> Result<(), String> {
        if self.eat(')') {
            Ok(())
        } else {
            Err(format!("a ) is missing in \"{}\"", self.text))
        }
    }
}

impl<'de> Deserialize<'de> for Num {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Reads;
        impl Visitor<'_> for Reads {
            type Value = Num;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number or a formula in quotes")
            }
            fn visit_f64<E>(self, v: f64) -> Result<Num, E> {
                Ok(Num::Is(v as f32))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Num, E> {
                Ok(Num::Is(v as f32))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Num, E> {
                Ok(Num::Is(v as f32))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Num, E> {
                Num::read(v).map_err(E::custom)
            }
        }
        d.deserialize_any(Reads)
    }
}

/// A name with numbers in it: `"seg{i-1}"`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Name {
    pub text: String,
    /// What to put in, by where.
    holes: Vec<(usize, Num)>,
}

impl Name {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            holes: Vec::new(),
        }
    }

    pub fn of(&self, scope: &Scope) -> String {
        let mut out = String::with_capacity(self.text.len() + self.holes.len() * 2);
        let mut at = 0;
        for (to, n) in &self.holes {
            out.push_str(&self.text[at..*to]);
            out.push_str(&(n.of(scope).round() as i32).to_string());
            at = *to;
        }
        out.push_str(&self.text[at..]);
        out
    }

    /// Whether it is this name for some numbers.
    pub fn fits(&self, name: &str) -> bool {
        let (mut at, mut left) = (0, name);
        for (to, _) in &self.holes {
            let Some(more) = left.strip_prefix(&self.text[at..*to]) else {
                return false;
            };
            let digits = more.strip_prefix('-').unwrap_or(more);
            left = digits.trim_start_matches(|c: char| c.is_ascii_digit());
            if left.len() == digits.len() {
                return false;
            }
            at = *to;
        }
        left == &self.text[at..]
    }

    pub fn numbers(&self) -> impl Iterator<Item = &Num> {
        self.holes.iter().map(|h| &h.1)
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let whole = String::deserialize(d)?;
        let mut name = Self::default();
        let mut rest = whole.as_str();
        while let Some((before, more)) = rest.split_once('{') {
            let (inside, after) = more
                .split_once('}')
                .ok_or_else(|| D::Error::custom("a } is missing"))?;
            name.text.push_str(before);
            let n = Num::read(inside).map_err(D::Error::custom)?;
            name.holes.push((name.text.len(), n));
            rest = after;
        }
        name.text.push_str(rest);
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_count() {
        let mut s = Scope::default();
        s.set("bulk", 2.0);
        let of = |t: &str| Num::read(t).unwrap().of(&s);
        assert_eq!(of("1 + bulk * 3 - 4 / bulk"), 5.0);
        assert_eq!(of("-(bulk - 5) % 2"), 1.0);
        assert_eq!(of("if(bulk > 1, max(3, bulk), 9)"), 3.0);
        assert!((of("sin(90) + mix(0, 10, 0.5)") - 6.0).abs() < 1e-5);
        assert!(Num::read("1 +").is_err() && Num::read("foo(1)").is_err());
        assert!(Num::read("min(1)").is_err() && Num::read("1 2").is_err());
    }

    #[test]
    fn names_are_filled_in() {
        let n: Name = ron::from_str("\"seg{i-1}-x\"").unwrap();
        let mut s = Scope::default();
        s.set("i", 4.0);
        assert_eq!(n.of(&s), "seg3-x");
        assert!(n.fits("seg3-x") && n.fits("seg-12-x"));
        assert!(!n.fits("seg-x") && !n.fits("seg3") && !n.fits("arm3-x"));
    }
}
