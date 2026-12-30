//! Rules every tale keeps, over many made-up worlds. No entry of the content is named here but in the tests that
//! try out new ones.

use content::Content;
use content::tale::{At, Change, Find, Kin, Step, Text, YEAR};
use graph::plan::Gift;
use pa_tale as tale;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tale::{Claim, Done, Scope, Shows, Stand, Story, Tale, Whereabouts, day, hour, sketch};

fn content() -> &'static Content {
    static C: OnceLock<Content> = OnceLock::new();
    C.get_or_init(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))))
}

fn told(seed: u64, across: i32) -> Tale<'static> {
    Tale::tell(sketch::world(seed, across, content()), content())
}

/// Runs a check on many seeds, some at a time.
fn over(seeds: std::ops::Range<u64>, check: impl Fn(u64) + Sync) {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= seeds.end {
                        break;
                    }
                    check(i);
                }
            });
        }
    });
}

#[test]
fn made_up_worlds_are_sound() {
    over(0..core_::trials(40), |seed| {
        let f = sketch::world(seed, 5, content());
        assert_eq!(f.flaws(), Vec::<String>::new());
    });
}

/// Everything the main way needs is there with every event going on at once and forever.
#[test]
fn no_event_blocks_the_main_way() {
    let changed = std::sync::Mutex::new((0, 0, 0, 0));
    // Always as many worlds: in fewer, no shop may happen to lack anything.
    over(0..60, |seed| {
        let t = told(seed, 5);
        assert!(t.harmless.holds(&t.facts, t.content), "seed {seed}");
        // And at any moment, what is open is no less than that.
        let story = Story::default();
        for i in 0..60 {
            let now = t.now(f64::from(i) * 23.7, &story);
            for (w, way) in t.facts.ways.iter().enumerate() {
                let open = t.open(w, &now, &story);
                if !way.latent && !open {
                    assert!(
                        t.harmless.shuts[w],
                        "seed {seed}: way {w} is shut and was needed"
                    );
                    changed.lock().unwrap().0 += 1;
                }
                if way.latent && open {
                    assert!(t.harmless.opens[w]);
                    changed.lock().unwrap().1 += 1;
                }
            }
            for (g, spare) in t.facts.gifts.iter().zip(&t.harmless.spares) {
                let Gift::Item(item) = g.what else { continue };
                if !g.sold {
                    continue;
                }
                let shop = t.shop(&now, g.at);
                let tags = &t.content.things[item].tags;
                let there = shop.open && !tags.iter().any(|x| shop.without.contains(&x.0));
                assert!(there || *spare, "seed {seed}: a shop lacks what is needed");
                changed.lock().unwrap().2 += usize::from(!there);
            }
        }
        changed.lock().unwrap().3 += t
            .harmless
            .shuts
            .iter()
            .zip(&t.facts.ways)
            .filter(|(s, w)| !**s && !w.latent)
            .count();
    });
    let (shut, opened, lacking, kept) = *changed.lock().unwrap();
    // The test means nothing if events never tried.
    assert!(
        shut > 50 && opened > 50 && lacking > 0 && kept > 50,
        "{shut} {opened} {lacking} {kept}"
    );
}

#[test]
fn every_quest_can_be_done_from_any_day() {
    let seen = std::sync::Mutex::new(BTreeMap::<String, usize>::new());
    over(0..core_::trials(60), |seed| {
        let t = told(seed, 5);
        for q in &t.quests {
            let name = t.content.quests.name(q.shape);
            *seen.lock().unwrap().entry(name.into()).or_default() += 1;
            for end in 0..q.ends.len() {
                for from in [0.0, 24.0 * 17.0 + 13.3, 24.0 * 200.0 + 2.2] {
                    let walk = t
                        .walk(q, end, from)
                        .unwrap_or_else(|e| panic!("seed {seed}, {name}: {e}"));
                    check_walk(&t, q, end, from, &walk);
                }
            }
        }
    });
    let seen = seen.into_inner().unwrap();
    println!("{seen:?}");
    for (_, name, _) in content().quests.iter() {
        assert!(
            seen.contains_key(name),
            "{name} never comes up in 60 worlds"
        );
    }
}

