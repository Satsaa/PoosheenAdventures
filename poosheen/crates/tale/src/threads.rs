//! Where a tale touches the land: the stops of each quest, and the ways that events open and shut.

use crate::Tale;
use crate::calendar::Story;
use crate::facts::{PlaceId, Spot, carries};
use crate::people::PersonId;
use crate::quests::{Deed, Done, Quest};
use content::tale::Change;
use core_::Point;
use pact::stage::{Errand, Stop};

fn tile(s: Spot) -> (u32, Point) {
    (s.area, s.at)
}

impl Tale<'_> {
    pub(crate) fn threads(&self) -> Vec<Errand> {
        let mut out: Vec<Errand> = self.quests.iter().map(|q| self.thread(q)).collect();
        out.extend(self.shifts());
        out
    }

    fn at(&self, p: PlaceId) -> (u32, Point) {
        let place = &self.facts.places[p as usize];
        // Where one stands in it, as a place below ground is known by its way in.
        place.spots.first().map_or((0, place.at), |s| tile(*s))
    }

    fn home(&self, p: PersonId) -> (u32, Point) {
        self.at(self.people[p as usize].home)
    }

    fn stop(&self, q: &Quest, d: &Deed) -> Stop {
        let mut over = None;
        let at = match d.what {
            Done::Talk(p) | Done::Give(_, p, _) | Done::Pay(p, _) | Done::Buy(_, p, _) => {
                self.home(p)
            }
            Done::Take(_, _, s) | Done::Beat(_, _, s) => tile(s),
            Done::Go(p) | Done::Lead(_, p) => self.at(p),
            Done::Mend(w) => {
                let w = &self.facts.ways[w];
                over = w.at.map(|a| tile(a.1));
                w.at.map_or_else(|| self.at(w.from), |a| tile(a.0))
            }
        };
        let abilities = &self.content.abilities;
        Stop {
            says: self.note(q, d, (crate::real::MORNING, &Story::default())),
            at,
            over,
            needs: d.needs.iter().map(|a| abilities[*a].name.clone()).collect(),
        }
    }

    fn thread(&self, q: &Quest) -> Errand {
        let shape = &self.content.quests[q.shape];
        let mut stops = vec![Stop {
            says: format!("{} asks for it.", self.people[q.giver as usize].full()),
            at: self.home(q.giver),
            ..Stop::default()
        }];
        stops.extend(q.deeds.iter().map(|d| self.stop(q, d)));
        for (i, e) in q.ends.iter().enumerate() {
            let or = if i > 0 { "Or: " } else { "" };
            stops.extend(e.deeds.iter().map(|d| {
                let s = self.stop(q, d);
                Stop {
                    says: format!("{or}{}", s.says),
                    ..s
                }
            }));
        }
        Errand {
            title: self.fill(
                &shape.name,
                &q.frames[0],
                self.people[q.giver as usize].home,
                (crate::real::MORNING, &Story::default()),
                &mut Vec::new(),
            ),
            sort: "quest".into(),
            about: shape.about.clone(),
            stops,
        }
    }

    /// Events by the ways they really open and shut in this world.
    fn shifts(&self) -> Vec<Errand> {
        let mut out = Vec::new();
        for (_, _, e) in self.content.events.iter() {
            let mut stops = Vec::new();
            for (i, w) in self.facts.ways.iter().enumerate() {
                let Some((a, b)) = w.at else { continue };
                let says = e.changes.iter().find_map(|c| match c {
                    Change::Opens(x)
                        if self.harmless.opens[i] && carries(self.content, &w.sorts, &x.0) =>
                    {
                        Some("Opens a way here for a while.")
                    }
                    Change::Shuts(x)
                        if self.harmless.shuts[i] && carries(self.content, &w.sorts, &x.0) =>
                    {
                        Some("Shuts this way for a while.")
                    }
                    _ => None,
                });
                stops.extend(says.map(|s| Stop {
                    says: s.into(),
                    at: tile(a),
                    over: Some(tile(b)),
                    needs: Vec::new(),
                }));
            }
            if !stops.is_empty() {
                out.push(Errand {
                    title: e.name.clone(),
                    sort: "event".into(),
                    about: e.about.clone(),
                    stops,
                });
            }
        }
        out
    }
}
