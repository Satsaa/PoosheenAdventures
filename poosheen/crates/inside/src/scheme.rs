//! From a brief to a plan: which idea the place is about, and the rooms and ways it takes.

use crate::brief::{Brief, Mouth};
use content::{
    Ability, Content, Hinge, Idea, Lives, Move, Need, Reach, Ref, Stands, Theme, Thing, Uses, Why,
};
use core_::Rng;
use graph::grammar::{self, EdgeId, NodeId, Rule};
use graph::plan::{self, Bar, DataRule, Gift, Path, Plan, Site, Story, Worked, flaws};
use std::collections::BTreeMap;

pub struct Scheme {
    pub plan: Plan,
    pub idea: Ref<Idea>,
    pub theme: Ref<Theme>,
    /// The place of each entrance of the brief.
    pub mouths: Vec<NodeId>,
    /// Signals below this move the state of the whole place on.
    pub states: u32,
}

/// The word of places with another way out.
const EXIT: &str = "exit";
/// Rules that ask for what is found in a place, for places where nothing else does.
const TEACHES: &str = "teaches";
/// Rules that break up long rows of rooms.
const BRANCHES: &str = "branches";

pub fn draw(brief: &Brief, content: &Content, rng: &Rng) -> Scheme {
    let theme = brief
        .theme
        .unwrap_or_else(|| theme(brief, content, &mut rng.fork("theme")));
    let idea = idea(brief, content, theme, &mut rng.fork("idea"));
    let about = &content.ideas[idea];
    let place = &content.places[brief.place];

    let central: Vec<Ref<Ability>> = match &about.turns_on {
        Hinge::Treasure(a) if a.is_empty() => granted(brief, content),
        Hinge::Held(a) if a.is_empty() => brief.have.clone(),
        Hinge::Treasure(a) | Hinge::Held(a) => a.clone(),
        _ => Vec::new(),
    };
    let carries = |_: EdgeId, bar: &Bar| match bar {
        Bar::Can(a) if !can_bar(content, *a) => 0.0,
        Bar::Can(a) if central.contains(a) => 8.0,
        Bar::Can(_) => 1.0,
        Bar::During(_) => 0.0,
        _ => 1.0,
    };
    let offers = |t: Ref<Thing>| {
        let grants = content.things[t]
            .item
            .as_ref()
            .is_some_and(|i| !i.grants.is_empty());
        // Only what the brief asks for teaches anything new here.
        if grants && !brief.holds.contains(&t) {
            0.0
        } else {
            1.0
        }
    };
    let mut story = Story::new(content);
    story.have.clone_from(&brief.have);
    story.fits = Some(&carries);
    story.offers = Some(&offers);

    let mut plan = plan::seed();
    let steps = about.as_rule();
    grammar::grow(
        &mut plan,
        &[&DataRule::new(&steps) as &dyn Rule<Site, Path, Story>],
        &mut story,
        &rng.fork("steps"),
        1,
        0.0,
    );
    let states = match about.turns_on {
        Hinge::State(_) => signals(&plan),
        _ => 0,
    };

    story.likes = place
        .rules
        .iter()
        .map(|(t, f)| (t.0.clone(), f64::from(*f)))
        .collect();
    let rules: Vec<DataRule> = content
        .rules
        .iter()
        .filter(|(_, _, r)| {
            place
                .rules
                .iter()
                .any(|(t, _)| r.tags.iter().any(|x| x.0 == t.0))
        })
        .map(|(_, _, r)| DataRule::new(r))
        .collect();
    let rules: Vec<&dyn Rule<Site, Path, Story>> = rules.iter().map(|r| r as _).collect();
    // Rules with this tag, wherever they are: for what a place must not be without.
    let tagged = |tag: &str| -> Vec<DataRule> {
        let all = content.rules.iter().map(|r| r.2);
        let of = all.filter(|r| r.tags.iter().any(|t| t.0 == tag));
        of.map(DataRule::new).collect()
    };
    let (teach, branch) = (tagged(TEACHES), tagged(BRANCHES));
    let mut chances = rng.fork("size");
    let chances = chances.poisson(f64::from(place.grows * brief.size));
    grammar::grow(
        &mut plan,
        &rules,
        &mut story,
        &rng.fork("grow"),
        chances,
        f64::from(place.rest),
    );

    // Homes are not grown, and nobody is to learn or to get lost there.
    let grown = place.grows > 0.0;
    let asked = |a: Ref<Ability>| plan.edges().any(|(_, e)| e.data.bar == Bar::Can(a));
    let new = granted(brief, content);
    if grown && new.iter().any(|a| can_bar(content, *a)) && !new.iter().any(|a| asked(*a)) {
        // What is found here is of use here as well.
        let rules: Vec<&dyn Rule<Site, Path, Story>> = teach.iter().map(|r| r as _).collect();
        grammar::once(&mut plan, &rules, &mut story, &rng.fork("teach"));
    }
    let far = rng.fork("branch");
    let mut rng = rng.fork("rest");
    let mouths = open_mouths(brief, &mut plan, &story, &mut rng);
    hold_all(brief, content, &mut plan, &mut rng);
    if grown {
        // The last of all, when it is known how the rooms hang together.
        let rules: Vec<&dyn Rule<Site, Path, Story>> = branch.iter().map(|r| r as _).collect();
        grammar::finish(&mut plan, &rules, &mut story, &far);
    }
    settle(&mut plan, &story, &mouths, brief);
    tidy(&mut plan, &story, &mouths, brief, states, &mut rng);
    Scheme {
        plan,
        idea,
        theme,
        mouths,
        states,
    }
}

