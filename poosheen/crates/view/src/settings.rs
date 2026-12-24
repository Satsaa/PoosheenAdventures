//! Graphics settings, each described once in the list below. The page's buttons, the window's panel, the command line,
//! what is remembered and what is measured are all made from that list, so a new setting is one entry in it, and the
//! place that asks for it.

use crate::frame::{Switches, less};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

/// Something one can choose in a setting.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Choice {
    /// A word, or a number where that says it best.
    pub name: &'static str,
    /// What it means to whoever asks for the setting.
    #[serde(skip)]
    pub value: f32,
}

const fn to(name: &'static str, value: f32) -> Choice {
    Choice { name, value }
}

const NO_YES: &[Choice] = &[to("off", 0.0), to("on", 1.0)];

/// Which choice holds until somebody makes another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Usual {
    /// One for each [`Level`].
    By([u8; 4]),
    /// A matter of taste, which no level touches.
    Always(u8),
}

#[derive(Serialize, Debug)]
pub struct Setting {
    #[serde(skip)]
    pub what: What,
    /// What it goes by in files, on the command line and between page and program.
    pub id: &'static str,
    pub name: &'static str,
    /// Lines of a drawing 24 wide and high.
    pub icon: &'static str,
    /// From the least work to the most.
    pub choices: &'static [Choice],
    #[serde(skip)]
    pub usual: Usual,
    /// What the shaders are told while it is not at its most, of [`less`].
    #[serde(skip)]
    pub less: u32,
    /// Hundredths of the best picture's time that go when it is at its least, where there is most to be saved: at noon in
    /// the snow, at a shore, or among many lamps at night. Measured by `view bench --each`, drawn in software, so a
    /// graphics card has other shares.
    pub cost: u8,
}

macro_rules! settings {
    ($($what:ident { $($field:ident: $value:expr),* $(,)? })*) => {
        /// Names a [`Setting`].
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum What { $($what),* }
        pub const ALL: &[Setting] = &[$(Setting { what: What::$what, $($field: $value),* }),*];
    };
}

settings! {
    Sun {
        id: "shadows",
        name: "Shadows of sun and moon",
        icon: "M9 3.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9M12 14l9 6H8z",
        choices: &[to("off", 0.0), to("short", 1.0), to("long", 2.0)],
        usual: Usual::By([0, 1, 1, 2]),
        less: less::LONG_SHADOWS,
        cost: 74,
    }
    Lamps {
        id: "lamps",
        name: "Lamps",
        icon: "M9 18h6M10 21h4M8.5 15a6 6 0 1 1 7 0z",
        // The least reach of one that burns, in tiles. By size and not by number, or some would go out and on again as
        // one looks around.
        choices: &[to("off", f32::INFINITY), to("large", 2.9), to("all", 0.0)],
        usual: Usual::By([1, 2, 2, 2]),
        less: 0,
        cost: 49,
    }
    LampShadows {
        id: "lamp-shadows",
        name: "Shadows of lamps",
        icon: "M4 4h6l2 6H2zM7 10v10M14 20l7-3v3z",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        less: 0,
        cost: 32,
    }
    Bloom {
        id: "bloom",
        name: "Glow in the air",
        icon: "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        less: 0,
        cost: 3,
    }
    Particles {
        id: "particles",
        name: "Particles",
        icon: "M7 4v6M4 7h6M16 9v8M12 13h8M7 16v4M5 18h4",
        // How many of all there could be. Fires always burn.
        choices: &[to("off", 0.0), to("few", 0.4), to("all", 1.0)],
        usual: Usual::By([1, 1, 2, 2]),
        less: 0,
        cost: 2,
    }
    Reflections {
        id: "reflections",
        name: "Reflections",
        icon: "M12 3l5 8H7zM3 13h18M8 16h8M10 19h4",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        less: less::REFLECTIONS,
        cost: 3,
    }
    Shores {
        id: "water",
        name: "Foam along shores",
        icon: "M3 9c3-3 6 3 9 0s6 3 9 0M3 15c3-3 6 3 9 0s6 3 9 0",
        choices: NO_YES,
        usual: Usual::By([0, 0, 1, 1]),
        less: less::SHORES,
        cost: 7,
    }
    Weather {
        id: "weather",
        name: "Snow and wet ground",
        icon: "M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9M9.5 4.5L12 7l2.5-2.5M9.5 19.5L12 17l2.5 2.5",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        less: 0,
        cost: 1,
    }
    Edges {
        id: "edges",
        name: "Light on edges",
        icon: "M5 20V10a7 7 0 0 1 7-7M9 20V11a4 4 0 0 1 8 0v9z",
        // How much of the full light there is on them.
        choices: &[to("off", 0.0), to("dim", 0.5), to("medium", 0.75), to("hard", 1.0)],
        usual: Usual::By([0, 3, 3, 3]),
        less: 0,
        cost: 1,
    }
    Fine {
        id: "fine",
        name: "Fine shading",
        icon: "M4 20L20 4M4 13l9-9M11 20l9-9",
        choices: NO_YES,
        usual: Usual::By([0, 0, 1, 1]),
        less: less::FINE,
        cost: 13,
    }
    Rate {
        id: "rate",
        name: "Pictures a second at most",
        icon: "M4 18a9 9 0 1 1 16 0M12 15l4-6",
        choices: &[to("30", 30.0), to("60", 60.0), to("any", 0.0)],
        usual: Usual::By([1, 1, 1, 2]),
        less: 0,
        cost: 0,
    }
    Density {
        id: "density",
        name: "Pixels in a tile",
        icon: "M4 4h16v16H4zM4 12h16M12 4v16",
        choices: &[to("16", 16.0), to("32", 32.0)],
        usual: Usual::Always(1),
        less: 0,
        cost: 0,
    }
    Grid {
        id: "grid",
        name: "Show grid",
        icon: "M3 3h18v18H3zM9 3v18M15 3v18M3 9h18M3 15h18",
        choices: NO_YES,
        usual: Usual::Always(0),
        less: 0,
        cost: 0,
    }
    Outlines {
        id: "outlines",
        name: "Show wall outlines",
        icon: "M4 20V9l5-5h11v11l-5 5zM4 9h11v11M15 9l5-5",
        choices: NO_YES,
        usual: Usual::Always(0),
        less: 0,
        cost: 0,
    }
}

