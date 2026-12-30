//! Words that creatures are chosen by. A country, a theme and a creature itself say words, and what goes with a creature
//! asks for some: see [`Fit`]. A word that only one side knows changes nothing and is never noticed, so it is an error.

use crate::creature::Fit;
use crate::formula::Word;
use crate::{Content, Kind, Set, Tag, magic};
use std::collections::BTreeSet;

/// What the program says of a creature by itself: its rank, how strong it is, and where it is.
const SAID: [&str; 15] = [
    "hero", "folk", "critter", "enemy", "miniboss", "boss", "champion", "foe", "dire", "water",
    "high", "sky", "wades", "below", "pet",
];

/// Who asks for a word, as the file it is in.
type Asks<'a> = Vec<(String, &'a Fit)>;

fn ask<'a, T: Kind, I: IntoIterator<Item = &'a Fit>>(
    set: &'a Set<T>,
    fits: impl Fn(&'a T) -> I,
    out: &mut Asks<'a>,
) {
    for (_, name, entry) in set.iter() {
        let file = format!("{}/{name}.ron", T::FOLDER);
        out.extend(fits(entry).into_iter().map(|f| (file.clone(), f)));
    }
}

impl Content {
    /// Everything that is chosen by the words of a creature.
    fn fits(&self) -> Asks<'_> {
        let mut out = Vec::new();
        ask(
            &self.plans,
            |p| {
                let shams = p.things.iter().map(|s| &s.fit);
                shams
                    .chain([&p.fit])
                    .chain(p.above.as_ref().map(|a| &a.fit))
            },
            &mut out,
        );
        ask(&self.ways, |e| [&e.fit], &mut out);
        ask(&self.features, |e| [&e.fit], &mut out);
        ask(&self.details, |e| [&e.fit], &mut out);
        ask(&self.coats, |e| [&e.fit], &mut out);
        ask(&self.hides, |e| [&e.fit], &mut out);
        ask(&self.gaits, |e| [&e.fit], &mut out);
        ask(&self.acts, |e| [&e.fit], &mut out);
        ask(&self.attacks, |e| [&e.fit], &mut out);
        ask(&self.variants, |e| [&e.fit], &mut out);
        ask(&self.kits, |e| [&e.fit], &mut out);
        ask(&self.breeds, |e| [&e.fit], &mut out);
        ask(&self.showdowns, |e| [&e.fit], &mut out);
        ask(
            &self.habits,
            |e| [&e.fit].into_iter().chain(&e.prey),
            &mut out,
        );
        ask(&self.clusters, |e| &e.traces, &mut out);
        out
    }

    /// All words that some creature somewhere may have.
    fn said(&self) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = SAID.map(str::to_owned).into();
        let mut tags = |all: &[Tag]| out.extend(all.iter().map(|t| t.0.clone()));
        self.biomes.iter().for_each(|(.., e)| tags(&e.tags));
        self.materials.iter().for_each(|(.., e)| tags(&e.tags));
        self.places.iter().for_each(|(.., e)| tags(&e.tags));
        out.extend(self.themes.iter().flat_map(|(.., e)| e.foes.clone()));
        out.extend(self.scenes.iter().flat_map(|(.., e)| e.foes.clone()));
        out.extend(self.ideas.iter().flat_map(|(.., e)| e.foes.clone()));
        out.extend(self.tiers.iter().map(|t| t.1.to_owned()));
        if !self.magics.is_empty() {
            out.insert("spellbound".to_owned());
        }
        out.extend(self.magics.iter().map(|(m, ..)| magic::land_word(self, m)));

        for (_, name, way) in self.ways.iter() {
            out.extend([name.to_owned(), way.temper.word().to_owned()]);
        }
        let moves = self.gaits.iter().map(|(.., g)| g.moves.word().to_owned());
        out.extend(moves);
        let mut words = |all: &[Word]| out.extend(all.iter().map(|w| w.text.clone()));
        for (.., p) in self.plans.iter() {
            words(&p.words);
            p.above.iter().for_each(|a| words(&a.words));
        }
        self.ways.iter().for_each(|(.., e)| words(&e.words));
        self.features.iter().for_each(|(.., e)| words(&e.words));
        self.coats.iter().for_each(|(.., e)| words(&e.words));
        self.hides.iter().for_each(|(.., e)| words(&e.words));
        self.gaits.iter().for_each(|(.., e)| words(&e.words));
        self.kits.iter().for_each(|(.., e)| words(&e.words));
        self.breeds.iter().for_each(|(.., e)| words(&e.words));
        self.showdowns.iter().for_each(|(.., e)| words(&e.words));
        self.attacks.iter().for_each(|(.., e)| words(&e.words));
        out
    }

    /// What is asked of creatures that none can be, and what a place asks of its foes that means nothing to any: the
    /// file, and what is wrong with it.
    pub(crate) fn unanswered(&self) -> Vec<(String, String)> {
        let (said, fits) = (self.said(), self.fits());
        let mut out = Vec::new();
        let mut asked = BTreeSet::new();
        for (file, fit) in &fits {
            let suits = fit.suits.iter().map(|s| &s.0);
            let always = fit.only.iter().chain(&fit.needs).chain(&fit.never);
            for word in suits.chain(always) {
                asked.insert(word.text.as_str());
                if !said.contains(&word.text) {
                    let why = format!("no creature is ever \"{}\"", word.text);
                    out.push((file.clone(), why));
                }
            }
        }
        let themes = self.themes.iter().map(|(_, n, t)| ("themes", n, &t.foes));
        let ideas = self.ideas.iter().map(|(_, n, i)| ("ideas", n, &i.foes));
        for (folder, name, foes) in themes.chain(ideas) {
            for word in foes.iter().filter(|w| !asked.contains(w.as_str())) {
                let why = format!("foes that are \"{word}\" are like all others");
                out.push((format!("{folder}/{name}.ron"), why));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}
