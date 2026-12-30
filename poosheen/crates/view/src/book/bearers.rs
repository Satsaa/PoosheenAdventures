//! What there is to see of an entry, if need be on whoever has it: the creatures that live so or strike so, the items
//! made with it, the corner of the world where it stands, the people whose work it is. It goes by what the world and
//! the content say of one another, so that a new file, and a new folder, is shown without a word here.

use super::census::Spot;
use super::picture::Source;
use super::{Book, Of, Page, capital, words};
use crate::Mover;
use content::pages::Node;
use content::{Blockage, Content, Growth, Kind, Model, Ref};
use core_::{Form, Tri};
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::sync::Arc;

/// So many are shown side by side, where not all are its own.
const MANY: usize = 8;
/// With fewer than so many in this world, others are grown beside them.
const FEW: usize = 3;
/// Creatures grown to find some that have it: where there is one already, and where there is none.
const TRIES: (usize, usize) = (12, 60);
/// Creatures grown with a coat that nobody wears, to find one in the colours asked for.
const DYED: usize = 12;
/// Corners of the world, where it is not the entry itself that is there.
const CORNERS: usize = 6;
/// How many files there may be between an entry and what shows it: a leap, the ability to do it, the boots.
const FAR: usize = 3;
/// Entries whose looks are kept, as they are asked for again with every small picture.
const KEPT: usize = 16;

/// Fields that say what the entry itself looks like.
const WORN: [&str; 4] = ["looks", "wears", "mood", "breed"];
/// Folders that others only may draw on, so that nobody can say where one of them was used.
const MAYBE: [&str; 1] = ["rules"];
/// Fields of what an entry keeps away from.
const SHUNS: &str = "never";
/// Fields of what helps against an entry, which has none of it itself.
const AGAINST: [&str; 4] = ["needs", "opens", "weakness", "on"];
/// Fields with words by which an entry is told in a world.
const TOLD_BY: [&str; 2] = ["seen", "on"];
/// Folders of what whole creatures are grown from. Their looks are such creatures.
const BODIES: [&str; 2] = ["plans", "breeds"];
/// What people do, which they are named after.
pub(super) const WORK: [&str; 2] = ["trades", "figures"];

#[derive(Clone)]
pub(super) struct Look {
    pub name: String,
    /// The entry it is.
    pub to: Option<usize>,
    pub source: Source,
    /// What it does to show what it is shown for. Empty for whatever it does first.
    pub clip: String,
    /// Where in the world this very one is, if that is known better than from its entry.
    pub at: Vec<Spot>,
}

/// Who is shown.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Shown {
    /// The entry itself.
    #[default]
    Own,
    Living,
    Grown,
    Items,
    Samples,
    People,
    Worn,
    There,
    Told,
    Users,
    Against,
    Parts,
}

impl Shown {
    /// What to know when looking at them.
    pub const fn note(self) -> &'static str {
        match self {
            Self::Own | Self::There | Self::Worn | Self::People => "",
            Self::Living => "Seen on those who have it. The ones with a page live in this world.",
            Self::Grown => "Nobody in this world has it. These could, in another.",
            Self::Items => "Seen on what is made with it.",
            Self::Samples => "No item there is has it. This is how it would look.",
            Self::Told => "Places like it in this world.",
            Self::Users => "Seen on what has it.",
            Self::Against => "Seen on what it is good for.",
            Self::Parts => "None is known in this world. This is what goes into it.",
        }
    }
}

#[derive(Default)]
pub(super) struct Looks {
    pub all: Vec<Look>,
    pub from: Shown,
}

/// Which entries a file speaks of, and how.
#[derive(Default)]
pub(super) struct Ties {
    /// What it has or is made of.
    pub has: BTreeSet<usize>,
    /// What helps against it.
    pub against: BTreeSet<usize>,
    /// What it looks like.
    pub worn: BTreeSet<usize>,
}