fn granted(brief: &Brief, content: &Content) -> Vec<Ref<Ability>> {
    brief
        .holds
        .iter()
        .filter_map(|t| content.things[*t].item.as_ref())
        .flat_map(|i| i.grants.iter().copied())
        .filter(|a| !brief.have.contains(a))
        .collect()
}

/// Things that shut a way of one tile until the player does something about them.
pub fn stoppers<'c>(
    content: &'c Content,
    fits: impl Fn(&Need) -> bool + 'c,
) -> impl Iterator<Item = (Ref<Thing>, &'c Thing)> {
    content
        .things
        .iter()
        .filter(move |(_, _, t)| t.solid && t.gate.as_ref().is_some_and(|g| fits(&g.needs)))
        .map(|(r, _, t)| (r, t))
}

/// Moves over a gap an ability gives, and which sort of gap: liquid or anything.
pub fn crossings(content: &Content, a: Ref<Ability>) -> impl Iterator<Item = &Move> {
    content.abilities[a]
        .moves
        .iter()
        .map(|m| &content.moves[*m])
        .filter(|m| m.reach == Reach::Swim || m.flies)
}

/// Whether there is any way to make a passage ask for an ability.
fn can_bar(content: &Content, a: Ref<Ability>) -> bool {
    crossings(content, a).next().is_some()
        || stoppers(content, move |n| *n == Need::Can(a))
            .any(|(_, t)| t.stands == Stands::Floor && t.size == (1, 1))
}

/// How well tags are met: the product of the factors of those that are.
pub fn liked(of: &[(String, f32)], has: impl Fn(&str) -> bool) -> f64 {
    of.iter()
        .filter(|(t, _)| has(t))
        .map(|(_, f)| f64::from(*f))
        .product()
}

pub fn lives(of: &[Lives], has: impl Fn(&str) -> bool) -> f64 {
    of.iter()
        .filter(|l| has(&l.at.0))
        .map(|l| f64::from(l.weight))
        .product()
}

fn theme(brief: &Brief, content: &Content, rng: &mut Rng) -> Ref<Theme> {
    let has = |w: &str| brief.has_word(content, w);
    let weights: Vec<f64> = content
        .themes
        .iter()
        .map(|(_, _, t)| {
            if t.of.iter().any(|w| has(&w.0)) {
                f64::from(t.weight) * liked(&t.at, has)
            } else {
                0.0
            }
        })
        .collect();
    Ref::new(rng.weighted(weights).unwrap_or(0) as u16)
}