/// Looks at a walk without the help of whoever made it.
fn check_walk(t: &Tale, q: &tale::Quest, end: usize, from: f64, walk: &tale::Walk) {
    let known = t.known();
    let story = Story::default();
    assert_eq!(walk.visits.len(), q.way(end).count() + 1);
    let story = Story {
        awaited: awaited(t, q, walk.visits[0].0),
        ..story
    };
    let mut last = from;
    let mut led = BTreeMap::new();
    for (d, (time, place)) in q.way(end).zip(&walk.visits[1..]) {
        assert!(*time >= last);
        assert!(known.reached(*place), "nobody gets there");
        if let Some(w) = d.within {
            assert!(*time <= last + f64::from(w) + 1e-6);
        }
        if let Some(h) = d.hours {
            assert!(tale::calendar::between(hour(*time), h));
        }
        if let Some(e) = d.during {
            let on = t.calendar.during(*time, *time + 1e-6, &story, t.content);
            assert!(
                on.iter().any(|h| h.event == e && t.felt(h.scope, *place)),
                "not going on there"
            );
        }
        assert!(d.needs.is_empty() || d.needs.iter().any(|a| known.can.contains_key(a)));
        match d.what {
            Done::Talk(p) | Done::Give(_, p, _) | Done::Pay(p, _) | Done::Buy(_, p, _) => {
                let at = match led.get(&p) {
                    Some(at) => *at,
                    None => held_alone(t, q, p, *time, &story).place,
                };
                assert_eq!(at, *place, "nobody there to talk to");
            }
            Done::Take(_, p, s) | Done::Beat(_, p, s) => {
                assert_eq!(p, *place);
                assert!(t.facts.places[p as usize].free.contains(&s));
            }
            Done::Go(p) => assert_eq!(p, *place),
            Done::Lead(who, p) => {
                assert_eq!(p, *place);
                led.insert(who, p);
            }
            Done::Mend(w) => assert!(t.facts.ways[w].latent && t.harmless.opens[w]),
        }
        last = *time + 0.25;
    }
}

/// What the calendar knows once this quest alone was taken on.
fn awaited(t: &Tale, q: &tale::Quest, from: f64) -> Vec<tale::Awaited> {
    let i = t.quests.iter().position(|o| o.giver == q.giver).unwrap() as u32;
    let mut story = Story::default();
    t.accept(i, from, &mut story);
    story.awaited
}

fn held_alone(t: &Tale, q: &tale::Quest, p: u32, time: f64, story: &Story) -> Whereabouts {
    let on = t.around(time, story);
    let m = tale::people::Moment {
        quests: std::slice::from_ref(q),
        ..t.moment(&on, story)
    };
    m.whereabouts(p, time)
}

/// Whoever is held by one quest is not needed by another, and nothing of one lies where that of another does.
#[test]
fn quests_keep_out_of_each_others_way() {
    over(0..core_::trials(60), |seed| {
        let t = told(seed, 5);
        let mut spots = BTreeSet::new();
        for (i, q) in t.quests.iter().enumerate() {
            for h in &q.held {
                for (j, o) in t.quests.iter().enumerate() {
                    let named = o
                        .frames
                        .iter()
                        .flat_map(|f| &f.0)
                        .any(|n| n.1 == tale::Bound::Person(h.who));
                    assert!(i == j || !named, "seed {seed}: {i} holds whom {j} needs");
                }
            }
            for d in q.deeds.iter().chain(q.ends.iter().flat_map(|e| &e.deeds)) {
                if let Done::Take(_, _, s) | Done::Beat(_, _, s) = d.what {
                    assert!(spots.insert(s), "seed {seed}: two things on one tile");
                }
            }
        }
        let givers: BTreeSet<_> = t.quests.iter().map(|q| q.giver).collect();
        assert_eq!(givers.len(), t.quests.len());
    });
}

/// Tiles between where two stand, if they are in one area.
fn tiles(t: &Tale, a: &Whereabouts, b: &Whereabouts) -> f64 {
    let spot = |w: &Whereabouts| t.facts.spot(w.place, w.stand);
    match (spot(a), spot(b)) {
        (Some(a), Some(b)) if a.area == b.area => {
            f64::from(a.at.x - b.at.x).hypot(f64::from(a.at.y - b.at.y))
        }
        _ => 0.0,
    }
}

#[test]
fn nobody_has_three_parents() {
    let most = std::sync::Mutex::new(0);
    over(0..core_::trials(200), |seed| {
        let t = told(seed, 5);
        for p in &t.people {
            let many = |kin: Kin| p.kin.iter().filter(|k| k.0 == kin).count();
            assert!(
                many(Kin::Partner) + many(Kin::Sweetheart) <= 1,
                "seed {seed}: {}",
                p.full()
            );
            assert!(many(Kin::Parent) <= 2, "seed {seed}: {}", p.full());
            let mut most = most.lock().unwrap();
            *most = many(Kin::Parent).max(*most);
        }
    });
    assert_eq!(most.into_inner().unwrap(), 2, "nobody has both");
}

/// Whoever a story marries off, or has long outlived a husband, has no one at home.
#[test]
fn nobody_married_is_courted() {
    let met = std::sync::Mutex::new(0);
    over(0..core_::trials(60), |seed| {
        let t = told(seed, 5);
        for q in &t.quests {
            for f in &t.content.quests[q.shape].find {
                let Find::Person(name, who) = f else { continue };
                if !who.single {
                    continue;
                }
                let p = &t.people[q.frames[0].person(name).unwrap() as usize];
                let wed = p.kin.iter().any(|k| k.0 == Kin::Partner);
                assert!(!wed, "seed {seed}: {} is married", p.full());
                *met.lock().unwrap() += 1;
            }
        }
    });
    assert!(met.into_inner().unwrap() > 0, "no story is about that");
}

