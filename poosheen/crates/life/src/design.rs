//! The choices a creature is made of. They follow from the seed of its species by the name of what is chosen,
//! so every member makes the same ones, and a variant differs only where it says so.

use crate::creature::Chosen;
use crate::species::Species;
use content::Words;
use content::creature::{Coat, Feature, Fit, Hide, Kit, SkinSketch, Socket};
use content::formula::Word;
use content::{Content, Kind, Ramp, Ref, Role, Set};
use core_::Rng;

type Ramps = [(Word, Vec<Ref<Ramp>>)];
type Wears = [(Word, Vec<Ref<Feature>>)];

pub struct Design<'a> {
    pub content: &'a Content,
    pub words: Words,
    pub kit: Option<Ref<Kit>>,
    pub coat: Option<&'a Coat>,
    species: Rng,
    member: Rng,
    /// Where dials like to be, and how strongly. Then what is added.
    toward: Vec<(u64, f32, f32)>,
    more: Vec<(u64, f32)>,
    /// How likely all sockets are filled, as a factor: the great are adorned.
    rich: f32,
    /// How likely slots are filled, as factors.
    wants: Vec<(u64, f32)>,
    /// Features that are settled, the most telling first.
    wears: Vec<&'a Wears>,
    /// So many of them are laid over what the species has.
    late: usize,
    ramps: Vec<&'a Ramps>,
    skins: Vec<&'a [(Word, SkinSketch)]>,
    pub asks: Asks,
    /// All that was chosen so far.
    pub from: Vec<Chosen>,
}

/// Entries that are wanted wherever they could be chosen, by their folders and numbers: one, and what brings it along.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asks(pub [Option<(&'static str, u16)>; 2]);

impl Asks {
    /// Those of one folder.
    pub fn of<T: Kind>(self) -> impl Iterator<Item = Ref<T>> {
        let all = self.0.into_iter().flatten();
        all.filter(|a| a.0 == T::FOLDER).map(|a| Ref::new(a.1))
    }
}

/// An entry by how well it fits. `more` is a factor of its own.
pub fn choose<T: Kind>(
    asks: Asks,
    set: &Set<T>,
    words: &Words,
    rng: &mut Rng,
    fit: impl Fn(Ref<T>, &T) -> Option<(&Fit, f64)>,
) -> Option<Ref<T>> {
    let all: Vec<(Ref<T>, f64)> = set
        .iter()
        .filter_map(|(r, _, e)| {
            let (f, more) = fit(r, e)?;
            Some((r, words.weigh(f) * more))
        })
        .filter(|w| w.1 > 0.0)
        .collect();
    let drawn = rng.weighted(all.iter().map(|w| w.1)).map(|i| all[i].0);
    let may = |r: &Ref<T>| fit(*r, &set[*r]).is_some_and(|(f, _)| words.allows(f));
    asks.of::<T>().find(may).or(drawn)
}