fn idea(brief: &Brief, content: &Content, theme: Ref<Theme>, rng: &mut Rng) -> Ref<Idea> {
    let has = |w: &str| brief.has_word(content, w);
    let new = granted(brief, content);
    let weigh = |i: &Idea, strict: bool| {
        if strict && !i.of.iter().any(|w| has(&w.0)) || !i.why.contains(&brief.why) {
            return 0.0;
        }
        let bars = |a: &&Ref<Ability>| can_bar(content, **a);
        let turns = match &i.turns_on {
            // What is found here should be what the place is about.
            Hinge::Treasure(a) => {
                let met = new
                    .iter()
                    .filter(bars)
                    .filter(|n| a.is_empty() || a.contains(n));
                8.0 * met.count() as f64 * if a.is_empty() { 0.3 } else { 1.0 }
            }
            Hinge::Held(a) => brief
                .have
                .iter()
                .filter(bars)
                .filter(|h| a.is_empty() || a.contains(h))
                .count()
                .min(1) as f64,
            _ => 1.0,
        };
        let theme = &content.themes[theme];
        let tags = |w: &str| i.tags.iter().any(|t| t.0 == w);
        f64::from(i.weight) * turns * liked(&theme.likes, tags)
    };
    let all = |strict| {
        let w: Vec<f64> = content
            .ideas
            .iter()
            .map(|(_, _, i)| weigh(i, strict))
            .collect();
        w
    };
    let i = rng
        .weighted(all(true))
        .or_else(|| rng.weighted(all(false)))
        .or_else(|| {
            let any = |i: &Idea| f64::from(u8::from(matches!(i.turns_on, Hinge::Nothing)));
            rng.weighted(
                content
                    .ideas
                    .iter()
                    .map(|(_, _, i)| any(i))
                    .collect::<Vec<_>>(),
            )
        });
    Ref::new(i.unwrap_or(0) as u16)
}

pub fn signals(plan: &Plan) -> u32 {
    plan.nodes()
        .flat_map(|(_, s)| &s.gifts)
        .filter_map(|g| match g {
            Gift::Signal(n) => Some(n + 1),
            Gift::Item(_) => None,
        })
        .max()
        .unwrap_or(0)
}

pub fn start(plan: &Plan) -> NodeId {
    plan.nodes()
        .find(|(_, s)| s.start)
        .map_or(NodeId(0), |(n, _)| n)
}

pub fn goal(plan: &Plan) -> NodeId {
    plan.nodes()
        .find(|(_, s)| s.goal)
        .map_or(NodeId(0), |(n, _)| n)
}

/// Gives every entrance its place in the plan. One that can be used first leads to where one gets freely
/// from the start, so that it goes around nothing. The others come out far in.
fn open_mouths(brief: &Brief, plan: &mut Plan, story: &Story, rng: &mut Rng) -> Vec<NodeId> {
    let (first, last) = (start(plan), goal(plan));
    let mut mouths = vec![first];
    for (k, e) in brief.entrances.iter().enumerate().skip(1) {
        // A passage ends where it leads out.
        if k == 1 && brief.why == Why::Passage {
            mouths.push(last);
            continue;
        }
        let free = plan.distances(first, |e| {
            e.data.bar == Bar::Open && !e.data.drop && !e.data.secret && !e.data.sight
        });
        let far = plan.distances(first, |e| !e.data.sight);
        let weight = |(n, s): (NodeId, &Site)| {
            let at = n.0 as usize;
            let busy = plan.at(n).count() as f64;
            let secret = s.words.iter().any(|w| w == "secret");
            if mouths.contains(&n) || secret || e.first && free[at] == u32::MAX {
                0.0
            } else {
                f64::from(far[at].min(30)) / (1.0 + busy)
            }
        };
        let at = rng.weighted(plan.nodes().map(weight).collect::<Vec<_>>());
        let at = at
            .and_then(|i| plan.nodes().nth(i))
            .map_or(first, |(n, _)| n);
        let n = plan.add(Site {
            words: vec![EXIT.into()],
            ..Site::default()
        });
        let way = plan.join(at, n, Path::default());
        if !e.first && !flaws(plan, story).is_empty() {
            plan.change_edge(way, |p| p.drop = false);
        }
        mouths.push(n);
    }
    for (n, e) in mouths.iter().zip(&brief.entrances) {
        let word = match e.mouth {
            Mouth::Door => "door",
            Mouth::Hole { .. } => "landing",
            Mouth::Dive => "dive",
        };
        plan.change(*n, |s| s.words.push(word.into()));
    }
    mouths
}

