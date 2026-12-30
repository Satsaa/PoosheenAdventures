//! The book of a world: a page for everything its content knows and everything that was made of it. All of it is read
//! from the files, the world and what is known beside them; no entry and no kind has to be listed here to be in it.
//!
//! It is made when somebody opens it, away from whoever draws the world, and hands out JSON and pictures.

mod bearers;
mod census;
mod picture;
mod solid;
mod words;

pub use picture::{Image, portrait};
pub(crate) use words::hearts;

use crate::about::{capital, of_creature, of_item, sort_of};
use crate::guide::{Guide, Sort};
use crate::maker::{Found, Maker};
use census::{Found as Counted, Numbers};
use content::pages::{Link, Node, Points};
use content::{Content, Ref, Role};
use core_::{Placed, Point, World};
use pact::stage::{Stage, Time};
use picture::{Show, Source};
use serde::Serialize;
use solid::Solid;
pub use solid::Turned;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use words::{Leads, plain};

/// A few words with where each leads: the id of an entry, `#` and a tag, `0x` and a color, or nowhere.
type Value = Vec<(String, String)>;

/// Somewhere a page leads to, as `Told::spots` has it.
type WayTo = (u32, i32, i32, String);

/// Kinds in the order they are shown. The rest comes after them, by the names of their folders.
const KINDS: &[(&str, &str)] = &[
    ("creature", "Creatures"),
    ("boss", "Bosses"),
    ("person", "People"),
    ("item", "Items"),
    ("plant", "Plants"),
    ("rock", "Rocks"),
    ("thing", "Things"),
    ("plan", "Plans"),
    ("puzzle-part", "Puzzle parts"),
    ("barrier", "Barriers"),
    ("way-across", "Ways across"),
    ("mark", "Places"),
    ("region", "Countries"),
    ("biomes", "Biomes"),
    ("materials", "Ground"),
    ("shells", "Buildings"),
    ("abilities", "Abilities"),
    ("events", "Events"),
    ("quests", "Quests"),
    ("twists", "Puzzles"),
    ("particles", "Particles"),
];

/// Folders of what things are grown or made from, with what one of them is called. They are told together.
const PLANS: &[(&str, &str)] = &[
    ("plans", "Body plan"),
    ("natures", "Plant plan"),
    ("guises", "Variation"),
    ("crafts", "Item plan"),
];

/// Folders whose name says too little.
const FOLDERS: &[(&str, &str)] = &[
    ("ideas", "Ideas for places"),
    ("places", "Sorts of places"),
    ("rules", "Rules for places"),
    ("rooms", "Rooms"),
    ("ways", "Ways of life"),
    ("fronts", "Entrances"),
    ("uses", "Uses of houses"),
    ("means", "Ways to get things"),
    ("sites", "Sorts of sites"),
    ("scenes", "Landmarks"),
    ("wordbooks", "Books of names"),
    ("inscriptions", "Writing on stones"),
    ("dials", "Settings of a world"),
    ("arms", "Sorts of weapons"),
];

#[derive(Clone, PartialEq, Debug)]
enum Of {
    /// By its number among the files.
    File(usize),
    /// The number of its kind among those of the world.
    Creature(usize),
    Person(u64),
    Mark(usize),
    Region(u32, u16),
}

struct Entry {
    id: String,
    kind: &'static str,
    name: String,
    of: Of,
    tags: Vec<String>,
}

/// A file of the content.
struct Page {
    folder: &'static str,
    /// Its place among those of its folder.
    index: u16,
    node: Node,
    /// The entries it speaks of, and tags it asks for.
    ties: bearers::Ties,
    asks: Vec<String>,
    /// What stands before its fields.
    preface: String,
}

/// Creatures of one design.
struct Species {
    members: Vec<usize>,
    creature: Option<Arc<life::Creature>>,
}

pub struct Book {
    content: Arc<Content>,
    maker: Arc<dyn Maker>,
    files: Vec<(String, String)>,
    links: Vec<Link>,
    folders: BTreeMap<String, &'static str>,
    world: Arc<World>,
    guide: Arc<Guide>,
    stage: Option<Option<Arc<dyn Stage>>>,
    entries: Vec<Entry>,
    pages: Vec<Page>,
    species: Vec<Species>,
    /// By the numbers of the world's grown creatures.
    kin: Vec<Option<usize>>,
    ids: HashMap<String, usize>,
    /// Who carries a tag.
    carry: BTreeMap<String, Vec<usize>>,
    /// Files that speak of an entry.
    named: BTreeMap<usize, Vec<usize>>,
    found: Vec<Counted>,
    grounds: census::Grounds,
    people: BTreeMap<u64, (u32, Placed)>,
    /// What people are as creatures, by their numbers among the world's grown.
    folk: BTreeMap<usize, Option<Arc<life::Creature>>>,
    /// The hour a page was last read at.
    now: Time,
    looks: picture::Studio,
    /// What was last found to show, with the entry it is of and how many were asked for.
    kept: Vec<(usize, usize, Arc<bearers::Looks>)>,
    shown: Option<((usize, usize), Show)>,
    /// What was last looked at as a body, kept while another clip of it is chosen.
    solid: Option<((usize, usize), Solid)>,
}

#[derive(Serialize)]
struct Line<'a> {
    id: &'a str,
    kind: &'a str,
    name: &'a str,
    /// What it is called among its kind, if it has several sorts.
    #[serde(skip_serializing_if = "Option::is_none")]
    sort: Option<&'static str>,
    /// How many there are, where they can be counted.
    count: Option<u32>,
    tags: String,
}

#[derive(Serialize)]
struct Kinds {
    key: String,
    title: String,
    /// One of those that stand first.
    main: bool,
}

