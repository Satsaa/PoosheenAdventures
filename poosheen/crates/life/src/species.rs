//! Species: what a region's creatures of one sort share, and their variants and champions.

use crate::design::{Asks, choose};
use crate::judge;
use crate::{Creature, grow};
use content::Words;
use content::creature::{Breed, Plan, Sham, Showdown, Variant, Way};
use content::{Content, Hour, Ref, Role};
use core_::Rng;

/// A group can be out of its usual depth. Draw once per encounter, never
/// per member. A high draw is rarer and spends more of the room on each foe.
pub fn pack_threat(base: f32, rng: &mut Rng) -> f32 {
    let base = base.clamp(0., 1.);
    let roll = rng.unit() as f32;
    let offset = if roll < 0.18 {
        0.15 + 0.22 * rng.unit() as f32
    } else {
        0.09 - 0.37 * rng.unit() as f32
    };
    (base + offset * (0.55 + 0.45 * base)).clamp(0., 1.)
}

/// Relative headcount for a given space. Tough packs can still roll many members.
pub fn pack_density(threat: f32) -> f64 {
    1.18 - 0.75 * f64::from(threat.clamp(0., 1.))
}

/// Compare magical ways and outfits with their peers throughout the danger range.
/// Civilian professions do not depend on the danger of their home.
pub(crate) fn magic_weight(rank: Role, threat: f32, words: &[content::formula::Word]) -> f64 {
    if hostile(rank) && words.iter().any(|w| w.text == "magic") {
        let t = f64::from(threat.clamp(0., 1.));
        0.48 + 0.5 * t + 2.0 * t * t
    } else {
        1.0
    }
}

/// A worm lives in the ground. Other bodies can dig as their way of hunting.
pub fn burrows(words: &[u64]) -> bool {
    ["burrowing", "burrower"]
        .iter()
        .any(|word| words.contains(&content::formula::Word::key(word)))
}

/// What a creature is grown for.
#[derive(Clone, Debug)]
pub struct Circumstances {
    /// Words of the country: tags of its biome and part, or of the place it is met.
    pub tags: Vec<String>,
    pub rank: Role,
    /// 0 for the first creatures met, 1 for the last.
    pub threat: f32,
    /// Of a dungeon or event.
    pub theme: Option<String>,
    pub hour: Option<Hour>,
    /// Fire, ice, spark, poison: a word like the others.
    pub element: Option<String>,
    /// What somebody wants to see: wherever it could be chosen, it is. Nothing in a world asks for any.
    pub asks: Asks,
}

impl Default for Circumstances {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            rank: Role::Enemy,
            threat: 0.3,
            theme: None,
            hour: None,
            element: None,
            asks: Asks::default(),
        }
    }
}

/// The word a rank goes by.
pub const fn rank_word(rank: Role) -> &'static str {
    match rank {
        Role::Hero => "hero",
        Role::Folk => "folk",
        Role::Critter => "critter",
        Role::Enemy => "enemy",
        Role::Miniboss => "miniboss",
        Role::Boss => "boss",
    }
}

/// Whether it is one of those the hero has to fear. They share the word `foe`.
const fn hostile(rank: Role) -> bool {
    matches!(rank, Role::Enemy | Role::Miniboss | Role::Boss)
}

impl Circumstances {
    pub fn words(&self) -> Words {
        let mut w = Words::default();
        self.tags.iter().for_each(|t| w.add(t));
        w.add(rank_word(self.rank));
        if hostile(self.rank) {
            w.add("foe");
        }
        if self.threat > 0.6 {
            w.add("dire");
        }
        self.theme
            .iter()
            .chain(&self.element)
            .for_each(|t| w.add(t));
        match self.hour {
            Some(Hour::Night) => w.add("night"),
            Some(Hour::Day) => w.add("day"),
            None => {}
        }
        w
    }
}

/// All its members come from here: [`Species::member`].
#[derive(Clone, Debug)]
pub struct Species {
    pub seed: u64,
    pub plan: Ref<Plan>,
    pub way: Ref<Way>,
    pub breed: Option<Ref<Breed>>,
    pub variant: Option<Ref<Variant>>,
    pub showdown: Option<Ref<Showdown>>,
    pub rank: Role,
    pub threat: f32,
    pub words: Words,
    pub asks: Asks,
}

impl Species {
    pub fn new(plan: Ref<Plan>, c: &Circumstances, seed: u64, content: &Content) -> Self {
        Self::make(plan, None, c, seed, content)
    }

