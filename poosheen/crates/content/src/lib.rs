//! Everything the world is made of, as data.
//!
//! One file is one entry: `content/things/lantern.ron` is the thing `lantern`. Dropping in a file adds
//! the entry; nothing has to be registered. Entries point at each other by name with [`Ref`], which is
//! checked while reading: a wrong name is an error with the file and line, never a surprise later.
//!
//! A new *kind* of entry is a struct with [`Kind`] and one line in [`kinds!`].

mod answers;
mod arms;
mod cluster;
mod craft;
pub mod creature;
mod defs;
pub mod dial;
pub mod formula;
pub mod habit;

mod flip;
mod holder;
mod inside;
pub mod item;
pub mod kin;
pub mod magic;
pub mod model;
pub mod mood;
pub mod naming;
mod nature;
mod outdoors;
pub mod pages;
mod scene;
pub mod script;
pub mod settle;
mod stood;
pub mod tale;
mod veil;
pub mod ways;
mod words;
mod wrought;

pub use arms::{Arm, WELLS_UP};
pub use cluster::*;
pub use craft::reach;
pub use defs::*;
pub use dial::{Dial, Recipe};
pub use holder::{Holder, Seat, Usual, Worth};
pub use inside::*;
pub use item::{Craft, Make, Piece, Stuff, Trait, Used};
pub use magic::{Aura, Magic};
pub use model::Model;
pub use mood::{Mood, Particle};
pub use naming::Wordbook;
pub use nature::{Guise, Nature, Realm, Way};
pub use outdoors::*;
pub use scene::*;
pub use stood::Stood;
pub use veil::hidden;
pub use words::Words;

use serde::{Deserialize, Deserializer, de::DeserializeOwned, de::Error as _};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// A sort of content entry, kept in a folder of its own.
pub trait Kind: DeserializeOwned + 'static {
    const FOLDER: &'static str;

    /// The text of a file as it can be read.
    fn readable(text: &str) -> std::borrow::Cow<'_, str> {
        text.into()
    }

    /// What is wrong with this entry by itself.
    fn problems(&self, _out: &mut Vec<String>) {}

    /// What is wrong with the entries taken together: names, and what is wrong with them.
    fn together(_all: &Set<Self>, _out: &mut Vec<(String, String)>) {}
}

/// Points at an entry by name in a file and by number in the program.
pub struct Ref<T> {
    pub index: u16,
    of: PhantomData<fn() -> T>,
}

impl<T> Ref<T> {
    pub const fn new(index: u16) -> Self {
        Self {
            index,
            of: PhantomData,
        }
    }
}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Ref<T> {}
impl<T> PartialEq for Ref<T> {
    fn eq(&self, o: &Self) -> bool {
        self.index == o.index
    }
}
impl<T> Eq for Ref<T> {}
impl<T> PartialOrd for Ref<T> {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl<T> Ord for Ref<T> {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.index.cmp(&o.index)
    }
}
impl<T> core_::wire::Wire for Ref<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.index.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        u16::get(from).map(Self::new)
    }
}
impl<T> std::hash::Hash for Ref<T> {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.index.hash(h);
    }
}
impl<T> fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.index)
    }
}

#[derive(Default)]
struct Reading {
    names: BTreeMap<&'static str, Vec<String>>,
    offered: BTreeSet<String>,
    wanted: BTreeMap<String, String>,
    file: String,
    /// What the files point at, in the order it is read, if anybody wants to know.
    trace: Option<Vec<pages::Link>>,
}

impl Reading {
    fn note(&mut self, points: pages::Points, word: &str) {
        if let Some(t) = &mut self.trace {
            t.push(pages::Link {
                file: self.file.clone(),
                points,
                word: word.to_owned(),
            });
        }
    }
}

thread_local! {
    static READING: RefCell<Reading> = RefCell::default();
}

