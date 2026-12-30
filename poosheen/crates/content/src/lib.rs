//! Everything the world is made of, as data.
//!
//! One file is one entry: `content/things/lantern.ron` is the thing `lantern`. Dropping in a file adds
//! the entry; nothing has to be registered. Entries point at each other by name with [`Ref`], which is
//! checked while reading: a wrong name is an error with the file and line, never a surprise later.
//!
//! A new *kind* of entry is a struct with [`Kind`] and one line in [`kinds!`].

mod answers;
mod arms;
pub mod bend;
mod cluster;
mod craft;
pub mod creature;
mod defs;
pub mod dial;
mod doubts;
mod filling;
pub mod formula;
pub mod habit;

mod flip;
mod gnarl;
mod ground;
mod holder;
mod inside;
pub mod item;
pub mod kin;
pub mod limb;
pub mod magic;
pub mod model;
pub mod mood;
pub mod naming;
mod nature;
mod outdoors;
pub mod pages;
mod scene;
pub mod script;
mod seats;
mod sight;
pub mod settle;
mod stood;
pub mod storeys;
pub mod tale;
mod tier;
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
pub use seats::turn_seats;
pub use sight::Sightlines;
pub use stood::Stood;
pub use tier::Tier;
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
    /// The text of what could not be read: what it offers is not known.
    unread: Vec<String>,
    /// For each thing those that stand where it does, and how often: see [`Thing::like`].
    like: BTreeMap<u16, Vec<(u16, f32)>>,
    /// What the files point at, in the order it is read, if anybody wants to know.
    trace: Option<Vec<pages::Link>>,
}

impl Reading {
    /// Notes what stands where another thing does, before the first list of things is read. That all of it is right is
    /// seen when the things themselves are.
    fn liken(&mut self, files: &[(String, String)]) {
        let names = self.names.get(Thing::FOLDER).map_or(&[][..], Vec::as_slice);
        let number = |name: &str| {
            let at = names.binary_search_by(|n| n.as_str().cmp(name));
            at.ok().map(|i| i as u16)
        };
        for (path, text) in files {
            let thing = path.split('/').next() == Some(Thing::FOLDER) && text.contains("like:");
            let Some(node) = thing.then(|| pages::Node::read(text, &[])).flatten() else {
                continue;
            };
            let Some(pages::Node::List(all)) = node.field("like") else {
                continue;
            };
            for one in all {
                if let pages::Node::Row(of) = one
                    && let [pages::Node::Text(that, _), pages::Node::Word(often)] = &of[..]
                    && let (Some(this), Some(that)) = (number(stem(path)), number(that))
                    && let Ok(often) = often.parse::<f32>()
                {
                    self.like.entry(that).or_default().push((this, often));
                }
            }
        }
    }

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
                    let near = meant(&name, names.iter().map(String::as_str));
                    D::Error::custom(format!("no \"{name}\" in {}{near}", T::FOLDER))
                })
        })
    }
}

/// Reads a list of things to choose from by weight, and adds those that stand wherever one of them does.
pub(crate) fn picks<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(Ref<Thing>, f32)>, D::Error> {
    let mut all = Vec::<(Ref<Thing>, f32)>::deserialize(d)?;
    READING.with_borrow(|r| {
        for i in 0..all.len() {
            let (of, often) = all[i];
            for (this, part) in r.like.get(&of.index).into_iter().flatten() {
                if all.iter().all(|a| a.0.index != *this) {
                    all.push((Ref::new(*this), often * part));
                }
            }
        }
    });
    Ok(all)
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

/// Before the word of a [`Shed`], among those that are asked for.
const PARTICLES: &str = "particles from ";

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
            r.wanted.entry(format!("{PARTICLES}{word}")).or_insert(file);
        });
        Ok(Self(word))
    }
}

impl<'de> Deserialize<'de> for Sheds {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        READING.with_borrow_mut(|r| r.offered.insert(format!("{PARTICLES}{word}")));
        Ok(Self(word))
    }
}

/// The one of some names that was perhaps meant, to put behind what says that there is none of this name.
fn meant<'a>(name: &str, of: impl IntoIterator<Item = &'a str>) -> String {
    let near = nearest(name, of);
    near.map_or_else(String::new, |n| format!(", did you mean \"{n}\"?"))
}