/// Puts what the brief asks for and the plan has not placed yet: the end first, then where something nice
/// lies anyway, never behind a secret. An end that is left with nothing gets something nice.
fn hold_all(brief: &Brief, content: &Content, plan: &mut Plan, rng: &mut Rng) {
    let secret = |plan: &Plan, n: NodeId| {
        let d = plan.distances(start(plan), |e| !e.data.secret && !e.data.sight);
        d[n.0 as usize] == u32::MAX
    };
    for t in &brief.holds {
        let there = |s: &Site| s.gifts.contains(&Gift::Item(*t));
        if plan.nodes().any(|(_, s)| there(s)) {
            continue;
        }
        let nice = |s: &Site| {
            s.gifts.iter().position(|g| match g {
                Gift::Item(i) => {
                    let i = content.things[*i].item.as_ref();
                    !brief.holds.iter().any(|h| *g == Gift::Item(*h))
                        && i.is_some_and(|i| i.grants.is_empty() && i.uses != Uses::Once)
                }
                Gift::Signal(_) => false,
            })
        };
        let end = goal(plan);
        let free = plan.get(end).is_some_and(|s| s.gifts.is_empty());
        let swap = plan
            .nodes()
            .filter(|(n, _)| !secret(plan, *n))
            .find_map(|(n, s)| Some((n, nice(s)?)));
        match swap {
            _ if free => plan.change(end, |s| s.gifts.push(Gift::Item(*t))),
            Some((n, i)) => plan.change(n, |s| s.gifts[i] = Gift::Item(*t)),
            None => plan.change(end, |s| s.gifts.push(Gift::Item(*t))),
        }
    }
    let end = goal(plan);
    let bare = plan
        .get(end)
        .is_some_and(|s| s.gifts.is_empty() && !s.start);
    if bare
        && !brief.holds.is_empty()
        && let Some(t) = rng.pick(&treats(brief, content))
    {
        plan.change(end, |s| s.gifts.push(Gift::Item(*t)));
    }
}

/// Things found for their own sake that belong here.
fn treats(brief: &Brief, content: &Content) -> Vec<Ref<Thing>> {
    let all = content.things.iter().filter(|(_, _, t)| {
        t.item.as_ref().is_some_and(|i| i.grants.is_empty())
            && t.tags.iter().any(|x| x.0 == "treasure")
            && (t.lives.is_empty() || t.lives.iter().any(|l| brief.has_word(content, &l.at.0)))
    });
    all.map(|t| t.0).collect()
}

/// How much is wrong with a plan, for whoever comes in by any of the entrances one may use first.
fn faults(plan: &mut Plan, story: &Story, mouths: &[NodeId], brief: &Brief) -> usize {
    let first = start(plan);
    let mut n = 0;
    for (a, _) in mouths.iter().zip(&brief.entrances).filter(|m| m.1.first) {
        plan.change(first, |s| s.start = false);
        plan.change(*a, |s| s.start = true);
        n += flaws(plan, story).len();
        plan.change(*a, |s| s.start = false);
        plan.change(first, |s| s.start = true);
    }
    n
}

/// Opens what does not hold for somebody who comes in by another entrance first.
pub fn settle(plan: &mut Plan, story: &Story, mouths: &[NodeId], brief: &Brief) {
    let bad = |plan: &mut Plan| faults(plan, story, mouths, brief);
    let mut now = bad(plan);
    while now > 0 {
        let doubtful: Vec<EdgeId> = plan
            .edges()
            .filter(|(_, e)| !e.data.sight && (e.data.bar != Bar::Open || e.data.drop))
            .map(|(e, _)| e)
            .collect();
        // The one whose opening helps most.
        let mut best: Option<(usize, EdgeId)> = None;
        for e in doubtful {
            let old = plan.edge(e).map(|e| e.data.clone()).unwrap_or_default();
            plan.change_edge(e, |p| (p.bar, p.drop) = (Bar::Open, false));
            let n = bad(plan);
            plan.change_edge(e, |p| *p = old);
            if best.is_none_or(|b| n < b.0) {
                best = Some((n, e));
            }
        }
        let Some((n, e)) = best else { return };
        plan.change_edge(e, |p| (p.bar, p.drop) = (Bar::Open, false));
        now = n;
    }
}

