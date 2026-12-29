//! Says what was made and why, for people.

use crate::check::Verdict;
use crate::make::{Chamber, NOBODY, Plane, Work, finished_rooms, finished_ways};
use crate::{Inside, Threshold};
use content::{Content, Idea, Mood, Ref, Theme};
use core_::{Dir8, Form, Link, Tile};
use graph::grammar::{Item, NodeId};
use graph::plan::{self, Bar, Gift, Plan, Worked};

/// Why a room is here: what it is for, what it means to the idea of the place, what lies in it, and which
/// rule of the plan asked for it.
pub fn reasons(w: &Work, n: NodeId) -> Vec<String> {
    let c = &w.rooms[&n];
    let part = &w.cast.part[&n];
    let mut out = vec![w.content.rooms[c.purpose].about.clone()];
    let beats = w.idea.beats.iter();
    out.extend(
        beats
            .filter(|b| part.words.contains(&b.word))
            .map(|b| b.says.clone()),
    );
    for g in w.plan.get(n).iter().flat_map(|s| &s.gifts) {
        out.push(match g {
            Gift::Item(t) => format!("holds the {}", w.content.things[*t].name.to_lowercase()),
            Gift::Signal(s) => format!("gives signal {s}: {}", w.signals[*s as usize].about),
        });
    }
    if let Some(r) = w.riddles.iter().find(|r| r.node == n.0) {
        let p = &r.puzzle.proof;
        out.push(format!(
            "a puzzle of {} steps, {:.0}% luck",
            p.steps,
            p.luck * 100.0
        ));
    }
    let foes = w.foes.iter().filter(|f| f.node == n.0).count();
    if foes > 0 {
        let what = if w.content.rooms[c.purpose].lord.is_some() {
            "a lord"
        } else {
            "foes"
        };
        out.push(format!("{what} to beat: {foes}"));
    }
    if let Some(rule) = plan::why(&w.plan, Item::Node(n)).last() {
        out.push(format!(
            "planned by \"{}\"",
            rule.split(" at ").next().unwrap_or(rule)
        ));
    }
    out
}

/// How dark each tile of a floor is, or nothing where no room is dark. The walls of a room are as dark as it is, and so is
/// the floor that they cut. Those of the rooms beside are not, as the top of a wall lies between.
fn shade<'a>(plane: &Plane, dark: impl Iterator<Item = &'a Chamber>) -> Vec<f32> {
    let area = &plane.area;
    let mut out = Vec::new();
    for c in dark {
        out.resize(area.tiles.len(), 1.0);
        let shows = |t: &Tile| t.cells.iter().any(|c| c.form != Form::Void);
        let around = c.tiles.iter().flat_map(|p| Dir8::ALL.map(|d| p.step(d)));
        let edge = around
            .filter(|q| plane.owner(*q) == NOBODY)
            .filter(|q| area.tile(*q).is_some_and(shows));
        for p in c.tiles.iter().copied().chain(edge) {
            out[area.index(p)] = c.gloom;
        }
    }
    out
}

