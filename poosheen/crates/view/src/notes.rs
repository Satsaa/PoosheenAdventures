//! Notes on what somebody finds odd: which things they mean, and where and when they saw them. As text, so that it can
//! be sent, and read again by whoever wants to see the same: `view notes`.

use crate::about::Hit;
use crate::scene::Who;
use crate::viewer::Settings;
use core_::{Area, Point};
use serde::Serialize;
use std::collections::HashSet;
use std::fmt::Write as _;

/// More than anybody writes at once.
const LONGEST: usize = 400_000;
const ALIKE: &str = ", all alike";

/// What is meant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    One(Hit),
    /// All between two tiles, which both belong to it.
    Within(Point, Point),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Pick {
    #[serde(skip)]
    pub what: What,
    pub area: usize,
    pub name: String,
    pub entry: String,
    /// How it was made.
    pub made: String,
    /// Not only this one is meant.
    pub alike: bool,
}

/// What is being noted.
#[derive(Default)]
pub struct Notes {
    /// Whether what is tapped is picked, instead of what it does otherwise.
    pub on: bool,
    pub picks: Vec<Pick>,
    /// The last one that was asked for, by the name it was asked for with.
    pub taken: Option<(String, String)>,
    /// The one to go to once its world is made.
    pub next: Option<Note>,
}

impl Notes {
    /// Picks something, or no longer.
    pub fn flip(&mut self, pick: Pick) {
        let same = |p: &Pick| p.area == pick.area && p.what == pick.what;
        match self.picks.iter().position(same) {
            Some(i) => _ = self.picks.remove(i),
            None => self.picks.push(pick),
        }
    }
}

/// Where and when something was seen.
#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    pub name: String,
    pub area: usize,
    /// The middle of the window, in tiles.
    pub at: (f64, f64),
    pub window: (u32, u32),
    /// Of the clock everything moves by.
    pub seconds: f64,
    /// Numbers of the things there that were switched, in turn.
    pub switched: Vec<u32>,
    pub settings: Settings,
}

impl Spot {
    fn write(&self) -> String {
        let mut out = format!(
            "spot: area {} at {:.3},{:.3} window {}x{} seconds {:.2}",
            self.area, self.at.0, self.at.1, self.window.0, self.window.1, self.seconds
        );
        if !self.switched.is_empty() {
            let all: Vec<String> = self.switched.iter().map(u32::to_string).collect();
            let _ = write!(out, " switched {}", all.join(","));
        }
        let _ = write!(
            out,
            " in {}\nlook: {}\n",
            self.name,
            self.settings.write().replace(['\n', '\r'], " ")
        );
        out
    }

    fn read(line: &str) -> Option<Self> {
        let (own, name) = line.split_once(" in ").unwrap_or((line, ""));
        let words: Vec<&str> = own.split_whitespace().collect();
        let after = |name: &str| {
            let i = words.iter().position(|w| *w == name)?;
            words.get(i + 1).copied()
        };
        let pair = |name: &str, by: char| after(name)?.split_once(by);
        let (x, y) = pair("at", ',')?;
        let (w, h) = pair("window", 'x').unwrap_or(("960", "540"));
        let at: (f64, f64) = (x.parse().ok()?, y.parse().ok()?);
        Some(Self {
            name: name.into(),
            area: after("area")?.parse().ok()?,
            at: (at.0.is_finite() && at.1.is_finite()).then_some(at)?,
            // A window nobody has would only be a picture too large to be made.
            window: (
                w.parse::<u32>().ok()?.clamp(16, 4096),
                h.parse::<u32>().ok()?.clamp(16, 4096),
            ),
            seconds: after("seconds")
                .and_then(|s| s.parse().ok())
                .filter(|s: &f64| s.is_finite())
                .unwrap_or(3.0),
            switched: after("switched")
                .into_iter()
                .flat_map(|s| s.split(','))
                .filter_map(|n| n.parse().ok())
                .collect(),
            settings: Settings::default(),
        })
    }
}