/// Some of those out of the ordinary have no trade but their name, and "Bober, the Bober" is no way to speak of them.
#[test]
fn only_a_trade_is_told_as_one() {
    let c = content();
    let odd = |f: &content::tale::Figure| {
        f.many.is_none() || f.name.starts_with("the ") || f.name.starts_with("somebody")
    };
    let check = |file: &str, finds: &[Find], texts: Vec<&Text>| {
        for find in finds {
            let Find::Person(name, who) = find else {
                continue;
            };
            let suits = who.suits();
            let fits = |f: &content::tale::Figure| {
                who.kin.is_none() && suits.weigh(|w| f.tags.iter().any(|t| t.0 == w)) > 0.0
            };
            let Some((_, figure, _)) = c.figures.iter().find(|f| odd(f.2) && fits(f.2)) else {
                continue;
            };
            for t in &texts {
                t.fill(|n, field| {
                    assert!(
                        n != name || field != "trade",
                        "{file}: {name} may be {figure}, who has no trade"
                    );
                    String::new()
                });
            }
        }
    };
    let of = |steps: &'static [Step]| steps.iter().flat_map(|s| s.says.iter().chain(&s.log));
    for (_, name, q) in c.quests.iter() {
        let mut texts: Vec<&Text> = q.asks.iter().chain(&q.rumours).collect();
        texts.extend(of(&q.steps));
        for e in &q.ends {
            texts.extend(of(&e.steps));
            texts.extend(e.choice.iter().chain(&e.says).chain(&e.later));
        }
        check(name, &q.find, texts);
    }
    for (_, name, m) in c.means.iter() {
        check(name, &m.find, of(&m.steps).collect());
    }
    for (_, name, l) in c.lines.iter() {
        check(name, &l.find, l.says.iter().chain(&l.plain).collect());
    }
}

/// Of whom there is only one, there is one whenever their event is on.
#[test]
fn who_comes_alone_is_one() {
    let met = std::sync::Mutex::new(0);
    over(0..core_::trials(24), |seed| {
        let t = told(seed, 5);
        let story = Story::default();
        // Quests may need all the room there is.
        let mut used = BTreeSet::new();
        for q in &t.quests {
            let ends = q.ends.iter();
            let stays = ends.clone().flat_map(|e| &e.stays);
            used.extend(q.held.iter().chain(stays).map(|h| h.place));
            for d in q.deeds.iter().chain(ends.flat_map(|e| &e.deeds)) {
                if let Done::Take(_, p, _) | Done::Beat(_, p, _) = d.what {
                    used.insert(p);
                }
            }
        }
        let year = 24.0 * f64::from(YEAR);
        for h in t.calendar.during(0.0, year, &story, t.content) {
            for change in &t.content.events[h.event].changes {
                let Change::Appear {
                    breed,
                    rank,
                    alone: true,
                    at,
                    ..
                } = change
                else {
                    continue;
                };
                let now = t.now(f64::midpoint(h.from, h.to), &story);
                let same = now.on.iter().filter(|o| o.0.event == h.event).count();
                let shown = t.shown(&now);
                let own = shown.iter().filter(
                    |s| matches!(s.what, Shows::Creature(b, r, _) if b == *breed && r == *rank),
                );
                let own = own.count();
                let room = (0..t.facts.places.len() as u32).any(|p| {
                    tale::calendar::place_weight(at, &t.facts, t.content, p) > 0.0
                        && t.felt(h.scope, p)
                        && !used.contains(&p)
                        && !t.facts.places[p as usize].free.is_empty()
                        && !shown.iter().any(|s| s.place == p)
                });
                let name = t.content.events.name(h.event);
                assert!(own <= same, "seed {seed}: {own} at {same} {name}");
                assert!(own > 0 || !room, "seed {seed}: nobody at {name}");
                *met.lock().unwrap() += own;
            }
        }
    });
    let met = met.into_inner().unwrap();
    assert!(met > 5, "only {met} came");
}