impl Ties {
    pub fn add(&mut self, path: &[&str], to: usize) {
        if path.iter().any(|p| p.starts_with(SHUNS)) {
            return;
        }
        if path.iter().any(|p| AGAINST.contains(p)) {
            self.against.insert(to);
            return;
        }
        self.has.insert(to);
        if path.last().is_some_and(|p| WORN.contains(p)) {
            self.worn.insert(to);
        }
    }
}

/// What a file says of itself before anything else, where it has no field for that.
pub(super) fn preface(text: &str) -> String {
    let lines = text.lines().map_while(|l| l.strip_prefix("//"));
    let said: Vec<&str> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
    let said = said.join(" ");
    // One that speaks to who writes such files.
    if said.contains(['`', '$', '{', '[']) {
        String::new()
    } else {
        said
    }
}

/// All texts of fields of a name, however deep.
fn texts<'a>(node: &'a Node, field: &str, out: &mut Vec<&'a str>) {
    match node {
        Node::Fields(all) => {
            for (name, n) in all {
                if name == field {
                    out.extend(n.text());
                }
                texts(n, field, out);
            }
        }
        Node::List(all) | Node::Row(all) => all.iter().for_each(|n| texts(n, field, out)),
        Node::Pairs(all) => all.iter().for_each(|(_, n)| texts(n, field, out)),
        Node::Named(_, n) => texts(n, field, out),
        Node::Word(_) | Node::Text(..) => {}
    }
}

fn model(m: Model, light: Option<content::Light>, mover: Mover) -> Source {
    Source::Model {
        mover,
        model: Arc::new(m),
        light,
        tags: Vec::new(),
    }
}

/// A creature in a clip, or what it lets fly.
fn body(c: &life::Creature, clip: String, to: Option<usize>) -> Look {
    let shot = c.strikes.iter().find_map(|s| s.shot.as_ref());
    let (source, clip) = match shot.filter(|_| clip == "shot") {
        Some(shot) => (model(shot.clone(), None, Mover::Works), String::new()),
        None => (model(c.model.clone(), c.light, Mover::acts(c.rank)), clip),
    };
    Look {
        name: capital(&c.name),
        to,
        source,
        clip,
        at: Vec::new(),
    }
}

/// One of the looks of an entry itself.
fn itself(name: String, source: Source, at: Vec<Spot>) -> Look {
    Look {
        name,
        to: None,
        source,
        clip: String::new(),
        at,
    }
}

/// The hour that best shows what comes and goes: the middle of all the time it may be there, or noon for what may come
/// at any hour.
fn best_hour(starts: (f32, f32), lasts: (f32, f32)) -> f32 {
    let (from, to) = (starts.0, starts.1 + lasts.1);
    if to - from >= 24.0 {
        12.0
    } else {
        f32::midpoint(from, to).rem_euclid(24.0)
    }
}

impl Book {
    /// What there is to see of an entry. Stops looking for others that have it when there are so many.
    pub(super) fn looks_of(&mut self, i: usize, many: usize) -> Arc<Looks> {
        let known = self.kept.iter().find(|k| k.0 == i && k.1 >= many);
        if let Some(known) = known {
            return known.2.clone();
        }
        let looks = Arc::new(self.look_for(i, many));
        self.kept.retain(|k| k.0 != i);
        if self.kept.len() >= KEPT {
            // A list asks for one look of each only once, so those go before all looks of a page.
            let once = self.kept.iter().position(|k| k.1 == 1);
            self.kept.remove(once.unwrap_or(0));
        }
        self.kept.push((i, many, looks.clone()));
        looks
    }

    /// All that are shown of an entry.
    pub(super) fn all_looks(&mut self, i: usize) -> Arc<Looks> {
        self.looks_of(i, MANY)
    }