impl<'a> Design<'a> {
    pub fn new(of: &Species, member: u64, content: &'a Content) -> Self {
        let breed = of.breed.map(|b| &content.breeds[b]);
        let mixed = breed.is_some_and(|b| b.mixed);
        let root = Rng::new(of.seed);
        let mut d = Self {
            content,
            words: of.words.clone(),
            kit: None,
            coat: None,
            species: if mixed { root.nth(member) } else { root },
            member: root.fork("member").nth(member),
            toward: Vec::new(),
            more: Vec::new(),
            rich: match of.rank {
                Role::Boss => 1.7,
                Role::Miniboss => 1.35,
                _ => 1.0,
            },
            wants: Vec::new(),
            wears: Vec::new(),
            late: 0,
            ramps: Vec::new(),
            skins: Vec::new(),
            asks: of.asks,
            from: vec![Chosen::of(of.plan), Chosen::of(of.way)],
        };
        let upper = of.upper(content);
        d.from.extend(upper.map(Chosen::of));
        d.from.extend(of.breed.map(Chosen::of));
        d.from.extend(of.variant.map(Chosen::of));
        d.from.extend(of.showdown.map(Chosen::of));
        let way = &content.ways[of.way];
        let lean = |l: &[(Word, f32)], hold: f32| -> Vec<_> {
            l.iter().map(|(w, v)| (w.key, *v, hold)).collect()
        };
        d.toward = lean(&way.leans, 0.7);
        d.wants.extend(way.wants.iter().map(|(w, v)| (w.key, *v)));
        if let Some(b) = breed {
            d.toward.extend(lean(&b.leans, 0.88));
            if b.kits {
                let mut rng = d.member.fork("kit");
                d.kit = choose(of.asks, &content.kits, &d.words, &mut rng, |_, k| {
                    Some((
                        &k.fit,
                        crate::species::magic_weight(of.rank, of.threat, &k.words),
                    ))
                });
            }
        }
        d.from.extend(d.kit.map(Chosen::of));
        let kit = d.kit.map(|k| &content.kits[k]);
        let variant = of.variant.map(|v| &content.variants[v]);
        let showdown = of.showdown.map(|s| &content.showdowns[s]);
        if let Some(k) = kit {
            d.words.all(&k.words);
        }
        let adds = [
            kit.map(|k| &k.leans),
            variant.map(|v| &v.leans),
            showdown.map(|s| &s.leans),
        ];
        for l in adds.into_iter().flatten() {
            d.more.extend(l.iter().map(|(w, v)| (w.key, *v)));
        }

        if let Some(a) = upper.and_then(|p| content.plans[p].above.as_ref()) {
            d.words.all(&a.words);
        }

        // Colors and cover first: features may want to go with them.
        let of_breed = |some: Option<&Vec<Ref<Coat>>>, r| match some {
            Some(v) if !v.is_empty() => v.contains(&r),
            _ => true,
        };
        let mut rng = d.species.fork("coat");
        let coat = choose(of.asks, &content.coats, &d.words, &mut rng, |r, c| {
            let ok = !c.base && of_breed(breed.map(|b| &b.coats), r);
            ok.then_some((&c.fit, 1.0))
        });
        let coat = coat.or_else(|| breed.and_then(|b| b.coats.first().copied()));
        d.from.extend(coat.map(Chosen::of));
        d.coat = coat.map(|c| &content.coats[c]);
        if let Some(c) = d.coat {
            d.words.all(&c.words);
        }
        let mut rng = d.species.fork("hide");
        let hide = choose(
            of.asks,
            &content.hides,
            &d.words,
            &mut rng,
            |r, h: &Hide| {
                let ok = match breed {
                    Some(b) if !b.hides.is_empty() => b.hides.contains(&r),
                    _ => true,
                };
                (ok && !h.base).then_some((&h.fit, 1.0))
            },
        );
        d.from.extend(hide.map(Chosen::of));
        let hide = hide.map(|h| &content.hides[h]);
        if let Some(h) = hide {
            d.words.all(&h.words);
        }

        d.wears.extend(variant.map(|v| &v.wears[..]));
        d.wears.extend(showdown.map(|s| &s.wears[..]));
        d.late = d.wears.len();
        d.wears.extend(kit.map(|k| &k.wears[..]));
        d.wears.extend(breed.map(|b| &b.wears[..]));

        d.ramps.extend(variant.map(|v| &v.ramps[..]));
        d.ramps.extend(kit.map(|k| &k.ramps[..]));
        d.ramps.extend(breed.map(|b| &b.ramps[..]));
        d.ramps.extend(d.coat.map(|c| &c.ramps[..]));
        for (r, _, c) in content.coats.iter().filter(|(.., c)| c.base) {
            d.from.push(Chosen::of(r));
            d.ramps.push(&c.ramps);
        }

        d.skins.extend(variant.map(|v| &v.skins[..]));
        d.skins.extend(showdown.map(|s| &s.skins[..]));
        d.skins.extend(breed.map(|b| &b.skins[..]));
        d.skins.extend(hide.map(|h| &h.skins[..]));
        for (r, _, h) in content.hides.iter().filter(|(.., h)| h.base) {
            d.from.push(Chosen::of(r));
            d.skins.push(&h.skins);
        }
        d
    }