#[test]
fn nobody_is_in_two_places_or_on_anothers_tile() {
    over(0..core_::trials(24), |seed| {
        let t = told(seed, 4);
        let mut settled = Story::default();
        for i in 0..t.quests.len() as u32 {
            t.settle(i, 0, 30.0, &mut settled);
        }
        let ends = t.quests.iter().flat_map(|q| &q.ends);
        let holds = t.quests.iter().flat_map(|q| &q.held);
        let holds: Vec<_> = holds.chain(ends.flat_map(|e| &e.stays)).collect();
        for story in [Story::default(), settled] {
            let mut last: Vec<Option<Whereabouts>> = vec![None; t.people.len()];
            for i in 0..24 * 4 * 12 {
                let time = 48.0 + f64::from(i) * 0.25;
                let on = t.around(time, &story);
                let m = t.moment(&on, &story);
                let mut taken: BTreeMap<(u32, Stand), u32> = BTreeMap::new();
                for p in 0..t.people.len() as u32 {
                    let w = m.whereabouts(p, time);
                    let me = &t.people[p as usize];
                    let bed = w.place == me.home
                        || me.round.iter().any(|s| s.asleep && s.place == w.place)
                        || holds.iter().any(|h| h.who == p && h.asleep);
                    assert!(
                        !w.asleep || bed,
                        "seed {seed}, hour {time}: {p} sleeps there: {w:?}"
                    );
                    // Two may be on their way to one tile when the first of them is wanted elsewhere by now.
                    let stays = w.walks.is_none();
                    if stays && let Some(o) = taken.insert((w.place, w.stand), p) {
                        let who = |p: u32| {
                            (
                                t.people[p as usize].trade.map(|x| t.content.trades.name(x)),
                                t.people[p as usize].home,
                                m.whereabouts(p, time),
                            )
                        };
                        panic!(
                            "seed {seed}, hour {time}: {o} {:?} and {p} {:?}",
                            who(o),
                            who(p)
                        );
                    }
                    // Whoever turns up elsewhere has walked there: looked at closely, each way begins where the last
                    // one ended, and nobody runs.
                    if let Some(l) = &last[p as usize]
                        && l.place != w.place
                        && p % 5 == 0
                    {
                        let mut before = l.clone();
                        for k in 1..=25 {
                            let at = time - 0.25 + f64::from(k) * 0.01;
                            let now = m.whereabouts(p, at);
                            if (now.place, now.stand) != (before.place, before.stand) {
                                let from = now.coming.map(|c| (c.0, c.1));
                                assert!(
                                    from == Some((before.place, before.stand)),
                                    "seed {seed}, hour {at}: {p} came from nowhere, {before:?} {now:?}"
                                );
                                let (a, b) = now.walks.expect("whoever comes walks");
                                let far = tiles(&t, &before, &now) / tale::people::STROLL;
                                assert!(
                                    b - a > far.min(1.5) - 1e-6,
                                    "seed {seed}, hour {at}: {p} runs, {before:?} {now:?}"
                                );
                            }
                            before = now;
                        }
                    }
                    last[p as usize] = Some(w);
                }
            }
        }
    });
}