impl<'de, T: Kind> Deserialize<'de> for Ref<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        READING.with_borrow_mut(|r| {
            r.note(pages::Points::At(T::FOLDER), &name);
            let names = r.names.get(T::FOLDER).map_or(&[][..], Vec::as_slice);
            names
                .binary_search(&name)
                .map(|i| Self::new(i as u16))
                .map_err(|_| {
                    let near = nearest(&name, names)
                        .map(|n| format!(", did you mean \"{n}\"?"))
                        .unwrap_or_default();
                    D::Error::custom(format!("no \"{name}\" in {}{near}", T::FOLDER))
                })
        })
    }
}

/// A word an entry carries, for others to ask for with [`Wanted`].
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Tag(pub String);

/// A word some entry must carry as a [`Tag`]. Asking for one nobody carries is an error.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Wanted(pub String);

impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        READING.with_borrow_mut(|r| {
            r.note(pages::Points::Carries, &word);
            r.offered.insert(word.clone())
        });
        Ok(Self(word))
    }
}

impl<'de> Deserialize<'de> for Wanted {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        READING.with_borrow_mut(|r| {
            r.note(pages::Points::Wants, &word);
            let file = r.file.clone();
            r.wanted.entry(word.clone()).or_insert(file);
        });
        Ok(Self(word))
    }
}

/// What a mark gives off, by the word its particles go by. A word of its own sort, so that it is never taken for a
/// tag of something else; one that no particle answers to is an error.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Shed(pub String);

/// The same word on the side of the particles.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Sheds(pub String);

impl<'de> Deserialize<'de> for Shed {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        READING.with_borrow_mut(|r| {
            let file = r.file.clone();
            r.wanted
                .entry(format!("particles from {word}"))
                .or_insert(file);
        });
        Ok(Self(word))
    }
}

impl<'de> Deserialize<'de> for Sheds {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        READING.with_borrow_mut(|r| r.offered.insert(format!("particles from {word}")));
        Ok(Self(word))
    }
}

fn nearest<'a>(name: &str, of: &'a [String]) -> Option<&'a String> {
    let distance = |b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, c) in name.chars().enumerate() {
            let mut corner = row[0];
            row[0] = i + 1;
            for j in 0..b.len() {
                let next = (corner + usize::from(b[j] != c))
                    .min(row[j] + 1)
                    .min(row[j + 1] + 1);
                corner = row[j + 1];
                row[j + 1] = next;
            }
        }
        row[b.len()]
    };
    of.iter()
        .map(|n| (distance(n), n))
        .filter(|(d, _)| *d <= 3)
        .min()
        .map(|(_, n)| n)
}

/// All entries of a kind, in name order.
pub struct Set<T> {
    names: Vec<String>,
    entries: Vec<T>,
}

impl<T> Set<T> {
    pub fn iter(&self) -> impl Iterator<Item = (Ref<T>, &str, &T)> {
        self.names
            .iter()
            .zip(&self.entries)
            .enumerate()
            .map(|(i, (n, e))| (Ref::new(i as u16), n.as_str(), e))
    }

    pub fn find(&self, name: &str) -> Option<Ref<T>> {
        self.names
            .binary_search_by(|n| n.as_str().cmp(name))
            .ok()
            .map(|i| Ref::new(i as u16))
    }

    pub fn name(&self, r: Ref<T>) -> &str {
        &self.names[r.index as usize]
    }

    /// Adds what was made from the files rather than read. Its name comes after all there are.
    fn push(&mut self, name: String, entry: T) -> Ref<T> {
        debug_assert!(self.names.last().is_none_or(|n| *n < name));
        self.names.push(name);
        self.entries.push(entry);
        Ref::new(self.names.len() as u16 - 1)
    }

    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl<T> Index<Ref<T>> for Set<T> {
    type Output = T;
    fn index(&self, r: Ref<T>) -> &T {
        &self.entries[r.index as usize]
    }
}

impl<T> IndexMut<Ref<T>> for Set<T> {
    fn index_mut(&mut self, r: Ref<T>) -> &mut T {
        &mut self.entries[r.index as usize]
    }
}

fn stem(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".ron")
}

