//! A rehearsal of a tale, separate from the clock, the map and the story on stage.
//! Only the actions in the freshly projected conversation can change this copy.

use crate::{Claim, Deed, Done, PersonId, PlaceId, Quest, Story, Tale, Time, day, guidance};
use content::tale::{Kin, Question, Text};
use core_::Rng;
use pact::stage::{Journal, JournalRequest, Objective, QuestRow, Quote, Reply, Speaker, Turn};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Subject {
    Person(PersonId),
    Quest(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Focus {
    subject: Subject,
    /// None when reading the book directly.
    person: Option<PersonId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Topic {
    Where,
    When,
    Barrier,
}

impl Topic {
    fn name(self) -> &'static str {
        match self {
            Self::Where => "where",
            Self::When => "when",
            Self::Barrier => "barrier",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Hint {
    step: usize,
    optional: Option<usize>,
    topic: Topic,
}

/// Completed times address the expanded path, common steps followed by the chosen branch.
#[derive(Clone, Debug)]
struct Entry {
    accepted: Time,
    times: Vec<Time>,
    branch: Option<usize>,
    counts: BTreeMap<Option<usize>, u32>,
    hints: BTreeMap<Hint, u8>,
    pending: bool,
}

impl Entry {
    fn deed<'a>(&self, q: &'a Quest, step: usize) -> Option<&'a Deed> {
        q.deeds.get(step).or_else(|| {
            q.ends
                .get(self.branch?)?
                .deeds
                .get(step.checked_sub(q.deeds.len())?)
        })
    }

    fn current<'a>(&self, q: &'a Quest) -> Option<&'a Deed> {
        self.deed(q, self.times.len())
    }

    fn count(&self, optional: Option<usize>) -> u32 {
        self.counts.get(&optional).copied().unwrap_or_default()
    }

    fn previous(&self) -> Time {
        self.times.last().copied().unwrap_or(self.accepted)
    }

    fn expired(&self, d: &Deed, t: Time) -> bool {
        d.within
            .is_some_and(|hours| t > self.previous() + f64::from(hours))
    }

    /// Re-do the start of the timed sequence. A fresh serving replaces the old one.
    fn retry(&mut self, q: &Quest) {
        while self.times.pop().is_some() && self.current(q).is_some_and(|d| d.within.is_some()) {}
        self.counts.clear();
    }
}

#[derive(Clone, Debug)]
enum Answer {
    Line(Option<PersonId>, Quote),
    Question(PersonId, Quote),
    Hint(Hint, u8),
}

#[derive(Clone, Debug)]
enum Action {
    Open(Focus),
    Leave,
    Back,
    Ask(PersonId, Quote),
    Accept,
    Perform(Option<usize>),
    Choose(usize),
    Retry,
    Help(Hint, u8),
    Thanks,
}

/// The only mutable data used by the preview. A new stage owns a fresh preview.
#[derive(Clone, Debug, Default)]
pub struct Preview {
    initial: Story,
    story: Story,
    entries: BTreeMap<u32, Entry>,
    focus: Option<Focus>,
    history: BTreeMap<Subject, Vec<Quote>>,
    answer: Option<Answer>,
    revision: u64,
}

/// Project all lines and their actions together. The view receives only the labels and tokens.
#[derive(Default)]
struct Menu {
    turn: Turn,
    actions: BTreeMap<String, Action>,
    prefix: String,
}

impl Menu {
    fn add(&mut self, key: &str, kind: &str, label: impl Into<String>, action: Action) {
        let id = format!("{}-{key}", self.prefix);
        self.turn.replies.push(Reply {
            id: id.clone(),
            kind: kind.into(),
            label: label.into(),
        });
        self.actions.insert(id, action);
    }

    fn say(&mut self, quote: Quote) {
        self.turn.speaker = quote.speaker;
        self.turn.line = quote.line;
    }
}

fn actor(d: &Deed) -> Option<PersonId> {
    match d.what {
        Done::Talk(p) | Done::Give(_, p, _) | Done::Buy(_, p, _) | Done::Pay(p, _) => Some(p),
        _ => None,
    }
}

/// Some decisions are replies to one person. Others are choices of what to go and do.
fn listener(q: &Quest) -> Option<PersonId> {
    let mut first = q.ends.iter().map(|e| e.deeds.first().and_then(actor));
    let person = first.next()??;
    first.all(|p| p == Some(person)).then_some(person)
}

fn scene(line: impl Into<String>, time: Time) -> Quote {
    Quote {
        speaker: "Journal".into(),
        line: line.into(),
        time,
    }
}

struct View<'a, 'c> {
    tale: &'a Tale<'c>,
    preview: &'a Preview,
    req: &'a JournalRequest,
}

impl View<'_, '_> {
    fn name(&self, p: PersonId) -> String {
        self.tale.people[p as usize].full()
    }

    fn place(&self, p: PersonId) -> PlaceId {
        self.tale
            .whereabouts(p, self.req.time, &self.preview.story)
            .place
    }

    fn available(&self, p: PersonId) -> Result<(), String> {
        let w = self.tale.whereabouts(p, self.req.time, &self.preview.story);
        if w.asleep {
            Err(format!("{} is asleep.", self.name(p)))
        } else if w.walks.is_some() {
            Err(format!("{} is still on the way.", self.name(p)))
        } else {
            Ok(())
        }
    }

    fn offer(&self, q: &Quest) -> Result<(), String> {
        self.available(q.giver)?;
        if let Some(event) = q.during {
            let at = self.place(q.giver);
            if !self
                .tale
                .now(self.req.time, &self.preview.story)
                .is_on(event, |s| self.tale.felt(s, at))
            {
                return Err(format!(
                    "Come back during {}.",
                    self.tale.content.events[event].called
                ));
            }
        }
        Ok(())
    }

    fn fill(&self, q: &Quest, frame: usize, here: PlaceId, text: &Text) -> String {
        self.tale.fill(
            text,
            &q.frames[frame],
            here,
            (self.req.time, &self.preview.story),
            &mut Vec::new(),
        )
    }

    fn title(&self, q: &Quest) -> String {
        self.fill(
            q,
            0,
            self.tale.people[q.giver as usize].home,
            &self.tale.content.quests[q.shape].name,
        )
    }

    fn quote(&self, p: PersonId, line: String) -> Quote {
        Quote {
            speaker: self.name(p),
            line,
            time: self.req.time,
        }
    }

    fn words(&self, q: &Quest, frame: usize, p: PersonId, text: &Text) -> Quote {
        self.quote(p, self.fill(q, frame, self.place(p), text))
    }

    fn reward(&self, q: &Quest, end: usize) -> String {
        let e = &q.ends[end];
        let mut gifts = Vec::new();
        if e.coins > 0 {
            gifts.push(format!("{} coins", e.coins));
        }
        if let Some(t) = e.thing {
            gifts.push(self.tale.content.things[t].name.clone());
        }
        if gifts.is_empty() {
            "Completed.".into()
        } else {
            format!("Received {}.", gifts.join(" and "))
        }
    }

    fn thanks(&self, id: u32) -> Quote {
        let q = &self.tale.quests[id as usize];
        let end = self.preview.story.settled[&id].1;
        let mut r = Rng::new(self.tale.facts.seed)
            .fork("thanks")
            .nth(u64::from(id))
            .nth(end as u64);
        let lines = &self.tale.content.quests[q.shape].ends[end].says;
        match r.pick(lines) {
            Some(text) => self.words(q, 0, q.ends[end].thanks, text),
            None => scene(self.reward(q, end), self.req.time),
        }
    }

    fn objective(&self, q: &Quest, d: &Deed, e: &Entry, optional: Option<usize>) -> Objective {
        guidance::objective(
            self.tale,
            q,
            d,
            &self.preview.story,
            self.req,
            e.count(optional),
            optional.is_some(),
        )
    }

    fn row(&self, id: u32, q: &Quest) -> QuestRow {
        let mut row = QuestRow {
            id,
            title: self.title(q),
            giver: q.giver,
            ..QuestRow::default()
        };
        if let Some(&(_, end)) = self.preview.story.settled.get(&id) {
            row.status = "done".into();
            row.note = self.reward(q, end);
            if self.preview.entries.get(&id).is_some_and(|e| e.pending) {
                row.note.push_str(&format!(
                    " {} has something to say.",
                    self.name(q.ends[end].thanks)
                ));
            }
        } else if let Some(e) = self.preview.entries.get(&id) {
            row.status = "active".into();
            if let Some(d) = e.current(q) {
                row.objectives.push(self.objective(q, d, e, None));
                for (n, side) in d.optional.iter().enumerate() {
                    row.objectives.push(self.objective(q, side, e, Some(n)));
                }
                if e.expired(d, self.req.time) {
                    row.note = "Time ran out. Start the timed part again.".into();
                } else if let Some(hours) = d.within
                    && self.req.time >= e.previous()
                {
                    let left = e.previous() + f64::from(hours) - self.req.time;
                    row.note = format!("{} minutes left.", (left * 60.0).ceil() as u32);
                }
            } else {
                row.note = self.decision(q);
            }
        } else {
            row.status = "offer".into();
            row.note = format!("Speak to {}.", self.name(q.giver));
        }
        row
    }

    fn decision(&self, q: &Quest) -> String {
        match listener(q) {
            Some(p) => format!("Decide what to tell {}.", self.name(p)),
            None => "Choose what to do next.".into(),
        }
    }

    /// Hand-ins and thanks come before other active topics, offers and recollections.
    fn subjects(&self, person: PersonId) -> Vec<u32> {
        let mut out = Vec::new();
        for (i, q) in self.tale.quests.iter().enumerate() {
            let id = i as u32;
            let entry = self.preview.entries.get(&id);
            let priority = if let Some(&(t, end)) = self.preview.story.settled.get(&id) {
                if q.ends[end].thanks != person {
                    continue;
                }
                if entry.is_some_and(|e| e.pending) {
                    0
                } else if day(self.req.time) > day(t)
                    && self.tale.content.quests[q.shape].ends[end]
                        .callback
                        .is_some()
                {
                    3
                } else {
                    continue;
                }
            } else if let Some(e) = entry {
                if let Some(d) = e.current(q) {
                    if actor(d) == Some(person)
                        || d.optional.iter().any(|side| actor(side) == Some(person))
                    {
                        0
                    } else if q.giver == person
                        || d.questions
                            .iter()
                            .any(|a| q.frames[d.frame].person(&a.who) == Some(person))
                    {
                        1
                    } else {
                        continue;
                    }
                } else if listener(q) == Some(person) {
                    0
                } else if q.giver == person {
                    1
                } else {
                    continue;
                }
            } else if person == q.giver && self.offer(q).is_ok() {
                2
            } else {
                continue;
            };
            out.push((priority, id));
        }
        out.sort_unstable();
        out.into_iter().map(|(_, id)| id).collect()
    }

    fn questions(
        &self,
        menu: &mut Menu,
        q: &Quest,
        frame: usize,
        list: &[Question],
        person: Option<PersonId>,
    ) {
        for (i, a) in list.iter().enumerate() {
            let Some(p) = q.frames[frame].person(&a.who) else {
                continue;
            };
            if person.is_some_and(|who| who != p) || self.available(p).is_err() {
                continue;
            }
            let question = self.words(q, frame, p, &a.question).line;
            let label = if menu.turn.person == Some(p) {
                question
            } else {
                format!("Ask {} — {question}", self.name(p))
            };
            menu.add(
                &format!("ask-{i}"),
                "ask",
                label,
                Action::Ask(p, self.words(q, frame, p, &a.answer)),
            );
        }
    }

    fn ambient(&self, menu: &mut Menu, p: PersonId) {
        if let Err(why) = self.available(p) {
            menu.say(scene(why, self.req.time));
            return;
        }
        let me = &self.tale.people[p as usize];
        let mut lines = self
            .tale
            .says(p, self.req.time, &self.preview.story)
            .into_iter()
            .filter(|s| {
                s.quest
                    .is_none_or(|id| self.tale.quests[id as usize].giver != p)
            });
        if let Some(first) = lines.next() {
            menu.say(self.quote(p, first.text));
        } else {
            menu.say(scene(format!("{} is here.", self.name(p)), self.req.time));
        }
        for (i, said) in lines.enumerate() {
            let label = if said.quest.is_some() {
                "Heard any rumours?"
            } else {
                match said.claims.first() {
                    Some(Claim::Barred(_)) => "Any trouble on the roads?",
                    Some(Claim::Comes(..)) => "What’s coming up?",
                    Some(Claim::Kin(..)) => "How’s your family?",
                    Some(Claim::Toward(..) | Claim::Lies(..)) => "What’s nearby?",
                    None if i == 0 => "What’s on your mind?",
                    None => "Any other news?",
                }
            };
            menu.add(
                &format!("talk-{i}"),
                "ask",
                label,
                Action::Ask(p, self.quote(p, said.text)),
            );
        }
        if let Some(pet) = self.tale.pet_of(p) {
            let at = self.tale.whereabouts(p, self.req.time, &self.preview.story);
            let name = &pet.name;
            let nearby = pet.beside(self.tale.facts.spot(at.place, at.stand)) != pet.home;
            let line = if pet.visits.is_empty() {
                format!(
                    "{name} stays home. I leave a little hollow in the quilt when I get up. By bedtime it’s a good deal wider."
                )
            } else if nearby {
                format!(
                    "See who’s come along? I used to call for {name} when I went out. Now I get called if I’m late."
                )
            } else if at.place == me.home {
                format!(
                    "{name} watches my shoes. Slippers mean we stay in. The minute I touch a lace, there’s a little face at the door."
                )
            } else {
                format!(
                    "{name} is home today. Some days we go together. It takes twice as long. We have to stop and look at everything."
                )
            };
            menu.add(
                "pet",
                "ask",
                format!("Tell me about {name}."),
                Action::Ask(p, self.quote(p, line)),
            );
        }
        if let Some(work) = me.work {
            let at = self.tale.facts.name(self.tale.content, work);
            menu.add(
                "work",
                "ask",
                "Where do you work?",
                Action::Ask(p, self.quote(p, format!("I work at {at}."))),
            );
        }
        if let Some(&(kin, other)) = me.kin.first() {
            let relation = match kin {
                Kin::Parent => "parent",
                Kin::Child => "child",
                Kin::Partner => "partner",
                Kin::Sibling => "sibling",
                Kin::Grandparent => "grandparent",
                Kin::Grandchild => "grandchild",
            };
            menu.add(
                "kin",
                "ask",
                "Who’s in your family?",
                Action::Ask(
                    p,
                    self.quote(p, format!("{} is my {relation}.", self.name(other))),
                ),
            );
        }
        let town = self
            .tale
            .facts
            .name(self.tale.content, self.tale.facts.top(me.home));
        menu.add(
            "home",
            "ask",
            "Where are you from?",
            Action::Ask(p, self.quote(p, format!("I live in {town}."))),
        );
    }

    fn completed(&self, menu: &mut Menu, id: u32, q: &Quest, time: Time, end: usize) {
        let p = q.ends[end].thanks;
        menu.turn.person = Some(p);
        let mut note = self.reward(q, end);
        if self.req.time < time {
            menu.say(scene(note, self.req.time));
            return;
        }
        let pending = self.preview.entries.get(&id).is_some_and(|e| e.pending);
        if pending {
            match self.available(p) {
                Ok(()) => menu.add(
                    "thanks",
                    "thanks",
                    format!("Hear from {}", self.name(p)),
                    Action::Thanks,
                ),
                Err(why) => note.push_str(&format!(" {why}")),
            }
        } else if day(self.req.time) > day(time)
            && self.available(p).is_ok()
            && let Some(text) = &self.tale.content.quests[q.shape].ends[end].callback
        {
            menu.say(self.words(q, 0, p, text));
            return;
        }
        menu.say(scene(note, self.req.time));
    }

    fn choices(&self, menu: &mut Menu, q: &Quest) {
        let shape = &self.tale.content.quests[q.shape];
        let p = listener(q);
        menu.turn.person = p;
        menu.say(scene(self.decision(q), self.req.time));
        if let Some(person) = p {
            if let Err(why) = self.available(person) {
                menu.say(scene(why, self.req.time));
                return;
            }
            if person == q.giver
                && let Some(text) = &shape.decision
            {
                menu.say(self.words(q, 0, person, text));
            }
        }
        let here = self.place(p.unwrap_or(q.giver));
        for (n, end) in shape.ends.iter().enumerate() {
            let mut label = end
                .choice
                .as_ref()
                .map(|t| self.fill(q, 0, here, t))
                .unwrap_or_else(|| format!("Option {}", n + 1));
            if let Some(Deed {
                what: Done::Pay(_, coins),
                ..
            }) = q.ends[n].deeds.first()
            {
                label.push_str(&format!(" ({coins} coins)"));
            }
            menu.add(&format!("choose-{n}"), "choose", label, Action::Choose(n));
        }
    }

    fn label(&self, d: &Deed) -> String {
        let c = self.tale.content;
        match d.what {
            Done::Talk(p) => format!("Talk to {}", self.name(p)),
            Done::Take(t, ..) => format!("Collect {}", c.things[t].name),
            Done::Give(t, p, Some(g)) => format!(
                "Trade {} for {} with {}",
                c.things[t].name,
                c.things[g].name,
                self.name(p)
            ),
            Done::Give(t, p, None) => format!("Give {} to {}", c.things[t].name, self.name(p)),
            Done::Pay(p, n) => format!("Pay {} {n} coins", self.name(p)),
            Done::Buy(t, p, 0) => format!("Take {} from {}", c.things[t].name, self.name(p)),
            Done::Buy(t, p, n) => format!(
                "Buy {} from {} for {n} coins",
                c.things[t].name,
                self.name(p)
            ),
            Done::Go(_) => "Visit and look around".into(),
            Done::Lead(p, _) => format!("Lead {} there", self.name(p)),
            Done::Beat(b, ..) => format!("Defeat {}", c.breeds[b].name),
            Done::Mend(_) => "Mend the crossing".into(),
        }
    }

    fn help(&self, q: &Quest, d: &Deed, topic: Topic, depth: u8) -> String {
        // The general forecast does not know this errand's deadline. On a
        // timed leg report current conditions and the countdown in the book.
        let depth = if topic == Topic::When && d.within.is_some() {
            0
        } else {
            depth
        };
        guidance::help(
            self.tale,
            q,
            d,
            &self.preview.story,
            self.req,
            topic.name(),
            depth,
        )
    }

    fn step(&self, menu: &mut Menu, q: &Quest, e: &Entry, d: &Deed, optional: Option<usize>) {
        if e.count(optional) >= u32::from(d.count) {
            return;
        }
        let key = optional.map_or_else(|| "main".into(), |n| format!("extra-{n}"));
        let prefix = optional.map_or_else(String::new, |n| format!("Optional {} · ", n + 1));
        match guidance::ready(self.tale, q, d, &self.preview.story, self.req) {
            Ok(()) => {
                let mut label = self.label(d);
                if optional.is_none()
                    && let Some(hours) = e.deed(q, e.times.len() + 1).and_then(|next| next.within)
                {
                    label.push_str(&format!(
                        " (starts a {} min timer)",
                        (hours * 60.0).round() as u32
                    ));
                }
                menu.add(
                    &format!("do-{key}"),
                    if optional.is_some() {
                        "optional"
                    } else {
                        "perform"
                    },
                    format!("{prefix}{label}"),
                    Action::Perform(optional),
                );
            }
            Err(why) if optional.is_none() && menu.turn.speaker == "Journal" => {
                menu.turn.line.push_str(&format!(" {why}"));
            }
            Err(_) => {}
        }
        for (topic, label) in [
            (Topic::Where, "Where?"),
            (Topic::When, "When?"),
            (Topic::Barrier, "What’s in the way?"),
        ] {
            if topic == Topic::Where && d.handholding.is_none() {
                continue;
            }
            let hint = Hint {
                step: e.times.len(),
                optional,
                topic,
            };
            let depth = e.hints.get(&hint).copied().unwrap_or_default();
            if self.help(q, d, topic, depth).is_empty() {
                continue;
            }
            menu.add(
                &format!("help-{key}-{}", topic.name()),
                "help",
                format!("{prefix}{label}"),
                Action::Help(hint, depth),
            );
        }
    }

    fn active(&self, menu: &mut Menu, q: &Quest, e: &Entry, person: Option<PersonId>) {
        // The clock is free to move backwards for inspection. Keep completed actions in order.
        if self.req.time < e.previous() {
            let at = (e.previous() * 60.0).ceil() as u64;
            let date = format!(
                "day {} at {:02}:{:02}",
                at / 1440 + 1,
                at / 60 % 24,
                at % 60
            );
            menu.say(scene(
                format!("To continue, set the simulation to {date} or later."),
                self.req.time,
            ));
            if let Some(d) = e.current(q) {
                self.questions(menu, q, d.frame, &d.questions, person);
            }
            return;
        }
        let Some(d) = e.current(q) else {
            self.choices(menu, q);
            return;
        };
        menu.turn.person = person.or_else(|| actor(d));
        let objective = self.objective(q, d, e, None);
        menu.say(scene(objective.label, self.req.time));
        if e.expired(d, self.req.time) {
            menu.say(scene(
                "Time ran out. You can try the timed part again.",
                self.req.time,
            ));
            let label = match e
                .times
                .len()
                .checked_sub(1)
                .and_then(|i| e.deed(q, i))
                .map(|d| d.what)
            {
                Some(Done::Buy(t, p, 0)) => format!(
                    "Ask {} for fresh {}",
                    self.name(p),
                    self.tale.content.things[t].name
                ),
                _ => "Try the timed part again".into(),
            };
            menu.add("retry", "retry", label, Action::Retry);
            return;
        }
        if person.is_none_or(|p| p == q.giver)
            && let Some(text) = &d.reminder
            && self.available(q.giver).is_ok()
        {
            menu.turn.person = Some(q.giver);
            menu.say(self.words(q, d.frame, q.giver, text));
        }
        self.questions(menu, q, d.frame, &d.questions, person);
        self.step(menu, q, e, d, None);
        for (i, side) in d.optional.iter().enumerate() {
            self.step(menu, q, e, side, Some(i));
        }
    }

    fn errand(&self, menu: &mut Menu, id: u32, person: Option<PersonId>) {
        let q = &self.tale.quests[id as usize];
        menu.turn.quest = Some(id);
        if let Some(&(time, end)) = self.preview.story.settled.get(&id) {
            self.completed(menu, id, q, time, end);
        } else if let Some(e) = self.preview.entries.get(&id) {
            self.active(menu, q, e, person);
        } else {
            menu.turn.person = Some(q.giver);
            if let Err(why) = self.offer(q) {
                menu.say(scene(why, self.req.time));
                return;
            }
            menu.say(self.words(q, 0, q.giver, &q.ask));
            self.questions(
                menu,
                q,
                0,
                &self.tale.content.quests[q.shape].questions,
                person,
            );
            menu.add("accept", "accept", "I’ll help.", Action::Accept);
        }
    }

    fn answer(&self, menu: &mut Menu, focus: Focus) {
        let Some(answer) = &self.preview.answer else {
            return;
        };
        match answer {
            Answer::Line(_, quote) | Answer::Question(_, quote) => {
                if quote.time != self.req.time {
                    return;
                }
                menu.say(quote.clone());
                if let Answer::Line(person, _) = answer {
                    menu.turn.person = *person;
                    return;
                }
                if let Answer::Question(person, _) = answer {
                    menu.turn.person = Some(*person);
                }
                menu.turn.replies.clear();
                menu.actions.clear();
            }
            Answer::Hint(hint, depth) => {
                let Subject::Quest(id) = focus.subject else {
                    return;
                };
                let q = &self.tale.quests[id as usize];
                let e = &self.preview.entries[&id];
                let Some(current) = e.current(q) else { return };
                if self.req.time < e.previous() || e.expired(current, self.req.time) {
                    return;
                }
                let d = hint.optional.map_or(current, |n| &current.optional[n]);
                menu.turn.person = None;
                menu.turn.replies.clear();
                menu.actions.clear();
                let line = self.help(q, d, hint.topic, *depth);
                let more = if *depth < 2 {
                    self.help(q, d, hint.topic, depth + 1)
                } else {
                    String::new()
                };
                let can_say_more = !more.is_empty() && more != line;
                menu.say(scene(
                    if line.is_empty() {
                        "No more details are known.".into()
                    } else {
                        line
                    },
                    self.req.time,
                ));
                if can_say_more {
                    let label = if *depth == 0 {
                        "A little more"
                    } else {
                        "Show me"
                    };
                    menu.add("more", "help", label, Action::Help(*hint, depth + 1));
                }
                if *depth > 0 {
                    menu.add(
                        "review",
                        "help",
                        "Review the earlier clue",
                        Action::Help(*hint, depth - 1),
                    );
                }
            }
        }
        menu.add("back", "back", "Back", Action::Back);
    }

    fn menu(&self) -> Option<Menu> {
        let focus = self.preview.focus?;
        let (area, at) = self.req.origin;
        let subject = match focus.subject {
            Subject::Person(p) => format!("p{p}"),
            Subject::Quest(id) => format!("q{id}"),
        };
        let actor = focus.person.unwrap_or(u32::MAX);
        let mut menu = Menu {
            prefix: format!(
                "{:x}-{:x}-{}-{:x}-{}-{area}-{}-{}-{subject}-{actor}",
                self.tale.content.mark,
                self.tale.facts.seed,
                self.preview.revision,
                self.req.time.to_bits(),
                self.req.guidance,
                at.x,
                at.y
            ),
            ..Menu::default()
        };
        match focus.subject {
            Subject::Person(p) => {
                menu.turn.person = Some(p);
                self.ambient(&mut menu, p);
            }
            Subject::Quest(id) => self.errand(&mut menu, id, focus.person),
        }
        self.answer(&mut menu, focus);
        if let Some(person) = focus.person {
            for id in self.subjects(person) {
                let subject = Subject::Quest(id);
                if focus.subject != subject {
                    let title = self.title(&self.tale.quests[id as usize]);
                    menu.add(
                        &format!("quest-{id}"),
                        "topic",
                        title,
                        Action::Open(Focus { subject, ..focus }),
                    );
                }
            }
            if matches!(focus.subject, Subject::Quest(_)) && self.available(person).is_ok() {
                menu.add(
                    "chat",
                    "topic",
                    "Talk about something else",
                    Action::Open(Focus {
                        subject: Subject::Person(person),
                        ..focus
                    }),
                );
            }
        }
        let leave = match menu.turn.quest {
            Some(id)
                if !self.preview.entries.contains_key(&id)
                    && !self.preview.story.settled.contains_key(&id) =>
            {
                "Maybe later"
            }
            Some(id)
                if self.preview.entries.get(&id).is_some_and(|e| {
                    e.current(&self.tale.quests[id as usize]).is_none() && e.branch.is_none()
                }) =>
            {
                "I’m still thinking"
            }
            _ => "Leave",
        };
        menu.add("leave", "leave", leave, Action::Leave);
        menu.turn.history = self
            .preview
            .history
            .get(&focus.subject)
            .cloned()
            .unwrap_or_default();
        if menu.turn.history.last().is_some_and(|q| {
            q.time == self.req.time && q.speaker == menu.turn.speaker && q.line == menu.turn.line
        }) {
            menu.turn.history.pop();
        }
        Some(menu)
    }

    fn projected(&self, message: String) -> Journal {
        let quests = self
            .tale
            .quests
            .iter()
            .enumerate()
            .map(|(i, q)| self.row(i as u32, q))
            .collect();
        let around = self.tale.around(self.req.time, &self.preview.story);
        let moment = self.tale.moment(&around, &self.preview.story);
        let mut people: Vec<_> = self
            .tale
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| Speaker {
                id: i as u32,
                name: p.full(),
                calling: self.tale.calling(i as u32),
            })
            .collect();
        // A pet's name is searchable in People alongside its owner's trade.
        for pet in &self.tale.pets {
            if let Some(owner) = people.get_mut(pet.owner as usize) {
                if !owner.calling.is_empty() {
                    owner.calling.push_str(" · ");
                }
                owner.calling.push_str(&format!("Owner of {}", pet.name));
            }
        }
        people.sort_by_cached_key(|p| {
            let at = moment.whereabouts(p.id, self.req.time);
            at.asleep || at.walks.is_some()
        });
        Journal {
            quests,
            people,
            turn: self.menu().map(|m| m.turn),
            message,
        }
    }
}

