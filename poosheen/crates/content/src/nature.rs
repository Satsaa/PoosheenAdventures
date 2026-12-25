//! Plans that plants and rocks are grown from, as creatures are grown from theirs. A file in `natures/` tells how one
//! sort of tree, fungus or stone is built, and gives as many species of it as it says. Each is a thing with a model of
//! its own: a file more in `things/` and `models/`, made here and read like any other. The species of a plan differ in
//! its `dials` and `choices`; those of one species differ as [`crate::kin`] has it, for the plan's model is a family.
//!
//! What is not a build of its own is a [`Guise`], written once in `guises/` and put on every plan it fits: a shape that
//! turns the plan's dials (bent, weeping, great), a state (burnt, snowed on), or an addition in one of the plan's
//! places (a door, a face, ore). Each gives every fitting plan a species more, or as many as it says.
//!
//! In `called`, `thing` and `model`, `$word` is what the choices say of the species, put in as [`crate::wrought`] does.
//! The model's formulas know the dials by name, so nothing has to be put into them.
//!
//! Growths ask for a species by a tag, with [`crate::Growth::kin`]: then every world has its own in every country. A
//! model that is asked for by name can be one of a plan too: see [`Grown`].

use crate::wrought::{Files, fill};
use crate::{Kind, stem};
use core_::Rng;
use ron::value::RawValue;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type Words = BTreeMap<String, Box<RawValue>>;
type Dials = Vec<(String, (f32, f32))>;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Nature {
    pub name: String,
    /// What it is, for the encyclopedia.
    pub about: String,
    pub sort: Realm,
    /// How many plain species there are of it, without those a guise gives.
    pub many: u8,
    /// Measures in which its species differ, from and to. They are spread evenly over them. Those that guises turn go
    /// from 0 to 1 in every plan: how bent, how bare.
    #[serde(default)]
    pub dials: Dials,
    /// Of each of these lists every species has one, all as often as each other: words, with what they stand for.
    #[serde(default)]
    pub choices: Vec<Vec<Words>>,
    /// The name of a species. No two have the same.
    pub called: String,
    pub thing: Box<RawValue>,
    pub model: Box<RawValue>,
}
impl Kind for Nature {
    const FOLDER: &'static str = "natures";
    fn readable(text: &str) -> std::borrow::Cow<'_, str> {
        readable(text).into()
    }
    fn problems(&self, out: &mut Vec<String>) {
        if self.about.is_empty() {
            out.push("`about` says what it is".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Realm {
    Plant,
    Rock,
}

/// Something that can be so of many plans, whatever their build.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Guise {
    pub name: String,
    pub about: String,
    pub way: Way,
    /// For one sort only, if it says so.
    #[serde(default)]
    pub sort: Option<Realm>,
    /// Not for plans whose species carry one of these tags.
    #[serde(default)]
    pub never: Vec<String>,
    /// How many species it gives each plan it fits. What fits few plans gives more, or every world would have the same.
    #[serde(default = "single")]
    pub many: u8,
    /// Only growths that ask for one of its own tags get it. Others are given it wherever its plan is asked for.
    #[serde(default)]
    pub apart: bool,
    /// Tags its species have besides those of the plan.
    #[serde(default)]
    pub tags: Vec<String>,
    /// The name of its species: `$it` is what it would be called without.
    pub called: String,
    /// How it turns dials of the plan. A shape fits plans that have them all; others turn those there are.
    #[serde(default)]
    pub dials: Dials,
    #[serde(default)]
    pub choices: Vec<Vec<Words>>,
    /// What is otherwise about the thing: these fields instead of the plan's.
    #[serde(default)]
    pub thing: Option<Box<RawValue>>,
    /// In which of the plan's places its piece goes. It fits plans that have it.
    #[serde(default)]
    pub place: Option<String>,
    /// What is put there: see `Piece` in [`crate::kin`].
    #[serde(default)]
    pub piece: Option<Box<RawValue>>,
    /// What becomes of what it is made of: see `Wear` in [`crate::kin`].
    #[serde(default)]
    pub wear: Option<Box<RawValue>>,
}
impl Kind for Guise {
    const FOLDER: &'static str = "guises";
    fn readable(text: &str) -> std::borrow::Cow<'_, str> {
        readable(text).into()
    }
    fn problems(&self, out: &mut Vec<String>) {
        if self.about.is_empty() {
            out.push("`about` says what it is".into());
        }
        if self.place.is_some() != self.piece.is_some() {
            out.push("a `piece` needs a `place`, and a `place` a `piece`".into());
        }
        if self.many == 0 {
            out.push("`many` is 1 or more".into());
        }
        if self.way == Way::Shape && self.dials.is_empty() {
            out.push("a shape turns `dials`".into());
        }
    }
}

const fn single() -> u8 {
    1
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The same build, turned another way.
    Shape,
    /// What has become of it.
    State,
    /// Something on it, in it or under it.
    Addition,
}

/// A file in `models/` that is one species of a plan, for whoever asks for it by name: `(grown: "tree", ...)`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grown {
    grown: String,
    /// Which one: any number.
    #[serde(default)]
    number: u16,
    /// Instead of the plan's choices, or some of them.
    #[serde(default)]
    words: Words,
    #[serde(default)]
    dials: Vec<(String, f32)>,
    #[serde(default)]
    guises: Vec<String>,
    /// Fields instead of the plan's: `kinds`, `dials`, `clips`.
    #[serde(default)]
    model: Option<Box<RawValue>>,
}

