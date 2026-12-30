//! Information the player can ask for about one expanded objective.
//! A bearing is never a route. A hunting ground is not a sighting.
use crate::calendar::{between, hour};
use crate::{Deed, Done, PersonId, PlaceId, Quest, Shows, Spot, Story, Tale, Time};
use content::tale::{Piece, Target};
use content::{Content, Role};
use core_::{Point, World};
use pact::stage::{JournalRequest, Objective};

/// Only remember the grounds of named enemy breeds. A resident or a pet
/// with the same breed cannot accidentally become a hunting target.
pub(crate) fn hunts(world: &World, c: &Content) -> Vec<(u16, Spot)> {
    let mut spots = Vec::new();
    for (area, a) in world.areas.iter().enumerate() {
        for t in &a.things {
            if let Some(i) = c.grown_of(t.thing)
                && let Some(g) = world.grown.get(i)
                && g.rank == Role::Enemy as u8
                && let Some(b) = g.breed
            {
                spots.push((
                    b,
                    Spot {
                        area: area as u32,
                        at: t.at,
                    },
                ));
            }
        }
    }
    spots
}

fn speaker(d: &Deed) -> Option<PersonId> {
    match d.what {
        Done::Talk(p) | Done::Give(_, p, _) | Done::Buy(_, p, _) | Done::Pay(p, _) => Some(p),
        _ => None,
    }
}

fn range(a: Point, b: Point) -> f64 {
    libm::hypot(
        f64::from(b.x) - f64::from(a.x),
        f64::from(b.y) - f64::from(a.y),
    )
}

fn bearing(a: Point, b: Point) -> String {
    if a == b {
        return "at the centre of the view".into();
    }
    let eighth = libm::round(
        libm::atan2(f64::from(b.x - a.x), f64::from(a.y - b.y)) / std::f64::consts::FRAC_PI_4,
    ) as i32;
    let way = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ][eighth.rem_euclid(8) as usize];
    let n = range(a, b).round() as u32;
    format!(
        "{n} {} {way} of the view centre",
        if n == 1 { "tile" } else { "tiles" }
    )
}

fn clock(t: Time) -> String {
    let n = (t * 60.0).round() as u64 % 1440;
    format!("{:02}:{:02}", n / 60, n % 60)
}

fn hours((from, to): (f32, f32)) -> String {
    let night = if from > to { " overnight" } else { "" };
    format!(
        "{} to before {}{night}",
        clock(from.into()),
        clock(to.into())
    )
}

struct Goal {
    place: PlaceId,
    spot: Option<Spot>,
    status: String,
    nearest: bool,
}

fn goal(t: &Tale, d: &Deed, story: &Story, r: &JournalRequest) -> Goal {
    let f = &t.facts;
    let mut status = String::new();
    let mut nearest = false;
    let (mut place, mut spot) = match d.what {
        Done::Talk(p) | Done::Give(_, p, _) | Done::Pay(p, _) | Done::Buy(_, p, _) => {
            let w = t.whereabouts(p, r.time, story);
            if let Some((_, end)) = w.walks {
                status = format!("on the way, expected at {}", clock(end));
            } else if w.asleep {
                status = "asleep".into();
            }
            (w.place, f.spot(w.place, w.stand))
        }
        Done::Beat(_, p, s) | Done::Take(_, p, s) => (p, Some(s)),
        Done::Go(p) | Done::Lead(_, p) => (p, None),
        Done::Mend(i) => {
            let w = &f.ways[i];
            (w.from, w.at.map(|a| a.0))
        }
    };
    let (area, at) = r.origin;
    let dist = |a: Spot| range(at, a.at);
    let point = |i: PlaceId| {
        let p = &f.places[i as usize];
        if area == 0 {
            Some(Spot { area, at: p.at })
        } else {
            p.tiles().find(|s| s.area == area).copied()
        }
    };
    match (&d.target, d.what) {
        (Some(Target::Site(tag)), Done::Go(_)) => {
            let places = (0..f.places.len() as u32)
                .filter(|&p| t.known().reached(p) && f.has(t.content, p, &tag.0));
            let candidates = places.filter_map(|p| point(p).map(|s| (p, s)));
            if let Some((p, s)) = candidates.min_by(|a, b| dist(a.1).total_cmp(&dist(b.1))) {
                place = p;
                spot = Some(s);
                nearest = true;
            }
        }
        (Some(Target::Enemy), Done::Beat(b, _, site)) => {
            let now = t.now(r.time, story);
            let guests = t.shown(&now).into_iter().filter_map(|s| {
                matches!(s.what,Shows::Creature(x,Role::Enemy,_) if x==b).then_some(s.spot)
            });
            let grounds = t
                .hunts
                .iter()
                .filter_map(|&(id, s)| (id == b.index).then_some(s));
            let sites = std::iter::once(site)
                .chain(grounds)
                .chain(guests)
                .filter(|s| s.area == area);
            if let Some(s) = sites.min_by(|a, b| dist(*a).total_cmp(&dist(*b))) {
                nearest = true;
                spot = Some(s);
                // Give a nearby landmark as context, never mislabel a closer
                // hunting ground as the camp originally bound to this quest.
                if s != site {
                    let close = (0..f.places.len() as u32)
                        .filter_map(|p| point(p).map(|x| (p, range(x.at, s.at))));
                    if let Some((p, _)) = close.min_by(|a, b| a.1.total_cmp(&b.1)) {
                        place = p;
                    }
                    status = "nearby landmark".into();
                }
            }
        }
        _ => {}
    }
    Goal {
        place,
        spot: spot.or_else(|| point(place)),
        status,
        nearest,
    }
}