impl Preview {
    pub fn new(story: Story) -> Self {
        Self {
            initial: story.clone(),
            story,
            ..Self::default()
        }
    }

    fn record(&mut self, subject: Subject, quote: Quote) {
        let history = self.history.entry(subject).or_default();
        if !history.last().is_some_and(|q| {
            q.time == quote.time && q.speaker == quote.speaker && q.line == quote.line
        }) {
            history.push(quote);
        }
    }

    fn advance(
        &mut self,
        tale: &Tale<'_>,
        req: &JournalRequest,
        id: u32,
        speaker: Option<PersonId>,
        mut response: Option<Quote>,
    ) {
        let q = &tale.quests[id as usize];
        let e = self
            .entries
            .get_mut(&id)
            .expect("only accepted errands advance");
        if e.times.len() == q.deeds.len() && q.ends.len() == 1 {
            e.branch = Some(0);
        }
        if let Some(end) = e.branch
            && e.current(q).is_none()
        {
            tale.settle(id, end, req.time, &mut self.story);
            e.pending = speaker != Some(q.ends[end].thanks);
            if !e.pending {
                let thanks = View {
                    tale,
                    req,
                    preview: self,
                }
                .thanks(id);
                if let Some(line) = response
                    .as_mut()
                    .filter(|line| line.speaker == thanks.speaker)
                {
                    line.line.push_str("\n\n");
                    line.line.push_str(&thanks.line);
                } else {
                    response = Some(thanks);
                }
            }
        }
        self.answer = response.map(|quote| Answer::Line(speaker, quote));
    }

