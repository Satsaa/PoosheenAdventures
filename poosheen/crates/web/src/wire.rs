//! What the page and its workers tell each other, as bytes.

use core_::wire::Wire;
pub use core_::wire::{read, write};
use store::Name;

/// A picture that is wished for: whose, its number there, and the name it is kept under.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tag {
    pub realm: u64,
    pub id: u32,
    pub name: Name,
}

impl Wire for Tag {
    fn put(&self, out: &mut Vec<u8>) {
        self.realm.put(out);
        self.id.put(out);
        self.name.to_le_bytes().put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(Self {
            realm: Wire::get(from)?,
            id: Wire::get(from)?,
            name: Name::from_le_bytes(Wire::get(from)?),
        })
    }
}

/// Pictures to make, each with its recipe, at so many pixels per tile.
pub type Job = (i32, Vec<(Tag, Vec<u8>)>);

/// Pictures that were made or found, as `pa_view::kept` writes them. `None` for one that was not found.
pub fn put_made<'a>(all: impl Iterator<Item = (Tag, Option<&'a [u8]>)>) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, bytes) in all {
        tag.put(&mut out);
        bytes.is_some().put(&mut out);
        let bytes = bytes.unwrap_or_default();
        (bytes.len() as u32).put(&mut out);
        out.extend_from_slice(bytes);
    }
    out
}

/// The other way. What is not whole is left out.
pub fn get_made(mut from: &[u8]) -> impl Iterator<Item = (Tag, Option<&[u8]>)> {
    std::iter::from_fn(move || {
        let tag = Tag::get(&mut from)?;
        let there = bool::get(&mut from)?;
        let n = u32::get(&mut from)? as usize;
        let (own, rest) = from.split_at_checked(n)?;
        from = rest;
        Some((tag, there.then_some(own)))
    })
}

pub fn put_names(all: impl Iterator<Item = Name>) -> Vec<u8> {
    all.flat_map(Name::to_le_bytes).collect()
}

pub fn get_names(from: &[u8]) -> impl Iterator<Item = Name> {
    let all = from.as_chunks::<16>().0;
    all.iter().map(|n| Name::from_le_bytes(*n))
}

/// How many workers make pictures. One core draws and another is for the rest of the machine, and there is no need to
/// press it: most land is there long before one gets to it. Each worker has the program's memory to itself, of which
/// small devices have little. `memory` is in GB, where the browser tells.
pub fn hands(cores: f64, memory: Option<f64>, phone: bool) -> usize {
    let small = phone || memory.is_some_and(|m| m <= 4.0);
    let most = match memory {
        Some(m) if m <= 2.0 => 1,
        _ if small => 2,
        _ => 3,
    };
    (cores as usize).saturating_sub(2).clamp(1, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_and_pictures_survive_the_way() {
        let tag = |id| Tag {
            realm: 7,
            id,
            name: Name::MAX - 3,
        };
        let job: Job = (32, vec![(tag(1), vec![1, 2, 3]), (tag(u32::MAX), vec![])]);
        assert_eq!(read(&write(&job)), Some(job));
        let made = [
            (tag(1), Some(&b"abc"[..])),
            (tag(2), None),
            (tag(3), Some(&b""[..])),
        ];
        let bytes = put_made(made.into_iter());
        assert_eq!(get_made(&bytes).collect::<Vec<_>>(), made);
        assert_eq!(get_made(&bytes[..bytes.len() - 1]).count(), 2);
        let names = [1, Name::MAX];
        let got: Vec<_> = get_names(&put_names(names.into_iter())).collect();
        assert_eq!(got, names);
    }

    #[test]
    fn small_devices_get_few_workers() {
        assert_eq!(hands(1.0, None, false), 1);
        assert_eq!(hands(4.0, Some(8.0), false), 2);
        assert_eq!(hands(32.0, Some(8.0), false), 3);
        assert_eq!(hands(8.0, None, true), 2);
        assert_eq!(hands(8.0, Some(2.0), true), 1);
    }
}