#[derive(Serialize, Default)]
struct Group {
    title: String,
    /// Id and name.
    of: Vec<(String, String)>,
    /// All there are, should that be more.
    all: usize,
}

#[derive(Serialize, Default)]
struct Told {
    id: String,
    name: String,
    kind: String,
    title: String,
    about: String,
    count: Option<u32>,
    /// What is counted, if it is not the thing itself.
    unit: &'static str,
    /// Area, east, south, and who is to be seen there: `t` and a number of a thing, or `a` and one of an actor.
    spots: Vec<WayTo>,
    /// The name by which the viewer goes to when it is next.
    event: Option<String>,
    facts: Vec<(String, Vec<Value>)>,
    says: Vec<content::tale::Phrase>,
    /// What this kind of entry is, and where it applies.
    means: &'static str,
    /// So many of its looks are to be seen side by side.
    row: usize,
    groups: Vec<Group>,
}

fn ways_to(spots: &[census::Spot]) -> Vec<WayTo> {
    let who = |t: &Option<u32>| t.map_or_else(String::new, |t| format!("t{t}"));
    let all = spots.iter();
    all.map(|(a, p, t)| (*a, p.x, p.y, who(t))).collect()
}

fn small(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("thing", |k| k.0)
}

/// The species of a plan that grow in this world, and those that only could.
const HERE: &str = "In this world";
const NOT_HERE: &str = "Not in this world";

/// Folders a creature's page has told of as what it was grown from, and one that says nothing to a reader.
const ORIGINS: [&str; 6] = ["breeds", "plans", "ways", "variants", "showdowns", "zones"];

/// Entries told in one group of links.
const GROUP: usize = 60;

impl Book {
    /// # Errors
    /// Every problem of the files.
    pub fn new(
        files: Vec<(String, String)>,
        maker: &dyn Fn(Arc<Content>) -> Arc<dyn Maker>,
    ) -> Result<Self, Vec<String>> {
        let (content, links) = Content::traced(&files)?;
        let files = Content::worked(&files)?;
        let content = Arc::new(content);
        let mut book = Self {
            maker: maker(content.clone()),
            looks: picture::Studio::new(content.clone()),
            content,
            links,
            folders: BTreeMap::new(),
            files,
            world: Arc::default(),
            guide: Arc::default(),
            stage: None,
            entries: Vec::new(),
            pages: Vec::new(),
            species: Vec::new(),
            kin: Vec::new(),
            ids: HashMap::new(),
            carry: BTreeMap::new(),
            named: BTreeMap::new(),
            found: Vec::new(),
            grounds: census::Grounds::default(),
            people: BTreeMap::new(),
            folk: BTreeMap::new(),
            now: 12.0,
            kept: Vec::new(),
            shown: None,
            solid: None,
        };
        book.read();
        Ok(book)
    }

    fn put(&mut self, e: Entry) -> usize {
        let i = self.entries.len();
        for t in &e.tags {
            self.carry.entry(t.clone()).or_default().push(i);
        }
        self.ids.insert(e.id.clone(), i);
        self.entries.push(e);
        self.found.push(Counted::default());
        i
    }