impl What {
    pub const fn setting(self) -> &'static Setting {
        &ALL[self as usize]
    }

    pub fn find(id: &str) -> Option<Self> {
        ALL.iter().find(|s| s.id == id).map(|s| s.what)
    }
}

impl Setting {
    const fn most(&self) -> usize {
        self.choices.len() - 1
    }

    /// "on" is all of it, also where there are steps by now: so it was remembered before.
    fn named(&self, choice: &str) -> Option<usize> {
        let there = self.choices.iter().position(|c| c.name == choice);
        there.or_else(|| (choice == "on").then(|| self.most()))
    }
}

/// Settings that go together, from the least work to the most.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Low,
    Medium,
    High,
    Best,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Best];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Best => "best",
        }
    }

    fn step(self, by: i32) -> Self {
        Self::ALL[(self as i32 + by).clamp(0, 3) as usize]
    }

    /// Where to begin on a card nobody has tried yet. `hand` is a device held in one.
    pub fn first(card: &wgpu::AdapterInfo, hand: bool) -> Self {
        let name = card.name.to_lowercase();
        let any = |words: &[&str]| words.iter().any(|w| name.contains(w));
        // A browser does not always say what sort of card it is, but often its name.
        if card.device_type == wgpu::DeviceType::Cpu
            || any(&[
                "swiftshader",
                "llvmpipe",
                "softpipe",
                "software",
                "basic render",
            ])
        {
            Self::Low
        } else if hand || any(&["adreno", "mali", "powervr", "videocore"]) {
            Self::Medium
        } else if card.device_type == wgpu::DeviceType::DiscreteGpu {
            Self::Best
        } else {
            Self::High
        }
    }
}

/// The word for the level that is found by itself.
pub const ADAPTS: &str = "auto";

/// What one can choose from as a whole: words and drawings, the last being [`ADAPTS`].
pub const PRESETS: [(&str, &str); 5] = [
    ("low", "M5 20v-4"),
    ("medium", "M5 20v-4M10 20v-8"),
    ("high", "M5 20v-4M10 20v-8M15 20V8"),
    ("best", "M5 20v-4M10 20v-8M15 20V8M20 20V4"),
    (
        ADAPTS,
        "M4 9a8 8 0 0 1 14-3l2 2M20 3v5h-5M20 15a8 8 0 0 1-14 3l-2-2M4 21v-5h5",
    ),
];