    fn look_for(&mut self, i: usize, many: usize) -> Looks {
        let all = self.own(i);
        if !all.is_empty() {
            let from = match self.entries[i].of {
                Of::File(p) if BODIES.contains(&self.pages[p].folder) => {
                    let known = self.owners(self.pages[p].folder, self.pages[p].index).0;
                    let linked = all.iter().any(|l| l.to.is_some());
                    if linked || !known.is_empty() {
                        Shown::Living
                    } else {
                        Shown::Grown
                    }
                }
                _ => Shown::Own,
            };
            return Looks { all, from };
        }
        let Of::File(p) = self.entries[i].of else {
            return Looks {
                all: self.standing(i, many),
                from: Shown::There,
            };
        };
        let (folder, index) = (self.pages[p].folder, self.pages[p].index);
        if MAYBE.contains(&folder) {
            return Looks::default();
        }
        let mut living = self.living(folder, index, many);
        if !living.iter().any(|l| self.leads(l)) {
            // Rather an item that is here than a creature that is not.
            let all = self.made_with(folder, index, many);
            if all.first().is_some_and(|l| self.leads(l)) {
                return Looks {
                    all,
                    from: Shown::Items,
                };
            }
        }
        let from = if living.is_empty() {
            Shown::Grown
        } else {
            Shown::Living
        };
        if living.len() < FEW.min(many) {
            let tries = if living.is_empty() { TRIES.1 } else { TRIES.0 };
            let more = self.grown(i, FEW.min(many), tries);
            let new = |l: &Look| !living.iter().any(|o| o.name == l.name);
            let more: Vec<Look> = more.into_iter().filter(new).collect();
            living.extend(more);
        }
        if !living.is_empty() {
            return Looks { all: living, from };
        }
        // Whatever has a place in a world and none in this one is not to be seen where others are.
        let parts = [Growth::FOLDER, Blockage::FOLDER].contains(&folder);
        let absent = parts && self.found[i].spots.is_empty() || self.counted(i) == Some(0);
        for from in [
            Shown::Items,
            Shown::Samples,
            Shown::People,
            Shown::There,
            Shown::Worn,
            Shown::Told,
            Shown::Users,
            Shown::Against,
            Shown::Parts,
        ] {
            let mut all = match from {
                Shown::Items => self.made_with(folder, index, many),
                Shown::Samples => self.samples(folder, index, many),
                Shown::People => self.workers(i, many),
                Shown::There => self.standing(i, many),
                Shown::Worn if !absent => self.worn(p, many),
                Shown::Told => self.told_by(p, many),
                Shown::Users => self.users(i, many, false, absent),
                Shown::Against if !absent => self.users(i, many, true, false),
                Shown::Parts if absent => self.parts(p, many),
                _ => Vec::new(),
            };
            if !all.is_empty() {
                // Of what is there itself, every place is one to go to.
                if from != Shown::There {
                    all.truncate(many);
                }
                return Looks { all, from };
            }
        }
        Looks::default()
    }

    /// Whether there is somewhere to go to for a look.
    fn leads(&self, look: &Look) -> bool {
        let there = |to: usize| {
            matches!(self.entries[to].of, Of::Person(_)) || !self.found[to].spots.is_empty()
        };
        !look.at.is_empty() || look.to.is_some_and(there)
    }

