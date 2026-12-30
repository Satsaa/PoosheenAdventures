//! Prints a made-up world's year, a village with everybody's day, and all quests:
//! `cargo run -p pa_tale --example tales -- [seed] [regions across] [calendar|people|quests|talk|sorts|places|ways]`.
//! `transcript [quest name] [ending, from 0]` follows one preview, preferring other-side if present.
//! With 0 regions across it is a real world.

use content::Content;
use content::tale::{Looks, MOON, Phase, SEASON, Season, WEEK, YEAR};
use pa_tale as tale;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;
use tale::{Facts, Scope, Story, Tale, hour, sketch};

thread_local!(static TOLD: RefCell<Option<Facts>> = const { RefCell::new(None) });

fn real(seed: u64, content: &Content) -> Facts {
    let settings = world::Settings {
        land: land::Settings::sized(480, 360),
        ..world::Settings::default()
    };
    let neighbours = world::Neighbours {
        tale: Some(|ask| {
            let watch = Instant::now();
            TOLD.set(Some(tale::real::facts(ask)));
            let towns = ask
                .facts
                .iter()
                .filter(|f| matches!(f.what, pact::What::Town(_)));
            println!("read the world in {:?}", watch.elapsed());
            println!(
                "{} towns told of, {} of them ruins",
                towns.clone().count(),
                towns
                    .filter(|f| f.tags.iter().any(|t| t == "ruined"))
                    .count()
            );
            pact::TaleGive::default()
        }),
        ..world::Neighbours::default()
    };
    world::make(seed, settings, content, &neighbours, &mut |_, _| true);
    TOLD.take().expect("tales were asked for")
}

fn clock(t: f64) -> String {
    let h = hour(t);
    format!("{:02}:{:02}", h as u32, ((h - h.floor()) * 60.0) as u32)
}

fn wrap(text: &str, indent: usize) -> String {
    let (mut out, mut line) = (String::new(), 0);
    for w in text.split(' ') {
        if line + w.len() > 100 - indent {
            out += &format!("\n{}", " ".repeat(indent));
            line = 0;
        }
        out += w;
        out.push(' ');
        line += w.len() + 1;
    }
    out.trim_end().to_owned()
}

fn main() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, other: u64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(other);
    let (seed, across) = (number(0, 1), number(1, 5) as i32);
    let what = args.get(2).map_or("all", String::as_str);
    let show = |s: &str| what == "all" || what == s;
    let facts = if across == 0 {
        real(seed, &content)
    } else {
        sketch::world(seed, across, &content)
    };
    let watch = Instant::now();
    let t = Tale::tell(facts, &content);
    let told = watch.elapsed();
    if what == "transcript" {
        transcript(&t, args.get(3).map(String::as_str), number(4, 0) as usize);
        return;
    }
    if show("calendar") {
        calendar(&t);
    }
    if show("people") {
        people(&t);
    }
    if show("quests") {
        quests(&t);
    }
    if show("talk") {
        talk(&t);
    }
    if show("sorts") {
        sorts(&t);
    }
    if show("places") {
        places(&t);
    }
    if show("ways") {
        ways(&t);
    }
    let watch = Instant::now();
    for i in 0..200 {
        std::hint::black_box(t.now(f64::from(i) * 7.3, &Story::default()));
    }
    let now = watch.elapsed() / 200;
    let watch = Instant::now();
    let story = Story::default();
    let on = t.around(36.0, &story);
    let m = t.moment(&on, &story);
    for p in 0..t.people.len() as u32 {
        std::hint::black_box(m.whereabouts(p, 36.0));
    }
    let all = watch.elapsed();
    println!(
        "\n{} regions, {} places, {} ways, {} people, {} quests, told in {told:?}. What goes on: {now:?}. Where everybody is: {all:?}.",
        t.facts.regions.len(),
        t.facts.places.len(),
        t.facts.ways.len(),
        t.people.len(),
        t.quests.len(),
    );
}