pub fn finish(
    w: Work,
    idea: Ref<Idea>,
    theme: Ref<Theme>,
    doors: Vec<Threshold>,
    verdict: Verdict,
) -> (Inside, Plan) {
    let mut rng = w.rng.fork("name");
    let word = rng.pick(&w.theme.words).cloned().unwrap_or_default();
    let name = format!("{word} {}", w.place.name);
    let (rooms, ways) = (finished_rooms(&w), finished_ways(&w));
    let mut areas = Vec::new();
    let many = w.planes.len();
    let light = w.brief.tier.map_or(1.0, |t| w.content.tiers[t].light);
    let dim = rng.range(f64::from(w.theme.dim.0), f64::from(w.theme.dim.1)) as f32 * light;
    // What the place is says more about its light than what it is made of.
    let own = if w.place.moods.is_empty() {
        &w.theme.moods
    } else {
        &w.place.moods
    };
    let suits = |m: Ref<Mood>| {
        let has = |t: &str| w.brief.has_word(w.content, t);
        crate::scheme::liked(&w.content.moods[m].at, has)
    };
    let mood = rng
        .weighted(own.iter().map(|m| f64::from(m.1) * suits(m.0)))
        .map(|i| own[i].0.index);
    let dark: Vec<_> = w.rooms.values().filter(|c| c.dark).collect();
    // Doors on both sides of a wall lead to each other.
    let mut links: Vec<Link> = w.links.into_iter().map(|l| l.1).collect();
    for h in w.holes.iter().filter(|h| !h.open) {
        let Some(e) = w.plan.edge(h.edge).filter(|e| !e.data.sight) else {
            continue;
        };
        let k = h.plane as u32;
        let ends = h.rows[0].iter().zip(&h.rows[h.rows.len() - 1]);
        links.extend(ends.map(|(a, b)| Link {
            from: (k, *a),
            to: (k, *b),
            back: !e.data.drop,
        }));
    }
    for (k, p) in w.planes.into_iter().enumerate() {
        let shade = shade(&p, dark.iter().copied().filter(|c| c.plane == k));
        let mut a = p.area;
        a.name = if many > 1 {
            format!("{name}, floor {}", a.floor)
        } else {
            name.clone()
        };
        a.dim = Some(dim);
        a.mood = mood;
        a.shade = shade;
        areas.push(a);
    }
    let inside = Inside {
        name,
        idea,
        theme,
        areas,
        links,
        doors,
        rooms,
        ways,
        riddles: w.riddles,
        treasures: w.treasures,
        foes: w.foes,
        signals: w.signals,
        stood: w.stood,
        verdict,
    };
    (inside, w.plan)
}

impl Inside {
    /// The whole place in words: every room with its reasons, every way, and a walk through it.
    pub fn describe(&self, brief: &crate::Brief, content: &Content, plan: &Plan) -> String {
        let name = |n: u32| {
            let r = self.rooms.iter().find(|r| r.node == n);
            r.map_or("?", |r| content.rooms[r.purpose].name.as_str())
        };
        let idea = &content.ideas[self.idea];
        let mut out = format!(
            "{} ({}), {} floors, {} rooms\nIdea: {}. {}\n",
            self.name,
            content.themes[self.theme].name,
            self.areas.len(),
            self.rooms.len(),
            idea.name,
            idea.about
        );
        for r in &self.rooms {
            let mark = if r.critical { "*" } else { " " };
            out += &format!(
                "{mark}{:2} {} (floor {}, depth {:.2}, tension {:.1}{})\n",
                r.node,
                name(r.node),
                self.areas[r.area as usize].floor,
                r.depth,
                r.tension,
                if r.dark { ", dark" } else { "" }
            );
            for why in &r.reasons {
                out += &format!("       - {why}\n");
            }
            for w in self.ways.iter().filter(|w| w.from == r.node) {
                let bar = match &w.bar {
                    Bar::Open => String::new(),
                    b => format!(", needs {}", b.describe(content)),
                };
                out += &format!(
                    "       -> {} {}{bar}{}{}{}{}\n",
                    w.to,
                    name(w.to),
                    if w.one_way {
                        ", opens from here only"
                    } else {
                        ""
                    },
                    if w.secret { ", hidden" } else { "" },
                    if w.sight { ", only seen" } else { "" },
                    if w.tiles.is_empty() {
                        ", by stairs"
                    } else {
                        ""
                    }
                );
            }
        }
        for r in &self.riddles {
            out += &format!("Puzzle in {} {}:\n", r.node, name(r.node));
            for (i, s) in r.solution.iter().enumerate() {
                out += &format!("   {}. {s}\n", i + 1);
            }
        }
        let mut story = graph::plan::Story::new(content);
        story.have.clone_from(&brief.have);
        let worked = Worked::new(plan, &story, false);
        out += "Walk-through:\n";
        for s in worked
            .walk(plan, content, crate::scheme::goal(plan))
            .unwrap_or_default()
        {
            out += &format!("   {s}\n");
        }
        if self.verdict.troubles.is_empty() {
            out += &format!(
                "Proven on the tiles: {} patches of floor, {} ways.\n",
                self.verdict.places, self.verdict.ways
            );
        } else {
            out += &format!("WRONG: {:?}\n", self.verdict.troubles);
        }
        out
    }
}