    fn perform(&mut self, tale: &Tale<'_>, req: &JournalRequest, id: u32, optional: Option<usize>) {
        let q = &tale.quests[id as usize];
        let e = self
            .entries
            .get_mut(&id)
            .expect("only accepted errands have deeds");
        let Some(current) = e.current(q) else { return };
        let d = optional.map_or(current, |n| &current.optional[n]);
        let count = e.counts.entry(optional).or_default();
        *count += 1;
        if *count < u32::from(d.count) {
            self.answer = Some(Answer::Line(
                None,
                scene(format!("{} of {} complete.", *count, d.count), req.time),
            ));
            return;
        }
        if optional.is_none() {
            e.times.push(req.time);
            e.counts.clear();
        }
        let speaker = actor(d);
        // From here the reviewer can visit the next speaker, even if they started at the giver.
        self.focus = Some(Focus {
            subject: Subject::Quest(id),
            person: None,
        });
        let view = View {
            tale,
            req,
            preview: self,
        };
        let response = d.says.as_ref().map(|text| {
            if let Some(p) = speaker {
                view.words(q, d.frame, p, text)
            } else {
                let here = match d.what {
                    Done::Take(_, p, _) | Done::Go(p) | Done::Beat(_, p, _) | Done::Lead(_, p) => p,
                    Done::Mend(w) => tale.facts.ways[w].from,
                    _ => unreachable!("a spoken reply has a speaker"),
                };
                scene(view.fill(q, d.frame, here, text), req.time)
            }
        });
        if optional.is_some() {
            self.answer = response.map(|quote| Answer::Line(speaker, quote));
        } else {
            self.advance(tale, req, id, speaker, response);
        }
    }