/// Where in a file the first word a problem quotes is, as `:7`.
fn line(text: &str, problem: &str) -> String {
    let Some(word) = problem.split('"').nth(1) else {
        return String::new();
    };
    // Within a text it stands in braces, perhaps after an article.
    let forms = [
        format!("\"{word}\""),
        format!("{{{word}"),
        format!(" {word}}}"),
        word.to_owned(),
    ];
    let whole = forms.iter().find_map(|f| text.find(f));
    whole.map_or_else(String::new, |at| {
        format!(":{}", text[..at].matches('\n').count() + 1)
    })
}

fn options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

fn read<T: Kind>(files: &[(String, String)], problems: &mut Vec<String>) -> Set<T> {
    let options = options();
    let mut found: Vec<(&str, &str, &str)> = files
        .iter()
        .filter(|(p, _)| p.split('/').next() == Some(T::FOLDER))
        .map(|(p, text)| (stem(p), p.as_str(), text.as_str()))
        .collect();
    found.sort_unstable();
    for pair in found.windows(2) {
        if pair[0].0 == pair[1].0 {
            problems.push(format!("{}: same name as {}", pair[1].1, pair[0].1));
        }
    }
    let mut set = Set {
        names: Vec::new(),
        entries: Vec::new(),
    };
    for (name, path, text) in found {
        READING.with_borrow_mut(|r| path.clone_into(&mut r.file));
        match options.from_str::<T>(&T::readable(text)) {
            Ok(entry) => {
                let mut own = Vec::new();
                entry.problems(&mut own);
                problems.extend(
                    own.into_iter()
                        .map(|p| format!("{path}{}: {p}", line(text, &p))),
                );
                set.names.push(name.to_owned());
                set.entries.push(entry);
            }
            Err(e) => problems.push(format!("{path}:{e}")),
        }
    }
    set
}

macro_rules! kinds {
    ($($field:ident: $kind:ty),* $(,)?) => {
        /// The loaded content.
        pub struct Content {
            /// The fingerprint of the files it was read from.
            pub mark: store::Mark,
            $(pub $field: Set<$kind>),*
        }

        impl Content {
            /// From paths under the content folder and their text.
            pub fn from_files(files: &[(String, String)]) -> Result<Self, Vec<String>> {
                Self::reading(files, false).map(|r| r.0)
            }

            /// The same, with what every file points at.
            ///
            /// # Errors
            /// Every problem found, each with its file.
            pub fn traced(files: &[(String, String)]) -> Result<(Self, Vec<pages::Link>), Vec<String>> {
                Self::reading(files, true)
            }

            fn reading(files: &[(String, String)], trace: bool) -> Result<(Self, Vec<pages::Link>), Vec<String>> {
                let mark = Self::mark_of(files);
                let (files, patterns) = wrought::work(files, &options())?;
                let files = &files[..];
                let mut reading = Reading { trace: trace.then(Vec::new), ..Reading::default() };
                let folders = [$(<$kind as Kind>::FOLDER),*];
                let mut problems = Vec::new();
                for (path, _) in files {
                    let folder = path.split('/').next().unwrap_or("");
                    match folders.iter().find(|f| **f == folder) {
                        Some(f) => reading.names.entry(f).or_default().push(stem(path).to_owned()),
                        None => problems.push(format!("{path}: no kind of content lives in \"{folder}\"")),
                    }
                }
                reading.names.values_mut().for_each(|n| n.sort_unstable());
                READING.set(reading);
                let mut content = Self { mark, $($field: read::<$kind>(files, &mut problems)),* };
                let reading = READING.take();
                for (word, file) in &reading.wanted {
                    if !reading.offered.contains(word) {
                        let text = files.iter().find(|(p, _)| p == file).map_or("", |(_, t)| t);
                        let p = format!("nothing carries the tag \"{word}\"");
                        problems.push(format!("{file}{}: {p}", line(text, &p)));
                    }
                }
                // Entries point at each other by number, which only hold when all of them could be read.
                if problems.is_empty() {
                    $({
                        let mut own = Vec::new();
                        <$kind as Kind>::together(&content.$field, &mut own);
                        problems.extend(own.into_iter().map(|(name, p)| {
                            format!("{}/{name}.ron: {p}", <$kind as Kind>::FOLDER)
                        }));
                    })*
                }
                if problems.is_empty() {
                    content.arm(&mut problems);
                    content.craft(&mut problems);
                }
                if problems.is_empty() {
                    problems.extend(content.unanswered().into_iter().map(|(file, p)| {
                        let text = files.iter().find(|(f, _)| *f == file).map_or("", |(_, t)| t);
                        format!("{file}{}: {p}", line(text, &p))
                    }));
                }
                // A failed entry shifts the numbers after it, so a set with problems is never handed out.
                if problems.is_empty() {
                    let mut content = content;
                    let magics = &content.magics;
                    content.models.entries.iter_mut().for_each(|m| script::engrave(m, magics));
                    return Ok((content, reading.trace.unwrap_or_default()));
                }
                // What is wrong with something made from a pattern is wrong with the pattern.
                for p in &mut problems {
                    let made = p.split(':').next().and_then(|n| Some((n.len(), patterns.get(n)?)));
                    if let Some((long, of)) = made {
                        p.replace_range(..long, of);
                    }
                }
                Err(problems)
            }
        }
    };
}