    /// One somebody thought out.
    pub fn of_breed(breed: Ref<Breed>, c: &Circumstances, seed: u64, content: &Content) -> Self {
        Self::make(content.breeds[breed].plan, Some(breed), c, seed, content)
    }

    fn make(
        plan: Ref<Plan>,
        breed: Option<Ref<Breed>>,
        c: &Circumstances,
        seed: u64,
        content: &Content,
    ) -> Self {
        let p = &content.plans[plan];
        let root = Rng::new(seed);
        let mut words = c.words();
        words.all(&p.words);
        if let Some(b) = breed {
            words.all(&content.breeds[b].words);
        }
        let settled = breed.and_then(|b| content.breeds[b].way);
        let way = settled.or_else(|| {
            choose(
                c.asks,
                &content.ways,
                &words,
                &mut root.fork("way"),
                |r, w| {
                    let own = p.ways.iter().find(|(q, _)| *q == r)?;
                    Some((
                        &w.fit,
                        f64::from(own.1) * magic_weight(c.rank, c.threat, &w.words),
                    ))
                },
            )
        });
        // The first is what the plan is mostly for, should no way of life suit the circumstances.
        let way = way.unwrap_or(p.ways[0].0);
        words.add(content.ways.name(way));
        words.all(&content.ways[way].words);
        let mut out = Self {
            seed,
            plan,
            way,
            breed,
            variant: None,
            showdown: None,
            rank: c.rank,
            threat: c.threat,
            words,
            asks: c.asks,
        };
        if matches!(c.rank, Role::Miniboss | Role::Boss) {
            out.stage(content);
        }
        out
    }

    /// Gives a miniboss or boss the idea its fight is about.
    fn stage(&mut self, content: &Content) {
        let settled = self.breed.map(|b| &content.breeds[b].showdowns);
        let mut rng = Rng::new(self.seed).fork("showdown");
        self.showdown = choose(
            self.asks,
            &content.showdowns,
            &self.words,
            &mut rng,
            |r, s| {
                let ok = settled.is_none_or(|b| b.is_empty() || b.contains(&r));
                ok.then_some((&s.fit, 1.0))
            },
        );
        if let Some(s) = self.showdown {
            self.words.all(&content.showdowns[s].words);
        }
    }

    /// As plain numbers, for the map. [`Species::of`] is the way back.
    pub fn grown(&self, member: u64) -> core_::Grown {
        core_::Grown {
            seed: self.seed,
            member,
            plan: self.plan.index,
            way: self.way.index,
            breed: self.breed.map(|r| r.index),
            variant: self.variant.map(|r| r.index),
            showdown: self.showdown.map(|r| r.index),
            rank: self.rank as u8,
            threat: self.threat,
            words: self.words.keys().to_vec(),
        }
    }

    /// None for numbers that this content does not have.
    pub fn of(g: &core_::Grown, content: &Content) -> Option<Self> {
        fn known<T>(i: u16, of: &content::Set<T>) -> Option<Ref<T>> {
            (usize::from(i) < of.len()).then(|| Ref::new(i))
        }
        fn maybe<T>(i: Option<u16>, of: &content::Set<T>) -> Option<Option<Ref<T>>> {
            i.map_or(Some(None), |i| known(i, of).map(Some))
        }
        const RANKS: [Role; 6] = [
            Role::Hero,
            Role::Folk,
            Role::Critter,
            Role::Enemy,
            Role::Miniboss,
            Role::Boss,
        ];
        Some(Self {
            seed: g.seed,
            plan: known(g.plan, &content.plans)?,
            way: known(g.way, &content.ways)?,
            breed: maybe(g.breed, &content.breeds)?,
            variant: maybe(g.variant, &content.variants)?,
            showdown: maybe(g.showdown, &content.showdowns)?,
            rank: *RANKS.get(usize::from(g.rank))?,
            threat: g.threat,
            words: Words::of(g.words.clone()),
            asks: Asks::default(),
        })
    }

    /// Whose upper body it has, if its plan carries one.
    pub fn upper(&self, content: &Content) -> Option<Ref<Plan>> {
        content.plans[self.plan].joined.as_ref()?;
        let mut rng = Rng::new(self.seed).fork("upper");
        let all = content.plans.iter();
        let all: Vec<_> = all
            .filter_map(|(r, _, p)| Some((r, self.words.weigh(&p.above.as_ref()?.fit))))
            .collect();
        rng.weighted(all.iter().map(|a| a.1)).map(|i| all[i].0)
    }