    /// Looks that are its own.
    fn own(&mut self, i: usize) -> Vec<Look> {
        match self.entries[i].of.clone() {
            Of::File(p) => {
                let (folder, index) = (self.pages[p].folder, self.pages[p].index);
                let lit = (folder == "moods").then(|| self.lit(i, Ref::new(index)));
                if let Some((lit, at)) = lit.flatten() {
                    return vec![itself(String::new(), lit, at)];
                }
                let page = |t| {
                    let id = format!("things/{}", self.content.things.name(t));
                    self.ids.get(&id).copied()
                };
                let here = |t| page(t).is_some_and(|i| self.found[i].count > 0);
                let things = self.looks.things_of(folder, index, &here);
                if !things.is_empty() {
                    let look = |(t, n, s)| Look {
                        to: page(t),
                        ..itself(n, s, Vec::new())
                    };
                    return things.into_iter().map(look).collect();
                }
                let mut all = if BODIES.contains(&folder) {
                    self.living(folder, index, MANY)
                } else {
                    Vec::new()
                };
                // Of whoever lives here there may be enough. Those that could fill up what is left.
                let left = match all.len() {
                    0 => usize::MAX,
                    n => MANY - n,
                };
                if left > 0 {
                    let own = self.looks.of_file(folder, index).into_iter().take(left);
                    all.extend(own.map(|(n, s)| itself(n, s, Vec::new())));
                }
                all
            }
            Of::Creature(s) => {
                let members = self.species[s].members.clone();
                let all = self.looks.of_grown(&members, &self.world);
                // After its members come the forms of the first.
                let who = members.iter().chain(std::iter::repeat(&members[0]));
                let all = all.into_iter().zip(who);
                all.map(|((n, s), who)| itself(n, s, self.spots_of(i, *who)))
                    .collect()
            }
            Of::Person(who) => {
                let placed = self.people.get(&who).map(|p| p.1.clone());
                placed
                    .and_then(|p| self.looks.of_placed(&p, &self.world))
                    .into_iter()
                    .map(|(n, s)| itself(n, s, Vec::new()))
                    .collect()
            }
            Of::Mark(m) => {
                let m = &self.guide.marks[m];
                let inside = m.door.is_some();
                let spots = [
                    Some((if inside { "Inside" } else { "" }, m.at)),
                    m.door.map(|d| ("Outside", d)),
                ];
                let spots = spots.into_iter().flatten();
                spots
                    .filter_map(|(n, at)| {
                        let source = self.looks.of_spot(&self.world, at)?;
                        Some(itself(n.into(), source, vec![(at.0, at.1, None)]))
                    })
                    .collect()
            }
            Of::Region(..) => Vec::new(),
        }
    }

    /// Where one member of a kind of creatures is, by its number among all that were grown.
    fn spots_of(&self, i: usize, who: usize) -> Vec<Spot> {
        let is = |s: &Spot| {
            let things = &self.world.areas[s.0 as usize].things;
            let thing = s.2.and_then(|t| things.get(t as usize));
            thing.and_then(|t| self.content.grown_of(t.thing)) == Some(who)
        };
        let all = self.found[i].spots.iter().copied();
        all.filter(is).collect()
    }

    /// Creatures and people of this world that have it, those of unlike bodies first.
    fn living(&mut self, folder: &'static str, index: u16, many: usize) -> Vec<Look> {
        let content = self.content.clone();
        let mut found = Vec::new();
        for s in 0..self.species.len() {
            let Some(c) = self.creature(s) else { continue };
            if let Some(clip) = self.has(s, &c, (folder, index), &content) {
                found.push((s, c, clip));
            }
        }
        // Some wait on no map until something calls them. They come last, as nobody can go to them.
        let (here, waiting): (Vec<_>, Vec<_>) = found
            .into_iter()
            .partition(|(s, ..)| self.there(*s).is_some());
        let mut plans = BTreeSet::new();
        let (first, more): (Vec<_>, Vec<_>) = here.into_iter().partition(|(s, ..)| {
            let g = &self.world.grown[self.species[*s].members[0]];
            plans.insert(g.plan)
        });
        let look =
            |(s, c, clip): (usize, Arc<life::Creature>, String)| body(&c, clip, self.there(s));
        let here = first.into_iter().chain(more).take(many);
        let mut all: Vec<Look> = here.map(look).collect();
        let waiting: Vec<Look> = waiting.into_iter().take(many).map(look).collect();
        all.extend(self.people_with(folder, index, many - all.len()));
        all.extend(waiting);
        all.truncate(many);
        all
    }

    /// People who have it.
    fn people_with(&mut self, folder: &str, index: u16, many: usize) -> Vec<Look> {
        let mut out = Vec::new();
        // They live by their work, not by habits.
        if folder == content::habit::Habit::FOLDER {
            return out;
        }
        for i in 0..self.entries.len() {
            if out.len() >= many {
                break;
            }
            let Of::Person(who) = self.entries[i].of else {
                continue;
            };
            let Some(c) = self.somebody(who) else {
                continue;
            };
            if let Some(clip) = c.shows(folder, index, &self.content) {
                out.push(Look {
                    name: self.entries[i].name.clone(),
                    ..body(&c, clip, Some(i))
                });
            }
        }
        out
    }