    fn apply(&mut self, tale: &Tale<'_>, req: &JournalRequest, focus: Focus, action: Action) {
        self.answer = None;
        match action {
            Action::Open(next) => self.focus = Some(next),
            Action::Leave => self.focus = None,
            Action::Back => {}
            Action::Ask(p, quote) => self.answer = Some(Answer::Question(p, quote)),
            _ => {
                let Subject::Quest(id) = focus.subject else {
                    return;
                };
                let q = &tale.quests[id as usize];
                match action {
                    Action::Accept => {
                        tale.accept(id, req.time, &mut self.story);
                        self.entries.insert(
                            id,
                            Entry {
                                accepted: req.time,
                                times: Vec::new(),
                                branch: None,
                                counts: BTreeMap::new(),
                                hints: BTreeMap::new(),
                                pending: false,
                            },
                        );
                        self.advance(tale, req, id, Some(q.giver), None);
                    }
                    Action::Choose(n) => {
                        self.entries.get_mut(&id).unwrap().branch = Some(n);
                        self.advance(tale, req, id, listener(q), None);
                    }
                    Action::Retry => self.entries.get_mut(&id).unwrap().retry(q),
                    Action::Perform(optional) => self.perform(tale, req, id, optional),
                    Action::Help(hint, depth) => {
                        self.entries.get_mut(&id).unwrap().hints.insert(hint, depth);
                        self.answer = Some(Answer::Hint(hint, depth));
                    }
                    Action::Thanks => {
                        self.entries.get_mut(&id).unwrap().pending = false;
                        let quote = View {
                            tale,
                            req,
                            preview: self,
                        }
                        .thanks(id);
                        self.answer = Some(Answer::Line(
                            Some(q.ends[self.story.settled[&id].1].thanks),
                            quote,
                        ));
                    }
                    _ => unreachable!(),
                }
            }
        }
    }