    /// One page for each file.
    fn read(&mut self) {
        let mut own: HashMap<&str, Vec<Link>> = HashMap::new();
        for l in &self.links {
            own.entry(&l.file).or_default().push(l.clone());
        }
        // Folders live as long as the program does where links name them; the few nobody points at are kept too.
        let mut all: Vec<(&'static str, String, Node, String)> = Vec::new();
        for (path, text) in &self.files {
            let (Some(folder), Some(stem)) = (path.split('/').next(), path.rsplit('/').next())
            else {
                continue;
            };
            let links = own.get(path.as_str()).map_or(&[][..], Vec::as_slice);
            let Some(node) = Node::read(text, links) else {
                continue;
            };
            let known = self.folders.entry(folder.to_owned());
            let folder = *known.or_insert_with(|| Box::leak(folder.to_owned().into_boxed_str()));
            let stem = stem.trim_end_matches(".ron").to_owned();
            all.push((folder, stem, node, bearers::preface(text)));
        }
        // The numbers of the content are those of the names in order.
        all.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut before = ("", 0);
        for (folder, stem, node, preface) in all {
            let index = if before.0 == folder { before.1 + 1 } else { 0 };
            before = (folder, index);
            let kind = if folder == "things" {
                let sort = sort_of(&self.content.things[Ref::new(index)]);
                match sort {
                    "Somebody" | "" => "thing",
                    s => small(&s.to_lowercase().replace(' ', "-")),
                }
            } else if plan_sort(folder).is_some() {
                "plan"
            } else {
                folder
            };
            let named = node.field("name").and_then(Node::text);
            let first = match node.field("names") {
                Some(Node::List(n)) => n.first().and_then(Node::text),
                _ => None,
            };
            let name = named.or(first).filter(|n| !n.contains('{'));
            let name = capital(&name.map_or_else(|| plain(&stem), str::to_owned));
            let mut tags = Vec::new();
            node.points(&mut Vec::new(), &mut |_, word, points| {
                if points == Points::Carries && !tags.iter().any(|t| t == word) {
                    tags.push(word.to_owned());
                }
            });
            let page = self.pages.len();
            self.pages.push(Page {
                folder,
                index,
                node,
                ties: bearers::Ties::default(),
                asks: Vec::new(),
                preface,
            });
            self.put(Entry {
                id: format!("{folder}/{stem}"),
                kind,
                name,
                of: Of::File(page),
                tags,
            });
        }
        for i in 0..self.pages.len() {
            let (mut to, mut asks) = (BTreeSet::new(), BTreeSet::new());
            let mut ties = bearers::Ties::default();
            self.pages[i]
                .node
                .points(&mut Vec::new(), &mut |path, word, points| match points {
                    Points::At(folder) => {
                        if let Some(other) = self.ids.get(&format!("{folder}/{word}")) {
                            to.insert(*other);
                            ties.add(path, *other);
                        }
                    }
                    // What it shuns is no friend of it.
                    Points::Wants if !path.iter().any(|p| p.starts_with("never")) => {
                        asks.insert(word.to_owned());
                    }
                    _ => {}
                });
            for t in &to {
                self.named.entry(*t).or_default().push(i);
            }
            self.pages[i].ties = ties;
            self.pages[i].asks = asks.into_iter().collect();
        }
    }

    /// Keep the index and world, but discard drawings and poses made under other constraints.
    pub fn animation(&mut self, graphics: &crate::settings::Graphics) -> bool {
        if !self.looks.animation(graphics) {
            return false;
        }
        self.kept.clear();
        self.shown = None;
        self.solid = None;
        true
    }

    /// Turns to another world. What the content says stays.
    pub fn open(&mut self, found: Found) {
        for e in self.entries.drain(self.pages.len()..) {
            self.ids.remove(&e.id);
            for t in &e.tags {
                if let Some(c) = self.carry.get_mut(t) {
                    c.retain(|i| *i < self.pages.len());
                }
            }
        }
        self.found.clear();
        self.found.resize(self.pages.len(), Counted::default());
        self.world = Arc::new(found.world);
        self.guide = Arc::new(found.guide);
        self.grounds = census::Grounds::new(&self.world, &self.guide.marks);
        self.stage = None;
        self.people.clear();
        self.folk.clear();
        self.kept.clear();
        self.shown = None;
        self.solid = None;
        self.looks.enter(self.world.grown.clone());
        self.meet();
        self.count();
    }

    /// An entry for each place, country and creature.
    fn meet(&mut self) {
        let guide = self.guide.clone();
        for (i, m) in guide.marks.iter().enumerate() {
            // Whoever rules a place has a page as what they are.
            if m.sort == Sort::Boss {
                continue;
            }
            self.put(Entry {
                id: format!("mark/{i}"),
                kind: "mark",
                name: m.name.clone(),
                of: Of::Mark(i),
                tags: Vec::new(),
            });
        }
        let world = self.world.clone();
        for (a, area) in world.areas.iter().enumerate() {
            for (r, region) in area.regions.iter().enumerate() {
                let (a, r) = (a as u32, r as u16);
                if region.name.is_empty() || census::country(area, r) != Some(r) {
                    continue;
                }
                self.put(Entry {
                    id: format!("region/{a}-{r}"),
                    kind: "region",
                    name: region.name.clone(),
                    of: Of::Region(a, r),
                    tags: Vec::new(),
                });
            }
        }
        self.species.clear();
        self.kin = vec![None; world.grown.len()];
        let mut known = BTreeMap::new();
        for (i, g) in world.grown.iter().enumerate() {
            // Folk have a page each, as people.
            if g.rank < Role::Critter as u8 {
                continue;
            }
            let key = (
                g.seed, g.plan, g.way, g.breed, g.variant, g.showdown, g.rank,
            );
            let s = *known.entry(key).or_insert_with(|| {
                self.species.push(Species {
                    members: Vec::new(),
                    creature: None,
                });
                self.species.len() - 1
            });
            self.species[s].members.push(i);
            self.kin[i] = Some(s);
        }
        for s in 0..self.species.len() {
            let first = self.species[s].members[0];
            let great = world.grown[first].rank >= Role::Miniboss as u8;
            self.put(Entry {
                id: format!("creature/{first}"),
                kind: if great { "boss" } else { "creature" },
                name: String::new(),
                of: Of::Creature(s),
                tags: Vec::new(),
            });
        }
    }

    fn count(&mut self) {
        let folder = |name: &str| -> Vec<usize> {
            let all = self.pages.iter().enumerate();
            all.filter(|(_, p)| p.folder == name)
                .map(|(i, _)| i)
                .collect()
        };
        let mut things: Vec<Option<usize>> = folder("things").into_iter().map(Some).collect();
        let spans = folder("spans");
        things.extend(spans.iter().copied().map(Some));
        things.extend(self.kin.iter().map(|s| {
            let first = self.species[(*s)?].members[0];
            self.ids.get(&format!("creature/{first}")).copied()
        }));
        let numbers = Numbers {
            things,
            materials: folder("materials"),
            shells: folder("shells"),
            biomes: folder("biomes"),
            region: &|a, r| self.ids.get(&format!("region/{a}-{r}")).copied(),
            inside: &|a, p| self.inside(a, p),
        };
        let mut found = census::count(&self.world, &numbers, self.entries.len());
        for (i, e) in self.entries.iter().enumerate() {
            let f = &mut found[i];
            match e.of {
                Of::Mark(m) => {
                    let m = &self.guide.marks[m];
                    let way = m.door.unwrap_or(m.at);
                    f.spots.push((m.at.0, m.at.1, None));
                    // It is in a country, and no part of itself.
                    let own = self.homes(way.0, way.1).filter(|h| *h != i);
                    f.homes.extend(own.map(|h| (h, 1)));
                }
                Of::Region(a, r) => {
                    let area = &self.world.areas[a as usize];
                    let region = &area.regions[usize::from(r)];
                    f.spots.push((a, region.label, None));
                }
                _ => {}
            }
        }
        for (i, e) in self.entries.iter().enumerate() {
            if let Of::Region(a, r) = e.of {
                let region = &self.world.areas[a as usize].regions[usize::from(r)];
                if let Some(b) = numbers.biomes.get(usize::from(region.biome)) {
                    found[*b].count += 1;
                    found[*b].spots.push((a, region.label, None));
                    found[i].homes.insert(*b, 1);
                }
            }
        }
        let mut firsts: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, p) in self.pages.iter().enumerate() {
            firsts.entry(p.folder).or_insert(i);
        }
        for s in &self.guide.spots {
            let Some(e) = firsts
                .get(s.folder.as_str())
                .map(|f| f + usize::from(s.entry))
            else {
                continue;
            };
            let f = &mut found[e];
            f.count += 1;
            f.spots.push((s.at.0, s.at.1, s.thing));
            for h in self.homes(s.at.0, s.at.1) {
                *f.homes.entry(h).or_default() += 1;
            }
        }
        // Each of a kind of creatures is shown where it is, so none may be missing.
        let whole = |i: usize| matches!(self.entries[i].of, Of::Creature(_));
        census::thin(&mut found, whole);
        self.found = found;
    }