/// One species in the making.
struct One<'a> {
    number: u16,
    given: Vec<(String, f32)>,
    words: BTreeMap<&'a str, &'a str>,
    guises: Vec<(&'a str, &'a Guise)>,
}

/// So many species of a plan at most have no guise: numbers from here on are for those that do.
const GUISED: u16 = 256;

/// Adds the files of all species, and notes for each which plan it is from.
pub(crate) fn grow(
    files: &mut Files,
    options: &ron::Options,
    from: &mut BTreeMap<String, String>,
    problems: &mut Vec<String>,
) {
    let plans: BTreeMap<String, Nature> = read(files, options, problems);
    let guises: BTreeMap<String, Guise> = read(files, options, problems);
    let mut asked = BTreeSet::new();
    for (path, text) in files.iter_mut().filter(|f| f.0.starts_with("models/")) {
        let bare = text
            .lines()
            .map(str::trim_start)
            .find(|l| !l.starts_with("//") && !l.is_empty());
        if !bare.is_some_and(|l| l.starts_with("(grown:")) {
            continue;
        }
        let made = options.from_str(text).map_err(|e| crate::mistake(&e));
        match made.and_then(|g: Grown| g.model(&plans, &guises, &mut asked)) {
            Ok(made) => *text = made,
            Err(e) => problems.push(format!("{path}: {e}")),
        }
    }
    let known: BTreeMap<String, String> = files
        .iter()
        .filter(|f| f.0.starts_with("things/") || f.0.starts_with("models/"))
        .cloned()
        .collect();
    let known = RefCell::new(known);
    let mut fits: BTreeSet<&str> = BTreeSet::new();
    for (key, plan) in &plans {
        let path = format!("{}/{key}.ron", Nature::FOLDER);
        let mut add = |made: Result<Files, String>, whose: String| match made {
            Ok(made) => {
                for (name, text) in made {
                    from.insert(name.clone(), whose.clone());
                    // Files that were worked before have it already.
                    let before = known.borrow_mut().insert(name.clone(), text.clone());
                    if before.is_none() {
                        files.push((name, text));
                    }
                }
                true
            }
            Err(e) => {
                problems.push(format!("{whose}: {e}"));
                false
            }
        };
        for n in 0..u16::from(plan.many) {
            let made = plan.species(key, n, &[], &known.borrow(), &mut asked);
            if !add(made, format!("{path} for its species {n}")) {
                break;
            }
        }
        let places = plan.places(key, options).unwrap_or_default();
        for (name, guise) in guises.iter().filter(|g| plan.takes(g.1, &places)) {
            fits.insert(name);
            // Some have a shape of their own as well.
            let rng = Rng::new(0).fork(Guise::FOLDER).fork(key).fork(name);
            let shapes = guises.iter().filter(|g| {
                g.1.way == Way::Shape
                    && !g.1.apart
                    && g.1.place.is_none()
                    && plan.takes(g.1, &places)
            });
            let shapes: Vec<_> = shapes.map(|(n, g)| (n.as_str(), g)).collect();
            let (mut shaped, mut shape) = (rng.fork("shaped"), rng.fork("shape"));
            let mut number = rng.fork("number");
            for _ in 0..guise.many {
                let mut worn = Vec::new();
                if guise.way != Way::Shape && !shapes.is_empty() && shaped.unit() < 0.4 {
                    worn.push(shapes[shape.below(shapes.len())]);
                }
                worn.push((name.as_str(), guise));
                let n = GUISED + (number.unit() * 4000.0) as u16;
                let made = plan.species(key, n, &worn, &known.borrow(), &mut asked);
                if !add(made, format!("{path} for guises/{name}.ron")) {
                    break;
                }
            }
        }
    }
    let words = |c: &[Vec<Words>]| -> BTreeSet<String> {
        c.iter()
            .flatten()
            .flat_map(BTreeMap::keys)
            .cloned()
            .collect()
    };
    let plans = plans
        .iter()
        .map(|(k, p)| (Nature::FOLDER, k, words(&p.choices)));
    let worn = guises
        .iter()
        .map(|(k, g)| (Guise::FOLDER, k, words(&g.choices)));
    for (folder, key, words) in plans.chain(worn) {
        for w in words.difference(&asked) {
            problems.push(format!("{folder}/{key}.ron: nothing asks for \"{w}\""));
        }
    }
    for key in guises.keys().filter(|g| !fits.contains(g.as_str())) {
        problems.push(format!("guises/{key}.ron: it fits no plan"));
    }
}

