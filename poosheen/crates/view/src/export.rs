//! Settings as text that people can read, send to each other and change by hand: a head that says which settings they
//! are, then a line for each. All that is written comes from the lists of settings, knobs and dials, so what is added
//! there is in here too. What is read may be of another version, or damaged: whatever is not understood is left out,
//! and said.

use crate::knobs::Knob;
use crate::settings::{ALL, CUSTOM, What};
use crate::viewer::{Settings, ZOOMS, Zoom};
use content::{Content, dial};
use core_::Point;
use std::fmt::Write as _;

/// What a text begins with, before the name of its [`Category`].
const HEAD: &str = "poosheen settings";
/// Grows when texts are written so that older programs would misread them.
const FORMAT: u32 = 1;
/// More than anybody has settings.
const LONGEST: usize = 100_000;
/// So many remarks are of use to somebody.
const REMARKS: usize = 12;

/// Settings that are written together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    /// How everything is drawn.
    Graphics,
    /// How the world is made.
    World,
    /// Where one is, and when.
    View,
}

impl Category {
    pub const ALL: [Self; 3] = [Self::Graphics, Self::World, Self::View];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Graphics => "graphics",
            Self::World => "world",
            Self::View => "view",
        }
    }

    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// An area, and a tile of it.
pub type Place = (usize, Option<Point>);

/// Writes the settings of one category. `place` is where one is.
pub fn write(
    category: Category,
    s: &Settings,
    place: Option<(usize, Point)>,
    content: &Content,
) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let name = category.name();
    let mut out = format!("{HEAD}: {name} (program {version}, format {FORMAT})\n");
    match category {
        Category::Graphics => graphics(s, &mut out),
        Category::World => {
            line(&mut out, "seed", &s.seed.to_string(), "");
            for (_, id, d) in dial::dials(content) {
                let own = s.dials.get(id).filter(|c| d.choices.contains(c));
                line(&mut out, id, own.unwrap_or(&d.usual), &d.name);
            }
        }
        Category::View => {
            line(
                &mut out,
                "world",
                &s.recipe().to_string(),
                "only to know which it was",
            );
            if let Some((area, at)) = place {
                line(&mut out, "area", &area.to_string(), "0 is the surface");
                line(&mut out, "at", &format!("{},{}", at.x, at.y), "");
            }
            line(&mut out, "hour", &format!("{:.2}", s.hour), "");
            line(&mut out, "day", &s.day.to_string(), "");
            line(
                &mut out,
                "clock",
                if s.playing { "runs" } else { "stands" },
                "",
            );
            if let Some(Zoom::Near(n)) = ZOOMS.get(s.zoom) {
                line(&mut out, "zoom", &n.to_string(), "");
            }
            let on = if s.events.is_empty() {
                "none".into()
            } else {
                s.events.join(" ")
            };
            line(&mut out, "events", &on, "laid over the light by hand");
        }
    }
    out
}

fn line(out: &mut String, name: &str, value: &str, about: &str) {
    let text = format!("{name} = {value}");
    if about.is_empty() {
        out.push_str(&text);
    } else {
        let _ = write!(out, "{text:<28}  # {about}");
    }
    out.push('\n');
}

/// All that holds is written, not only what was chosen, as the levels may be others where it is read.
fn graphics(s: &Settings, out: &mut String) {
    let g = &s.graphics;
    let now = format!("now {}", g.level().name());
    line(
        out,
        "quality",
        g.preset(),
        if g.adapts() { &now } else { "" },
    );
    for s in ALL {
        let name = s.names().nth(g.at(s.what)).unwrap_or(CUSTOM);
        line(out, s.id, name, s.name);
        if g.is_custom(s.what) {
            for e in s.knobs() {
                let _ = writeln!(out, "  {} = {}", e.id, e.say(g.knob(e.knob)));
            }
        }
    }
}

/// What came of reading a text.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Taken {
    /// Which categories there was something of.
    pub of: Vec<Category>,
    /// How many lines held.
    pub lines: usize,
    /// What was left out or changed, a sentence each.
    pub remarks: Vec<String>,
    pub place: Option<Place>,
}

impl Taken {
    /// All of it in a few words, for whoever sent the text.
    pub fn sum(&self) -> String {
        let of: Vec<&str> = self.of.iter().map(|c| c.name()).collect();
        match (self.lines, of.join(" and ")) {
            (0, _) => "Found no settings in this".into(),
            (1, of) => format!("Took 1 setting of {of}"),
            (n, of) => format!("Took {n} settings of {of}"),
        }
    }
}