/// What was chosen.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Graphics {
    /// `None` where it adapts to how long pictures take.
    preset: Option<Level>,
    /// The level it has come to by that, kept for when it may adapt again. `None` before anything is known of the
    /// card, which counts as the best.
    level: Option<Level>,
    /// Single choices, by their names. They hold whatever the level is.
    own: BTreeMap<String, String>,
}

impl Graphics {
    pub fn level(&self) -> Level {
        self.preset.or(self.level).unwrap_or(Level::Best)
    }

    pub const fn adapts(&self) -> bool {
        self.preset.is_none()
    }

    /// The word for what was chosen as a whole.
    pub fn preset(&self) -> &'static str {
        self.preset.map_or(ADAPTS, Level::name)
    }

    fn usual(&self, what: What) -> usize {
        match what.setting().usual {
            Usual::By(levels) => usize::from(levels[self.level() as usize]),
            Usual::Always(i) => usize::from(i),
        }
    }

    /// The number of the choice that holds.
    pub fn at(&self, what: What) -> usize {
        let s = what.setting();
        // A name from another version may be gone.
        let own = self.own.get(s.id).and_then(|c| s.named(c));
        own.unwrap_or_else(|| self.usual(what))
    }

    pub fn value(&self, what: What) -> f32 {
        what.setting().choices[self.at(what)].value
    }

    /// Whether it is more than its least.
    pub fn on(&self, what: What) -> bool {
        self.at(what) > 0
    }

    /// Whether it differs from what the level says.
    pub fn is_own(&self, what: What) -> bool {
        self.at(what) != self.usual(what)
    }

    /// Makes a choice by its number.
    pub fn set(&mut self, what: What, i: usize) {
        let s = what.setting();
        let i = i.min(s.most());
        if i == self.usual(what) {
            self.own.remove(s.id);
        } else {
            self.own.insert(s.id.into(), s.choices[i].name.into());
        }
    }

    /// The next choice, or the one before, round and round.
    pub fn turn(&mut self, what: What, by: i32) {
        let n = what.setting().choices.len() as i32;
        self.set(what, (self.at(what) as i32 + by).rem_euclid(n) as usize);
    }

    /// Puts several to their least, or back if they all are there.
    pub fn flip(&mut self, all: &[What]) {
        let off = all.iter().any(|w| self.on(*w));
        for what in all {
            let s = what.setting();
            self.own.remove(s.id);
            if off {
                self.set(*what, 0);
            } else if !self.on(*what) {
                self.set(*what, s.most());
            }
        }
    }

    /// Chooses as a whole. Single choices end, but for those that are a matter of taste.
    ///
    /// # Errors
    /// When there is no preset of that name.
    pub fn choose(&mut self, preset: &str) -> Result<(), String> {
        let named = Level::ALL.into_iter().find(|l| l.name() == preset);
        if named.is_none() && preset != ADAPTS {
            let all: Vec<&str> = PRESETS.iter().map(|p| p.0).collect();
            return Err(format!("no \"{preset}\"; there are {}", all.join(", ")));
        }
        self.preset = named;
        self.own.retain(|id, _| {
            What::find(id).is_some_and(|w| matches!(w.setting().usual, Usual::Always(_)))
        });
        Ok(())
    }

    /// Makes a choice as it is written: `shadows=off`.
    ///
    /// # Errors
    /// When there is no such setting or choice.
    pub fn say(&mut self, text: &str) -> Result<What, String> {
        let (id, choice) = text
            .split_once('=')
            .ok_or_else(|| format!("\"{text}\" should be like shadows=off"))?;
        let what = What::find(id).ok_or_else(|| {
            let all: Vec<&str> = ALL.iter().map(|s| s.id).collect();
            format!("no setting \"{id}\"; there are {}", all.join(", "))
        })?;
        let i = what.setting().named(choice).ok_or_else(|| {
            let all: Vec<&str> = what.setting().choices.iter().map(|c| c.name).collect();
            format!("{id} cannot be \"{choice}\", only {}", all.join(", "))
        })?;
        self.set(what, i);
        Ok(what)
    }

    /// The level to begin with, if nobody has been here before.
    pub fn begin(&mut self, level: Level) {
        self.level.get_or_insert(level);
    }

    /// Goes to a level near by, where it adapts. Whether there is one.
    pub fn shift(&mut self, by: i32) -> bool {
        let to = self.level().step(by);
        if !self.adapts() || to == self.level() {
            return false;
        }
        self.level = Some(to);
        true
    }

    /// What the renderer is told.
    pub fn switches(&self) -> Switches {
        let bits = ALL.iter().filter(|s| self.at(s.what) < s.most());
        Switches {
            lamps: self.on(What::Lamps),
            shadows: self.on(What::Sun),
            bloom: self.on(What::Bloom),
            edges: (self.value(What::Edges) * 100.0).round() as u8,
            less: bits.fold(0, |all, s| all | s.less),
        }
    }

    /// The least time between two pictures.
    pub fn between(&self) -> Duration {
        match self.value(What::Rate) {
            0.0 => Duration::ZERO,
            // Screens show pictures at beats of their own. One that comes a little early must not wait for the next.
            most => Duration::from_secs_f32((1.0 / most - 0.003).max(0.0)),
        }
    }
}