fn scope(t: &Tale, s: Scope) -> String {
    match s {
        Scope::World => "everywhere".into(),
        Scope::Region(r) => format!("in {}", t.facts.regions[r as usize].name),
        Scope::Place(p) => {
            let top = t.facts.name(t.content, t.facts.top(p));
            let own = t.facts.name(t.content, p);
            if top == own {
                format!("at {own}")
            } else {
                format!("at {own} of {top}")
            }
        }
    }
}

/// Where to look for it in the viewer.
fn places(t: &Tale) {
    println!("== Places\n");
    for (i, p) in t
        .facts
        .places
        .iter()
        .enumerate()
        .filter(|p| p.1.within.is_none())
    {
        let i = i as u32;
        let sort = p.sorts.first().map_or("", |s| t.content.sites.name(*s));
        let folk = t.people.iter().filter(|f| t.facts.top(f.home) == i).count();
        println!(
            "{:>4},{:<4} {} [{sort}] in {}, {folk} people, round {:?}",
            p.at.x,
            p.at.y,
            t.facts.name(t.content, i),
            t.facts.regions[p.region as usize].name,
            t.known().round[i as usize],
        );
    }
}

fn ways(t: &Tale) {
    let mut all: BTreeMap<String, [usize; 6]> = BTreeMap::new();
    for (i, w) in t.facts.ways.iter().enumerate() {
        let sort = w
            .sorts
            .first()
            .map_or("nothing", |s| t.content.sites.name(*s));
        let of = all.entry(sort.into()).or_default();
        let flags = [
            true,
            w.quiet,
            w.span.is_some(),
            w.bar != graph::plan::Bar::Open,
            t.harmless.shuts[i],
            t.harmless.opens[i],
        ];
        of.iter_mut()
            .zip(flags)
            .for_each(|(n, f)| *n += usize::from(f));
    }
    println!("== Ways\n\n[all, nameless, over something, barred, may shut, may open]");
    for (sort, n) in all {
        println!("{sort:>16} {n:?}");
    }
}

fn calendar(t: &Tale) {
    println!("== A year\n");
    let all = t
        .calendar
        .during(0.0, f64::from(YEAR) * 24.0, &Story::default(), t.content);
    for d in 0..YEAR {
        if d % SEASON == 0 {
            println!("{:?}", Season::of(d));
        }
        let today = f64::from(d) * 24.0;
        let on: Vec<_> = all
            .iter()
            .filter(|h| h.from >= today && h.from < today + 24.0)
            .collect();
        let moon = match d % MOON {
            0 => " new moon".to_owned(),
            4 => " full moon".to_owned(),
            _ => String::new(),
        };
        println!("  day {d:2}, week {} day {}{moon}", d / WEEK, d % WEEK);
        for h in on {
            let e = &t.content.events[h.event];
            let days = tale::day(h.to) - tale::day(h.from);
            let more = if h.to - h.from > 24.0 {
                format!(" (+{days} days)")
            } else {
                String::new()
            };
            println!(
                "      {}-{}{more}  {} {}",
                clock(h.from),
                clock(h.to),
                e.name,
                scope(t, h.scope)
            );
        }
    }
    assert_eq!(Phase::of(4), Phase::Full);
}

/// How many there are of each sort of place and of each trade.
fn sorts(t: &Tale) {
    let c = t.content;
    let mut many = BTreeMap::<&str, usize>::new();
    for p in &t.facts.places {
        *many.entry(c.sites.name(p.sorts[0])).or_default() += 1;
    }
    println!("\n{many:?}");
    let mut many = BTreeMap::<&str, usize>::new();
    for p in &t.people {
        let trade = p.trade.map(|t| c.trades.name(t));
        let figure = p.figure.map(|f| c.figures.name(f));
        *many
            .entry(trade.or(figure).unwrap_or("nothing"))
            .or_default() += 1;
    }
    println!("\n{many:?}");
}