/// Takes a text into the settings. Never fails: what is no setting is left out, and [`Taken::remarks`] says so.
pub fn read(text: &str, s: &mut Settings, content: &Content) -> Taken {
    let mut t = Taken::default();
    let mut remarks = Vec::new();
    let mut within = None;
    // It may be cut off within a letter otherwise.
    let end = (0..=LONGEST.min(text.len()))
        .rev()
        .find(|i| text.is_char_boundary(*i));
    let text = &text[..end.unwrap_or(0)];
    for whole in text.lines() {
        // As mails and chats bring it.
        let said = whole.split('#').next().unwrap_or_default();
        let said =
            said.trim_matches(|c: char| c.is_whitespace() || "`>*|\"\u{feff}\u{200b}".contains(c));
        if said.is_empty() {
            continue;
        }
        let small = said.to_lowercase();
        if let Some(rest) = small.strip_prefix(HEAD) {
            let mut words = rest
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty());
            let name = words.next().unwrap_or_default();
            within = Some(Category::find(name));
            if within == Some(None) {
                remarks.push(format!("There are no settings of \"{}\"", short(name)));
            }
            let format = words.skip_while(|w| *w != "format").nth(1);
            if format
                .and_then(|f| f.parse::<u32>().ok())
                .is_some_and(|f| f > FORMAT)
            {
                remarks.push("This is from a newer program, so some of it may be misread".into());
            }
            continue;
        }
        let Some((name, value)) = said.split_once('=').or_else(|| said.split_once(':')) else {
            remarks.push(format!("\"{}\" is no setting", short(said)));
            continue;
        };
        // A list's dash is not part of a name, but one within it is.
        let name = name
            .trim_matches(['-', '+', '•', ' ', '`', '*', '"'])
            .to_lowercase();
        let name = name.replace([' ', '_'], "-");
        let value = value.trim().trim_matches(['"', '`', '*', ',', ';']).trim();
        // Without a head it is of the first category that knows it.
        let of = match within {
            Some(None) => continue,
            Some(of) => of,
            None => Category::ALL.into_iter().find(|c| c.knows(&name, content)),
        };
        let done = match of {
            Some(Category::Graphics) => take_graphics(&name, value, s),
            Some(Category::World) => take_world(&name, value, s, content),
            Some(Category::View) => take_view(&name, value, s, &mut t.place, content),
            None => Err(format!("There is no \"{}\"", short(&name))),
        };
        match done {
            Ok(remark) => {
                t.lines += 1;
                t.of.extend(of.filter(|c| !t.of.contains(c)));
                remarks.extend(remark);
            }
            Err(why) => remarks.push(format!("{why}. Left out")),
        }
    }
    let more = remarks.len().saturating_sub(REMARKS);
    remarks.truncate(REMARKS);
    if more > 0 {
        remarks.push(format!("And {more} more like that"));
    }
    t.remarks = remarks;
    t
}

/// What somebody wrote, but not a whole page of it.
fn short(text: &str) -> String {
    let mut own: String = text.chars().filter(|c| !c.is_control()).take(40).collect();
    if text.chars().count() > 40 {
        own.push('…');
    }
    own
}

/// What came of a line: perhaps something to say about it, or why it was left out.
type Done = Result<Option<String>, String>;

impl Category {
    fn knows(self, name: &str, content: &Content) -> bool {
        match self {
            Self::Graphics => {
                name == "quality" || Knob::find(name).is_some() || What::find(name).is_some()
            }
            Self::World => name == "seed" || content.dials.find(name).is_some(),
            Self::View => VIEW.contains(&name),
        }
    }
}

fn take_graphics(name: &str, value: &str, s: &mut Settings) -> Done {
    let g = &mut s.graphics;
    let small = value.to_lowercase();
    if name == "quality" {
        g.choose(&small)?;
        return Ok(None);
    }
    if let Some(k) = Knob::find(name) {
        let e = k.entry();
        let told = e.told(value)?;
        let sound = e.sound(told).unwrap_or(told);
        g.tune(k, sound);
        let other = format!(
            "{name} cannot be {}, so it is {}",
            short(value),
            e.say(sound)
        );
        return Ok((sound != told).then_some(other));
    }
    let word = small.replace([' ', '_'], "-");
    match What::find(name) {
        // Its values follow. Those of a version that did not have them all yet are the usual ones.
        Some(what) if word == CUSTOM && what.setting().knobs().next().is_some() => g.afresh(what),
        Some(_) => {
            _ = g.say(&format!("{name}={word}")).map_err(|_| {
                let all: Vec<&str> = What::find(name)
                    .into_iter()
                    .flat_map(|w| w.setting().names())
                    .collect();
                format!(
                    "{name} cannot be \"{}\", only {}",
                    short(value),
                    all.join(", ")
                )
            })?
        }
        None => return Err(format!("There is no \"{}\" in graphics", short(name))),
    }
    Ok(None)
}