kinds! {
    abilities: Ability,
    moves: Move,
    ramps: Ramp,
    signs: Sign,
    models: Model,
    materials: Material,
    spans: Span,
    shells: Shell,
    biomes: Biome,
    things: Thing,
    plans: creature::Plan,
    ways: creature::Way,
    features: creature::Feature,
    zones: creature::Zone,
    details: creature::Detail,
    coats: creature::Coat,
    hides: creature::Hide,
    gaits: creature::Gait,
    acts: creature::Act,
    attacks: creature::Attack,
    variants: creature::Variant,
    kits: creature::Kit,
    breeds: creature::Breed,
    showdowns: creature::Showdown,
    habits: habit::Habit,
    particles: Particle,
    moods: Mood,
    magics: Magic,
    rules: Rule,
    sites: tale::Site,
    events: tale::Event,
    trades: tale::Trade,
    figures: tale::Figure,
    names: tale::Naming,
    wordbooks: Wordbook,
    inscriptions: tale::Inscription,
    lines: tale::Lines,
    quests: tale::Quest,
    means: tale::Means,
    rewards: tale::Reward,
    places: Place,
    themes: Theme,
    rooms: Purpose,
    clusters: Cluster,
    ideas: Idea,
    households: Household,
    setpieces: Setpiece,
    crossings: Crossing,
    fronts: Front,
    growths: Growth,
    natures: Nature,
    guises: Guise,
    scenes: Scene,
    roads: settle::Road,
    plots: settle::Plot,
    uses: settle::Use,
    settlements: settle::Settlement,
    characters: settle::Character,
    dressings: settle::Dressing,
    twists: Twist,
    crafts: Craft,
    pieces: Piece,
    stuffs: Stuff,
    traits: Trait,
    arms: Arm,
    dials: Dial,
}

impl Content {
    /// The number that stands for the span in `Placed::thing` where no thing is made of it.
    pub const fn bare_span(&self, span: Ref<Span>) -> u16 {
        self.things.len() as u16 + span.index
    }

    /// The number that stands for the `i`th of a world's grown creatures in `Placed::thing`.
    pub const fn grown(&self, i: usize) -> u16 {
        (self.things.len() + self.spans.len() + i) as u16
    }

    /// The other way: which grown creature a number stands for, if any.
    pub const fn grown_of(&self, thing: u16) -> Option<usize> {
        (thing as usize).checked_sub(self.things.len() + self.spans.len())
    }

    /// The content built into the program.
    ///
    /// # Errors
    /// Every problem found, each with its file.
    pub fn embedded() -> Result<Self, Vec<String>> {
        Self::from_files(&Self::embedded_files())
    }

    /// The files built into the program: paths under the content folder and their text.
    pub fn embedded_files() -> Vec<(String, String)> {
        FILES
            .iter()
            .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
            .collect()
    }