/// Which of the locks something is used up on.
fn lock_of<'a>(content: &Content, g: &Gift, locks: &'a BTreeMap<String, usize>) -> Option<&'a str> {
    let Gift::Item(t) = g else { return None };
    let t = &content.things[*t];
    t.item.as_ref().filter(|i| i.uses == Uses::Once)?;
    let mut tags = t.tags.iter();
    tags.find_map(|x| locks.get_key_value(&x.0).map(|l| l.0.as_str()))
}

/// Takes away keys there are more of than locks. Any key opens any lock of its sort, but not every one is had before
/// it: the one goes that is missed least.
fn spare(
    plan: &mut Plan,
    story: &Story,
    mouths: &[NodeId],
    brief: &Brief,
    locks: &BTreeMap<String, usize>,
) {
    for (tag, many) in locks {
        loop {
            let mut keys: Vec<(NodeId, usize)> = Vec::new();
            for (n, s) in plan.nodes() {
                for (i, g) in s.gifts.iter().enumerate() {
                    if lock_of(story.content, g, locks) == Some(tag.as_str()) {
                        keys.push((n, i));
                    }
                }
            }
            if keys.len() <= *many {
                break;
            }
            let mut best: Option<(usize, NodeId, usize)> = None;
            for (n, i) in keys.into_iter().rev() {
                let old = plan.get(n).map(|s| s.gifts.clone()).unwrap_or_default();
                plan.change(n, |s| {
                    s.gifts.remove(i);
                });
                let bad = faults(plan, story, mouths, brief);
                plan.change(n, |s| s.gifts = old);
                if best.is_none_or(|b| bad < b.0) {
                    best = Some((bad, n, i));
                }
            }
            let Some((_, n, i)) = best else { break };
            plan.change(n, |s| {
                s.gifts.remove(i);
            });
        }
    }
}

/// Takes away what nothing asks for any more, and gives ends that were left empty something nice.
pub fn tidy(
    plan: &mut Plan,
    story: &Story,
    mouths: &[NodeId],
    brief: &Brief,
    states: u32,
    rng: &mut Rng,
) {
    let content = story.content;
    let mut wanted: BTreeMap<String, usize> = BTreeMap::new();
    let mut heard = Vec::new();
    for (_, e) in plan.edges() {
        match &e.data.bar {
            Bar::Spend(t) => *wanted.entry(t.clone()).or_default() += 1,
            Bar::Signal(s) => heard.push(*s),
            _ => {}
        }
    }
    spare(plan, story, mouths, brief, &wanted);
    let nodes: Vec<NodeId> = plan.nodes().map(|(n, _)| n).collect();
    for n in &nodes {
        let site = plan.get(*n).cloned().unwrap_or_default();
        let kept: Vec<Gift> = site
            .gifts
            .iter()
            .filter(|g| match g {
                Gift::Signal(s) => heard.contains(s) || *s < states,
                Gift::Item(t) => {
                    let i = content.things[*t].item.as_ref();
                    i.is_none_or(|i| i.uses != Uses::Once) || lock_of(content, g, &wanted).is_some()
                }
            })
            .copied()
            .collect();
        if kept.len() != site.gifts.len() {
            plan.change(*n, |s| s.gifts = kept.clone());
        }
        let ways = plan.at(*n).filter(|(_, e)| !e.data.sight).count();
        let end = ways < 2 && !site.start && !site.goal;
        if end
            && kept.is_empty()
            && !site.words.iter().any(|w| w == EXIT)
            && let Some(t) = rng.pick(&treats(brief, content))
        {
            plan.change(*n, |s| s.gifts.push(Gift::Item(*t)));
        }
    }
}