fn take_world(name: &str, value: &str, s: &mut Settings, content: &Content) -> Done {
    if name == "seed" {
        s.seed = value
            .parse()
            .map_err(|_| format!("\"{}\" is no seed", short(value)))?;
        return Ok(None);
    }
    let Some(d) = content.dials.find(name).map(|d| &content.dials[d]) else {
        return Err(format!("There is no \"{}\" in world", short(name)));
    };
    let choice = value.to_lowercase();
    if !d.choices.contains(&choice) {
        let all = d.choices.join(", ");
        return Err(format!("{name} cannot be \"{}\", only {all}", short(value)));
    }
    if choice == d.usual {
        s.dials.remove(name);
    } else {
        s.dials.insert(name.into(), choice);
    }
    Ok(None)
}

/// The names of what [`Category::View`] has.
const VIEW: &[&str] = &[
    "world", "area", "at", "hour", "day", "clock", "zoom", "events",
];

fn take_view(
    name: &str,
    value: &str,
    s: &mut Settings,
    place: &mut Option<Place>,
    content: &Content,
) -> Done {
    let no = || format!("{name} cannot be \"{}\"", short(value));
    match name {
        "world" => {}
        "area" => *place = Some((value.parse().map_err(|_| no())?, None)),
        "at" => {
            let (x, y) = value.split_once(',').ok_or_else(no)?;
            let (x, y) = (x.trim().parse(), y.trim().parse());
            let at = Point::new(x.map_err(|_| no())?, y.map_err(|_| no())?);
            place.get_or_insert((0, None)).1 = Some(at);
        }
        "hour" => {
            let told: f32 = value.parse().map_err(|_| no())?;
            if !told.is_finite() {
                return Err(no());
            }
            s.hour = told.clamp(0.0, 23.99);
            if s.hour != told {
                return Ok(Some(format!("{}, so it is {}", no(), s.hour)));
            }
        }
        "day" => s.day = value.parse().map_err(|_| no())?,
        "clock" => {
            s.playing = match value.to_lowercase().as_str() {
                "runs" => true,
                "stands" => false,
                _ => return Err(no()),
            };
        }
        "zoom" => {
            let n = Zoom::Near(value.parse().map_err(|_| no())?);
            s.zoom = ZOOMS.iter().position(|z| *z == n).ok_or_else(no)?;
        }
        "events" => {
            let named = value.split_whitespace().filter(|w| *w != "none");
            let (there, gone): (Vec<_>, Vec<_>) =
                named.partition(|w| content.moods.find(w).is_some());
            s.events = there.into_iter().map(String::from).collect();
            s.events.sort();
            s.events.dedup();
            if !gone.is_empty() {
                let gone = short(&gone.join(" "));
                return Ok(Some(format!("There is no event \"{gone}\"")));
            }
        }
        _ => return Err(format!("There is no \"{}\" in view", short(name))),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knobs::{KNOBS, Kind};

    fn content() -> Content {
        Content::embedded().expect("content")
    }

    fn back(text: &str, c: &Content) -> (Settings, Taken) {
        let mut s = Settings::default();
        let t = read(text, &mut s, c);
        (s, t)
    }

    #[test]
    fn every_knob_comes_back_as_it_went() {
        let c = content();
        for e in KNOBS {
            let ends = match e.kind {
                Kind::Amount(least, most, step, _) => vec![least, most, most - step],
                Kind::Choice(names) => (0..names.len()).map(|i| i as f32).collect(),
            };
            for v in ends {
                let mut s = Settings::default();
                s.graphics.tune(e.knob, v);
                let text = write(Category::Graphics, &s, None, &c);
                let (got, t) = back(&text, &c);
                assert!(t.remarks.is_empty(), "{:?}\n{text}", t.remarks);
                assert!((got.graphics.knob(e.knob) - v).abs() < 1e-5, "{}", e.id);
                let (mut a, mut b) = (got.graphics.knobs(), s.graphics.knobs());
                a.set(e.knob, 0.0);
                b.set(e.knob, 0.0);
                assert!(a == b, "{} brought others along", e.id);
                // Written once more it is the same text.
                assert_eq!(write(Category::Graphics, &got, None, &c), text);
            }
        }
    }

    #[test]
    fn levels_and_choices_come_back_wherever_they_are_read() {
        let c = content();
        for preset in crate::settings::PRESETS {
            for s in ALL {
                for i in 0..s.names().count() {
                    let mut was = Settings::default();
                    was.graphics.choose(preset.0).expect("a preset");
                    was.graphics.set(s.what, i);
                    let text = write(Category::Graphics, &was, None, &c);
                    let mut got = Settings::default();
                    // Whoever reads it had something else, and may have come to another level.
                    got.graphics.begin(crate::settings::Level::Low);
                    got.graphics.say("lamp-strength=3%").expect("a knob");
                    got.graphics.say("grid=on").expect("a choice");
                    let t = read(&text, &mut got, &c);
                    assert!(t.remarks.is_empty(), "{:?}", t.remarks);
                    assert_eq!(got.graphics.knobs(), was.graphics.knobs(), "{text}");
                    for s in ALL {
                        assert_eq!(got.graphics.at(s.what), was.graphics.at(s.what), "{}", s.id);
                    }
                }
            }
        }
    }

    #[test]
    fn worlds_and_views_come_back() {
        let c = content();
        let mut s = Settings {
            seed: u64::MAX,
            hour: 3.25,
            day: 12,
            playing: true,
            zoom: ZOOMS.len() - 1,
            ..Settings::default()
        };
        for (_, id, d) in dial::dials(&c) {
            if d.choices[0] != d.usual {
                s.dials.insert(id.into(), d.choices[0].clone());
            }
        }
        s.events
            .push(c.moods.iter().next().expect("a mood").1.into());
        let at = Point::new(-3, 44);
        let text = Category::ALL
            .map(|c2| write(c2, &s, Some((2, at)), &c))
            .concat();
        let (got, t) = back(&text, &c);
        assert_eq!(t.remarks, Vec::<String>::new());
        assert_eq!(t.place, Some((2, Some(at))));
        assert_eq!(t.of, Category::ALL);
        assert_eq!((got.seed, &got.dials), (s.seed, &s.dials));
        assert_eq!(
            (got.hour, got.day, got.playing, got.zoom),
            (3.25, 12, true, s.zoom)
        );
        assert_eq!(got.events, s.events);
        assert_eq!(got.graphics, s.graphics);
    }

    #[test]
    fn what_is_wrong_is_said_and_left_out() {
        let c = content();
        let (s, t) = back(
            "> Poosheen Settings: graphics (program 9.0, format 1)\n\
             > - `Lamp Strength: 900%`\n\
             > edges_of_night = 4\n\
             fine-width = blue\n\
             bloom = off   # said\n\
             lamps = purple\n\
             nonsense",
            &c,
        );
        assert_eq!(s.graphics.knob(Knob::LampStrength), 2.0);
        assert!(!s.graphics.on(What::Bloom) && s.graphics.on(What::Lamps));
        assert_eq!((t.lines, t.remarks.len()), (2, 5), "{:?}", t.remarks);
        // Without a head, and of a head nobody knows.
        assert_eq!(
            back("lamp-strength = 40%", &c)
                .0
                .graphics
                .knob(Knob::LampStrength),
            0.4
        );
        assert_eq!(back("poosheen settings: sound\nbloom = off", &c).1.lines, 0);
        assert_eq!(back("poosheen settings: graphics\nseed = 4", &c).1.lines, 0);
        assert!(
            back("poosheen settings: graphics (format 7)", &c)
                .1
                .remarks
                .len()
                == 1
        );
    }

    #[test]
    fn no_text_makes_it_panic() {
        let c = content();
        let mut s = Settings::default();
        s.graphics.say("lamps=custom").expect("a choice");
        let good = Category::ALL
            .map(|k| write(k, &s, Some((1, Point::new(2, 3))), &c))
            .concat();
        let mut bad: Vec<String> = [
            "",
            "=",
            ":",
            "#",
            "==",
            "poosheen settings",
            "poosheen settings:",
            "a = b = c",
            "\0",
            "`",
            "at = ,",
            "at = 99999999999,1",
            "hour = NaN",
            "hour = -5",
            "day = -1",
            "zoom = 0",
            "seed = -1",
            "events = ,",
            "lamp-strength = NaN",
            "lamp-strength = 1e999",
            "lamp-shadow-of = 7",
            "lamps = 9",
            "quality = ",
            "ä = ö",
            "rate = custom",
        ]
        .map(String::from)
        .into();
        bad.push("x".repeat(3 * LONGEST));
        bad.push("ä".repeat(LONGEST));
        bad.push("lamp-strength = 1\n".repeat(20_000));
        bad.push("warp = 1\n".repeat(20_000));
        // The good text with a letter changed or the rest cut off, over and over.
        let letters = ['=', '#', '-', ' ', '\n', '9', 'ß', '\u{202e}', '%', ':'];
        for i in 0..good.len() {
            bad.push(good[..i].into());
            let l = letters[i * 7 % letters.len()];
            bad.push(format!("{}{l}{}", &good[..i], &good[i + 1..]));
        }
        for text in bad {
            let (s, t) = back(&text, &c);
            assert!(t.remarks.len() <= REMARKS + 1);
            assert!(t.remarks.iter().all(|r| r.len() < 400), "{:?}", t.remarks);
            for e in KNOBS {
                let v = s.graphics.knob(e.knob);
                assert_eq!(e.sound(v), Some(v));
            }
            let _ = t.sum();
        }
    }
}