/// All settings with their choices, for the command line. A star marks what holds at best.
pub fn list() -> String {
    let mut out = String::from("  --quality ");
    for (i, (name, _)) in PRESETS.iter().enumerate() {
        out += if i > 0 { "|" } else { "" };
        out += name;
    }
    out += "\n  --set NAME=CHOICE, of these; may be repeated\n";
    let best = Graphics::default();
    for s in ALL {
        let mut choices = String::new();
        for (i, c) in s.choices.iter().enumerate() {
            let star = if i == best.at(s.what) { "*" } else { "" };
            let _ = write!(choices, "{}{star} ", c.name);
        }
        let _ = write!(out, "    {:<14}{choices:<19}{}", s.id, s.name);
        if s.cost > 0 {
            let _ = write!(out, ", up to {}% of the work", s.cost);
        }
        out.push('\n');
    }
    out
}

/// Watches how long pictures take, and says when there should be less or more in them.
#[derive(Debug)]
pub struct Pace {
    /// Of this stretch: how long each picture took beyond what it was held back.
    over: Vec<f64>,
    long: f64,
    /// Seconds it has gone well without a break, and how many it takes before more is tried.
    well: f64,
    wait: f64,
    /// Seconds since more was tried.
    since: f64,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            over: Vec::new(),
            long: 0.0,
            well: 0.0,
            wait: Self::WAIT,
            since: f64::INFINITY,
        }
    }
}

impl Pace {
    /// Seconds in a stretch, which has three pictures at least.
    const STRETCH: f64 = 1.0;
    /// A picture at 60 a second that missed its turn takes twice as long as one that did not. This lies between.
    const SLOW: f64 = 0.025;
    const HOPELESS: f64 = 0.1;
    const WAIT: f64 = 8.0;
    /// If more was too much within so many seconds, it was the change that did it.
    const TRIAL: f64 = 20.0;

    /// Begins to count anew, after something that says nothing about the card.
    pub fn pause(&mut self) {
        self.over.clear();
        self.long = 0.0;
    }

    /// Hears of a picture: seconds since the last, and how many of them it was held back on purpose. `resting` says that
    /// this was because nobody does anything, so that there is no telling how fast it could be. Answers how many
    /// levels to go up or down.
    pub fn step(&mut self, took: f64, held: f64, resting: bool) -> i32 {
        // Longer than that and it was only out of sight.
        if took > 8.0 {
            self.pause();
            return 0;
        }
        self.over.push(took - held);
        self.long += took;
        self.since += took;
        if self.long < Self::STRETCH || self.over.len() < 3 {
            return 0;
        }
        let slow = self.over.iter().filter(|o| **o > Self::SLOW).count();
        let (half, few) = (slow * 2 > self.over.len(), slow * 20 <= self.over.len());
        // Far from fast enough, there is no use in going there step by step.
        let far = self.over.iter().filter(|o| **o > Self::HOPELESS).count() * 2 > self.over.len();
        let long = self.long;
        self.pause();
        if half {
            // What was tried in vain is tried again later and later.
            self.wait = if self.since < Self::TRIAL {
                (self.wait * 3.0).min(1800.0)
            } else {
                self.wait
            };
            self.since = f64::INFINITY;
            self.well = 0.0;
            return if far { -3 } else { -1 };
        }
        if resting {
            return 0;
        }
        self.well = if few { self.well + long } else { 0.0 };
        if self.well < self.wait {
            return 0;
        }
        self.well = 0.0;
        self.since = 0.0;
        1
    }
}