fn nearest<'a>(name: &str, of: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let name: Vec<char> = name.chars().collect();
    // Letters added, left out, taken for others, or two of them swapped.
    let distance = |b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut before: Vec<usize> = Vec::new();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=name.len() {
            let mut next = vec![i];
            for j in 1..=b.len() {
                let other = usize::from(name[i - 1] != b[j - 1]);
                let mut least = (row[j - 1] + other).min(row[j] + 1).min(next[j - 1] + 1);
                if i > 1 && j > 1 && name[i - 1] == b[j - 2] && name[i - 2] == b[j - 1] {
                    least = least.min(before[j - 2] + 1);
                }
                next.push(least);
            }
            before = std::mem::replace(&mut row, next);
        }
        row[b.len()]
    };
    of.into_iter()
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

/// Where and how a file is not as it has to be, what may stand there, and what was perhaps meant.
pub(crate) fn mistake(e: &ron::error::SpannedError) -> String {
    use ron::Error::{
        DuplicateStructField, MissingStructField, NoSuchEnumVariant, NoSuchStructField,
    };
    let within = |outer: &Option<String>| {
        let outer = outer.as_ref();
        outer.map_or_else(String::new, |o| format!(" in {o}"))
    };
    let none = |what: &str, found: &str, outer: &Option<String>, may: &[&str]| {
        let near = meant(found, may.iter().copied());
        let end = if near.is_empty() { "." } else { "" };
        let may = may.join(", ");
        format!(
            "no {what} \"{found}\"{}{near}{end} There are: {may}",
            within(outer)
        )
    };
    let why = match &e.code {
        NoSuchStructField {
            expected,
            found,
            outer,
        } => none("field", found, outer, expected),
        NoSuchEnumVariant {
            expected,
            found,
            outer,
        } => none("choice", found, outer, expected),
        MissingStructField { field, outer } => {
            format!("the field \"{field}\"{} is missing", within(outer))
        }
        DuplicateStructField { field, outer } => {
            format!("the field \"{field}\"{} is there twice", within(outer))
        }
        other => other.to_string(),
    };
    format!("{}: {why}", e.span)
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
            Err(e) => {
                READING.with_borrow_mut(|r| r.unread.push(text.to_owned()));
                problems.push(format!("{path}:{}", mistake(&e)));
            }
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
                        None => {
                            let near = meant(folder, folders);
                            let end = if near.is_empty() { "." } else { "" };
                            problems.push(format!(
                                "{path}: no kind of content lives in \"{folder}\"{near}{end} There are: {}",
                                folders.join(", ")
                            ));
                        }
                    }
                }
                reading.names.values_mut().for_each(|n| n.sort_unstable());
                reading.liken(files);
                READING.set(reading);
                let mut content = Self { mark, $($field: read::<$kind>(files, &mut problems)),* };
                let reading = READING.take();
                for (word, file) in &reading.wanted {
                    // It may well be in what could not be read, which has been told.
                    let bare = format!("\"{}\"", word.trim_start_matches(PARTICLES));
                    let hidden = reading.unread.iter().any(|t| t.contains(&bare));
                    if !hidden && !reading.offered.contains(word) {
                        let text = files.iter().find(|(p, _)| p == file).map_or("", |(_, t)| t);
                        let near = meant(word, reading.offered.iter().map(String::as_str));
                        let p = format!("nothing carries the tag \"{word}\"{near}");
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
                    content.settle();
                    content.lay();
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
                    content.dim();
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
    tiers: Tier,
    rooms: Purpose,
    clusters: Cluster,
    ideas: Idea,
    households: Household,
    setpieces: Setpiece,
    crossings: Crossing,
    fronts: Front,
    growths: Growth,
    blockages: Blockage,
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
    /// What most waters are filled with: the liquid tagged as water that one can swim in.
    pub fn water(&self) -> Option<Ref<Material>> {
        let clear = self.materials.iter().find(|(_, _, m)| {
            m.liquid.is_some_and(|l| l.swimmable) && m.tags.iter().any(|t| t.0 == "water")
        });
        clear.map(|(r, _, _)| r)
    }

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
        Self::from_files(&Self::files(root)?)
    }

    /// The files of a content folder: paths under it and their text.
    ///
    /// # Errors
    /// What cannot be read, and what lies there without being an entry, but for hidden files and an editor's copies.
    pub fn files(root: &Path) -> Result<Vec<(String, String)>, Vec<String>> {
        fn walk(
            dir: &Path,
            root: &Path,
            out: &mut Vec<(String, String)>,
            strays: &mut Vec<String>,
        ) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                let name = path.strip_prefix(root).unwrap_or(&path);
                let name = name.to_string_lossy().replace('\\', "/");
                let own = name.rsplit('/').next().unwrap_or("");
                if own.starts_with(['.', '#']) || own.ends_with('~') {
                    continue;
                }
                if path.is_dir() {
                    walk(&path, root, out, strays)?;
                } else if path.extension().is_some_and(|e| e == "ron") {
                    out.push((name, std::fs::read_to_string(&path)?));
                } else {
                    strays.push(format!(
                        "{name}: nobody reads it, the name of an entry ends in .ron"
                    ));
                }
            }
            Ok(())
        }
        let (mut files, mut strays) = (Vec::new(), Vec::new());
        walk(root, root, &mut files, &mut strays)
            .map_err(|e| vec![format!("{}: {e}", root.display())])?;
        if !strays.is_empty() {
            return Err(strays);
        }
        files.sort_unstable();
        Ok(files)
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
            "(name: \"A\", tags: [\"moon\"], lives: [(at: \"mooon\", weight: 1)])",
        )]))
        .err()
        .unwrap();
        assert!(e[0].contains("\"mooon\", did you mean \"moon\""), "{e:?}");
    }

    #[test]
    fn what_a_broken_file_offers_is_not_missed() {
        let e = Content::from_files(&files(&[
            (
                "things/a.ron",
                "(name: \"A\", lives: [(at: \"fen\", weight: 1)])",
            ),
            ("things/b.ron", "(name: \"B\", tags: [\"fen\"], colour: 3)"),
        ]))
        .err()
        .unwrap();
        assert!(e.len() == 1 && e[0].starts_with("things/b.ron:1:"), "{e:?}");
    }

    #[test]
    fn a_new_prop_stands_where_another_does() {
        let gong = "(name: \"Gong\", like: [(\"stove\", 0.5)], models: [(\"statue\", 1)])";
        let c = Content::embedded_with(&[("things/gong.ron", gong)])
            .unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let gong = c.things.find("gong").unwrap();
        let kitchen = &c.rooms[c.rooms.find("kitchen").unwrap()];
        let there = kitchen.puts.iter().any(|p| match &p.what {
            What::Things(all) => all.contains(&(gong, 0.5)),
            _ => false,
        });
        assert!(there, "{:?}", kitchen.puts);
    }

    #[test]
    fn a_new_building_stands_where_another_does() {
        let shop = "(name: \"Kite shop\", tags: [\"trade\"], built: \"shop\", wide: (5, 6), deep: (4, 5), \
                    like: [(\"bakery\", 0.5)])";
        let c = Content::embedded_with(&[("uses/kite_shop.ron", shop)])
            .unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let [shop, bakery] = ["kite_shop", "bakery"].map(|u| c.uses.find(u).unwrap());
        let kinds = c.settlements.iter().map(|(_, name, s)| (name, &s.has));
        let own = c.characters.iter().map(|(_, name, s)| (name, &s.has));
        let mut towns = 0;
        for (name, has) in kinds.chain(own) {
            let likely = |u| has.iter().find(|h| h.what == u).map(|h| h.likely);
            let (new, old) = (likely(shop), likely(bakery));
            assert_eq!(new, old.map(|l| l * 0.5), "{name}");
            towns += usize::from(new.is_some());
        }
        assert!(towns > 0);
    }

    #[test]
    fn a_word_no_creature_has_or_heeds_is_an_error() {
        let grave = include_str!("../../../content/themes/grave.ron")
            .replace("foes: [\"night\", \"ghostly\"]", "foes: [\"undead\"]");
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
        for (path, text, why) in [
            (
                "things/a.ron",
                "(name: \"A\", tgas: [])",
                "no field \"tgas\" in Thing, did you mean \"tags\"? There are: name, ",
            ),
            (
                "things/a.ron",
                "(name: \"A\", stands: Flor)",
                "no choice \"Flor\" in Stands, did you mean \"Floor\"? There are: Floor, Wall",
            ),
            (
                "things/a.ron",
                "(about: \"A\")",
                "the field \"name\" in Thing is missing",
            ),
            ("thigns/a.ron", "(name: \"A\")", "did you mean \"things\"?"),
        ] {
            let e = Content::from_files(&files(&[(path, text)])).err().unwrap();
            assert!(e[0].starts_with(path) && e[0].contains(why), "{e:?}");
        }
    }
}