    /// The place a spot belongs to.
    fn inside(&self, area: u32, at: Point) -> Option<usize> {
        let i = self.grounds.of(area, at)?;
        self.ids.get(&format!("mark/{i}")).copied()
    }

    /// The country and the place a spot is in.
    fn homes(&self, area: u32, at: Point) -> impl Iterator<Item = usize> + use<> {
        let region = census::region_at(&self.world.areas[area as usize], at);
        let region = region.and_then(|r| self.ids.get(&format!("region/{area}-{r}")).copied());
        region.into_iter().chain(self.inside(area, at))
    }

    fn stage(&mut self) -> Option<Arc<dyn Stage>> {
        let (maker, world) = (&self.maker, &self.world);
        self.stage.get_or_insert_with(|| maker.stage(world)).clone()
    }

    /// The entries by and by, as some take a while to be found out: files and places, then creatures, then people.
    /// `None` when there are no more.
    pub fn index(&mut self, step: usize) -> Option<String> {
        // More is known after each.
        self.kept.clear();
        let of_creatures = |entries: &[Entry], yes: bool| -> Vec<usize> {
            let all = entries.iter().enumerate();
            all.filter(|(_, e)| matches!(e.of, Of::Creature(_)) == yes)
                .map(|(i, _)| i)
                .collect()
        };
        let text = match step {
            0 => {
                let mut kinds: Vec<Kinds> = KINDS
                    .iter()
                    .map(|(key, title)| Kinds {
                        key: (*key).into(),
                        title: (*title).into(),
                        main: true,
                    })
                    .collect();
                let more: BTreeSet<&str> = self.entries.iter().map(|e| e.kind).collect();
                for key in more {
                    if !kinds.iter().any(|k| k.key == key) {
                        kinds.push(Kinds {
                            key: key.into(),
                            title: title(key),
                            main: false,
                        });
                    }
                }
                let all = of_creatures(&self.entries, false);
                serde_json::json!({ "kinds": kinds, "entries": self.lines(&all) })
            }
            1 => {
                for s in 0..self.species.len() {
                    let c = self.creature(s);
                    let id = format!("creature/{}", self.species[s].members[0]);
                    if let (Some(c), Some(i)) = (c, self.ids.get(&id)) {
                        self.entries[*i].name = capital(&c.name);
                    }
                }
                let all = of_creatures(&self.entries, true);
                serde_json::json!({ "entries": self.lines(&all) })
            }
            2 => {
                let from = self.entries.len();
                self.gather();
                let all: Vec<usize> = (from..self.entries.len()).collect();
                serde_json::json!({ "entries": self.lines(&all) })
            }
            _ => return None,
        };
        Some(text.to_string())
    }