fn spot(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

impl Pick {
    fn write(&self) -> String {
        let what = match self.what {
            What::One(Hit::Who(Who::Thing(i))) => format!("thing {i}"),
            What::One(Hit::Who(Who::Actor(i))) => format!("actor {i}"),
            What::One(Hit::Building(i) | Hit::Gate { wall: i, .. }) => format!("building {i}"),
            What::One(Hit::Way(from, (area, to))) => {
                format!("way {} {area} {}", spot(from), spot(to))
            }
            What::One(Hit::Ground(p)) => format!("tile {}", spot(p)),
            What::Within(a, b) => format!("box {} {}", spot(a), spot(b)),
        };
        let mut out = format!("- {what} of area {}: ", self.area);
        let more = [&self.entry, &self.made].map(|t| t.replace(['\n', '\r'], " "));
        let more: Vec<&str> = more
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect();
        out.push_str(&more.join(" "));
        if !self.name.is_empty() {
            let _ = write!(out, " \"{}\"", self.name.replace('"', "'"));
        }
        if self.alike {
            out.push_str(ALIKE);
        }
        out.push('\n');
        out
    }

    fn read(line: &str) -> Option<Self> {
        let (what, more) = line.split_once(':').unwrap_or((line, ""));
        let words: Vec<&str> = what.split_whitespace().collect();
        let tile = |i: usize| {
            let (x, y) = words.get(i)?.split_once(',')?;
            Some(Point::new(x.parse().ok()?, y.parse().ok()?))
        };
        let of = words.iter().position(|w| *w == "area")?;
        let one = *words.get(1)?;
        let what = match *words.first()? {
            "thing" => What::One(Hit::Who(Who::Thing(one.parse().ok()?))),
            "actor" => What::One(Hit::Who(Who::Actor(one.parse().ok()?))),
            "building" => What::One(Hit::Building(one.parse().ok()?)),
            "way" => What::One(Hit::Way(tile(1)?, (words.get(2)?.parse().ok()?, tile(3)?))),
            "tile" => What::One(Hit::Ground(tile(1)?)),
            "box" => What::Within(tile(1)?, tile(2)?),
            _ => return None,
        };
        let more = more.trim();
        let alike = more.ends_with(ALIKE);
        let more = more.trim_end_matches(ALIKE);
        let (more, name) = more
            .strip_suffix('"')
            .and_then(|m| m.rsplit_once('"'))
            .unwrap_or((more, ""));
        let more = more.trim();
        // Not everything has a page in the book.
        let (entry, made) = more.split_once(' ').unwrap_or((more, ""));
        let (entry, made) = if entry.contains('/') {
            (entry, made)
        } else {
            ("", more)
        };
        Some(Self {
            what,
            area: words.get(of + 1)?.parse().ok()?,
            name: name.into(),
            entry: entry.into(),
            made: made.into(),
            alike,
        })
    }

    /// The tiles it covers, unless it is somebody, who has a shape of their own.
    pub fn tiles(&self, area: &Area) -> HashSet<Point> {
        let within = |a: Point, b: Point| {
            // Not more than there is, whatever was read.
            let (a, b) = (
                Point::new(a.x.min(b.x).max(-1), a.y.min(b.y).max(-1)),
                Point::new(a.x.max(b.x).min(area.w), a.y.max(b.y).min(area.h)),
            );
            (a.y..=b.y)
                .flat_map(|y| (a.x..=b.x).map(move |x| Point::new(x, y)))
                .collect()
        };
        match self.what {
            What::One(Hit::Who(_)) => HashSet::new(),
            What::One(Hit::Ground(p)) => HashSet::from([p]),
            // Doors are drawn above their tile.
            What::One(Hit::Way(p, _)) => within(Point::new(p.x, p.y - 1), p),
            What::Within(a, b) => within(a, b),
            What::One(Hit::Building(i) | Hit::Gate { wall: i, .. }) => {
                area.buildings.get(i).map_or_else(HashSet::new, |b| {
                    let up = i32::from(b.floors) * 2;
                    let mut all = HashSet::new();
                    for y in 0..i32::from(b.h) {
                        let wall = |x: &i32| b.cell(*x, y) != 0 || b.stand(*x, y).gate.is_some();
                        for x in (0..i32::from(b.w)).filter(wall) {
                            let top = b.at.y + y - i32::from(b.level);
                            all.extend((0..=up).map(|k| Point::new(b.at.x + x, top - k)));
                        }
                    }
                    all
                })
            }
        }
    }
}

/// The text of a note, but for its first line: what is wrong is for whoever took it to say.
pub fn write(spot: &Spot, picks: &[Pick]) -> String {
    let mut out = spot.write();
    for p in picks {
        out.push_str(&p.write());
    }
    out
}

#[derive(Clone)]
pub struct Note {
    /// What its first line says.
    pub says: String,
    pub spot: Spot,
    pub picks: Vec<Pick>,
}

/// All notes in a text, and the lines that could not be read. Whatever stands around them does no harm.
pub fn read(text: &str) -> (Vec<Note>, Vec<String>) {
    let end = (0..=LONGEST.min(text.len()))
        .rev()
        .find(|i| text.is_char_boundary(*i));
    let (mut out, mut wrong): (Vec<Note>, Vec<String>) = (Vec::new(), Vec::new());
    let mut says = String::new();
    for line in text[..end.unwrap_or(0)].lines() {
        // As mails and chats bring it.
        let line = line.trim_matches(|c: char| c.is_whitespace() || "`>*•".contains(c));
        let read = if line.starts_with("note ") {
            says = line.into();
            Some(())
        } else if let Some(rest) = line.strip_prefix("spot:") {
            Spot::read(rest).map(|spot| {
                out.push(Note {
                    says: std::mem::take(&mut says),
                    spot,
                    picks: Vec::new(),
                });
            })
        } else if let Some(rest) = line.strip_prefix("look:") {
            out.last_mut()
                .map(|n| n.spot.settings = Settings::read(rest.trim()))
        } else if let Some(rest) = line.strip_prefix("- ") {
            Pick::read(rest)
                .zip(out.last_mut())
                .map(|(p, n)| n.picks.push(p))
        } else {
            continue;
        };
        if read.is_none() {
            wrong.push(line.into());
        }
    }
    (out, wrong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::AreaKind;

    fn pick(what: What) -> Pick {
        Pick {
            what,
            area: 7,
            name: "Old 'thing', all: of it".into(),
            entry: "things/old-thing".into(),
            made: "at 1,2 level -1 seed 5".into(),
            alike: false,
        }
    }

    #[test]
    fn what_is_written_is_read_again() {
        let (a, b) = (Point::new(-3, 4), Point::new(50, 60));
        let mut picks: Vec<Pick> = [
            What::One(Hit::Who(Who::Thing(4))),
            What::One(Hit::Who(Who::Actor(u64::MAX))),
            What::One(Hit::Building(0)),
            What::One(Hit::Way(a, (3, b))),
            What::One(Hit::Ground(b)),
            What::Within(a, b),
        ]
        .map(pick)
        .into();
        picks[1].alike = true;
        picks[4].entry.clear();
        picks[5].name.clear();
        let mut settings = Settings {
            seed: 77,
            hour: 20.5,
            ..Settings::default()
        };
        settings.events.push("rain".into());
        let spot = Spot {
            name: "The inn in Harford".into(),
            area: 7,
            at: (12.5, 80.25),
            window: (1080, 2000),
            seconds: 12.25,
            switched: vec![4, 9, 4],
            settings,
        };
        let text = write(&spot, &picks);
        let text =
            format!("Hello\nnote 1: Looks wrong, \"odd\"\n{text}\nnote 2: x\n{text}Bye - bye");
        let (notes, wrong) = read(&text);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].says, "note 1: Looks wrong, \"odd\"");
        for n in notes {
            assert_eq!(n.spot, spot);
            assert_eq!(n.picks, picks);
        }
    }

    #[test]
    fn what_is_damaged_is_told_and_the_rest_is_read() {
        let text = "note 1: a\nspot: area x at 1,2\n- thing 4 of area 0: x\nnote 2: b\nspot: area 0 at 1,2\n- thing y of area 0:\n- tile 1,2 of area 0:";
        let (notes, wrong) = read(text);
        assert_eq!((notes.len(), wrong.len()), (1, 3));
        assert_eq!(notes[0].picks.len(), 1);
    }

    #[test]
    fn a_huge_box_ends_with_the_area() {
        let area = Area::new("", AreaKind::Surface, 10, 10);
        let (a, b) = (Point::new(i32::MIN, 3), Point::new(i32::MAX, 3));
        assert_eq!(pick(What::Within(a, b)).tiles(&area).len(), 12);
    }

    #[test]
    fn picked_twice_is_not_picked() {
        let mut n = Notes::default();
        n.flip(pick(What::One(Hit::Building(1))));
        n.flip(pick(What::One(Hit::Building(2))));
        n.flip(pick(What::One(Hit::Building(1))));
        assert_eq!(n.picks.len(), 1);
    }
}