    /// What a person is as a creature, if they were grown as one.
    fn somebody(&mut self, who: u64) -> Option<Arc<life::Creature>> {
        let n = self.content.grown_of(self.people.get(&who)?.1.thing)?;
        let g = self.world.grown.get(n)?;
        let grown = || life::creature(g, &self.content).map(Arc::new);
        self.folk.entry(n).or_insert_with(grown).clone()
    }

    /// The clip a species of this world shows it in, if it has it.
    fn has(
        &self,
        s: usize,
        c: &life::Creature,
        (folder, index): (&str, u16),
        content: &Content,
    ) -> Option<String> {
        let clip = c.shows(folder, index, content)?;
        // What it does all day also hangs on where it lives.
        if folder == content::habit::Habit::FOLDER
            && let Some((a, at, _)) = self.page_of(s).and_then(|i| self.found[i].spots.first())
        {
            let area = &self.world.areas[*a as usize];
            let below = area.dim.is_some();
            let cell = area.cell(*at, Tri::at(0.5, 0.5));
            let wades = cell.is_some_and(|c| matches!(c.form, Form::Liquid { .. }));
            let never = &content.fit_of(folder, index)?.never;
            let shuns = |word: &str| never.iter().any(|w| *w.text == *word);
            if below && shuns("below") || wades && shuns("wades") {
                return None;
            }
        }
        Some(clip)
    }

    /// The pages of the creatures of this world that have it, and how many sorts of creatures there are in all. Only
    /// of those that were grown already.
    pub(super) fn owners(&self, folder: &str, index: u16) -> (Vec<usize>, usize) {
        let mut own = Vec::new();
        for (s, species) in self.species.iter().enumerate() {
            let Some(c) = &species.creature else { continue };
            if self.has(s, c, (folder, index), &self.content).is_some() {
                own.extend(self.page_of(s));
            }
        }
        (own, self.species.len())
    }

    fn page_of(&self, s: usize) -> Option<usize> {
        let first = self.species[s].members[0];
        self.ids.get(&format!("creature/{first}")).copied()
    }

    /// The page of a species of which one stands somewhere in this world.
    fn there(&self, s: usize) -> Option<usize> {
        let stands = |i: &usize| !self.found[*i].spots.is_empty();
        self.page_of(s).filter(stands)
    }

    /// Creatures that could have it.
    fn grown(&self, i: usize, many: usize, tries: usize) -> Vec<Look> {
        let Of::File(p) = self.entries[i].of else {
            return Vec::new();
        };
        let entry = (self.pages[p].folder, self.pages[p].index);
        // Only what creatures are made with.
        let mut known = self.species.iter().filter_map(|s| s.creature.as_ref());
        let of_bodies = self.content.fit_of(entry.0, entry.1).is_some()
            || known.any(|c| c.from.iter().any(|f| f.folder == entry.0));
        if !of_bodies {
            return Vec::new();
        }
        let named = self.named.get(&i).into_iter().flatten();
        let with: Vec<life::Entry> = named
            .map(|n| (self.pages[*n].folder, self.pages[*n].index))
            .collect();
        let all = life::examples(entry, &with, many, tries, &self.content);
        all.iter()
            .filter_map(|c| Some(body(c, c.shows(entry.0, entry.1, &self.content)?, None)))
            .collect()
    }

    /// Items made with it, those of this world first.
    pub(super) fn items_with(&self, folder: &'static str, index: u16) -> Vec<(usize, Ref<Model>)> {
        let mut all: Vec<_> = (self.content.things.iter())
            .filter_map(|(_, name, t)| {
                let make = t.item.as_ref()?.make.as_ref()?;
                let look = make.of.iter().find(|m| m.1.contains(&(folder, index)))?.0;
                Some((*self.ids.get(&format!("things/{name}"))?, look))
            })
            .collect();
        all.sort_by_key(|(i, _)| Reverse(self.found[*i].count));
        all
    }