/// What stands for the `$` of a word that is asked for outside of quotes, while a file is read: a value has to be a
/// value before the word is put in.
const ASKS: &str = "_asks_";

/// The text with each `$` outside of quotes and remarks as something that can be read.
fn readable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut remark) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => remark = false,
            _ if remark => {}
            '\\' if quoted => {
                out.push(c);
                out.extend(chars.next());
                continue;
            }
            '"' => quoted = !quoted,
            '/' if !quoted && chars.peek() == Some(&'/') => remark = true,
            '$' if !quoted => {
                out.push_str(ASKS);
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// A part of a file as it was written.
fn written(raw: &RawValue) -> String {
    raw.get_ron().replace(ASKS, "$")
}

/// All files of a kind that is needed before the others are.
fn read<T: Kind + serde::de::DeserializeOwned>(
    files: &Files,
    options: &ron::Options,
    problems: &mut Vec<String>,
) -> BTreeMap<String, T> {
    let folder = format!("{}/", T::FOLDER);
    let mut out = BTreeMap::new();
    for (path, text) in files.iter().filter(|f| f.0.starts_with(&folder)) {
        match options.from_str(&T::readable(text)) {
            Ok(one) => {
                out.insert(stem(path).to_owned(), one);
            }
            Err(e) => problems.push(format!("{path}:{}", crate::mistake(&e))),
        }
    }
    out
}

impl Grown {
    fn model(
        &self,
        plans: &BTreeMap<String, Nature>,
        guises: &BTreeMap<String, Guise>,
        asked: &mut BTreeSet<String>,
    ) -> Result<String, String> {
        let plan = plans
            .get(&self.grown)
            .ok_or_else(|| format!("no plan is called \"{}\"", self.grown))?;
        let worn: Result<Vec<_>, String> = (self.guises.iter())
            .map(|g| match guises.get_key_value(g) {
                Some((name, guise)) => Ok((name.as_str(), guise)),
                None => Err(format!("no guise is called \"{g}\"")),
            })
            .collect();
        let mut one = plan.one(&self.grown, self.number, 0, &worn?);
        for (name, v) in &self.dials {
            match one.given.iter_mut().find(|d| d.0 == *name) {
                Some(d) => d.1 = *v,
                None => return Err(format!("the plan has no dial \"{name}\"")),
            }
        }
        let own = self
            .words
            .iter()
            .map(|(w, v)| (w.as_str(), v.get_ron().trim()));
        one.words.extend(own);
        let made = plan.model_of(&one, "", asked)?;
        match &self.model {
            Some(own) => over(&made, own.get_ron()),
            None => Ok(made),
        }
    }
}

impl Nature {
    /// The places of its model, by name.
    fn places(&self, stem: &str, options: &ron::Options) -> Result<BTreeSet<String>, String> {
        #[derive(Deserialize)]
        struct Named {
            name: String,
        }
        let one = self.one(stem, 0, 0, &[]);
        let made = self.model_of(&one, "", &mut BTreeSet::new())?;
        let Some((_, places)) = fields(&made)?.into_iter().find(|f| f.0 == "places") else {
            return Ok(BTreeSet::new());
        };
        let places: Vec<Named> = options.from_str(&places).map_err(|e| e.to_string())?;
        Ok(places.into_iter().map(|p| p.name).collect())
    }

    fn takes(&self, guise: &Guise, places: &BTreeSet<String>) -> bool {
        let has = |name: &str| self.dials.iter().any(|d| d.0 == name);
        let tagged = |tag: &String| self.thing.get_ron().contains(&format!("{tag:?}"));
        guise.sort.is_none_or(|s| s == self.sort)
            && !guise.never.iter().any(tagged)
            && guise.place.as_ref().is_none_or(|p| places.contains(p))
            && (guise.way != Way::Shape || guise.dials.iter().all(|d| has(&d.0)))
    }

    /// What one species has of the dials and choices. Another `deal` gives it other words.
    fn one<'a>(
        &'a self,
        stem: &str,
        number: u16,
        deal: usize,
        guises: &[(&'a str, &'a Guise)],
    ) -> One<'a> {
        let rng = Rng::new(0).fork(Self::FOLDER).fork(stem);
        let many = usize::from(self.many).max(1);
        let n = usize::from(number);
        let turned = |name: &str| {
            guises
                .iter()
                .rev()
                .find_map(|g| g.1.dials.iter().find(|d| d.0 == name))
        };
        let given = self.dials.iter().map(|(name, plain)| {
            let own = rng.fork("dial").fork(name);
            let place = dealt(&own, n, many) as f64;
            let at = (place + own.nth(u64::from(number)).unit()) / many as f64;
            let (a, b) = turned(name).map_or(*plain, |d| d.1);
            (name.clone(), a + (b - a) * at as f32)
        });
        let given = given.collect();
        let mut words: BTreeMap<&str, &str> = BTreeMap::new();
        let worn = guises.iter().flat_map(|g| &g.1.choices);
        for (k, list) in self.choices.iter().chain(worn).enumerate() {
            let own = rng.fork("choice").nth(k as u64);
            // The first list keeps its turns, so that species stay as different as they can.
            let place = n + if k == 0 { 0 } else { deal * (k + 1) };
            if let Some(one) = list.get(dealt(&own, place, list.len())) {
                words.extend(one.iter().map(|(w, v)| (w.as_str(), v.get_ron().trim())));
            }
        }
        One {
            number,
            given,
            words,
            guises: guises.to_vec(),
        }
    }

    fn model_of(
        &self,
        one: &One<'_>,
        key: &str,
        asked: &mut BTreeSet<String>,
    ) -> Result<String, String> {
        let mut put = |raw: &RawValue| {
            fill(
                &written(raw),
                key,
                |w| one.words.get(w).map(|v| (*v).to_owned()),
                asked,
            )
        };
        let text = put(&self.model)?;
        let rest = text
            .trim()
            .strip_prefix('(')
            .ok_or("`model` is written in brackets")?;
        let mut first = format!("(strain: ({}, {:?}), ", one.number, one.given);
        let (mut pieces, mut wear) = (Vec::new(), Vec::new());
        for (_, g) in &one.guises {
            if let (Some(place), Some(piece)) = (&g.place, &g.piece) {
                pieces.push(format!("({place:?}, {})", put(piece)?));
            }
            if let Some(w) = &g.wear {
                wear.push(put(w)?);
            }
        }
        if !pieces.is_empty() {
            first += &format!("pieces: [{}], ", pieces.join(", "));
        }
        if !wear.is_empty() {
            first += &format!("wear: [{}], ", wear.join(", "));
        }
        Ok(first + rest)
    }

    /// The model and the thing of one species, by the names of their files.
    fn species(
        &self,
        stem: &str,
        number: u16,
        guises: &[(&str, &Guise)],
        known: &BTreeMap<String, String>,
        asked: &mut BTreeSet<String>,
    ) -> Result<Files, String> {
        // Another deal where the name was taken.
        for deal in 0..64 {
            let one = self.one(stem, number, deal, guises);
            let word = |w: &str| one.words.get(w).map(|v| (*v).to_owned());
            let mut name = fill(&format!("{:?}", self.called), "", word, asked)?;
            for (_, g) in guises {
                let it = small(name.trim_matches('"'));
                let word = |w: &str| if w == "it" { Some(it.clone()) } else { word(w) };
                name = fill(&format!("{:?}", g.called), "", word, asked)?;
            }
            let name = name.trim_matches('"').to_owned();
            let key = slug(&name);
            let word = |w: &str| match w {
                "called" => Some(format!("{name:?}")),
                _ => word(w),
            };
            let mut thing = fill(&written(&self.thing), &key, word, asked)?;
            let mut tags: Vec<&String> = Vec::new();
            for (_, g) in guises {
                if let Some(own) = &g.thing {
                    thing = over(&thing, &fill(&written(own), &key, word, asked)?)?;
                }
                tags.extend(&g.tags);
            }
            let mut first = format!("(nature: {stem:?}, ");
            if !guises.is_empty() {
                let names: Vec<&str> = guises.iter().map(|g| g.0).collect();
                first += &format!("guises: {names:?}, ");
                thing = thing.replacen("tags: [", &format!("tags: [{}", list(&tags)), 1);
            }
            let rest = thing
                .trim()
                .strip_prefix('(')
                .ok_or("`thing` is written in brackets")?;
            let made = vec![
                (
                    format!("models/{key}.ron"),
                    self.model_of(&one, &key, asked)?,
                ),
                (format!("things/{key}.ron"), first + rest),
            ];
            let fresh = |(name, text): &(String, String)| known.get(name).is_none_or(|t| t == text);
            if made.iter().all(fresh) {
                return Ok(made);
            }
        }
        Err(format!("too few names for {} species", self.many))
    }
}

