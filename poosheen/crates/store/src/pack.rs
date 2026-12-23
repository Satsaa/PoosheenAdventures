//! A batch of things as bytes: first what is in it, then the things, each squeezed by itself so that one can be had
//! without the others.

use crate::digest::digest;
use crate::{Mark, Name};
use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::decompress_to_vec_with_limit;

const MAGIC: [u8; 4] = *b"PSN1";
/// Magic, mark, how many things, and the check on all of the head.
const FIXED: usize = 4 + 16 + 4 + 16;
/// Name, start, length, length before squeezing, step, check.
const ROW: usize = 16 + 4 + 4 + 4 + 1 + 16;
/// The lowest level that looks for more than runs is enough: pictures are mostly runs, and it is quick.
const LEVEL: u8 = 2;
/// No thing is larger. A damaged length must not ask for all the memory there is.
const LARGEST: usize = 256 << 20;

/// A thing ready to be kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Squeezed {
    pub(crate) name: Name,
    bytes: Vec<u8>,
    raw: u32,
    step: u8,
}

/// The first of every `step` bytes, then the second of each, and so on. The channels of a picture have little to do
/// with each other, but much with themselves.
fn apart(raw: &[u8], step: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    for k in 0..step {
        out.extend(raw.iter().skip(k).step_by(step));
    }
    out
}

fn together(apart: &[u8], step: usize) -> Vec<u8> {
    let mut out = vec![0; apart.len()];
    let mut from = apart.iter();
    for k in 0..step {
        for (to, v) in out.iter_mut().skip(k).step_by(step).zip(&mut from) {
            *to = *v;
        }
    }
    out
}

impl Squeezed {
    /// `step`: after how many bytes comes one that means the same.
    pub fn new(name: Name, raw: &[u8], step: u8) -> Option<Self> {
        let step = step.max(1);
        (raw.len() <= LARGEST).then(|| Self {
            name,
            bytes: compress_to_vec(&apart(raw, usize::from(step)), LEVEL),
            raw: raw.len() as u32,
            step,
        })
    }

    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// Where a thing is in its pack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub name: Name,
    pub from: u32,
    pub len: u32,
    raw: u32,
    step: u8,
    check: u128,
}

impl Entry {
    /// The thing, out of its own bytes. `None` when they are not what was written.
    pub fn read(&self, own: &[u8]) -> Option<Vec<u8>> {
        if own.len() != self.len as usize || digest(own) != self.check {
            return None;
        }
        let raw = decompress_to_vec_with_limit(own, self.raw as usize).ok()?;
        (raw.len() == self.raw as usize).then(|| together(&raw, usize::from(self.step.max(1))))
    }

    /// The same, out of its whole pack.
    pub fn read_in(&self, pack: &[u8]) -> Option<Vec<u8>> {
        let from = self.from as usize;
        self.read(pack.get(from..from.checked_add(self.len as usize)?)?)
    }
}

/// What a pack says is in it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Head {
    pub entries: Vec<Entry>,
}

impl Head {
    /// How many bytes at the start of a pack have to be read to know its head, told by the first of them.
    pub fn size(start: &[u8]) -> Option<usize> {
        let n = u32::from_le_bytes(start.get(20..24)?.try_into().ok()?);
        (start[..4] == MAGIC).then_some(FIXED + n as usize * ROW)
    }

    /// `None` for one that is damaged, cut off, or by another program.
    pub fn read(bytes: &[u8], mark: Mark) -> Option<Self> {
        let size = Self::size(bytes)?;
        let head = bytes.get(..size)?;
        let (body, check) = head.split_at(size - 16);
        if head[4..20] != mark.to_le_bytes() || check != digest(body).to_le_bytes() {
            return None;
        }
        let entries = body[24..].as_chunks::<ROW>().0.iter().map(|r| {
            let four = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
            let all = |i: usize| {
                let mut n = [0; 16];
                n.copy_from_slice(&r[i..i + 16]);
                u128::from_le_bytes(n)
            };
            Entry {
                name: all(0),
                from: four(16),
                len: four(20),
                raw: four(24),
                step: r[28],
                check: all(29),
            }
        });
        Some(Self {
            entries: entries.collect(),
        })
    }
}

pub struct Pack {
    pub bytes: Vec<u8>,
    /// Of them, those that are its head.
    pub head: usize,
}

impl Pack {
    pub fn new(mark: Mark, things: &[Squeezed]) -> Self {
        let head = FIXED + things.len() * ROW;
        let size = things.iter().map(Squeezed::len).sum::<usize>();
        let mut bytes = Vec::with_capacity(head + size);
        bytes.extend(MAGIC);
        bytes.extend(mark.to_le_bytes());
        bytes.extend((things.len() as u32).to_le_bytes());
        let mut from = head;
        for t in things {
            bytes.extend(t.name.to_le_bytes());
            for n in [from as u32, t.len() as u32, t.raw] {
                bytes.extend(n.to_le_bytes());
            }
            bytes.push(t.step);
            bytes.extend(digest(&t.bytes).to_le_bytes());
            from += t.len();
        }
        bytes.extend(digest(&bytes).to_le_bytes());
        for t in things {
            bytes.extend(&t.bytes);
        }
        Self { bytes, head }
    }
}