    /// The stream of this member alone.
    pub const fn member(&self) -> Rng {
        self.member
    }

    /// The stream all its kind share.
    pub const fn species(&self) -> Rng {
        self.species
    }

    /// Where a dial stands.
    pub fn dial(&self, name: &str, (lo, hi): (f32, f32), path: &str) -> f32 {
        let key = Word::key(name);
        let mut rng = self.species.fork(path).fork(name);
        let mut q = rng.unit() as f32;
        for (_, to, hold) in self.toward.iter().filter(|t| t.0 == key) {
            q += (to - q) * hold;
        }
        q += self
            .more
            .iter()
            .filter(|t| t.0 == key)
            .map(|t| t.1)
            .sum::<f32>();
        q += self.member.fork(path).fork(name).normal() as f32 * 0.08;
        lo + (hi - lo) * q.clamp(-0.2, 1.4)
    }

    /// What goes in a socket, if anything. Its words are taken up.
    pub fn feature(&mut self, s: &Socket, path: &str, chance: f32) -> Option<Ref<Feature>> {
        let content = self.content;
        let mut rng = self.species.fork(path).fork("feature");
        let takes = |f: &Feature| s.takes.iter().any(|t| t.key == f.slot.key);
        let wants = self
            .wants
            .iter()
            .filter(|w| s.takes.iter().any(|t| t.key == w.0));
        let chance = chance * self.rich * wants.map(|w| w.1).product::<f32>();
        // Drawn whether or not it is needed, so that what comes after stays the same.
        let filled = rng.chance(f64::from(chance));
        let drawn = filled
            .then(|| {
                choose(
                    Asks::default(),
                    &content.features,
                    &self.words,
                    &mut rng,
                    |_, f| takes(f).then_some((&f.fit, 1.0)),
                )
            })
            .flatten();
        let settled = self.wears.iter().enumerate().find_map(|(n, w)| {
            let own = w.iter().find(|(name, _)| name.text == s.name.text);
            let own = own.or_else(|| {
                w.iter()
                    .find(|(slot, _)| s.takes.iter().any(|t| t.key == slot.key))
            });
            own.map(|(_, some)| (n, some))
        });
        let late = settled.is_some_and(|(n, _)| n < self.late);
        let chosen = match settled {
            Some((_, some)) => {
                // Those that fit before those that do not.
                let mut rng = rng.fork("settled");
                let by_fit = choose(
                    Asks::default(),
                    &content.features,
                    &self.words,
                    &mut rng.clone(),
                    |r, f| some.contains(&r).then_some((&f.fit, 1.0)),
                );
                by_fit.or_else(|| rng.pick(some).copied())
            }
            None => drawn,
        };
        let asked = self.asks.of::<Feature>().find(|r| {
            let f = &content.features[*r];
            takes(f) && self.words.allows(&f.fit)
        });
        let chosen = asked.or(chosen);
        // A variant or a showdown takes nothing back that was built on what its species has.
        let kept = if late { drawn } else { None };
        for f in [kept, chosen].into_iter().flatten() {
            self.words.all(&content.features[f].words);
        }
        chosen
    }

    pub fn one_of(&self, part: &Word, some: &[Ref<Ramp>]) -> Option<Ref<Ramp>> {
        self.species
            .fork("ramp")
            .fork(&part.text)
            .pick(some)
            .copied()
    }

    /// The ramp that plays a part.
    pub fn ramp(&self, part: &Word) -> Option<Ref<Ramp>> {
        let some = self
            .ramps
            .iter()
            .find_map(|r| r.iter().find(|(w, _)| w.key == part.key));
        some.and_then(|(_, some)| self.one_of(part, some))
    }

    pub fn cover(&self, part: u64) -> Option<&'a SkinSketch> {
        let found = self
            .skins
            .iter()
            .find_map(|s| s.iter().find(|(w, _)| w.key == part));
        found.map(|(_, s)| s)
    }
}