    fn made_with(&self, folder: &'static str, index: u16, many: usize) -> Vec<Look> {
        let all = self.items_with(folder, index).into_iter().take(many);
        all.map(|(i, look)| Look {
            name: self.entries[i].name.clone(),
            to: Some(i),
            source: model(self.content.models[look].clone(), None, Mover::Works),
            clip: String::new(),
            at: Vec::new(),
        })
        .collect()
    }

    fn samples(&self, folder: &str, index: u16, many: usize) -> Vec<Look> {
        let all = self.content.samples(folder, index, many.min(FEW));
        all.into_iter()
            .map(|(craft, m)| Look {
                name: capital(&words::plain(self.content.crafts.name(craft))),
                to: None,
                source: model(m, None, Mover::Works),
                clip: String::new(),
                at: Vec::new(),
            })
            .collect()
    }

    /// Whether somebody's work, or who they are, is what the page is about.
    pub(super) fn works(&self, person: usize, page: usize) -> bool {
        let (e, own) = (&self.entries[person], &self.entries[page]);
        let folder = own.id.split('/').next().unwrap_or_default();
        WORK.contains(&folder) && (e.name == own.name || e.tags.contains(&own.name.to_lowercase()))
    }

    /// The people of this world whose work it is.
    pub(super) fn at_work(&self, page: usize) -> Vec<usize> {
        let all = self.entries.iter().enumerate();
        let people = all.filter(|(_, e)| matches!(e.of, Of::Person(_)));
        people
            .map(|(n, _)| n)
            .filter(|n| self.works(*n, page))
            .collect()
    }

    /// People at their work.
    fn workers(&mut self, i: usize, many: usize) -> Vec<Look> {
        let Of::File(p) = self.entries[i].of else {
            return Vec::new();
        };
        let mut does = Vec::new();
        texts(&self.pages[p].node, "acts", &mut does);
        let does: Vec<String> = does.into_iter().map(str::to_owned).collect();
        let mut out = Vec::new();
        for n in self.at_work(i) {
            if out.len() >= many {
                break;
            }
            let Some(mut look) = self.own(n).into_iter().next() else {
                continue;
            };
            let clips = look.source.clips();
            let own = does.iter().find(|d| clips.contains(d));
            look.clip = own.cloned().unwrap_or_default();
            look.name.clone_from(&self.entries[n].name);
            look.to = Some(n);
            out.push(look);
        }
        out
    }

    /// Corners of the world where it is: all of them on its own page.
    fn standing(&self, i: usize, many: usize) -> Vec<Look> {
        let spots = &self.found[i].spots;
        let many = if many < MANY { many } else { spots.len() };
        let mut all = self.corners(spots.iter().take(many));
        for look in &mut all {
            look.to = look.to.filter(|to| *to != i);
        }
        all
    }