/// Up to the last moment before somebody sets out they are where they were, or on a way that began there.
#[test]
fn nobody_is_gone_before_they_set_out() {
    let met = std::sync::atomic::AtomicUsize::new(0);
    over(0..core_::trials(24), |seed| {
        let t = told(seed, 4);
        let story = Story::default();
        for (p, me) in t.people.iter().enumerate() {
            for s in &me.round {
                let sets_out = 48.0 + f64::from(s.from);
                let on = t.around(sets_out, &story);
                let m = t.moment(&on, &story);
                let before = m.whereabouts(p as u32, sets_out - 1e-3);
                let last = m.whereabouts(p as u32, sets_out.next_down());
                if (before.place, before.stand) != (last.place, last.stand) {
                    let from = last.coming.map(|c| (c.0, c.1));
                    assert!(
                        from == Some((before.place, before.stand)),
                        "seed {seed}, hour {sets_out}: {p} is gone too early, {before:?} {last:?}"
                    );
                }
                met.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
    assert!(met.into_inner() > 0, "nobody has a round");
}

/// What is said of the world is so, looked up again in plain ways.
#[test]
fn what_people_claim_is_true() {
    let count = std::sync::Mutex::new([0usize; 5]);
    over(0..core_::trials(16), |seed| {
        let t = told(seed, 5);
        // What was done changes what is to come, and they know of it.
        let mut settled = Story::default();
        for i in 0..t.quests.len() as u32 {
            t.settle(i, 0, 30.0, &mut settled);
        }
        for story in [Story::default(), settled] {
            for p in 0..t.people.len() as u32 {
                for d in [1.0, 11.0, 40.0] {
                    let time = d * 24.0 + 9.0 + f64::from(p % 9);
                    for s in t.says(p, time, &story) {
                        assert!(!s.text.contains(['{', '<']), "{}", s.text);
                        for c in &s.claims {
                            count.lock().unwrap()[kind(c)] += 1;
                            check_claim(&t, &story, c, &s.text);
                        }
                    }
                }
            }
        }
    });
    let count = count.into_inner().unwrap();
    println!("{count:?}");
    assert!(count.iter().all(|c| *c > 100), "{count:?}");
}

const fn kind(c: &Claim) -> usize {
    match c {
        Claim::Toward(..) => 0,
        Claim::Lies(..) => 1,
        Claim::Comes(..) => 2,
        Claim::Kin(..) => 3,
        Claim::Barred(..) => 4,
    }
}

fn check_claim(t: &Tale, story: &Story, c: &Claim, text: &str) {
    match c {
        Claim::Toward(a, b, d) => {
            let (p, q) = (
                t.facts.places[*a as usize].at,
                t.facts.places[*b as usize].at,
            );
            let (x, y) = (q.x - p.x, q.y - p.y);
            let Some(d) = d else {
                return assert!(p == q || t.facts.top(*a) == t.facts.top(*b));
            };
            // North is up, and up is less y.
            assert!(!d.contains("north") || y < 0, "{text}");
            assert!(!d.contains("south") || y > 0, "{text}");
            assert!(!d.contains("east") || x > 0, "{text}");
            assert!(!d.contains("west") || x < 0, "{text}");
        }
        Claim::Lies(thing, at) => {
            let there = t
                .facts
                .gifts
                .iter()
                .any(|g| g.what == Gift::Item(*thing) && g.at == *at);
            assert!(there && t.known().reached(*at), "{text}");
        }
        Claim::Comes(e, at, now, days) => {
            // Counted day by day.
            let mut d = 0;
            loop {
                let from = if d == 0 {
                    *now
                } else {
                    f64::from(day(*now) + d) * 24.0
                };
                let to = f64::from(day(*now) + d + 1) * 24.0;
                let on = t.calendar.during(from, to, story, t.content);
                if on.iter().any(|h| h.event == *e && t.felt(h.scope, *at)) {
                    break;
                }
                d += 1;
                assert!(d < 200, "{text}");
            }
            assert_eq!(d, *days, "{text}");
        }
        Claim::Kin(a, kin, b) => {
            let back = t.people[*b as usize]
                .kin
                .iter()
                .find(|k| k.1 == *a)
                .map(|k| k.0);
            let other = match kin {
                Kin::Parent => Kin::Child,
                Kin::Child => Kin::Parent,
                Kin::Partner => Kin::Partner,
                Kin::Sweetheart => Kin::Sweetheart,
                Kin::Sibling => Kin::Sibling,
                Kin::Grandparent => Kin::Grandchild,
                Kin::Grandchild => Kin::Grandparent,
            };
            assert_eq!(back, Some(other), "{text}");
        }
        Claim::Barred(w) => {
            let w = &t.facts.ways[*w];
            assert!(
                !w.latent && !w.secret && w.bar != graph::plan::Bar::Open,
                "{text}"
            );
        }
    }
}

#[test]
fn events_come_about_as_often_as_they_say() {
    let c = content();
    let sums = std::sync::Mutex::new(BTreeMap::<String, (f64, usize, usize)>::new());
    over(0..30, |seed| {
        let f = sketch::world(seed, 5, c);
        let cal = tale::Calendar::new(&f, c);
        for (e, name, _) in c.events.iter() {
            let (mean, drawn, gave_way) = cal.tally(e, 2 * YEAR, c);
            let mut s = sums.lock().unwrap();
            let s = s.entry(name.into()).or_default();
            *s = (s.0 + mean, s.1 + drawn, s.2 + gave_way);
        }
    });
    for (name, (mean, drawn, gave_way)) in sums.into_inner().unwrap() {
        println!("{name}: {mean:.0} meant, {drawn} drawn, {gave_way} gave way");
        let e = &c.events[c.events.find(&name).unwrap()];
        let alone = !c
            .events
            .iter()
            .any(|x| x.2.calls.iter().any(|f| c.events.name(f.event) == name));
        if e.chance > 0.0 && e.follows.is_empty() && alone && mean > 30.0 {
            // Five times what chance allows.
            let off = (drawn as f64 - mean).abs();
            assert!(
                off < 5.0 * mean.sqrt() + 1.0,
                "{name}: {drawn} instead of {mean:.0}"
            );
        }
        assert!(
            gave_way as f64 <= drawn as f64 * 0.6,
            "{name} mostly gives way: {gave_way} of {drawn}"
        );
        let waits = e
            .when
            .iter()
            .any(|w| matches!(w, content::tale::When::Since(_)));
        assert!(drawn > 0 || waits, "{name} never comes");
    }
}

/// Events that shun each other never meet, and the answer does not depend on how one asks.
#[test]
fn the_calendar_gives_the_same_answer_however_asked() {
    over(0..core_::trials(12), |seed| {
        let c = content();
        let f = sketch::world(seed, 4, c);
        let cal = tale::Calendar::new(&f, c);
        let story = Story::default();
        let all = cal.during(0.0, 24.0 * 80.0, &story, c);
        for i in 0..150 {
            let t = f64::from(i) * 12.7;
            let one = cal.during(t, t + 1e-6, &story, c);
            let same: Vec<_> = all
                .iter()
                .filter(|h| h.from < t + 1e-6 && h.to > t)
                .cloned()
                .collect();
            assert_eq!(one, same, "seed {seed}, hour {t}");
        }
        for (i, a) in all.iter().enumerate() {
            for b in all[i + 1..].iter().take_while(|b| b.from < a.to) {
                let (x, y) = (&c.events[a.event], &c.events[b.event]);
                let shuns = x
                    .never_with
                    .iter()
                    .any(|w| y.tags.iter().any(|t| t.0 == w.0))
                    || y.never_with
                        .iter()
                        .any(|w| x.tags.iter().any(|t| t.0 == w.0));
                let region = |s| match s {
                    Scope::World => None,
                    Scope::Region(r) => Some(r),
                    Scope::Place(p) => Some(f.places[p as usize].region),
                };
                let near = match (a.scope, b.scope) {
                    (Scope::Place(p), Scope::Place(q)) => p == q,
                    (p, q) => region(p).is_none() || region(q).is_none() || region(p) == region(q),
                };
                // An event may meet itself, as rain after rain does.
                assert!(
                    a.event == b.event || !shuns || !near,
                    "{} and {}",
                    x.name,
                    y.name
                );
            }
        }
    });
}

#[test]
fn what_events_show_has_room() {
    let shown = std::sync::Mutex::new(0);
    over(0..core_::trials(16), |seed| {
        let t = told(seed, 5);
        let mut quests = BTreeSet::new();
        for q in &t.quests {
            for d in q.deeds.iter().chain(q.ends.iter().flat_map(|e| &e.deeds)) {
                if let Done::Take(_, _, s) | Done::Beat(_, _, s) = d.what {
                    quests.insert(s);
                }
            }
        }
        for i in 0..100 {
            let now = t.now(f64::from(i) * 17.3, &Story::default());
            let mut spots = BTreeSet::new();
            for s in t.shown(&now) {
                assert!(
                    spots.insert(s.spot) && !quests.contains(&s.spot),
                    "seed {seed}"
                );
                if let Shows::Thing(x) = s.what {
                    assert!(!t.content.things[x].name.is_empty());
                }
                *shown.lock().unwrap() += 1;
            }
        }
    });
    assert!(*shown.lock().unwrap() > 500);
}

#[test]
fn the_same_seed_tells_the_same_tale_on_any_thread() {
    let print = |t: &Tale| {
        format!(
            "{:?} {:?} {:?}",
            t.people,
            t.quests,
            t.says(3, 100.0, &Story::default())
        )
    };
    let here = print(&told(5, 5));
    let there = std::thread::scope(|s| {
        let all: Vec<_> = (0..3).map(|_| s.spawn(|| print(&told(5, 5)))).collect();
        all.into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(there.iter().all(|t| *t == here));
    assert_ne!(here, print(&told(6, 5)));
}

/// The characters there is one of live in nearly every world, and once.
#[test]
fn characters_turn_up() {
    let c = content();
    let seen = std::sync::Mutex::new(BTreeMap::<String, usize>::new());
    over(0..40, |seed| {
        let t = told(seed, 5);
        for (r, name, f) in c.figures.iter() {
            let n = t.people.iter().filter(|p| p.figure == Some(r)).count();
            assert!(f.many.is_some() || n <= 1);
            *seen.lock().unwrap().entry(name.into()).or_default() += usize::from(n > 0);
        }
    });
    println!("{seen:?}");
    let least = |name: &str| {
        if c.figures[c.figures.find(name).unwrap()].many.is_none() {
            34
        } else {
            8
        }
    };
    for (name, n) in seen.into_inner().unwrap() {
        assert!(n >= least(&name), "{name} lives in {n} worlds of 40");
    }
}

/// Whoever sells something to the hero trades in such things, and everything that can be bought has somebody who does.
#[test]
fn a_thing_is_bought_from_somebody_who_sells_it() {
    let c = content();
    let mut names = BTreeSet::new();
    for (_, name, m) in c.means.iter() {
        let sellers = m.find.iter().filter_map(|f| match f {
            Find::Person(n, w) => Some((n, w.sells.as_ref()?)),
            _ => None,
        });
        for pair in sellers {
            names.insert(pair);
            for (_, what, t) in c.things.iter().filter(|t| t.2.item.is_some()) {
                let has = |w: &str| t.tags.iter().any(|x| x.0 == w);
                let mut trades = c.trades.iter();
                let sold = trades.any(|(.., s)| s.sells.iter().any(|w| has(&w.0)));
                assert!(
                    m.gives.weigh(has) <= 0.0 || sold,
                    "{name}: nobody sells {what}"
                );
            }
        }
    }
    let seen = std::sync::atomic::AtomicU32::new(0);
    over(0..20, |seed| {
        let t = told(seed, 5);
        for f in t.quests.iter().flat_map(|q| &q.frames) {
            for (who, what) in &names {
                let (Some(who), Some(what)) = (f.person(who), f.thing(what)) else {
                    continue;
                };
                let (who, what) = (&t.people[who as usize], &c.things[what]);
                assert!(
                    who.sells(c, what),
                    "seed {seed}: {} has no {}",
                    who.given,
                    what.name
                );
                seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
    assert!(seen.into_inner() > 0);
}

/// A new event, trade, line and quest are one file each, and take part at once.
#[test]
fn one_file_is_enough() {
    let c = Content::embedded_with(&[
        (
            "events/frogs.ron",
            r#"(name: "Frogs", called: "the rain of frogs", about: "They come down.", tags: ["frog-rain"],
                at: World, chance: 0.2, starts: (9, 10), lasts: (2, 3),
                changes: [Shows(what: "curio", many: 1, at: (any: ["water"]))], says: ["Mind your head."])"#,
        ),
        (
            "trades/clockmaker.ron",
            r#"(name: "clockmaker", tags: ["grown", "clockmaker"], age: Grown, weight: 30, wears: [("smith", [She, He, They])],
                round: [(from: 8, at: Home, does: "ticks"), (from: 21, at: Home, does: "sleeps", asleep: true)],
                says: ["{me} is my name. You are late."])"#,
        ),
        (
            "quests/clock.ron",
            r#"(name: "Late", about: "A test.", weight: 50, find: [Person("a", (any: ["clockmaker"])), Event("e", (any: ["frog-rain"])),
                Place("p", (any: ["water"], never: ["in-town"], under: "e"))], asks: ["Go to {p}, {p.way}, on {e}."],
                steps: [(act: Go("p"), during: "e")], ends: [(says: ["So it is true."])])"#,
        ),
    ])
    .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let t = Tale::tell(sketch::world(1, 5, &c), &c);
    let is = |p: &tale::Person| p.trade.is_some_and(|t| c.trades[t].name == "clockmaker");
    assert!(t.people.iter().any(is));
    let e = c.events.find("frogs").unwrap();
    let year = t
        .calendar
        .during(0.0, 24.0 * f64::from(YEAR), &Story::default(), &c);
    assert!(year.iter().any(|h| h.event == e));
    assert!(t.quests.iter().any(|q| c.quests.name(q.shape) == "clock"));
}

#[test]
fn mistakes_in_files_say_where() {
    let wrong = |file: &str, text: &str, wants: &[&str]| {
        let e = Content::embedded_with(&[(file, text)])
            .err()
            .unwrap_or_default()
            .join("\n");
        assert!(
            e.starts_with(file) && wants.iter().all(|w| e.contains(w)),
            "{e}"
        );
    };
    let event = |more: &str| {
        format!(
            "(name: \"X\", called: \"x\", about: \"\", tags: [\"x\"], chance: 0.1,\n starts: (1, 2), lasts: (2, 3),\n {more})"
        )
    };
    wrong(
        "events/x.ron",
        &event("at: Regions((any: [\"foresst\"]))"),
        &[":3:", "foresst"],
    );
    wrong(
        "events/x.ron",
        &event("at: World, follows: [(event: \"x\", chance: 1)]"),
        &["follows itself"],
    );
    wrong(
        "events/x.ron",
        &event("at: World, changes: [Shuts(\"nothing-such\")]"),
        &[":3:", "nothing-such"],
    );
    let quest = |asks: &str, act: &str| {
        format!(
            "(name: \"Q\", about: \"\", find: [Person(\"a\", ()), Thing(\"t\", ())],\n asks: [\"{asks}\"],\n steps: [(act: {act})], ends: [(says: [\"Ha.\"])])"
        )
    };
    wrong(
        "quests/x.ron",
        &quest("I miss {b}.", "Talk(\"a\")"),
        &[":2:", "\"b\""],
    );
    wrong(
        "quests/x.ron",
        &quest("I miss {a.nose}.", "Talk(\"a\")"),
        &[":2:", "a.nose"],
    );
    wrong(
        "quests/x.ron",
        &quest("Hm.", "Give(what: \"t\", to: \"a\")"),
        &["before it was had"],
    );
    wrong(
        "quests/x.ron",
        &quest("Hm.", "Talk(\"t\")"),
        &["is a thing"],
    );
}

/// Words that events hand to creatures are words creatures know.
#[test]
fn words_for_creatures_are_known() {
    let c = content();
    let mut known = BTreeSet::new();
    let mut add = |f: &content::creature::Fit| {
        for w in f
            .only
            .iter()
            .chain(&f.needs)
            .chain(f.suits.iter().map(|s| &s.0))
        {
            known.insert(w.text.clone());
        }
    };
    c.plans.iter().for_each(|x| add(&x.2.fit));
    c.ways.iter().for_each(|x| add(&x.2.fit));
    c.features.iter().for_each(|x| add(&x.2.fit));
    c.coats.iter().for_each(|x| add(&x.2.fit));
    c.variants.iter().for_each(|x| add(&x.2.fit));
    c.attacks.iter().for_each(|x| add(&x.2.fit));
    c.kits.iter().for_each(|x| add(&x.2.fit));
    for (_, name, e) in c.events.iter() {
        for change in &e.changes {
            if let content::tale::Change::Creatures { words, .. } = change {
                for w in words {
                    assert!(known.contains(w), "{name}: no creature minds \"{w}\"");
                }
            }
        }
        assert!(
            !matches!(&e.at, At::Places(s) if s.any.is_empty()),
            "{name} is at no sort of place"
        );
    }
    let first = |f: &[Find]| matches!(f.first(), Some(Find::Person(..)));
    assert!(c.quests.iter().all(|q| first(&q.2.find)));
}

/// Whatever is not mere information is told by one person of a world; news by one of each town. And whoever is
/// awake has something to say.
#[test]
fn a_joke_is_told_once() {
    let sums = std::sync::Mutex::new((0, 0, 0));
    over(0..core_::trials(12), |seed| {
        let t = told(seed, 5);
        let story = Story::default();
        let mut by: BTreeMap<(u32, String), u32> = BTreeMap::new();
        let (mut awake, mut mute, mut jokes) = (0, 0, 0);
        for i in 0..30 {
            let time = f64::from(i) * 61.0 + 9.0;
            for p in 0..t.people.len() as u32 {
                if t.whereabouts(p, time, &story).asleep {
                    continue;
                }
                let says = t.says(p, time, &story);
                awake += 1;
                mute += usize::from(says.is_empty());
                let town = t.facts.top(t.people[p as usize].home);
                for s in says.into_iter().filter(|s| !s.plain) {
                    jokes += 1;
                    let first = *by.entry((town, s.text.to_string())).or_insert(p);
                    assert_eq!(first, p, "seed {seed}: \"{}\"", s.text);
                }
            }
        }
        let mut s = sums.lock().unwrap();
        *s = (s.0 + awake, s.1 + mute, s.2 + jokes);
    });
    let (awake, mute, jokes) = *sums.lock().unwrap();
    println!("{awake} met, {jokes} jokes, {mute} had nothing to say");
    assert!(mute * 50 < awake, "{mute} of {awake} are mute");
}

/// No story is told twice in a world, no words turn up twice in its quests, and over many worlds every story is
/// told.
#[test]
fn stories_do_not_repeat() {
    let c = content();
    let seen = std::sync::Mutex::new(BTreeMap::<String, usize>::new());
    over(0..60, |seed| {
        let t = told(seed, 5);
        let mut shapes = BTreeSet::new();
        let mut words = BTreeSet::new();
        for q in &t.quests {
            assert!(shapes.insert(q.shape), "{}", c.quests.name(q.shape));
            *seen
                .lock()
                .unwrap()
                .entry(c.quests.name(q.shape).into())
                .or_default() += 1;
            let ends = q.ends.iter().flat_map(|e| &e.deeds);
            for x in q.deeds.iter().chain(ends).filter_map(|d| d.says.as_ref()) {
                assert!(words.insert(format!("{x:?}")), "seed {seed}: {x:?}");
            }
        }
    });
    let seen = seen.into_inner().unwrap();
    println!("{seen:?}");
    for (_, name, _) in c.quests.iter() {
        assert!(seen.contains_key(name), "{name} is never asked for");
    }
}

#[test]
fn regional_chat_follows_the_house_and_preserves_other_topics() {
    let c = content();
    let mut facts = sketch::world(33, 3, c);
    let home = facts.start;
    let here = facts.places[home as usize].region as usize;
    facts.regions[here].words = vec!["vampiric".into()];
    facts.customs.insert(home, vec!["near-marches".into()]);
    facts.events = Some(0.0);
    let t = Tale::tell(facts, c);
    let mut local = BTreeMap::new();
    for (_, _, x) in c.lines.iter() {
        let Some(when) = &x.local else { continue };
        for s in x.says.iter().chain(&x.plain) {
            local.insert(s.fill(|_, _| String::new()), when);
        }
    }
    let mut chats = 0;
    let mut heard = 0;
    let story = Story::default();
    for (p, me) in t.people.iter().enumerate() {
        for hour in [8., 13., 18., 34., 39.] {
            let talk = t.says(p as u32, hour, &story);
            let mut count = 0;
            for said in &talk {
                if let Some(when) = local.get(&*said.text) {
                    count += 1;
                    assert!(
                        when.weigh(|w| t.facts.local(me.home, w)) > 0.,
                        "{}",
                        said.text
                    );
                }
            }
            assert!(count <= 1);
            if t.facts.top(me.home) == home && !talk.is_empty() {
                chats += 1;
                heard += count;
            }
        }
    }
    println!("{heard} of {chats} conversations in the marches included a local subject");
    assert!(heard * 3 > chats && heard < chats);
}

#[test]
fn regional_quests_bind_to_the_land_and_can_be_finished() {
    let c = content();
    let cases = [
        ("ant-post", "trail", "jungle"),
        ("bog-bell", "pool", "bog"),
        ("shade-for-two", "rest", "dry"),
        ("winter-washing", "line", "cold"),
        ("one-whole-head", "table", "vampiric"),
    ];
    let mut seen = BTreeSet::new();
    for seed in 0..8 {
        let mut f = sketch::world(seed, 4, c);
        // Include enclaves, which have zero weight as entire countries.
        for (i, region) in f.regions.iter_mut().enumerate() {
            let biome = ["jungle", "marsh", "desert", "tundra", "vampiric"][i % 5];
            let b = &c.biomes[c.biomes.find(biome).unwrap()];
            region.words = b.tags.iter().map(|t| t.0.clone()).collect();
        }
        let t = Tale::tell(f, c);
        for q in &t.quests {
            let name = c.quests.name(q.shape);
            let Some(&(_, target, tag)) = cases.iter().find(|case| case.0 == name) else {
                continue;
            };
            let at = q.frames[0].place(target).unwrap();
            assert!(
                t.facts.region_has(t.facts.places[at as usize].region, tag),
                "{name}"
            );
            for end in 0..q.ends.len() {
                let walk = t
                    .walk(q, end, 13.25)
                    .unwrap_or_else(|e| panic!("{name} {e}"));
                check_walk(&t, q, end, 13.25, &walk);
            }
            seen.insert(name);
        }
        if seen.len() == cases.len() {
            break;
        }
    }
    assert_eq!(seen.len(), cases.len(), "{seen:?}");
}