fn where_to(t: &Tale, d: &Deed, story: &Story, r: &JournalRequest, depth: u8) -> String {
    let Some(level) = d.handholding else {
        return String::new();
    };
    if r.guidance == 0 || r.guidance < level {
        return String::new();
    }
    let g = goal(t, d, story, r);
    let f = &t.facts;
    let p = &f.places[g.place as usize];
    let region = &f.regions[p.region as usize].name;
    let top = f.top(g.place);
    let context = if top == g.place {
        region.as_str()
    } else {
        f.name(t.content, top)
    };
    let name = f.name(t.content, g.place);
    if depth == 0 && !context.is_empty() {
        return format!("Look around {context}.");
    }
    let mut parts = Vec::new();
    if g.nearest {
        parts.push(if matches!(d.target, Some(Target::Enemy)) {
            "Nearest known hunting ground".into()
        } else {
            "Nearest matching site".into()
        });
    }
    if let Some(who) = speaker(d) {
        parts.push(t.people[who as usize].full());
    }
    if !name.is_empty() {
        parts.push(name.to_owned());
    }
    if !context.is_empty() && context != name {
        parts.push(context.to_owned());
    }
    if !g.status.is_empty() {
        parts.push(g.status);
    }
    if depth >= 2 || g.nearest {
        if let Some(s) = g.spot.filter(|s| s.area == r.origin.0) {
            parts.push(bearing(r.origin.1, s.at));
        } else if r.origin.0 == 0 {
            parts.push(format!("entrance {}", bearing(r.origin.1, p.at)));
        }
    }
    parts.join(" · ")
}

/// The action button simulates being at the destination, never moving the
/// camera. It still has to be possible at this hour in this preview's story.
pub(crate) fn ready(
    t: &Tale,
    q: &Quest,
    d: &Deed,
    story: &Story,
    r: &JournalRequest,
) -> Result<(), String> {
    if let Some(h) = d.hours
        && !between(hour(r.time), h)
    {
        return Err(format!("Come back between {}.", hours(h)));
    }
    if let Some(p) = speaker(d) {
        let w = t.whereabouts(p, r.time, story);
        let name = t.people[p as usize].full();
        if let Some((_, end)) = w.walks {
            return Err(format!("{name} is travelling until {}.", clock(end)));
        }
        let bedside =
            matches!(d.what, Done::Give(..)) && q.held.iter().any(|h| h.who == p && h.asleep);
        if w.asleep && !bedside {
            return Err(format!("{name} is asleep."));
        }
    }
    if d.during.is_some() || matches!(d.what, Done::Buy(..)) {
        let place = goal(t, d, story, r).place;
        let now = t.now(r.time, story);
        if let Some(e) = d.during
            && !now.is_on(e, |s| t.felt(s, place))
        {
            return Err(format!("Wait for {}.", t.content.events[e].name));
        }
        if let Done::Buy(item, ..) = d.what {
            let shop = t.shop(&now, place);
            if !shop.open {
                return Err("The shop is closed.".into());
            }
            if t.content.things[item]
                .tags
                .iter()
                .any(|a| shop.without.contains(&a.0))
            {
                return Err("The shop has sold out.".into());
            }
        }
    }
    Ok(())
}