/// The settings as lines of text to walk through with the arrow keys, for the window.
#[derive(Default)]
pub struct Panel {
    row: usize,
}

/// What a key does to a [`Panel`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Up,
    Down,
    Less,
    More,
}

impl Panel {
    pub fn lines(&self, g: &Graphics) -> Vec<String> {
        let mark = |row: usize| if row == self.row { "[" } else { " " };
        let end = |row: usize| if row == self.row { "]" } else { "" };
        let whole = if g.adapts() {
            format!("{}, now {}", g.preset(), g.level().name())
        } else {
            g.preset().into()
        };
        let mut out = vec![format!("{}all  {whole}{}", mark(0), end(0))];
        for (i, s) in ALL.iter().enumerate() {
            let own = if g.is_own(s.what) { "!" } else { "" };
            out.push(format!(
                "{}{}  {}{own}{}",
                mark(i + 1),
                s.name,
                s.choices[g.at(s.what)].name,
                end(i + 1)
            ));
        }
        out.push("arrows choose and change   c closes".into());
        out
    }

    pub fn press(&mut self, key: Press, g: &mut Graphics) {
        let rows = ALL.len() + 1;
        let by = match key {
            Press::Up => return self.row = (self.row + rows - 1) % rows,
            Press::Down => return self.row = (self.row + 1) % rows,
            Press::Less => -1,
            Press::More => 1,
        };
        if let Some(s) = self.row.checked_sub(1).and_then(|i| ALL.get(i)) {
            g.turn(s.what, by);
            return;
        }
        let n = PRESETS.len() as i32;
        let now = PRESETS.iter().position(|p| p.0 == g.preset());
        let next = (now.unwrap_or(0) as i32 + by).rem_euclid(n) as usize;
        // It comes from the list of those there are.
        let _ = g.choose(PRESETS[next].0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_makes_sense() {
        for (i, s) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|o| o.id != s.id), "two are {}", s.id);
            assert_eq!(What::find(s.id), Some(s.what));
            assert!(s.choices.len() > 1, "{} leaves no choice", s.id);
            for (k, c) in s.choices.iter().enumerate() {
                assert_eq!(s.named(c.name), Some(k), "{} has two {}", s.id, c.name);
            }
            match s.usual {
                Usual::By(l) => {
                    assert!(l.is_sorted(), "{}: a higher level does less", s.id);
                    assert_eq!(usize::from(l[3]), s.most(), "{}: the best is not all", s.id);
                }
                Usual::Always(n) => assert!(usize::from(n) <= s.most()),
            }
        }
        for l in Level::ALL {
            assert_eq!(PRESETS[l as usize].0, l.name());
        }
    }

    #[test]
    fn shaders_know_what_they_are_told() {
        let light = include_str!("light.wgsl");
        for (name, bit) in less::NAMES {
            assert!(
                light.contains(&format!("const NO_{name} = {bit};")),
                "NO_{name} is not {bit} in the shader"
            );
        }
        for s in ALL.iter().filter(|s| s.less != 0) {
            assert!(less::NAMES.iter().any(|n| n.1 == s.less), "{}", s.id);
        }
    }

    #[test]
    fn single_choices_hold_until_a_preset_is_chosen() {
        let mut g = Graphics::default();
        g.say("lamps=off").expect("a choice");
        g.say("density=16").expect("a choice");
        assert!(g.shift(-1), "it adapts");
        assert!(!g.on(What::Lamps));
        g.choose("low").expect("a preset");
        assert!(g.on(What::Lamps) && !g.on(What::Bloom));
        assert_eq!(g.value(What::Density), 16.0, "a level took away a taste");
        assert!(!g.shift(1), "what was chosen does not adapt");
        assert!(g.say("lamps=blue").is_err() && g.say("lamp=off").is_err());
        assert!(g.choose("great").is_err());
    }

    #[test]
    fn every_choice_is_remembered() {
        for s in ALL {
            for i in 0..s.choices.len() {
                let mut g = Graphics::default();
                g.set(s.what, i);
                let text = ron::to_string(&g).expect("text");
                let back: Graphics = ron::from_str(&text).expect("the same");
                assert_eq!(back.at(s.what), i, "{text}");
            }
        }
        // Written by a version that had more to choose from.
        let old = "(preset:Some(Low),own:{\"warp\":\"on\",\"lamps\":\"pink\"})";
        let g: Graphics = ron::from_str(old).expect("the rest");
        assert_eq!(g.level(), Level::Low);
        assert!(g.on(What::Lamps));
        // There was only on and off.
        for (was, is) in [("on", 1.0), ("off", 0.0)] {
            let old = format!("(preset:Some(Low),own:{{\"edges\":\"{was}\"}})");
            let g: Graphics = ron::from_str(&old).expect("edges");
            assert_eq!(g.value(What::Edges), is);
        }
    }

    #[test]
    fn flipping_twice_changes_nothing() {
        for l in Level::ALL {
            let mut g = Graphics::default();
            g.choose(l.name()).expect("a preset");
            for s in ALL.iter().filter(|s| g.on(s.what)) {
                let mut other = g.clone();
                other.flip(&[s.what]);
                assert!(!other.on(s.what));
                other.flip(&[s.what]);
                assert_eq!(other, g, "{}", s.id);
            }
        }
    }

    /// Runs so many seconds on a card where pictures of each level take so long.
    fn run(g: &mut Graphics, pace: &mut Pace, seconds: f64, takes: [f64; 4]) -> usize {
        let (mut now, mut changes) = (0.0, 0);
        while now < seconds {
            // The screen shows one at each sixtieth of a second.
            let took = (takes[g.level() as usize] * 60.0).ceil() / 60.0;
            now += took;
            changes += usize::from(g.shift(pace.step(took, 0.0, false)));
        }
        changes
    }

    #[test]
    fn it_finds_the_level_that_is_fast_enough_and_stays() {
        let takes = [0.004, 0.010, 0.020, 0.030];
        for start in Level::ALL {
            let (mut g, mut pace) = (Graphics::default(), Pace::default());
            g.begin(start);
            run(&mut g, &mut pace, 60.0, takes);
            assert_eq!(g.level(), Level::Medium, "from {start:?}");
            // It looks whether more would do, but ever more seldom.
            let changes = run(&mut g, &mut pace, 1800.0, takes);
            assert!(changes <= 10, "it changed {changes} times in half an hour");
        }
        let (mut g, mut pace) = (Graphics::default(), Pace::default());
        run(&mut g, &mut pace, 5.0, [0.3, 0.6, 0.9, 1.2]);
        assert_eq!(g.level(), Level::Low, "slow cards wait long");
        let (mut g, mut pace) = (Graphics::default(), Pace::default());
        g.begin(Level::Low);
        run(&mut g, &mut pace, 60.0, [0.001; 4]);
        assert_eq!(g.level(), Level::Best);
    }

    #[test]
    fn being_held_back_is_not_being_slow() {
        let mut pace = Pace::default();
        for _ in 0..4000 {
            assert_eq!(pace.step(0.066, 0.05, true), 0);
        }
        // A limit does not hide that there is time left.
        let up = (0..400)
            .map(|_| pace.step(0.034, 0.030, false))
            .sum::<i32>();
        assert!(up > 0);
    }

    #[test]
    fn all_can_be_reached_by_keys() {
        let (mut p, mut g) = (Panel::default(), Graphics::default());
        for row in 0..=ALL.len() {
            let before = p.lines(&g);
            p.press(Press::More, &mut g);
            assert_ne!(before[row], p.lines(&g)[row]);
            p.press(Press::Less, &mut g);
            assert_eq!(before[row], p.lines(&g)[row]);
            p.press(Press::Down, &mut g);
        }
        assert_eq!(p.row, 0);
    }
}
