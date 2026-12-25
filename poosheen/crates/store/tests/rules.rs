//! What holds of everything that is kept.

use pa_store::{Folder, Head, Pack, Shelf, Squeezed, digest, too_many};
use std::fs;
use std::path::PathBuf;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let at = std::env::temp_dir().join(format!("pa-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        Self(at)
    }

    fn files(&self) -> Vec<PathBuf> {
        let all = fs::read_dir(&self.0).into_iter().flatten().flatten();
        all.map(|f| f.path()).collect()
    }

    fn size(&self) -> u64 {
        let all = self.files().into_iter();
        all.map(|f| fs::metadata(f).map_or(0, |m| m.len())).sum()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Bytes that cannot be squeezed, always the same for the same number.
fn noise(n: u64, len: usize) -> Vec<u8> {
    let words = (0..).flat_map(|i: u64| digest(&(n << 32 | i).to_le_bytes()).to_le_bytes());
    words.take(len).collect()
}

const MUCH: u64 = 1 << 30;

#[test]
fn what_is_kept_comes_back() {
    let place = Place::new("back");
    let things: Vec<(u128, Vec<u8>, u8)> = (0..40_u64)
        .map(|i| {
            (
                digest(&i.to_le_bytes()),
                noise(i, i as usize * 31),
                1 + i as u8 % 13,
            )
        })
        .collect();
    {
        let f = Folder::open(place.0.clone(), 7, MUCH);
        assert!(things.iter().all(|t| f.find(t.0).is_none()));
        things
            .iter()
            .for_each(|(name, raw, step)| f.put(*name, raw, *step));
        f.flush();
        assert!(things.iter().all(|t| f.find(t.0).as_ref() == Some(&t.1)));
    }
    assert_eq!(place.files().len(), 1, "many small things make one file");
    let f = Folder::open(place.0.clone(), 7, MUCH);
    assert!(things.iter().all(|t| f.find(t.0).as_ref() == Some(&t.1)));
}

#[test]
fn another_program_finds_nothing_and_clears_up() {
    let place = Place::new("other");
    let f = Folder::open(place.0.clone(), 7, MUCH);
    f.put(1, b"old", 1);
    f.flush();
    let new = Folder::open(place.0.clone(), 8, MUCH);
    assert_eq!(new.find(1), None);
    assert!(place.files().is_empty());
    // The one that still runs only loses what it had.
    assert_eq!(f.find(1), None);
    f.put(1, b"old", 1);
    f.flush();
    assert_eq!(f.find(1).as_deref(), Some(&b"old"[..]));
}

#[test]
fn whatever_is_damaged_is_never_shown() {
    let raw = noise(3, 300);
    let pack = Pack::new(7, &[Squeezed::new(1, &raw, 3).unwrap()]).bytes;
    let read = |bytes: &[u8]| Head::read(bytes, 7).and_then(|h| h.entries[0].read_in(bytes));
    assert_eq!(read(&pack), Some(raw));
    for i in 0..pack.len() {
        let mut bad = pack.clone();
        bad[i] ^= 1 << (i % 8);
        assert_eq!(read(&bad), None, "byte {i}");
        assert_eq!(read(&pack[..i]), None, "cut off at {i}");
    }
    // The same on the disk, where it can then be kept anew.
    let place = Place::new("bad");
    let f = Folder::open(place.0.clone(), 7, MUCH);
    f.put(1, b"some bytes", 1);
    f.flush();
    let file = place.files().remove(0);
    let mut bytes = fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&file, bytes).unwrap();
    assert_eq!(f.find(1), None);
    f.put(1, b"some bytes", 1);
    f.flush();
    assert_eq!(f.find(1).as_deref(), Some(&b"some bytes"[..]));
}

#[test]
fn there_is_never_more_than_may_be() {
    let place = Place::new("cap");
    let cap = 50_000;
    // Two programs at once.
    let two = [(); 2].map(|()| Folder::open(place.0.clone(), 7, cap));
    for i in 0..40 {
        let f = &two[i as usize % 2];
        f.put(u128::from(i), &noise(i, 4000), 1);
        f.flush();
        assert!(place.size() <= cap, "{} bytes", place.size());
    }
    assert!(place.size() > cap / 2);
    assert!(two[1].find(39).is_some(), "the newest stays");
    assert!(two[0].find(0).is_none());
}

#[test]
fn what_was_not_used_for_longest_goes_first() {
    let packs = vec![
        (5.0, 10, 'a'),
        (9.0, 10, 'b'),
        (1.0, 10, 'c'),
        (7.0, 10, 'd'),
    ];
    assert_eq!(too_many(packs.clone(), 25), ['a', 'c']);
    assert!(too_many(packs, 40).is_empty());
}

#[test]
fn a_folder_that_cannot_be_had_is_no_error() {
    let place = Place::new("none");
    fs::write(&place.0, "a file is in the way").unwrap();
    let f = Folder::open(place.0.join("deeper"), 7, MUCH);
    f.put(1, b"some", 1);
    f.flush();
    assert_eq!(f.find(1), None);
    let _ = fs::remove_file(&place.0);
}

#[test]
fn a_shelf_gathers_before_it_writes() {
    let mut s: Shelf<u8> = Shelf::new(7);
    let mut packs = 0;
    for i in 0..5000_u32 {
        s.put(Squeezed::new(u128::from(i), &i.to_le_bytes(), 1).unwrap());
        packs += usize::from(s.fill(|| 0, false).is_some());
    }
    assert!((1..=20).contains(&packs), "{packs}");
    assert!(s.fill(|| 0, true).is_some());
    assert!(s.is_clean());
}

#[test]
fn a_shelf_tells_what_each_pack_has() {
    let mut s: Shelf<u8> = Shelf::new(7);
    for (id, names) in [(1, 0..3_u128), (2, 3..5)] {
        for n in names.clone() {
            s.put(Squeezed::new(n, b"some", 1).unwrap());
        }
        let full = s.fill(|| id, true).unwrap();
        assert!(s.learn(id, &full.pack.bytes[..full.pack.head]));
        let mut own: Vec<u128> = s.names_in(&id).collect();
        own.sort_unstable();
        assert_eq!(own, names.collect::<Vec<_>>());
    }
    assert_eq!(s.names().count(), 5);
}

#[test]
fn names_differ_wherever_their_bytes_do() {
    let mut all = std::collections::HashSet::new();
    for len in 0..40 {
        for bit in 0..len * 8 {
            let mut b = vec![0_u8; len];
            b[bit / 8] |= 1 << (bit % 8);
            all.insert(digest(&b));
        }
        all.insert(digest(&vec![0; len]));
    }
    assert_eq!(all.len(), (0..40).map(|n| n * 8 + 1).sum::<usize>());
    let half: std::collections::HashSet<u64> = all.iter().map(|d| *d as u64).collect();
    assert_eq!(half.len(), all.len());
}