    fn lines(&self, all: &[usize]) -> Vec<Line<'_>> {
        all.iter()
            .map(|i| {
                let e = &self.entries[*i];
                Line {
                    id: &e.id,
                    kind: e.kind,
                    name: &e.name,
                    sort: self.sort(*i),
                    count: self.counted(*i),
                    tags: e.tags.join(" "),
                }
            })
            .collect()
    }

    fn sort(&self, i: usize) -> Option<&'static str> {
        match self.entries[i].of {
            Of::File(p) if self.pages[p].folder == "natures" => {
                let sort = self.content.natures[Ref::new(self.pages[p].index)].sort;
                Some(match sort {
                    content::Realm::Plant => "Plant plan",
                    content::Realm::Rock => "Rock plan",
                })
            }
            Of::File(p) if self.pages[p].folder == "guises" => {
                Some(way(self.content.guises[Ref::new(self.pages[p].index)].way).0)
            }
            Of::File(p) => plan_sort(self.pages[p].folder),
            _ => None,
        }
    }

    /// How many of an entry there are. Nothing for what only shows in what is made with it, and what there is one of.
    fn counted(&self, i: usize) -> Option<u32> {
        let counts = match &self.entries[i].of {
            Of::File(p) => {
                let folder = self.pages[*p].folder;
                // Of what grows in patches the guide knows only some places.
                ["things", "spans", "materials", "shells", "biomes"].contains(&folder)
                    || folder != "growths" && self.guide.spots.iter().any(|s| s.folder == folder)
            }
            Of::Creature(_) => true,
            _ => false,
        };
        counts.then(|| self.found[i].count)
    }

    fn creature(&mut self, s: usize) -> Option<Arc<life::Creature>> {
        if self.species[s].creature.is_none() {
            let g = &self.world.grown[self.species[s].members[0]];
            self.species[s].creature = life::creature(g, &self.content).map(Arc::new);
        }
        self.species[s].creature.clone()
    }

    /// Finds everybody who lives here, wherever they are at noon or in the evening. They belong where they sleep.
    fn gather(&mut self) {
        let Some(stage) = self.stage() else { return };
        for t in [12.0, 21.0] {
            self.seek(&*stage, t);
        }
        let all: Vec<u64> = self.people.keys().copied().collect();
        for id in all {
            let Some(p) = stage.person(id, 12.0) else {
                continue;
            };
            let homes: Vec<usize> = self.homes(p.home.0, p.home.1).collect();
            let i = self.put(Entry {
                id: format!("person/{id}"),
                kind: "person",
                name: p.name,
                of: Of::Person(id),
                tags: vec![p.calling.to_lowercase()],
            });
            self.found[i].homes = homes.into_iter().map(|h| (h, 1)).collect();
        }
    }

    fn seek(&mut self, stage: &dyn Stage, t: Time) {
        for a in 0..self.world.areas.len() as u32 {
            for who in stage.act(a, t).actors {
                if stage.person(who.id, t).is_some() {
                    self.people.insert(who.id, (a, who.placed));
                }
            }
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        if let Some(i) = self.ids.get(id) {
            return Some(*i);
        }
        // Any of its kind will do.
        let of = id.strip_prefix("creature/")?.parse::<usize>().ok()?;
        let s = (*self.kin.get(of)?)?;
        let first = self.species[s].members[0];
        self.ids.get(&format!("creature/{first}")).copied()
    }

    /// All there is to tell of an entry at a time.
    pub fn entry(&mut self, id: &str, t: Time) -> Option<String> {
        let i = self.find(id)?;
        self.now = t;
        let mut told = Told {
            id: self.entries[i].id.clone(),
            name: self.entries[i].name.clone(),
            kind: self.entries[i].kind.into(),
            title: self
                .sort(i)
                .map_or_else(|| title(self.entries[i].kind), str::to_owned),
            count: self.counted(i),
            ..Told::default()
        };
        match self.entries[i].of.clone() {
            Of::File(p) => self.tell_file(i, p, &mut told),
            Of::Creature(s) => self.tell_creature(s, &mut told),
            Of::Person(who) => self.tell_person(who, t, &mut told),
            Of::Mark(m) => {
                let m = &self.guide.marks[m];
                told.title = capital(m.sort.name());
                told.about = capital(&m.about);
                self.tell_residents(i, &mut told);
            }
            Of::Region(..) => self.tell_residents(i, &mut told),
        }
        if told.spots.is_empty() {
            told.spots = ways_to(&self.found[i].spots);
        }
        if self.sort(i).is_some() {
            told.row = self.all_looks(i).all.len();
        }
        self.tell_homes(i, &mut told);
        serde_json::to_string(&told).ok()
    }

    fn link(&self, i: usize) -> (String, String) {
        (self.entries[i].id.clone(), self.entries[i].name.clone())
    }

    fn group(&self, title: &str, of: &[usize]) -> Option<Group> {
        let named = of.iter().filter(|i| !self.entries[**i].name.is_empty());
        (!of.is_empty()).then(|| Group {
            title: title.into(),
            of: named.take(GROUP).map(|i| self.link(*i)).collect(),
            all: of.len(),
        })
    }

    /// Entries sorted into a group for each kind.
    fn by_kind(&self, of: impl IntoIterator<Item = usize>, out: &mut Vec<Group>) {
        let place = |kind: &str| {
            KINDS
                .iter()
                .position(|k| k.0 == kind)
                .unwrap_or(KINDS.len())
        };
        let mut kinds: BTreeMap<(usize, &str), Vec<usize>> = BTreeMap::new();
        for i in of {
            let kind = self.entries[i].kind;
            let all = kinds.entry((place(kind), kind)).or_default();
            if !all.contains(&i) {
                all.push(i);
            }
        }
        out.extend(
            kinds
                .iter()
                .filter_map(|((_, k), all)| self.group(&title(k), all)),
        );
    }

    fn tell_file(&self, i: usize, p: usize, told: &mut Told) {
        let page = &self.pages[p];
        let about = page.node.field("about").and_then(Node::text);
        told.about = about.map_or_else(|| page.preface.clone(), str::to_owned);
        told.means = words::means(page.folder);
        let said = words::tell(&page.node, page.folder, self);
        told.facts = said.rows;
        told.says = said.says.into_iter().take(6).map(Into::into).collect();
        if page.folder == "things" {
            let thing = &self.content.things[Ref::new(page.index)];
            let sort = sort_of(thing);
            // As its sort fills it in, not as its file has it.
            let item = thing.item.iter().flat_map(|i| of_item(i, &self.content));
            let item = item
                .map(|(label, all)| (label.to_owned(), all.into_iter().map(|w| vec![w]).collect()));
            told.facts.splice(0..0, item);
            told.title = if sort.is_empty() { "Thing" } else { sort }.to_owned();
        }
        if page.folder == "materials" {
            told.unit = "tiles";
        }
        if page.folder == "events" {
            let id = &self.entries[i].id;
            told.event = id.split('/').nth(1).map(str::to_owned);
        }
        if page.folder == "biomes" {
            self.tell_residents(i, told);
        }
        let made_from = self.made_from(page);
        if let Some(craft) = made_from.and_then(|c| self.entry_of("crafts", c)) {
            told.facts.push(("Made after".into(), vec![vec![craft]]));
        }
        self.tell_guises(page, told);
        self.by_kind(self.grown_from(page), &mut told.groups);
        self.tell_bearers(i, page, told);
        let mut near: Vec<usize> = self.named.get(&i).cloned().unwrap_or_default();
        // Models have the names of what they show, which says nothing more.
        near.retain(|n| self.pages[*n].folder != "models");
        // What there is of anything is not known at first.
        let counted = self.found.iter().any(|c| c.count > 0);
        if counted && ["natures", "guises"].contains(&page.folder) {
            // A world has only some of the species there could be.
            let (grown, other): (Vec<usize>, Vec<usize>) = near
                .iter()
                .partition(|n| self.pages[**n].folder == "things");
            let count = |n: usize| self.found.get(n).map_or(0, |c| c.count);
            let (mut here, not): (Vec<usize>, Vec<usize>) =
                grown.into_iter().partition(|n| count(*n) > 0);
            here.sort_by_key(|n| std::cmp::Reverse(count(*n)));
            told.groups.extend(self.group(HERE, &here));
            told.groups.extend(self.group(NOT_HERE, &not));
            self.by_kind(other, &mut told.groups);
        } else {
            self.by_kind(near.iter().copied(), &mut told.groups);
        }
        let tags = &self.entries[i].tags;
        let ask = self.pages.iter().enumerate();
        let ask = ask.filter(|(n, p)| {
            *n != i && !near.contains(n) && p.asks.iter().any(|a| tags.contains(a))
        });
        let mut more = Vec::new();
        self.by_kind(ask.map(|a| a.0), &mut more);
        for g in more {
            match told.groups.iter_mut().find(|o| o.title == g.title) {
                Some(o) => {
                    for l in g.of {
                        if !o.of.contains(&l) {
                            o.all += 1;
                            o.of.push(l);
                        }
                    }
                }
                None => told.groups.push(g),
            }
        }
    }

    /// What a plan of plants or rocks can look like besides, and which plans that goes for.
    fn tell_guises(&self, page: &Page, told: &mut Told) {
        use content::Way::{Addition, Shape, State};
        let c = &self.content;
        let grown = || c.things.iter().map(|t| t.2);
        match page.folder {
            "natures" => {
                let own = grown().filter(|t| t.nature == Some(Ref::new(page.index)));
                let worn: BTreeSet<_> = own.flat_map(|t| &t.guises).map(|g| g.index).collect();
                for kind in [Shape, State, Addition] {
                    let of = worn.iter().map(|g| Ref::new(*g));
                    let of = of.filter(|g| c.guises[*g].way == kind);
                    let all: Vec<_> = of
                        .filter_map(|g| self.entry_of("guises", c.guises.name(g)))
                        .map(|e| vec![e])
                        .collect();
                    if !all.is_empty() {
                        told.facts.push((way(kind).1.into(), all));
                    }
                }
            }
            "guises" => {
                let own = grown().filter(|t| t.guises.last() == Some(&Ref::new(page.index)));
                let on: BTreeSet<_> = own.filter_map(|t| t.nature).map(|n| n.index).collect();
                let on = on.into_iter().map(|n| c.natures.name(Ref::new(n)));
                let on = on.filter_map(|n| self.entry_of("natures", n));
                told.facts
                    .push(("Goes with".into(), on.map(|e| vec![e]).collect()));
            }
            _ => {}
        }
    }

    /// Who has it, and who has not: creatures, items and people.
    fn tell_bearers(&self, i: usize, page: &Page, told: &mut Told) {
        let mut share = |of: usize, all: usize, what: &str| {
            let text = format!("{of} of {all} {what}");
            told.facts
                .push(("In this world".into(), vec![vec![(text, String::new())]]));
        };
        // A plan has told of its own already.
        let (own, all) = self.owners(page.folder, page.index);
        let made = ["crafts", "plans"].contains(&page.folder);
        if !own.is_empty() && !made {
            share(own.len(), all, "sorts of creatures");
            told.groups.extend(self.group(HERE, &own));
        }
        let work = self.at_work(i);
        if bearers::WORK.contains(&page.folder) && !self.people.is_empty() {
            share(work.len(), self.people.len(), "people");
            told.groups.extend(self.group(HERE, &work));
        }
        let items = if made { Vec::new() } else { self.bearers(page) };
        if !items.is_empty() {
            let count = |n: &usize| self.found[*n].count > 0;
            let (here, not): (Vec<usize>, Vec<usize>) = items.into_iter().partition(count);
            share(here.len(), here.len() + not.len(), "sorts of items with it");
            told.groups.extend(self.group(HERE, &here));
            told.groups.extend(self.group(NOT_HERE, &not));
        }
    }

    /// The craft of an item that was put together.
    fn made_from(&self, page: &Page) -> Option<&str> {
        let things = (page.folder == "things").then_some(&self.content.things)?;
        let item = things[Ref::new(page.index)].item.as_ref()?;
        let craft = item.make.as_ref()?.craft?;
        Some(self.content.crafts.name(craft))
    }

    /// Everything that comes of a plan: items, and the creatures of this world.
    fn grown_from(&self, page: &Page) -> Vec<usize> {
        let id = |id: String| self.ids.get(&id).copied();
        match page.folder {
            "plans" => {
                let firsts = self.species.iter().map(|s| s.members[0]);
                let own = firsts.filter(|m| self.world.grown[*m].plan == page.index);
                own.filter_map(|m| id(format!("creature/{m}"))).collect()
            }
            "crafts" => {
                let own = self.pages.iter().filter(|p| {
                    self.made_from(p) == Some(self.content.crafts.name(Ref::new(page.index)))
                });
                own.filter_map(|p| {
                    id(format!(
                        "things/{}",
                        self.content.things.name(Ref::new(p.index))
                    ))
                })
                .collect()
            }
            _ => Vec::new(),
        }
    }

    fn tell_creature(&mut self, s: usize, told: &mut Told) {
        let Some(c) = self.creature(s) else { return };
        let card = of_creature(&c, &self.content);
        told.title = card.kind;
        told.name = capital(&c.name);
        told.about = card.about;
        told.says = c.says.iter().cloned().map(Into::into).collect();
        let word = |s: String| vec![vec![(s, String::new())]];
        for (label, text) in card.facts {
            if label == "What helps" {
                let to =
                    c.weakness.to.iter().filter_map(|a| {
                        self.entry_of("abilities", self.content.abilities.name(*a))
                    });
                told.facts
                    .push((label.into(), to.map(|e| vec![e]).collect()));
            } else {
                told.facts.push((label.into(), word(text)));
            }
        }
        if !c.drops.is_empty() {
            let drops = c.drops.iter().map(|t| vec![(plain(t), format!("#{t}"))]);
            told.facts.push(("Drops".into(), drops.collect()));
        }
        let tiles = |v: f32| format!("{} tiles", (v * 10.0).round() / 10.0);
        told.facts.push(("Height".into(), word(tiles(c.tall))));
        told.facts.push((
            "Gets about".into(),
            word(format!(
                "{}, {} a second",
                plain(&format!("{:?}", c.going.moves)).to_lowercase(),
                tiles(c.going.speed)
            )),
        ));
        told.facts
            .push(("Sees".into(), word(tiles(c.senses.sight))));
        if c.group.1 > 1 {
            told.facts.push((
                "Together".into(),
                word(format!("{} to {}", c.group.0, c.group.1)),
            ));
        }
        if let Some(l) = c.light {
            let color = (String::new(), format!("0x{:06x}", l.color));
            told.facts.push((
                "Light".into(),
                vec![vec![color], vec![(tiles(l.reach), String::new())]],
            ));
        }
        told.facts.retain(|f| {
            f.1.iter()
                .flatten()
                .any(|b| !b.0.is_empty() || !b.1.is_empty())
        });
        // What it was grown from.
        let g = &self.world.grown[self.species[s].members[0]];
        let mut from = Vec::new();
        let mut add = |folder: &str, n: Option<u16>| {
            let page = self
                .pages
                .iter()
                .position(|p| p.folder == folder && Some(p.index) == n);
            from.extend(page.map(|p| vec![self.bit(p)]));
        };
        add("breeds", g.breed);
        add("plans", Some(g.plan));
        let whole = life::Species::of(g, &self.content);
        let upper = whole.and_then(|s| s.upper(&self.content));
        add("plans", upper.map(|p| p.index));
        add("ways", Some(g.way));
        add("variants", g.variant);
        add("showdowns", g.showdown);
        told.facts.push(("Grown from".into(), from));
        // And what it was given, by what that is.
        let mut given: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for chosen in &c.from {
            if ORIGINS.contains(&chosen.folder) {
                continue;
            }
            let of = given.entry(chosen.folder).or_default();
            let bit = self.nth(chosen.folder, chosen.entry);
            of.extend(bit.filter(|b| !of.contains(b)));
        }
        // Its blows were told of already, with how hard they are.
        let given = given.into_iter().map(|(folder, of)| match folder {
            "attacks" => ("Strikes by".into(), of),
            _ => (title(folder), of),
        });
        told.facts.extend(given);
        let drops = c
            .drops
            .iter()
            .filter_map(|t| self.carry.get(t))
            .flatten()
            .copied();
        let drops: BTreeSet<usize> = drops
            .filter(|i| matches!(&self.entries[*i].of, Of::File(p) if self.pages[*p].folder == "things"))
            .collect();
        let drops: Vec<usize> = drops.into_iter().collect();
        told.groups.extend(self.group("Drops one of", &drops));
    }

    /// A link to an entry by its number.
    fn nth(&self, folder: &str, index: u16) -> Option<Value> {
        let first = self.pages.partition_point(|p| p.folder < folder);
        let page = self.pages.get(first + usize::from(index))?;
        (page.folder == folder).then(|| vec![self.bit(first + usize::from(index))])
    }

    fn bit(&self, i: usize) -> (String, String) {
        let (id, name) = self.link(i);
        (name, id)
    }

    fn entry_of(&self, folder: &str, name: &str) -> Option<(String, String)> {
        self.ids
            .get(&format!("{folder}/{name}"))
            .map(|i| self.bit(*i))
    }

    fn tell_person(&mut self, who: u64, t: Time, told: &mut Told) {
        let Some(stage) = self.stage() else { return };
        let Some(p) = stage.person(who, t) else {
            return;
        };
        // Where they are by now.
        self.seek(&*stage, t);
        told.spots = self.way_to(who);
        told.title.clone_from(&p.calling);
        told.about = p.about;
        told.says = p.says;
        let word = |s: &str| vec![vec![(capital(s), String::new())]];
        told.facts = vec![("Now".into(), word(&p.does)), ("At".into(), word(&p.at))];
        let own = self
            .find(&format!("person/{who}"))
            .and_then(|person| (0..self.pages.len()).find(|page| self.works(person, *page)));
        if let Some(i) = own {
            told.facts.push(("Work".into(), vec![vec![self.bit(i)]]));
        }
    }

    /// Where somebody was last seen.
    fn way_to(&self, who: u64) -> Vec<WayTo> {
        let at = self.people.get(&who).into_iter();
        at.map(|(a, p)| (*a, p.at.x, p.at.y, format!("a{who}")))
            .collect()
    }

    /// Who and what is in a country or place, the most frequent first.
    fn tell_residents(&self, home: usize, told: &mut Told) {
        let mut all: Vec<(u32, usize)> = self
            .found
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some((*f.homes.get(&home)?, i)))
            .collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.0));
        self.by_kind(all.into_iter().map(|a| a.1), &mut told.groups);
    }

    /// Where it is found.
    fn tell_homes(&self, i: usize, told: &mut Told) {
        let mut all: Vec<(u32, usize)> =
            self.found[i].homes.iter().map(|(h, n)| (*n, *h)).collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut at = 0;
        for kind in ["biomes", "region", "mark"] {
            let own = all
                .iter()
                .map(|a| a.1)
                .filter(|h| self.entries[*h].kind == kind);
            let own: Vec<usize> = own.collect();
            if let Some(g) = self.group(&title(kind), &own) {
                told.groups.insert(at, g);
                at += 1;
            }
        }
    }

    // Pictures.

    /// Puts an entry on the stage: which of its looks, doing what, seen from where (eight: from its best side). Says what there is to choose from.
    pub fn show(&mut self, id: &str, variant: usize, clip: &str, view: usize) -> Option<String> {
        let i = self.find(id)?;
        let looks = self.all_looks(i);
        let all = &looks.all;
        if all.is_empty() {
            self.shown = None;
            return None;
        }
        let variant = variant.min(all.len() - 1);
        let person = all[variant].to.and_then(|to| match self.entries[to].of {
            Of::Person(who) => Some(who),
            _ => None,
        });
        // People are somewhere else every hour.
        if person.is_some()
            && let Some(stage) = self.stage()
        {
            self.seek(&*stage, self.now);
        }
        let entry = &self.entries[i].name;
        let names: Vec<String> = all.iter().map(|a| words::look(&a.name, entry)).collect();
        let to = |l: &bearers::Look| l.to.map_or("", |to| self.entries[to].id.as_str());
        let links: Vec<&str> = all.iter().map(to).collect();
        // Those that only have it stand side by side, to be told from each other.
        let row = looks.from != bearers::Shown::Own;
        let look = &all[variant];
        let source = look.source.clone();
        // Where this very look is, or else the entry, or else whoever is shown for it.
        let own = &self.found[i].spots;
        let spots = match (look.to, person) {
            _ if !look.at.is_empty() => ways_to(&look.at),
            (_, Some(who)) if own.is_empty() => self.way_to(who),
            (Some(to), _) if own.is_empty() => ways_to(&self.found[to].spots),
            _ => ways_to(own),
        };
        let there = matches!(source, Source::Ground { .. }) && !look.at.is_empty();
        let apart = all.len() > 1 && all.iter().all(|l| !l.at.is_empty());
        let clips = source.clips();
        let views = source.views();
        let solid = matches!(source, Source::Model { .. });
        let known = |c: &&str| clips.iter().any(|k| k == c);
        let clip = [clip, look.clip.as_str()].into_iter().find(known);
        let clip = clip.map(str::to_owned).or_else(|| clips.first().cloned());
        let clip = clip.unwrap_or_default();
        // The places to go to from here, whether they are what is on the stage, and whether each look has its own.
        let told = serde_json::json!({
            "links": links, "row": row, "note": looks.from.note(),
            "spots": spots, "there": there, "apart": apart,
        });
        let view = if view < 8 {
            view
        } else {
            source.best(&self.looks) as usize
        };
        let show = Show::new(source, &clip, view, &mut self.looks);
        let (w, h) = show.size();
        self.shown = Some(((i, variant), show));
        let titles: Vec<String> = clips
            .iter()
            .map(|c| capital(&plain(&c.replace('.', " "))))
            .collect();
        let mut out = serde_json::json!({
            "variants": names, "variant": variant, "clips": clips, "titles": titles,
            "clip": clip, "views": views, "view": view, "w": w, "h": h, "solid": solid,
        });
        if let (Some(out), serde_json::Value::Object(told)) = (out.as_object_mut(), told) {
            out.extend(told);
        }
        Some(out.to_string())
    }

    /// The stage at a moment. Whatever is not drawn yet is, for about so many thousandths of a second.
    pub fn frame(&mut self, seconds: f64, patience: f64) -> Option<Image> {
        let (_, show) = self.shown.as_mut()?;
        Some(show.frame(seconds, patience, &mut self.looks))
    }

    /// A small picture for a list. `plans/blob:2` is that of its third look.
    pub fn thumb(&mut self, id: &str) -> Option<Image> {
        let (id, n) = id
            .split_once(':')
            .map_or((id, None), |(id, n)| (id, Some(n)));
        let i = self.find(id)?;
        // In a list one is enough.
        let looks = match n {
            Some(_) => self.all_looks(i),
            None => self.looks_of(i, 1),
        };
        let look = looks.all.get(n.unwrap_or("0").parse::<usize>().ok()?)?;
        Some(picture::thumb(
            look.source.clone(),
            &look.clip,
            &mut self.looks,
        ))
    }

    /// A small picture of somewhere a page leads to.
    pub fn place(&mut self, area: u32, x: i32, y: i32) -> Option<Image> {
        let at = (area, Point::new(x, y));
        let source = self.looks.of_spot(&self.world, at)?;
        Some(picture::thumb(source, "", &mut self.looks))
    }

    /// Ids of all entries known so far.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.id.as_str())
    }
}

fn title(kind: &str) -> String {
    let known = KINDS.iter().chain(FOLDERS).find(|k| k.0 == kind);
    known.map_or_else(|| capital(&plain(kind)), |k| k.1.into())
}

/// What a guise is called, and several of them.
const fn way(way: content::Way) -> (&'static str, &'static str) {
    match way {
        content::Way::Shape => ("Variation", "Variations"),
        content::Way::State => ("State", "States"),
        content::Way::Addition => ("Addition", "Additions"),
    }
}

fn plan_sort(folder: &str) -> Option<&'static str> {
    PLANS.iter().find(|p| p.0 == folder).map(|p| p.1)
}

impl Leads for Book {
    fn entry(&self, folder: &str, name: &str) -> Option<(String, String)> {
        let (id, name) = (format!("{folder}/{name}"), name);
        let i = self.ids.get(&id);
        Some((
            id,
            i.map_or_else(|| name.to_owned(), |i| self.entries[*i].name.clone()),
        ))
    }

    fn tag(&self, word: &str) -> bool {
        self.carry.contains_key(word)
    }
}