    fn transition(&mut self, tale: &Tale<'_>, req: &JournalRequest) -> Option<()> {
        let revision = self.revision.wrapping_add(1);
        let view = View {
            tale,
            req,
            preview: self,
        };
        match req.action.as_str() {
            "" => return Some(()),
            "reset" => *self = Self::new(self.initial.clone()),
            "back" => {
                self.focus = None;
                self.answer = None;
            }
            action if action.starts_with("speak:") => {
                let p: u32 = action.strip_prefix("speak:")?.parse().ok()?;
                tale.people.get(p as usize)?;
                let subject = view
                    .subjects(p)
                    .first()
                    .copied()
                    .map_or(Subject::Person(p), Subject::Quest);
                self.focus = Some(Focus {
                    subject,
                    person: Some(p),
                });
                self.answer = None;
            }
            action if action.starts_with("quest:") => {
                let id: u32 = action.strip_prefix("quest:")?.parse().ok()?;
                tale.quests.get(id as usize)?;
                self.focus = Some(Focus {
                    subject: Subject::Quest(id),
                    person: None,
                });
                self.answer = None;
            }
            token => {
                let focus = self.focus?;
                let mut menu = view.menu()?;
                let action = menu.actions.remove(token)?;
                let reply = menu.turn.replies.iter().find(|r| r.id == token)?;
                self.record(
                    focus.subject,
                    Quote {
                        speaker: menu.turn.speaker,
                        line: menu.turn.line,
                        time: req.time,
                    },
                );
                if !matches!(action, Action::Back | Action::Open(_) | Action::Leave) {
                    self.record(
                        focus.subject,
                        Quote {
                            speaker: "You".into(),
                            line: reply.label.clone(),
                            time: req.time,
                        },
                    );
                }
                self.apply(tale, req, focus, action);
                if let Some(Answer::Line(_, quote) | Answer::Question(_, quote)) = &self.answer {
                    self.record(focus.subject, quote.clone());
                }
            }
        }
        self.revision = revision;
        Some(())
    }