pub(crate) fn objective(
    t: &Tale,
    q: &Quest,
    d: &Deed,
    story: &Story,
    r: &JournalRequest,
    done: u32,
    optional: bool,
) -> Objective {
    let here = t.people[q.giver as usize].home;
    let now = (r.time, story);
    let label = if let Some(label) = &d.objective {
        t.fill(label, &q.frames[d.frame], here, now, &mut Vec::new())
    } else {
        // The text of the checklist never embeds a live hint.
        t.action_text(d, false)
    };
    let mut clues = Vec::new();
    if r.guidance > 0 {
        if let Some(log) = &d.log {
            let text = t.note(q, d, now);
            let relative = log
                .0
                .iter()
                .any(|p| matches!(p,Piece::Slot{field,..} if field=="way"));
            if relative {
                clues.push(format!("From {} — {text}", t.facts.name(t.content, here)));
            } else if text != label {
                clues.push(text);
            }
        }
        if let Some(h) = d.hours {
            clues.push(hours(h));
        }
        if let Some(e) = d.during {
            clues.push(format!("During {}", t.content.events[e].name));
        }
    }
    let location = if r.guidance >= 2 && done < u32::from(d.count) {
        where_to(t, d, story, r, r.guidance - 1)
    } else {
        String::new()
    };
    Objective {
        label,
        optional,
        done,
        total: d.count.into(),
        clue: clues.join(" · "),
        location,
    }
}

fn when(t: &Tale, q: &Quest, d: &Deed, story: &Story, r: &JournalRequest, depth: u8) -> String {
    let mut notes = Vec::new();
    if let Some(h) = d.hours {
        notes.push(format!("The window is {}.", hours(h)));
    }
    if let Some(e) = d.during {
        notes.push(format!("Watch for {}.", t.content.events[e].name));
    }
    if ready(t, q, d, story, r).is_ok() {
        notes.push("Now is a good time.".into());
    } else if depth > 0 {
        // Only name a time that actually satisfies every guard. No date at
        // all is better than a prediction for the other end of the world.
        let mut next = r.clone();
        let limit = r.time + 24.0 * 14.0;
        next.time = (r.time * 4.0).floor() / 4.0 + 0.25;
        for _ in 0..192 {
            if next.time > limit {
                break;
            }
            if let Some(e) = d.during {
                let p = goal(t, d, story, &next).place;
                let Some(event) = t
                    .calendar
                    .next(e, p, next.time, 14, &t.facts, story, t.content)
                else {
                    break;
                };
                next.time = next.time.max((event.from * 60.0).ceil() / 60.0);
                if next.time > limit {
                    break;
                }
            }
            if ready(t, q, d, story, &next).is_ok() {
                notes.push(format!(
                    "Try day {} at {}.",
                    crate::day(next.time) + 1,
                    clock(next.time)
                ));
                break;
            }
            next.time += 0.25;
        }
    }
    if notes.is_empty() {
        return ready(t, q, d, story, r).err().unwrap_or_default();
    }
    notes.join(" ")
}

pub(crate) fn help(
    t: &Tale,
    q: &Quest,
    d: &Deed,
    story: &Story,
    r: &JournalRequest,
    topic: &str,
    depth: u8,
) -> String {
    match topic {
        "where" => where_to(t, d, story, r, depth),
        "when" => when(t, q, d, story, r, depth),
        "barrier" => {
            let mut advice = Vec::new();
            if !d.needs.is_empty() {
                let options: Vec<_> = d
                    .needs
                    .iter()
                    .map(|a| t.content.abilities[*a].name.as_str())
                    .collect();
                advice.push(format!("You can use {}.", options.join(" or ")));
            }
            if let Done::Mend(i) = d.what {
                let w = &t.facts.ways[i];
                if !w.quiet && !w.secret && !t.open(i, &t.now(r.time, story), story) {
                    advice.push("The crossing is closed right now.".to_owned());
                }
            }
            if let Some(h) = d.within {
                advice.push(format!(
                    "You have {} minutes from the previous step.",
                    (h * 60.).round() as u32
                ));
            }
            advice.join(" ")
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bearings_and_midnight() {
        assert_eq!(
            bearing(Point::new(1, 1), Point::new(2, 1)),
            "1 tile east of the view centre"
        );
        assert!(bearing(Point::new(1, 2), Point::new(0, 1)).contains("north-west"));
        assert_eq!(hours((21., 2.)), "21:00 to before 02:00 overnight");
        assert_eq!(clock(24. + 10. + 59. / 60.), "10:59");
    }
}