    /// The thing it passes for, if its plan does that.
    pub fn sham<'c>(&self, content: &'c Content) -> Option<&'c Sham> {
        let all = &content.plans[self.plan].things;
        let mut rng = Rng::new(self.seed).fork("guise");
        let likely = all.iter().map(|s| self.words.weigh(&s.fit));
        rng.weighted(likely).map(|i| &all[i]).or(all.first())
    }

    /// One of them. The same number is the same creature.
    pub fn member(&self, member: u64, content: &Content) -> Creature {
        grow::grow(self, member, content)
    }

    /// Relatives that could live here too.
    pub fn variants(&self, content: &Content) -> Vec<Self> {
        content
            .variants
            .iter()
            .filter(|(.., v)| self.words.weigh(&v.fit) > 0.0)
            .map(|(r, ..)| self.varied(r, content))
            .collect()
    }

    /// One of them. None when only rare ones fit and none came up.
    pub fn relative(&self, rng: &mut Rng, content: &Content) -> Option<Self> {
        let likely: f64 = content
            .variants
            .iter()
            .map(|(.., v)| self.words.weigh(&v.fit))
            .sum();
        if !rng.chance(likely.min(1.0)) {
            return None;
        }
        let one = choose(self.asks, &content.variants, &self.words, rng, |_, v| {
            Some((&v.fit, 1.0))
        })?;
        Some(self.varied(one, content))
    }

    pub fn varied(&self, variant: Ref<Variant>, content: &Content) -> Self {
        let v = &content.variants[variant];
        Self {
            variant: Some(variant),
            threat: (self.threat + v.threat).clamp(0.0, 1.0),
            ..self.clone()
        }
    }

    /// The one the others look up to: the same creature, grown into a miniboss.
    pub fn champion(&self, content: &Content) -> Self {
        let mut out = self.clone();
        out.rank = Role::Miniboss;
        out.words.add(rank_word(Role::Miniboss));
        out.words.add("champion");
        out.stage(content);
        out
    }
}

/// Tilt the mix of body weights, keeping every compatible body in the draw.
/// Near either end the preferred extreme has about four times the odds of
/// the other. The middle of the journey keeps the authored mix.
fn size_bias(c: &Circumstances, p: &Plan) -> f64 {
    if c.rank != Role::Enemy {
        return 1.0;
    }
    let bulk = f64::from(p.weight.clamp(1, 3)) - 2.0;
    let along = f64::from(c.threat.clamp(0.0, 1.0)) * 2.0 - 1.0;
    1.0 + 0.62 * bulk * along
}

/// A plan that goes with the circumstances.
pub fn plan_for(c: &Circumstances, rng: &mut Rng, content: &Content) -> Option<Ref<Plan>> {
    choose(c.asks, &content.plans, &c.words(), rng, |_, p| {
        Some((&p.fit, size_bias(c, p)))
    })
}

/// The best looking of a handful of species of one plan, by their pictures. Dearer than [`Species::new`]: some
/// milliseconds, for what is made once per region.
pub fn best_of(
    plan: Ref<Plan>,
    c: &Circumstances,
    seed: u64,
    handful: usize,
    beside: &[judge::Look],
    content: &Content,
) -> (Species, judge::Look) {
    let root = Rng::new(seed).fork("handful");
    let palette = art::Palette::new(&content.ramps);
    let all = (0..handful.max(1) as u64).map(|i| {
        let s = Species::new(plan, c, root.nth(i).next_u64(), content);
        let model = s.member(0, content).model;
        let (mut look, front) = judge::glance(&model, &palette);
        let near = beside.iter().map(|b| look.apart(b)).fold(1.0, f32::min);
        // As good as it can be, should its face be seen from everywhere.
        look.face = 1.0;
        (look.score() + near, near, s, look, model, front)
    });
    let mut all: Vec<_> = all.enumerate().collect();
    all.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    // Looking for the face takes most of the time, so only those are asked that could still win. Of equals the first.
    let mut best: Option<(f32, usize, Species, judge::Look)> = None;
    for (i, (most, near, s, mut look, model, front)) in all {
        let wins = |v: f32| {
            let better = |b: &(f32, usize, _, _)| v > b.0 || v == b.0 && i < b.1;
            best.as_ref().is_none_or(better)
        };
        if !wins(most) {
            continue;
        }
        look.face = judge::faces(&model, &front);
        let score = look.score() + near;
        if wins(score) {
            best = Some((score, i, s, look));
        }
    }
    let (.., s, look) = best.expect("a handful is one or more");
    (s, look)
}