    /// Reading the same request is pure. An action must still belong to this exact turn,
    /// including the selected time, camera, world, content and simulation revision.
    pub fn journal(&mut self, tale: &Tale<'_>, req: &JournalRequest) -> Journal {
        if !(0.0..24.0 * 365.0 * 10_000.0).contains(&req.time) {
            return Journal {
                message: "Choose a valid simulation time.".into(),
                ..Journal::default()
            };
        }
        let message = if self.transition(tale, req).is_none() {
            "That reply is no longer available.".into()
        } else {
            String::new()
        };
        View {
            tale,
            req,
            preview: self,
        }
        .projected(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch;
    use content::Content;

    fn ask(tale: &Tale, preview: &mut Preview, time: Time, action: &str) -> Journal {
        preview.journal(
            tale,
            &JournalRequest {
                time,
                action: action.into(),
                guidance: 3,
                ..JournalRequest::default()
            },
        )
    }

    fn reply(journal: &Journal, kind: &str) -> String {
        journal
            .turn
            .as_ref()
            .unwrap()
            .replies
            .iter()
            .find(|r| r.kind == kind)
            .unwrap()
            .id
            .clone()
    }

    #[test]
    fn hill_preview_is_scoped_to_the_current_turn() {
        let c = Content::embedded().unwrap();
        let (mut tale, i) = (0..60)
            .find_map(|seed| {
                let tale = Tale::tell(sketch::world(seed, 5, &c), &c);
                let i = tale
                    .quests
                    .iter()
                    .position(|q| c.quests.name(q.shape) == "other-side")?;
                Some((tale, i))
            })
            .expect("hill quest in a sketch world");
        let q = &tale.quests[i];
        let id = i as u32;
        let open = format!("quest:{id}");
        let mut preview = Preview::default();
        let awake = |from: f64| {
            (0..192)
                .map(|k| from + f64::from(k) * 0.25)
                .find(|&time| {
                    let w = tale.whereabouts(q.giver, time, &Story::default());
                    !w.asleep && w.walks.is_none()
                })
                .unwrap()
        };
        let start = awake(8.0);
        let offer = ask(&tale, &mut preview, start, &open);
        let question = ask(&tale, &mut preview, start, &reply(&offer, "ask"));
        assert!(
            question
                .turn
                .as_ref()
                .unwrap()
                .line
                .to_lowercase()
                .contains("halfway")
        );
        assert!(preview.entries.is_empty());
        let again = ask(&tale, &mut preview, start, &reply(&question, "back"));
        let accept = reply(&again, "accept");
        let active = ask(&tale, &mut preview, start, &accept);
        assert_eq!(active.quests[i].status, "active");
        assert!(!format!("{:?}", active.quests[i]).contains("lies a toad"));
        assert!(!ask(&tale, &mut preview, start, &accept).message.is_empty());
        assert_eq!(preview.entries.len(), 1);
        let midnight = f64::from(day(start) + 1) * 24.0;
        for (minutes, allowed) in [(299, false), (300, true), (659, true), (660, false)] {
            let now = ask(
                &tale,
                &mut preview,
                midnight + f64::from(minutes) / 60.0,
                "",
            );
            assert_eq!(
                now.turn
                    .unwrap()
                    .replies
                    .iter()
                    .any(|r| r.kind == "perform"),
                allowed
            );
        }
        let morning = midnight + 5.0;
        let now = ask(&tale, &mut preview, morning, "");
        // A more explicit destination is opt-in on this step.
        for guidance in 0..=3 {
            let book = preview.clone().journal(
                &tale,
                &JournalRequest {
                    action: open.clone(),
                    guidance,
                    time: morning,
                    ..JournalRequest::default()
                },
            );
            let step = &book.quests[i].objectives[0];
            assert_eq!(step.clue.is_empty(), guidance == 0);
            assert_eq!(step.location.is_empty(), guidance < 3);
        }
        let visit = reply(&now, "perform");
        assert!(
            !ask(&tale, &mut preview, midnight + 11.0, &visit)
                .message
                .is_empty()
        );
        let seen = ask(&tale, &mut preview, morning, &visit);
        assert!(seen.turn.unwrap().line.contains("lies a toad"));
        let back = awake(midnight + 11.0);
        let decision = ask(&tale, &mut preview, back, &open);
        let options: Vec<_> = decision
            .turn
            .unwrap()
            .replies
            .into_iter()
            .filter(|r| r.kind == "choose")
            .collect();
        assert_eq!(options.len(), 2);
        for (end, choice) in options.iter().enumerate() {
            let mut branch = preview.clone();
            let chosen = ask(&tale, &mut branch, back, &choice.id);
            let tell = reply(&chosen, "perform");
            let done = ask(&tale, &mut branch, back, &tell);
            assert_eq!(done.quests[i].status, "done");
            assert_eq!(branch.story.settled[&id], (back, end));
            let settled = branch.story.clone();
            assert!(!ask(&tale, &mut branch, back, &tell).message.is_empty());
            assert_eq!(branch.story, settled);
            let callback = ask(&tale, &mut branch, awake(back + 24.0), &open)
                .turn
                .unwrap();
            assert_eq!(callback.line.contains("ships"), end == 1);
        }
        // Repeat the visit with a counted objective and an optional diversion.
        let mut counted = Preview::default();
        let d = &mut tale.quests[i].deeds[0];
        let extra = d.clone();
        d.optional.push(extra);
        d.count = 3;
        let offer = ask(&tale, &mut counted, start, &open);
        ask(&tale, &mut counted, start, &reply(&offer, "accept"));
        let menu = ask(&tale, &mut counted, morning, &open);
        let side = ask(&tale, &mut counted, morning, &reply(&menu, "optional"));
        let steps = &side.quests[i].objectives;
        assert!(steps[1].optional);
        assert_eq!((steps[0].done, steps[1].done), (0, 1));
        for n in 0..3 {
            let next = ask(&tale, &mut counted, morning, &open);
            let d = &next.quests[i].objectives[0];
            assert_eq!((d.done, d.total), (n, 3));
            ask(&tale, &mut counted, morning, &reply(&next, "perform"));
        }
        assert_eq!(counted.entries[&id].times.len(), 1);
        assert!(preview.story.settled.is_empty());
    }
}