fn list(words: &[&String]) -> String {
    words.iter().map(|w| format!("{w:?}, ")).collect()
}

/// A name within another begins small.
fn small(name: &str) -> String {
    let mut c = name.chars();
    let first = c.next().map(|f| f.to_lowercase().to_string());
    first.unwrap_or_default() + c.as_str()
}

/// The fields of one entry instead of those of another, which keeps the rest.
fn over(base: &str, own: &str) -> Result<String, String> {
    let mut all = fields(base)?;
    for (name, value) in fields(own)? {
        match all.iter_mut().find(|f| f.0 == name) {
            Some(f) => f.1 = value,
            None => all.push((name, value)),
        }
    }
    let all: Vec<String> = all.iter().map(|(n, v)| format!("{n}: {v}")).collect();
    Ok(format!("({})", all.join(", ")))
}

/// What is written in brackets, field by field. Remarks are left out before.
fn fields(text: &str) -> Result<Vec<(String, String)>, String> {
    let inner = text
        .trim()
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'));
    let inner = inner.ok_or("it has to be written in brackets")?;
    let mut out = Vec::new();
    let mut add = |part: &str| match part.split_once(':') {
        Some((name, value)) => {
            out.push((name.trim().to_owned(), value.trim().to_owned()));
            Ok(())
        }
        None if part.trim().is_empty() => Ok(()),
        None => Err(format!("\"{}\" is no field", part.trim())),
    };
    let (mut deep, mut quoted, mut escaped, mut from) = (0, false, false, 0);
    for (i, c) in inner.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '[' | '{' => deep += 1,
            ')' | ']' | '}' => deep -= 1,
            ',' if deep == 0 => {
                add(&inner[from..i])?;
                from = i + 1;
            }
            _ => {}
        }
    }
    add(&inner[from..])?;
    Ok(out)
}