/// A named local species competes with the ordinary regional fauna.
/// The latter keeps a fixed share of the draw even in a haunted place.
pub fn local_enemy(c: &Circumstances, rng: &mut Rng, content: &Content) -> Option<Species> {
    if c.rank != Role::Enemy {
        return None;
    }
    let words = c.words();
    let choices = content
        .breeds
        .iter()
        .filter(|(_, _, b)| b.ranks.contains(&Role::Enemy));
    let choices: Vec<_> = choices
        .filter_map(|(r, _, b)| {
            let w = words.weigh(&b.fit);
            (w > 0.0).then_some((r, w))
        })
        .collect();
    let k = rng.weighted(choices.iter().map(|(_, w)| *w).chain([14.0]))?;
    Some(Species::of_breed(
        choices.get(k)?.0,
        c,
        rng.next_u64(),
        content,
    ))
}

/// The species of a region: `many` on average. Each differs from those before it in how it lives, moves and
/// looks, as far as there are plans for that here.
pub fn region(c: &Circumstances, many: f64, seed: u64, content: &Content) -> Vec<Species> {
    regional(c, many, seed, content, false)
}

/// A surface habitat can contain several packs of differing strength.
pub fn packs(c: &Circumstances, many: f64, seed: u64, content: &Content) -> Vec<Species> {
    regional(c, many, seed, content, true)
}

fn regional(
    c: &Circumstances,
    many: f64,
    seed: u64,
    content: &Content,
    mixed: bool,
) -> Vec<Species> {
    let root = Rng::new(seed);
    let n = root.fork("many").poisson((many - 1.0).max(0.0)) + 1;
    // Seldom far from what was asked for: one creature does not make a country.
    let n = n.clamp((many * 0.6).ceil().max(1.0) as _, (many * 1.6).ceil() as _);
    let mut out: Vec<Species> = Vec::new();
    let mut looks = Vec::new();
    for i in 0..n as u64 {
        let mut rng = root.nth(i);
        let pack;
        let c = if mixed {
            pack = Circumstances {
                threat: pack_threat(c.threat, &mut rng.fork("danger")),
                ..c.clone()
            };
            &pack
        } else {
            c
        };
        let words = c.words();
        if let Some(s) = local_enemy(c, &mut rng.fork("local"), content)
            && !out.iter().any(|other| other.breed == s.breed)
        {
            out.push(s);
            continue;
        }
        let plan = choose(c.asks, &content.plans, &words, &mut rng, |r, p| {
            // Seldom the same body twice.
            let had = out.iter().filter(|s| s.plan == r).count();
            Some((&p.fit, size_bias(c, p) * [1.0, 0.04][had.min(1)]))
        });
        let Some(plan) = plan else { continue };
        let (s, look) = best_of(plan, c, rng.next_u64(), 4, &looks, content);
        out.push(s);
        looks.push(look);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_floors_rule_out_worms_and_other_burrowers() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let worm = c.plans.find("worm").unwrap();
        let crawler = c.plans.find("crawler").unwrap();
        let way = c.ways.find("burrower").unwrap();
        for rank in [Role::Enemy, Role::Miniboss, Role::Boss] {
            let mut here = Circumstances {
                rank,
                asks: Asks([Some(("plans", worm.index)), Some(("ways", way.index))]),
                ..Default::default()
            };
            let picks = |here: &Circumstances| plan_for(here, &mut Rng::new(1), &c);
            let digs =
                |here: &Circumstances| burrows(Species::new(crawler, here, 1, &c).words.keys());
            assert_eq!(picks(&here), Some(worm));
            assert!(digs(&here));
            here.tags.push("hard".into());
            assert_ne!(picks(&here).unwrap(), worm);
            assert!(!digs(&here));
        }
    }

    #[test]
    fn stronger_packs_are_rarer_and_smaller() {
        let root = Rng::new(27);
        let mut count = [0; 2];
        let mut members = [0; 2];
        for i in 0..2048 {
            let mut rng = root.nth(i);
            let threat = pack_threat(0.55, &mut rng);
            let class = usize::from(threat > 0.65);
            count[class] += 1;
            members[class] += rng.poisson(4.0 * pack_density(threat));
        }
        println!("normal / hard groups {count:?}, members {members:?}");
        assert!(count[1] > 100 && count[1] < count[0] / 2);
        assert!(members[1] * count[0] < members[0] * count[1]);
    }
}