fn people(t: &Tale) {
    let c = t.content;
    let mut towns: Vec<u32> = t.people.iter().map(|p| t.facts.top(p.home)).collect();
    towns.sort_unstable();
    towns.dedup();
    // Someone who lives alone in the wild is no town, unless there is no other.
    if t.people.iter().any(|p| t.facts.top(p.home) != p.home) {
        towns.retain(|x| {
            let of = |p: &tale::Person| t.facts.top(p.home) == *x && p.home != *x;
            t.people.iter().any(of)
        });
    }
    towns.sort_by_key(|x| {
        t.people
            .iter()
            .filter(|p| t.facts.top(p.home) == *x)
            .count()
    });
    let Some(town) = towns.get(towns.len() / 2 + towns.len() / 4).copied() else {
        return;
    };
    println!("\n== {}\n", t.facts.name(c, town));
    let mut home = u32::MAX;
    for (i, p) in t.people.iter().enumerate() {
        if t.facts.top(p.home) != town {
            continue;
        }
        if p.home != home {
            home = p.home;
            println!("{} {home}:", t.facts.name(c, home));
        }
        let looks = match p.looks {
            Looks::Breed(b) => &c.breeds[b].name,
            Looks::Thing(x) => &c.things[x].name,
        };
        println!(
            "  {}, {} ({looks}, {:?})",
            p.full(),
            t.calling(i as u32),
            p.pronoun
        );
        let kin: Vec<_> = p
            .kin
            .iter()
            .map(|(k, o)| format!("{k:?} {}", t.people[*o as usize].given))
            .collect();
        if !kin.is_empty() {
            println!("      kin: {}", kin.join(", "));
        }
        if let Some(w) = &p.wants {
            println!("      wants {w}");
        }
        for s in &p.round {
            println!(
                "      {} {} at {}",
                clock(f64::from(s.from)),
                s.does,
                t.facts.name(c, s.place)
            );
        }
    }
}

fn quests(t: &Tale) {
    let c = t.content;
    let story = Story::default();
    println!("\n== Quests");
    for q in &t.quests {
        let shape = &c.quests[q.shape];
        let g = &t.people[q.giver as usize];
        let f = &q.frames[0];
        println!(
            "\n# {} [{}]",
            t.fill(&shape.name, f, g.home, (0.0, &story), &mut Vec::new()),
            c.quests.name(q.shape)
        );
        println!(
            "  asked by {}, {} in {}",
            g.full(),
            t.calling(q.giver),
            t.facts.name(c, t.facts.top(g.home))
        );
        if let Some(e) = q.during {
            println!("  only during {}", c.events[e].called);
        }
        println!(
            "  \"{}\"",
            wrap(
                &t.fill(&q.ask, f, g.home, (0.0, &story), &mut Vec::new()),
                4
            )
        );
        let deed = |d: &tale::Deed, in_: usize| {
            println!(
                "{}- {}",
                " ".repeat(in_),
                wrap(&t.note(q, d, (0.0, &story)), in_ + 2)
            );
            if let Some(s) = &d.says {
                println!(
                    "{}  \"{}\"",
                    " ".repeat(in_),
                    wrap(
                        &t.fill(
                            s,
                            &q.frames[d.frame],
                            g.home,
                            (0.0, &story),
                            &mut Vec::new()
                        ),
                        in_ + 4
                    )
                );
            }
        };
        q.deeds.iter().for_each(|d| deed(d, 2));
        for (i, e) in q.ends.iter().enumerate() {
            let s = &shape.ends[i];
            if let Some(x) = &s.choice {
                println!(
                    "  * {}",
                    t.fill(x, f, g.home, (0.0, &story), &mut Vec::new())
                );
            }
            e.deeds.iter().for_each(|d| deed(d, 4));
            let thing = e
                .thing
                .map_or_else(String::new, |x| format!(" and {}", c.things[x].name));
            println!(
                "    = \"{}\"",
                wrap(
                    &t.fill(&s.says[0], f, g.home, (0.0, &story), &mut Vec::new()),
                    6
                )
            );
            let (first, last) = (e.proof.visits.first(), e.proof.visits.last());
            if let (Some(a), Some(b)) = (first, last) {
                println!(
                    "      {} coins{thing}; effort {:.1}, done from day {} {} to day {} {}",
                    e.coins,
                    e.effort,
                    tale::day(a.0),
                    clock(a.0),
                    tale::day(b.0),
                    clock(b.0)
                );
            }
        }
    }
}