    /// The world around these spots, each called by the place it is in.
    fn corners<'a>(&self, spots: impl Iterator<Item = &'a Spot>) -> Vec<Look> {
        spots
            .filter_map(|at| {
                let home = self.homes(at.0, at.1).last();
                Some(Look {
                    name: home.map_or_else(String::new, |h| self.entries[h].name.clone()),
                    to: home,
                    source: self.looks.of_spot(&self.world, (at.0, at.1))?,
                    clip: String::new(),
                    at: vec![*at],
                })
            })
            .collect()
    }

    /// What its file says it looks like, one of each.
    fn worn(&mut self, p: usize, many: usize) -> Vec<Look> {
        let all: Vec<usize> = self.pages[p].ties.worn.iter().copied().collect();
        let mut out = Vec::new();
        for e in all.into_iter().take(many) {
            let looks = self.looks_of(e, 1);
            out.extend(looks.all.first().cloned().map(|l| Look {
                name: self.entries[e].name.clone(),
                to: Some(e),
                ..l
            }));
        }
        out
    }

    /// Where in the world there is what its file tells it by.
    fn told_by(&self, p: usize, many: usize) -> Vec<Look> {
        let page = &self.pages[p];
        if self.content.fit_of(page.folder, page.index).is_some() {
            return Vec::new();
        }
        let told = TOLD_BY.iter().find_map(|f| page.node.field(f));
        let Some(Node::List(told)) = told else {
            return Vec::new();
        };
        let mut told: Vec<Vec<&str>> = (told.iter().filter_map(Node::text))
            .map(|t| t.split(' ').collect())
            .collect();
        told.sort_by_key(|t| Reverse(t.len()));
        for words in told {
            let mut spots: Vec<Spot> = Vec::new();
            for m in &self.guide.marks {
                let name = m.name.to_lowercase();
                let own: Vec<&str> = name.split(' ').chain([m.sort.name()]).collect();
                if words.iter().all(|w| own.contains(w)) {
                    let at = m.door.unwrap_or(m.at);
                    spots.push((at.0, at.1, None));
                }
            }
            for (i, e) in self.entries.iter().enumerate() {
                let Some(first) = self.found[i].spots.first() else {
                    continue;
                };
                if words.iter().all(|w| e.tags.iter().any(|t| t == w)) {
                    spots.push(*first);
                }
            }
            let step = spots.len().div_ceil(many.clamp(1, CORNERS)).max(1);
            let there = self.corners(spots.iter().step_by(step));
            if !there.is_empty() {
                return there;
            }
        }
        Vec::new()
    }

    /// What there is to see of somebody who has something.
    fn bears(&mut self, u: usize) -> Vec<Look> {
        let mut all = self.own(u);
        if all.is_empty() {
            let Of::File(p) = self.entries[u].of else {
                return all;
            };
            let (folder, index) = (self.pages[p].folder, self.pages[p].index);
            all = self.living(folder, index, 2);
            if all.is_empty() {
                all = self.standing(u, 1);
            }
            return all;
        }
        // A model is known by the thing it is of.
        let of_model = self.entries[u].id.starts_with("models/");
        let things = |t: &usize| of_model && self.pages[*t].folder == "things";
        let thing = self.users_of(u, false).filter(things);
        let to = thing.max_by_key(|t| self.found[*t].count).unwrap_or(u);
        // Those that live here have pages of their own.
        for look in all.iter_mut().filter(|l| l.to.is_none()) {
            look.name.clone_from(&self.entries[to].name);
            look.to = Some(to);
        }
        all
    }

    fn users_of(&self, i: usize, against: bool) -> impl Iterator<Item = usize> + '_ {
        let all = self.named.get(&i).into_iter().flatten().copied();
        all.filter(move |n| {
            let ties = &self.pages[*n].ties;
            if against {
                ties.against.contains(&i)
            } else {
                ties.has.contains(&i)
            }
        })
    }

    /// What has it, or has what has it: only the nearest that are to be seen.
    fn users(&mut self, i: usize, many: usize, against: bool, things: bool) -> Vec<Look> {
        let ramp = match self.entries[i].of {
            Of::File(p) if self.pages[p].folder == "ramps" => Some(self.pages[p].index),
            _ => None,
        };
        let mut met = BTreeSet::from([i]);
        let mut from = vec![i];
        for step in 0..FAR {
            let mut users: Vec<usize> = Vec::new();
            for f in &from {
                let near = self.users_of(*f, against && step == 0);
                users.extend(near.filter(|u| met.insert(*u)));
            }
            if things {
                users.retain(|u| self.pages[*u].folder == "things");
            }
            users.sort_by_cached_key(|u| {
                let around = self.users_of(*u, false).map(|t| self.found[t].count);
                let count = around.max().unwrap_or(0).max(self.found[*u].count);
                (self.pages[*u].folder != "things", Reverse(count))
            });
            let mut out: Vec<Look> = Vec::new();
            from.clear();
            for u in users.iter().copied() {
                let here = out.iter().filter(|l| self.leads(l)).count();
                if here >= many || out.len() >= MANY {
                    break;
                }
                let all = self.bears(u);
                if all.is_empty() {
                    from.push(u);
                }
                let shows = |l: &Look| ramp.is_none_or(|r| l.source.dyed(r));
                let look = all.into_iter().find(shows);
                out.extend(look.filter(|l| !out.iter().any(|o| o.to == l.to && o.name == l.name)));
            }
            if let Some(ramp) = ramp
                && out.is_empty()
            {
                // Nobody here is of these colours, but somebody could be.
                let grown = users.iter().map(|u| self.grown(*u, DYED, DYED * 2));
                let look = grown.flatten().find(|l| l.source.dyed(ramp));
                out.extend(look);
            }
            if !out.is_empty() {
                out.sort_by_key(|l| !self.leads(l));
                return out;
            }
        }
        Vec::new()
    }

    /// What it would be made of.
    fn parts(&mut self, p: usize, many: usize) -> Vec<Look> {
        /// Neither is a part of anything by itself.
        const LOOSE: [&str; 3] = ["ramps", "particles", "moods"];
        let page = &self.pages[p];
        let all: Vec<usize> = if page.folder == Growth::FOLDER {
            // Not what it grows by, and also what it only names by a tag.
            let growth = &self.content.growths[Ref::new(page.index)];
            let things = growth.could(&self.content).into_iter();
            things
                .map(|t| format!("things/{}", self.content.things.name(t)))
                .filter_map(|id| self.ids.get(&id).copied())
                .collect()
        } else {
            page.ties.has.iter().copied().collect()
        };
        let mut out = Vec::new();
        for e in all {
            if out.len() >= many {
                break;
            }
            if matches!(self.entries[e].of, Of::File(p) if LOOSE.contains(&self.pages[p].folder)) {
                continue;
            }
            out.extend(self.own(e).into_iter().next().map(|l| Look {
                name: self.entries[e].name.clone(),
                to: Some(e),
                ..l
            }));
        }
        out
    }

    /// A corner of the world in the light of a mood: a place that has it, and where that is, or any under the same sky.
    fn lit(&self, i: usize, mood: Ref<content::Mood>) -> Option<(Source, Vec<Spot>)> {
        use content::mood::Over;
        let users: Vec<usize> = self.users_of(i, false).collect();
        let own = users.iter().find_map(|u| self.found[*u].spots.first());
        let over = self.content.moods[mood].over;
        let below = matches!(over, Over::Under | Over::Within);
        let marks = &self.guide.marks;
        let any = marks.iter().find(|k| k.door.is_some() == below);
        let at = own.map(|s| (s.0, s.1)).or_else(|| Some(any?.at))?;
        let comes = users.iter().find(|u| self.pages[**u].folder == "events");
        let hour = comes.map_or(12.0, |e| {
            let event = &self.content.events[Ref::new(self.pages[*e].index)];
            best_hour(event.starts, event.lasts)
        });
        let source = self.looks.of_spot(&self.world, at)?.under(mood, hour);
        Some((source, own.copied().into_iter().collect()))
    }

    /// Things with an entry, for its page.
    pub(super) fn bearers(&self, page: &Page) -> Vec<usize> {
        let made = self.items_with(page.folder, page.index).into_iter();
        made.map(|m| m.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_helps_against_a_thing_is_no_part_of_it() {
        let mut t = Ties::default();
        t.add(&["gate", "needs"], 1);
        t.add(&["item", "grants"], 2);
        t.add(&["never_with"], 3);
        t.add(&["changes", "breed"], 4);
        assert_eq!(t.has, BTreeSet::from([2, 4]));
        assert_eq!(t.against, BTreeSet::from([1]));
        assert_eq!(t.worn, BTreeSet::from([4]));
    }

    #[test]
    fn what_comes_at_night_is_seen_at_night() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
        near(best_hour((20.0, 20.6), (8.5, 9.4)), 1.0);
        near(best_hour((5.0, 9.0), (3.0, 6.0)), 10.0);
        near(best_hour((0.0, 24.0), (1.5, 4.0)), 12.0);
    }

    #[test]
    fn a_file_begins_with_what_it_is() {
        assert_eq!(
            preface("// A ring.\n// Of gold.\n(\n// Not this.\n)"),
            "A ring. Of gold."
        );
        assert_eq!(preface("(name: \"X\")"), "");
        assert_eq!(preface("// Filled in for each `$magic`.\n()"), "");
    }
}