/// Which of `all` the `n`th gets: each of them before any comes again, and another order every time round.
fn dealt(rng: &Rng, n: usize, all: usize) -> usize {
    if all == 0 {
        return 0;
    }
    let mut order: Vec<usize> = (0..all).collect();
    let mut round = rng.nth((n / all) as u64);
    for i in (1..all).rev() {
        order.swap(i, round.below(i + 1));
    }
    order[n % all]
}

fn slug(name: &str) -> String {
    let plain = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            ' '
        }
    };
    let text: String = name.replace('\'', "").chars().map(plain).collect();
    text.split_whitespace().collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use crate::Content;
    use crate::model::Shape;

    const PLAN: &str = r#"(
        name: "Test tree", about: "It tests.", sort: Plant, many: 6,
        dials: [("tall", (1, 2))],
        choices: [
            [{"hue": "Red"}, {"hue": "Green"}, {"hue": "Blue"}],
            [{"bark": "bark"}, {"bark": "moss"}],
            [{"what": "oak"}, {"what": "elm"}],
        ],
        called: "$hue $what",
        thing: (name: $called, tags: ["test-tree"], models: [("~", 1)]),
        model: (kinds: 2, skins: [(ramp: "$bark")], parts: [(skin: 0, shape: Ball("0.2 * tall * roll(0.8, 1.2, 1)"))]),
    )"#;

    fn with(text: &str) -> Result<Content, Vec<String>> {
        Content::embedded_with(&[("natures/test-tree.ron", text)])
    }

    #[test]
    fn a_file_gives_species_that_are_all_unlike_each_other() {
        let content = with(PLAN).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let plan = content.natures.find("test-tree");
        let own: Vec<_> = content
            .things
            .iter()
            .filter(|t| t.2.nature == plan && t.2.guises.is_empty())
            .collect();
        assert_eq!(own.len(), 6);
        let mut names: Vec<_> = own.iter().map(|t| &t.2.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 6, "{names:?}");
        let mut looks: Vec<String> = own
            .iter()
            .flat_map(|t| content.models[t.2.models[0].0].family())
            .map(|m| format!("{:?}", m.parts))
            .collect();
        looks.sort_unstable();
        looks.dedup();
        assert_eq!(looks.len(), 12);
    }

    #[test]
    fn what_is_wrong_with_a_plan_is_told_of_the_plan() {
        let told = |text: &str| with(text).err().unwrap_or_default().join("\n");
        let e = told(&PLAN.replace("\"$bark\"", "\"$brak\""));
        assert!(
            e.contains("natures/test-tree.ron") && e.contains("brak"),
            "{e}"
        );
        let e = told(&PLAN.replace("{\"bark\": \"moss\"}", "{\"bark\": \"mos\"}"));
        assert!(
            e.contains("natures/test-tree.ron") && e.contains("did you mean \"moss\""),
            "{e}"
        );
        let e = told(&PLAN.replace("many: 6", "many: 60"));
        assert!(e.contains("too few names"), "{e}");
    }

    const BENT: &str = r#"(
        name: "Askew", about: "It tests.", way: Shape, tags: ["askew"],
        called: "Askew $it", dials: [("tall", (3, 4))],
    )"#;
    const HATTED: &str = r#"(
        name: "Hatted", about: "It tests.", way: Addition, apart: true, tags: ["hatted"],
        called: "$It in a $what", choices: [[{"what": "hat", "hat": "ember"}, {"what": "cap", "hat": "moss"}]],
        thing: (solid: true), place: Some("test-top"),
        piece: (skins: [(ramp: "$hat")], parts: [(skin: 0, shape: Ball("r * 0.5"))]),
        wear: (rest: ["snow"]),
    )"#;

    #[test]
    fn a_guise_fits_every_plan_that_has_its_dials_or_its_place() {
        let other = PLAN
            .replace("test-tree", "test-bush")
            .replace("oak", "box")
            .replace("elm", "broom");
        let placed = other.replace(
            "parts: [",
            "places: [(name: \"test-top\", at: (0, 0, \"tall\"), size: \"0.1 * tall\")], parts: [",
        );
        let content = Content::embedded_with(&[
            ("natures/test-tree.ron", PLAN),
            ("natures/test-bush.ron", &placed),
            ("guises/askew.ron", BENT),
            ("guises/hatted.ron", HATTED),
        ]);
        let content = content.unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let of = |plan: &str, guise: &str| -> Vec<_> {
            let (plan, guise) = (content.natures.find(plan), content.guises.find(guise));
            let own = content.things.iter().filter(|t| t.2.nature == plan);
            own.filter(|t| t.2.guises.last() == guise.as_ref())
                .map(|t| t.2)
                .collect()
        };
        for plan in ["test-tree", "test-bush"] {
            let askew = of(plan, "askew");
            assert_eq!(askew.len(), 1, "{plan}");
            assert!(askew[0].name.starts_with("Askew "), "{}", askew[0].name);
            assert!(askew[0].tags.iter().any(|t| t.0 == "askew"));
        }
        assert!(of("test-tree", "hatted").is_empty(), "it has no such place");
        let hatted = of("test-bush", "hatted");
        assert_eq!(hatted.len(), 1);
        assert!(
            hatted[0].solid && hatted[0].name.contains(" in a "),
            "{}",
            hatted[0].name
        );
        let model = &content.models[hatted[0].models[0].0];
        assert!(
            model
                .family()
                .all(|m| m.parts.len() == 2 && m.skins.len() == 2)
        );
        assert_eq!(
            Some(model.skins[0].ramp),
            content.ramps.find("snow"),
            "worn"
        );
        assert_ne!(
            Some(model.skins[1].ramp),
            content.ramps.find("snow"),
            "but not what is put on it"
        );
        // One that keeps apart comes only when it is asked for.
        assert!(
            content
                .species("test-tree")
                .all(|t| content.things[t].guises.last() != content.guises.find("hatted").as_ref())
        );
        assert_eq!(content.species("hatted").count(), 1);
    }

    #[test]
    fn a_guise_gives_as_many_species_as_it_says() {
        let many = BENT.replace("way: Shape,", "way: Shape, many: 3,");
        let content =
            Content::embedded_with(&[("natures/test-tree.ron", PLAN), ("guises/askew.ron", &many)]);
        let content = content.unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let plan = content.natures.find("test-tree");
        let own = content.species("askew");
        assert_eq!(own.filter(|t| content.things[*t].nature == plan).count(), 3);
    }

    #[test]
    fn a_model_can_be_one_of_a_plan() {
        let own = r#"(grown: "test-tree", dials: [("tall", 5)], words: {"bark": "ember"}, guises: ["askew"], model: (kinds: 3))"#;
        let read = |own: &str| {
            Content::embedded_with(&[
                ("natures/test-tree.ron", PLAN),
                ("guises/askew.ron", BENT),
                ("models/tree.ron", own),
            ])
        };
        let content = read(own).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let model = &content.models[content.models.find("tree").unwrap()];
        assert_eq!(model.family().count(), 3);
        assert_eq!(Some(model.skins[0].ramp), content.ramps.find("ember"));
        let e = read(&own.replace("(\"tall\"", "(\"tal\""))
            .err()
            .unwrap_or_default()
            .join("\n");
        assert!(
            e.contains("models/tree.ron") && e.contains("no dial \"tal\""),
            "{e}"
        );
    }

    #[test]
    fn a_piece_goes_to_each_of_its_places_and_brings_its_own_skins() {
        let content = Content::embedded_with(&[("models/test-one.ron", r#"(skins: [(ramp: "bark")], views: 1, bones: [(name: "b{i}", times: Some("3"), at: (0, 0, "i"))],
            places: [(name: "bough", bone: "b{i}", times: Some("n2"), size: "0.1 * i"), (name: "foot", size: 1)], lets: [("n2", 2)],
            parts: [(skin: 0, shape: Ball(0.1))],
            pieces: [("bough", (skins: [(ramp: "leaf")], parts: [(skin: 0, shape: Ball("r"))], marks: [(skin: 0, shape: Ball("r"))]))])"#)]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let m = &content.models[content.models.find("test-one").unwrap()];
        assert!(m.faults.is_empty(), "{:?}", m.faults);
        let own: Vec<_> = m.parts[1..].iter().map(|p| (p.skin, p.shape)).collect();
        assert_eq!(own, [(1, Shape::Ball(0.1)), (1, Shape::Ball(0.2))]);
        let on: Vec<_> = m.marks.iter().map(|m| m.on.as_deref()).collect();
        assert_eq!(on, [Some("b1"), Some("b2")]);
        let of = |name: &str| {
            m.bones
                .iter()
                .find(|b| b.name == name)
                .and_then(|b| b.parent.clone())
        };
        assert_eq!(of(&m.parts[2].bone).as_deref(), Some("b2"));
    }

    #[test]
    fn what_is_worn_changes_leaves_and_wood_and_lies_on_top() {
        let content = Content::embedded_with(&[("models/test-one.ron", r#"(skins: [(ramp: "bark", grain: Some(Wood(0.1))), (ramp: "leaf", grain: Some(Leaves(0.1)), glow: 1), (ramp: "moss")], views: 1, local: [0, 1],
            parts: [(skin: 0, shape: Ball(0.5)), (skin: 1, shape: Ball(0.5), at: (0, 0, 1)), (skin: 2, shape: Ball(0.5))],
            wear: [(leaves: ["soot"], dark: true, cover: Some("snow"), size: 0.5)])"#)]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let m = &content.models[content.models.find("test-one").unwrap()];
        let ramps: Vec<_> = m.skins.iter().map(|s| content.ramps.name(s.ramp)).collect();
        assert_eq!(ramps, ["bark", "soot", "moss", "snow"]);
        assert_eq!(
            (m.skins[1].glow, m.size, &m.local[..]),
            (0.0, 0.5, &[0][..])
        );
        assert_eq!(m.parts.len(), 4, "only the leaves are covered");
        assert!(m.parts[3].skin == 3 && m.parts[3].at[2] > 1.0);
    }

    #[test]
    fn what_is_worn_makes_it_sway_further() {
        let content = Content::embedded_with(&[("models/test-one.ron", r#"(skins: [(ramp: "bark")], views: 1, bones: [(name: "top")],
            parts: [(bone: "top", skin: 0, shape: Ball(0.5))], wear: [(size: 0.5, sways: 4)],
            clips: {"idle": (seconds: 1, frames: 4, tracks: [(bone: "top", of: Move, waves: [(amount: (0.1, 0, 0))])])})"#)]).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let m = &content.models[content.models.find("test-one").unwrap()];
        assert!((m.clips["idle"].tracks[0].waves[0].amount[0] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn working_files_twice_changes_nothing() {
        let once = Content::worked(&Content::embedded_files()).unwrap();
        assert_eq!(Content::worked(&once).unwrap(), once);
    }
}