fn talk(t: &Tale) {
    println!("\n== Said at noon on three days\n");
    let none = Story::default();
    for d in [2.0, 13.0, 30.0] {
        for p in (0..t.people.len() as u32).step_by(9) {
            println!("{}, {}:", t.people[p as usize].given, t.calling(p));
            for s in t.says(p, d * 24.0 + 12.0, &none) {
                println!("    \"{}\"", wrap(&s.text, 6));
            }
        }
    }
}

/// The proof suggests visit times only. Every action must still be offered by the preview.
fn transcript(t: &Tale, name: Option<&str>, end: usize) {
    use pact::stage::{JournalRequest, Turn};
    let mut preview = tale::Preview::default();
    let mut visit = |time, action| {
        let req = JournalRequest {
            time,
            action,
            guidance: 3,
            ..JournalRequest::default()
        };
        preview.journal(t, &req).turn.unwrap_or_default()
    };
    let reply = |turn: &Turn, kind: &str, n: usize| {
        turn.replies
            .iter()
            .filter(|r| r.kind == kind)
            .nth(n)
            .map(|r| r.id.clone())
    };
    let print = |turn: Turn| {
        for h in turn.history {
            println!(
                "  Day {} {}  {}  {}",
                tale::day(h.time) + 1,
                clock(h.time),
                h.speaker,
                wrap(&h.line, 6)
            );
        }
        println!("  {}  {}", turn.speaker, wrap(&turn.line, 6));
    };
    println!("== Neighbour");
    if let Some(p) = (0..t.people.len() as u32).find(|p| {
        let w = t.whereabouts(*p, 12.0, &Story::default());
        !w.asleep && w.walks.is_none() && !t.quests.iter().any(|q| q.giver == *p)
    }) {
        let mut turn = visit(12.0, format!("speak:{p}"));
        if let Some(ask) = reply(&turn, "ask", 0) {
            turn = visit(12.0, ask);
        }
        print(turn);
    }
    let id = t
        .quests
        .iter()
        .position(|q| t.content.quests.name(q.shape) == name.unwrap_or("other-side"))
        .or_else(|| (name.is_none() && !t.quests.is_empty()).then_some(0));
    let Some((id, q)) = id.map(|id| (id, &t.quests[id])) else {
        println!("No matching quest in this world.");
        return;
    };
    let Some(ending) = q.ends.get(end) else {
        println!("Choose an ending from 0 to {}.", q.ends.len() - 1);
        return;
    };
    println!("== {} · ending {end}", t.content.quests.name(q.shape));
    let visits = &ending.proof.visits;
    let (time, _) = visits[0];
    let mut turn = visit(time, format!("quest:{id}"));
    if let Some(ask) = reply(&turn, "ask", 0) {
        turn = visit(time, ask);
        if let Some(back) = reply(&turn, "back", 0) {
            turn = visit(time, back);
        }
    }
    let Some(accept) = reply(&turn, "accept", 0) else {
        return print(turn);
    };
    turn = visit(time, accept);
    for step in 0..visits.len() {
        let when = visits.get(step + 1).unwrap_or(&visits[step]).0;
        if step == q.deeds.len() && q.ends.len() > 1 {
            turn = visit(when, String::new());
            let Some(choice) = reply(&turn, "choose", end) else {
                break;
            };
            turn = visit(when, choice);
        }
        let Some(deed) = q.way(end).nth(step) else {
            break;
        };
        for _ in 0..deed.count {
            turn = visit(when, String::new());
            let Some(perform) = reply(&turn, "perform", 0) else {
                return print(turn);
            };
            turn = visit(when, perform);
        }
    }
    let last = visits.last().unwrap().0;
    if let Some(thanks) = reply(&turn, "thanks", 0) {
        turn = visit(last, thanks);
    }
    print(turn);
    let mut req = JournalRequest {
        time: last,
        ..JournalRequest::default()
    };
    let book = preview.journal(t, &req);
    let row = &book.quests[id];
    println!("  {}", row.note);
    if row.status == "done" && t.content.quests[q.shape].ends[end].callback.is_some() {
        req.action = format!("quest:{id}");
        req.time = last + 24.0;
        if let Some(later) = preview.journal(t, &req).turn {
            println!("  Next day · {}  {}", later.speaker, wrap(&later.line, 6));
        }
    }
}