/// How far along each place is, 0 to 1, and the places on the shortest walk to the end.
pub fn course(plan: &Plan, story: &Story) -> (BTreeMap<NodeId, f32>, Vec<NodeId>) {
    let w = Worked::new(plan, story, true);
    let far = plan.distances(start(plan), |e| !e.data.sight);
    let round = |n: NodeId| w.place.get(&n).and_then(|p| w.base.round(*p)).unwrap_or(0);
    let value = |n: NodeId| f32::from(round(n)) * 2.0 + far[n.0 as usize].min(99) as f32;
    let most = plan.nodes().map(|(n, _)| value(n)).fold(1.0, f32::max);
    let depth = plan.nodes().map(|(n, _)| (n, value(n) / most)).collect();
    // Every place the walk to the end sets foot in.
    let mut critical = vec![start(plan)];
    for step in w.walk(plan, story.content, goal(plan)).unwrap_or_default() {
        if let Some(places) = step.strip_prefix("go") {
            critical.extend(places.split(' ').filter_map(|p| p.parse().ok()).map(NodeId));
        }
    }
    critical.sort_unstable();
    critical.dedup();
    (depth, critical)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key that lies behind the only lock left opens nothing, so it is the other one that stays.
    #[test]
    fn the_key_one_can_get_to_stays() {
        let content = Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let key = Gift::Item(content.things.find("small-key").expect("a key"));
        let mut plan = plan::seed();
        let (first, last) = (start(&plan), goal(&plan));
        let holds = |gifts: Vec<Gift>| Site {
            gifts,
            ..Site::default()
        };
        let way = plan.edges().next().expect("a way").0;
        plan.cut(way);
        let behind = plan.add(holds(vec![key]));
        let nook = plan.add(holds(vec![key]));
        let door = Path {
            bar: Bar::Spend("small-key".into()),
            ..Path::default()
        };
        plan.join(first, behind, door);
        plan.join(behind, last, Path::default());
        plan.join(first, nook, Path::default());

        let brief = Brief::new(content.places.find("ruin").expect("a ruin"), Why::Secret);
        let story = Story::new(&content);
        tidy(
            &mut plan,
            &story,
            &[first],
            &brief,
            0,
            &mut Rng::new(1).fork("tidy"),
        );
        assert_eq!(plan.get(nook).map(|s| s.gifts.clone()), Some(vec![key]));
        assert_eq!(plan.get(behind).map(|s| s.gifts.clone()), Some(Vec::new()));
        assert_eq!(flaws(&plan, &story), Vec::<String>::new());
    }
}

#[cfg(test)]
mod odds {
    use super::*;

    /// How hard a place is shifts the odds of what it is built of, evenly and without ever settling them.
    #[test]
    fn harder_places_are_darker_more_often_and_never_always() {
        const MANY: usize = 1500;
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        for name in ["dungeon", "cave"] {
            let (place, ..) = c.places.iter().find(|p| p.1 == name).expect("a place");
            let shares = [0.0, 0.25, 0.5, 0.75, 1.0].map(|hard| {
                let mut of = [0; 3];
                for seed in 0..MANY {
                    let mut rng = Rng::new(seed as u64);
                    let mut b = Brief::new(place, content::Why::Quest);
                    b.tier = c.tier(hard, &mut rng);
                    let theme = &c.themes[theme(&b, &c, &mut rng)];
                    let is = |tag: &str| theme.tags.iter().any(|t| t.0 == tag);
                    let sort = if is("black") {
                        0
                    } else {
                        1 + usize::from(!is("fire"))
                    };
                    of[sort] += 1;
                }
                of.map(|n| n as f32 / MANY as f32)
            });
            let [black, fire, other] = [0, 1, 2].map(|i| shares.map(|s| s[i]));
            println!("{name}: black {black:?}, fire {fire:?}, other {other:?}");
            assert!(black.is_sorted(), "{name}: black {black:?}");
            assert!(
                black[4] > 0.25 && black[4] < 0.75,
                "{name}: black {black:?}"
            );
            assert!(black[0] > 0.0 && black[0] < 0.05, "{name}: black {black:?}");
            assert!(
                fire[3] > 2.0 * fire[0] && fire[0] > 0.0,
                "{name}: fire {fire:?}"
            );
            assert!(other[4] > 0.1, "{name}: neither {other:?}");
        }
        // No odds are nothing: whatever is found late may be found early once, and the other way around.
        let tier = |w: &str| c.tiers.iter().any(|t| t.1 == w);
        for (_, name, t) in c.themes.iter() {
            let never = t.at.iter().any(|(w, f)| tier(w) && *f <= 0.0);
            assert!(
                !never,
                "themes/{name} is ruled out somewhere by how hard it is"
            );
        }
    }
}