    /// The fingerprint of some files, as [`Content::mark`] has it.
    pub fn mark_of(files: &[(String, String)]) -> store::Mark {
        let all = files.iter().flat_map(|(path, text)| [path, text]);
        let all = all.flat_map(|t| store::digest(t.as_bytes()).to_le_bytes());
        store::digest(&all.collect::<Vec<u8>>())
    }

    /// The files as they are read: every pattern made out for every magic, and no patterns.
    ///
    /// # Errors
    /// Every problem found, each with its file.
    pub fn worked(files: &[(String, String)]) -> Result<Vec<(String, String)>, Vec<String>> {
        wrought::work(files, &options()).map(|w| w.0)
    }

    /// The built-in content with some files added or replaced, as (`things/gong.ron`, text): for trying an
    /// entry out without putting it in the folder.
    ///
    /// # Errors
    /// Every problem found, each with its file.
    pub fn embedded_with(extra: &[(&str, &str)]) -> Result<Self, Vec<String>> {
        let mut files: BTreeMap<&str, &str> = FILES.iter().copied().collect();
        files.extend(extra.iter().copied());
        let files: Vec<_> = files
            .into_iter()
            .map(|(p, t)| (p.to_owned(), t.to_owned()))
            .collect();
        Self::from_files(&files)
    }

    /// The content of a folder, to see edits without building.
    ///
    /// # Errors
    /// Every problem found, each with its file.
    pub fn folder(root: &Path) -> Result<Self, Vec<String>> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    walk(&path, root, out)?;
                } else if path.extension().is_some_and(|e| e == "ron") {
                    let name = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((name, std::fs::read_to_string(&path)?));
                }
            }
            Ok(())
        }
        let mut files = Vec::new();
        walk(root, root, &mut files).map_err(|e| vec![format!("{}: {e}", root.display())])?;
        files.sort_unstable();
        Self::from_files(&files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(of: &[(&str, &str)]) -> Vec<(String, String)> {
        of.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn embedded_content_is_sound() {
        if let Err(problems) = Content::embedded() {
            panic!("{}", problems.join("\n"));
        }
    }

    #[test]
    fn a_wrong_name_says_where_and_what_was_meant() {
        let e = Content::from_files(&files(&[
            ("abilities/light.ron", "(name: \"Light\")"),
            (
                "things/lamp.ron",
                "(name: \"Lamp\", item: (grants: [\"lihgt\"]))",
            ),
        ]))
        .err()
        .unwrap();
        assert!(
            e[0].starts_with("things/lamp.ron:1:") && e[0].contains("did you mean \"light\""),
            "{e:?}"
        );
    }

    #[test]
    fn a_tag_nobody_carries_is_an_error() {
        let e = Content::from_files(&files(&[(
            "things/a.ron",
            "(name: \"A\", lives: [(at: \"mooon\", weight: 1)])",
        )]))
        .err()
        .unwrap();
        assert!(e[0].contains("mooon"), "{e:?}");
    }

    #[test]
    fn a_word_no_creature_has_or_heeds_is_an_error() {
        let grave = include_str!("../../../content/themes/grave.ron")
            .replace("foes: [\"night\"]", "foes: [\"undead\"]");
        for (path, text, why) in [
            (
                "habits/hum.ron",
                "(about: \"\", beats: [()],\n fit: (only: [\"airborn\"]))",
                "habits/hum.ron:2: no creature is ever \"airborn\"",
            ),
            (
                "themes/grave.ron",
                grave.as_str(),
                "foes that are \"undead\" are like all others",
            ),
        ] {
            let e = Content::embedded_with(&[(path, text)]).err().unwrap();
            assert!(e.len() == 1 && e[0].contains(why), "{e:?}");
        }
    }

    #[test]
    fn an_unknown_field_or_folder_is_an_error() {
        assert!(
            Content::from_files(&files(&[("things/a.ron", "(name: \"A\", colour: 3)")])).is_err()
        );
        assert!(Content::from_files(&files(&[("thigns/a.ron", "(name: \"A\")")])).is_err());
    }
}
