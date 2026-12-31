//! Graphics settings, each described once in the list below. The page's buttons, the window's panel, the command line,
//! what is remembered and what is measured are all made from that list, so a new setting is one entry in it, and the
//! place that asks for it. What its choices do to the picture is in knobs.rs: they are sets of values there, and who
//! chooses "custom" has a set of their own.

use crate::frame::Switches;
use crate::knobs::{Entry, KNOBS, Kind, Knob, Knobs};
use crate::viewer::{ZOOMS, Zoom};
use crate::views::{self, View};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

/// Something one can choose in a setting.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Choice {
    /// A word, or a number where that says it best.
    pub name: &'static str,
    /// What it means to whoever asks for the setting, if it has no knobs that say so.
    #[serde(skip)]
    pub value: f32,
}

pub(crate) const fn to(name: &'static str, value: f32) -> Choice {
    Choice { name, value }
}

/// One whose knobs say what it means.
const fn set(name: &'static str) -> Choice {
    to(name, 0.0)
}

const NO_YES: &[Choice] = &[to("off", 0.0), to("on", 1.0)];

/// The choice that has values of one's own, after all others, where there are any knobs.
pub const CUSTOM: &str = "custom";

/// The name of the choice that is nothing at all.
const OFF: &str = "off";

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
        choices: &[set("off"), set("short"), set("long")],
        usual: Usual::By([0, 1, 1, 2]),
        cost: 74,
    }
    Lamps {
        id: "lamps",
        name: "Lamps",
        icon: "M9 18h6M10 21h4M8.5 15a6 6 0 1 1 7 0z",
        // By size and not by number, or some would go out and on again as one looks around.
        choices: &[set("off"), set("large"), set("all")],
        usual: Usual::By([1, 2, 2, 2]),
        cost: 49,
    }
    LampShadows {
        id: "lamp-shadows",
        name: "Shadows of lamps",
        icon: "M4 4h6l2 6H2zM7 10v10M14 20l7-3v3z",
        choices: &[set("off"), set("indoors-still"), set("indoors"), set("still"), set("on")],
        // On a device held in one hand "still": see [`Graphics::hand`].
        usual: Usual::By([0, 4, 4, 4]),
        cost: 32,
    }
    Soft {
        id: "soft-shadows",
        name: "Soft shadows",
        icon: "M9 3.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9M12 14l3 2M14 18h1M18 17h1M17 20h1M20 20h1M9 17h1",
        choices: &[set("off"), set("soft"), set("softer")],
        usual: Usual::By([0, 1, 2, 2]),
        cost: 20,
    }
    Grain {
        id: "shadow-size",
        name: "Shadow resolution",
        icon: "M4 4h16v16H4zM4 12h8M12 4v16M12 8h8M16 4v8",
        // Pixels to a side of what is one spot of all shadows.
        choices: &[to("quarter", 4.0), to("half", 2.0), to("full", 1.0)],
        usual: Usual::By([1, 1, 2, 2]),
        cost: 20,
    }
    Zoomed {
        id: "shadow-zoom",
        name: "Halve shadows when zooming out",
        icon: "M10 4a6 6 0 1 0 0 12 6 6 0 0 0 0-12M14.5 14.5L20 20M7 10h6",
        // How many times each time the world gets half as large on the screen. Each of these differs from the one before
        // it at some zoom.
        choices: &[
            to("at-once", 3.0),
            to("quickest", 2.0),
            to("quicker", 1.5),
            to("quick", 1.0),
            to("slow", 0.75),
            to("slower", 0.5),
            to("slowest", 0.34),
            to("never", 0.0),
        ],
        usual: Usual::By([3, 4, 5, 7]),
        cost: 10,
    }
    Bloom {
        id: "bloom",
        name: "Glow in the air",
        icon: "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        cost: 3,
    }
    Particles {
        id: "particles",
        name: "Particles",
        icon: "M7 4v6M4 7h6M16 9v8M12 13h8M7 16v4M5 18h4",
        choices: &[set("off"), set("few"), set("all")],
        usual: Usual::By([1, 1, 2, 2]),
        cost: 2,
    }
    Reflections {
        id: "reflections",
        name: "Reflections",
        icon: "M12 3l5 8H7zM3 13h18M8 16h8M10 19h4",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        cost: 3,
    }
    Shores {
        id: "water",
        name: "Foam along shores",
        icon: "M3 9c3-3 6 3 9 0s6 3 9 0M3 15c3-3 6 3 9 0s6 3 9 0",
        choices: NO_YES,
        usual: Usual::By([0, 0, 1, 1]),
        cost: 7,
    }
    Weather {
        id: "weather",
        name: "Snow and wet ground",
        icon: "M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9M9.5 4.5L12 7l2.5-2.5M9.5 19.5L12 17l2.5 2.5",
        choices: NO_YES,
        usual: Usual::By([0, 1, 1, 1]),
        cost: 1,
    }
    Fine {
        id: "fine",
        name: "Fine shading",
        icon: "M4 20L20 4M4 13l9-9M11 20l9-9",
        choices: NO_YES,
        usual: Usual::By([0, 0, 1, 1]),
        cost: 13,
    }
    Motion {
        id: "animation",
        name: "Animation smoothness",
        icon: "M4 8h9M2 12h9M4 16h9M17 6l4 6-4 6",
        // Times as many drawings as usual. More is a matter of taste, so no level has it.
        choices: &[
            set("off"),
            set("half"),
            set("no-clutter"),
            set("usual"),
            set("1.5x"),
            set("2x"),
            set("3x"),
        ],
        usual: Usual::By([2, 3, 3, 3]),
        cost: 1,
    }
    Darkness {
        id: "darkness",
        name: "Darkness",
        icon: "M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z",
        choices: &[set("bright"), set("usual"), set("dark")],
        usual: Usual::Always(1),
        cost: 0,
    }
    Haze {
        id: "haze",
        name: "Haze around lamps",
        icon: "M4 8h10M17 8h3M4 12h3M10 12h10M4 16h8M15 16h5",
        choices: &[set("off"), set("usual"), set("thick")],
        usual: Usual::Always(1),
        cost: 0,
    }
    Color {
        id: "color",
        name: "Colors",
        icon: "M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11M12 17a3 3 0 0 0 3-3",
        choices: &[set("muted"), set("usual"), set("rich")],
        usual: Usual::Always(1),
        cost: 0,
    }
    Float {
        id: "float",
        name: "Items that float",
        icon: "M8 3h8v7H8zM12 14v7M9 18l3 3 3-3",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
    Rate {
        id: "rate",
        name: "Pictures a second at most",
        icon: "M4 18a9 9 0 1 1 16 0M12 15l4-6",
        choices: &[to("30", 30.0), to("60", 60.0), to("any", 0.0)],
        usual: Usual::By([1, 1, 1, 2]),
        cost: 0,
    }
    Density {
        id: "density",
        name: "Pixels in a tile",
        icon: "M4 4h16v16H4zM4 12h16M12 4v16",
        choices: &[to("16", 16.0), to("32", 32.0)],
        usual: Usual::Always(1),
        cost: 0,
    }
    RigRotation {
        id: "rig-rotation",
        name: "Rig rotation step (degrees)",
        icon: "M5 8a8 8 0 1 1-1 7M5 3v5h5M12 12l5-3",
        choices: &[
            to("0", 0.0), to("5", 5.0), to("10", 10.0),
            to("15", 15.0), to("30", 30.0), to("45", 45.0),
        ],
        usual: Usual::Always(0),
        cost: 0,
    }
    RigPixels {
        id: "rig-pixels",
        name: "Rig pixel snapping",
        icon: "M3 8h18M3 16h18M8 3v18M16 3v18M8 8h8v8H8z",
        choices: &[set("usual"), set("off"), set("1-px")],
        usual: Usual::Always(0),
        cost: 0,
    }
    Clouds {
        id: "clouds",
        name: "Drifting shade on the ground",
        icon: "M7 17a4 4 0 0 1 0-8 5 5 0 0 1 9.6-1A4.5 4.5 0 0 1 17 17zM8 21h8",
        choices: &[set("off"), set("on")],
        usual: Usual::Always(1),
        cost: 1,
    }
    MiniMap {
        id: "small-map",
        name: "Small map",
        icon: "M4 4h16v16H4zM4 10h6V4M10 14v6M14 10h6M17 14h.01",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
    Grid {
        id: "grid",
        name: "Show grid",
        icon: "M3 3h18v18H3zM9 3v18M15 3v18M3 9h18M3 15h18",
        choices: NO_YES,
        usual: Usual::Always(0),
        cost: 0,
    }
    Outlines {
        id: "outlines",
        name: "Show wall outlines",
        icon: "M4 20V9l5-5h11v11l-5 5zM4 9h11v11M15 9l5-5",
        choices: NO_YES,
        usual: Usual::Always(0),
        cost: 0,
    }
    Debug {
        id: "debug",
        name: "Debug view",
        icon: "M12 4l9 5-9 5-9-5zM3 13l9 5 9-5M3 17l9 5 9-5",
        // What the picture is made of, in its place.
        choices: &views::CHOICES,
        usual: Usual::Always(0),
        cost: 0,
    }
    Ink {
        id: "raster-ink",
        name: "Ink outlines",
        icon: "M4 20l2-6L17 3l4 4L10 18zM14 6l4 4M6 14l4 4",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
    Join {
        id: "raster-join",
        name: "Continuous lines",
        icon: "M3 19h6v-5h6V9h6V4",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
    Area {
        id: "raster-area",
        name: "Fill over 50%",
        icon: "M4 4h16v16H4zM4 20L20 4M9 20L20 9M14 20l6-6",
        choices: NO_YES,
        usual: Usual::Always(0),
        cost: 0,
    }
    Trim {
        id: "raster-trim",
        name: "Trim stray pixels",
        icon: "M4 5h8v8h8v7H4zM16 4l5 5M21 4l-5 5",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
    Balance {
        id: "raster-balance",
        name: "Balance spans",
        icon: "M9 4h6M6 9h12M3 14h18M6 19h12",
        choices: NO_YES,
        usual: Usual::Always(0),
        cost: 0,
    }
    Local {
        id: "raster-local",
        name: "Vertex directions",
        icon: "M5 19V5h14M15 1l4 4-4 4M1 15l4 4 4-4",
        choices: NO_YES,
        usual: Usual::Always(1),
        cost: 0,
    }
}

impl What {
    /// Choices that must be on for this one to affect the picture.
    pub const fn requires(self) -> &'static [Self] {
        match self {
            Self::Trim | Self::Balance => &[Self::Area],
            Self::Local => &[Self::Area, Self::Balance],
            _ => &[],
        }
    }

    /// Frame counts can change within a studio. Other baking options replace it.
    pub(crate) const fn rebakes(self) -> bool {
        use What::*;
        matches!(
            self,
            Density | RigRotation | RigPixels | Ink | Join | Area | Trim | Balance | Local
        )
    }

    /// Display order is independent of the indices used in saved state and
    /// in the live values sent to the browser. Shared by both panels.
    const fn section(self) -> (u8, &'static str) {
        use What::*;
        match self {
            Motion | Density | RigRotation | RigPixels | Ink | Join | Area | Trim | Balance
            | Local => (0, "Baking options"),
            Lamps | Bloom | Fine | Darkness | Haze | Color => (1, "Lighting and color"),
            Sun | LampShadows | Soft | Grain | Zoomed | Clouds => (2, "Shadows"),
            Particles | Reflections | Shores | Weather | Float => (3, "World effects"),
            Rate | MiniMap | Grid | Outlines | Debug => (4, "Display and overlays"),
        }
    }

    pub const fn setting(self) -> &'static Setting {
        &ALL[self as usize]
    }

    pub fn find(id: &str) -> Option<Self> {
        ALL.iter().find(|s| s.id == id).map(|s| s.what)
    }
}

impl Setting {
    /// What can be set of it one by one. Without any it has no choice of one's own.
    pub fn knobs(&self) -> impl Iterator<Item = &'static Entry> {
        let what = self.what;
        KNOBS.iter().filter(move |e| e.of == what)
    }

    /// Whether its choices are steps of one amount, which a slider shows best: what each of them comes to, in words.
    fn steps(&self) -> Option<Vec<String>> {
        (self.what == What::Zoomed).then(|| {
            let all = self.choices.iter();
            all.map(|c| halvings(c.value)).collect()
        })
    }

    fn tunable(&self) -> bool {
        self.knobs().next().is_some()
    }

    /// All there is to choose, with one's own where there is that.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let own = self.tunable().then_some(CUSTOM);
        self.choices.iter().map(|c| c.name).chain(own)
    }

    const fn most(&self) -> usize {
        self.choices.len() - 1
    }

    /// "on" is all of it, also where there are steps by now: so it was remembered before.
    fn named(&self, choice: &str) -> Option<usize> {
        let there = self.names().position(|n| n == choice);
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
    /// The values of the knobs of settings that are [`CUSTOM`], by their names.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    custom: BTreeMap<String, f32>,
    /// The system asks for less motion, so nothing floats unless it was chosen here. Found out anew at each start.
    #[serde(skip)]
    pub calm: bool,
    /// It is a device held in one hand: there lamps throw the shadows of still things only, which are kept, unless
    /// something else was chosen here. Found out as well.
    #[serde(skip)]
    pub hand: bool,
}

/// The choice of [`What::LampShadows`] whose shadows are drawn once.
const STORED: usize = 3;

/// Per-category choices for the sprite baker. Resolve before using as a
/// cache key so changing to Custom alone never rebuilds an identical set.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RigSnaps([art::pose::RigSnap; 6]);

impl RigSnaps {
    pub fn at(self, category: crate::Mover) -> art::pose::RigSnap {
        self.0[category as usize]
    }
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
            _ if self.calm && what == What::Float => 0,
            Usual::By(levels) => {
                let i = usize::from(levels[self.level() as usize]);
                let stored = self.hand && what == What::LampShadows;
                if stored { i.min(STORED) } else { i }
            }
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

    /// What the choice that holds means, of a setting without knobs.
    pub fn value(&self, what: What) -> f32 {
        let choices = what.setting().choices;
        choices.get(self.at(what)).map_or(0.0, |c| c.value)
    }

    /// Requested frame counts, before any temporary reduction to fit the atlas.
    pub fn paces(&self) -> crate::Paces {
        let each = [
            Knob::MotionClutter,
            Knob::MotionWorks,
            Knob::MotionPlants,
            Knob::MotionFolk,
            Knob::MotionEnemies,
            Knob::MotionBosses,
        ];
        crate::Paces::new(self.knob(Knob::MotionAll), each.map(|k| self.knob(k)))
    }

    /// Refinements stay saved while their sampling rule is turned off.
    pub fn visible(&self, what: What) -> bool {
        what.requires().iter().all(|w| self.on(*w))
    }

    /// Inactive choices take their defaults so they don't split the picture cache.
    pub fn raster(&self) -> art::Raster {
        let active = |w| {
            if self.visible(w) {
                self.on(w)
            } else {
                self.usual(w) > 0
            }
        };
        art::Raster {
            ink: self.on(What::Ink),
            continuous: self.on(What::Join),
            area: self.on(What::Area),
            trim: active(What::Trim),
            balance: active(What::Balance),
            local: active(What::Local),
        }
    }

    pub fn rig_snap(&self) -> RigSnaps {
        let mut result = RigSnaps::default();
        for (category, angle, pixels) in [
            (
                crate::Mover::Clutter,
                self.knob(Knob::RigRotationClutter),
                self.knob(Knob::RigPixelsClutter),
            ),
            (
                crate::Mover::Works,
                self.knob(Knob::RigRotationWorks),
                self.knob(Knob::RigPixelsWorks),
            ),
            (
                crate::Mover::Plants,
                self.knob(Knob::RigRotationPlants),
                self.knob(Knob::RigPixelsPlants),
            ),
            (
                crate::Mover::Folk,
                self.knob(Knob::RigRotationFolk),
                self.knob(Knob::RigPixelsFolk),
            ),
            (
                crate::Mover::Enemies,
                self.knob(Knob::RigRotationEnemies),
                self.knob(Knob::RigPixelsEnemies),
            ),
            (
                crate::Mover::Bosses,
                self.knob(Knob::RigRotationBosses),
                self.knob(Knob::RigPixelsBosses),
            ),
        ] {
            result.0[category as usize] = art::pose::RigSnap {
                degrees: What::RigRotation.setting().choices[angle as usize].value,
                pixels: match pixels as usize {
                    1 => Some(false),
                    2 => Some(true),
                    _ => None,
                },
            };
        }
        result
    }

    /// Whether it is more than its least.
    pub fn on(&self, what: What) -> bool {
        self.at(what) > 0
    }

    /// Whether it differs from what the level says.
    pub fn is_own(&self, what: What) -> bool {
        self.at(what) != self.usual(what)
    }

    /// Whether it has values of its own.
    pub fn is_custom(&self, what: What) -> bool {
        self.at(what) == what.setting().choices.len()
    }

    /// The value of a knob that holds.
    pub fn knob(&self, k: Knob) -> f32 {
        let e = k.entry();
        if !self.is_custom(e.of) {
            return e.level(self.at(e.of));
        }
        let own = self.custom.get(e.id).and_then(|v| e.sound(*v));
        own.unwrap_or_else(|| self.knob_usual(k))
    }

    /// What a knob goes back to: its value at the level, or with all of it where the level has nothing.
    pub fn knob_usual(&self, k: Knob) -> f32 {
        let e = k.entry();
        let at = match (self.usual(e.of), e.of.setting().usual) {
            (0, Usual::By(_)) => e.of.setting().most(),
            (i, _) => i,
        };
        e.level(at)
    }

    /// All values that hold.
    pub fn knobs(&self) -> Knobs {
        Knobs::by(|e| self.knob(e.knob))
    }

    /// Sets a knob, and makes its setting one's own if it is not yet.
    pub fn tune(&mut self, k: Knob, value: f32) {
        let e = k.entry();
        let Some(value) = e.sound(value) else { return };
        self.customize(e.of);
        self.custom.insert(e.id.into(), value);
    }

    /// Puts a knob back to what is usual.
    pub fn untune(&mut self, k: Knob) {
        self.tune(k, self.knob_usual(k));
    }

    /// Gives a setting values of its own, which begin as those that hold. What was off begins as it usually is, or
    /// with all of it, as else nobody would see what the knobs do.
    fn customize(&mut self, what: What) {
        let s = what.setting();
        if self.is_custom(what) || !s.tunable() {
            return;
        }
        let at = match (self.at(what), self.usual(what)) {
            (0, 0) if s.choices[0].name == OFF => s.most(),
            (0, usual) if s.choices[0].name == OFF => usual,
            (at, _) => at,
        };
        for e in s.knobs() {
            self.custom.insert(e.id.into(), e.level(at));
        }
        self.own.insert(s.id.into(), CUSTOM.into());
    }

    /// Gives a setting values of its own, which are the usual ones, whatever it had before.
    pub fn afresh(&mut self, what: What) {
        let s = what.setting();
        if !s.tunable() {
            return;
        }
        for e in s.knobs() {
            self.custom.insert(e.id.into(), self.knob_usual(e.knob));
        }
        self.own.insert(s.id.into(), CUSTOM.into());
    }

    fn forget(&mut self, what: What) {
        for e in what.setting().knobs() {
            self.custom.remove(e.id);
        }
    }

    /// Makes a choice by its number. The one after all others is that of one's own values.
    pub fn set(&mut self, what: What, i: usize) {
        let s = what.setting();
        if i == s.choices.len() && s.tunable() {
            self.customize(what);
            return;
        }
        self.forget(what);
        self.put(what, i.min(s.most()));
    }

    fn put(&mut self, what: What, i: usize) {
        let s = what.setting();
        if i == self.usual(what) {
            self.own.remove(s.id);
        } else {
            self.own.insert(s.id.into(), s.choices[i].name.into());
        }
    }

    /// The next choice, or the one before, round and round.
    pub fn turn(&mut self, what: What, by: i32) {
        let n = what.setting().names().count() as i32;
        self.set(what, (self.at(what) as i32 + by).rem_euclid(n) as usize);
    }

    /// Puts several to their least, or back if they all are there.
    pub fn flip(&mut self, all: &[What]) {
        let off = all.iter().any(|w| self.on(*w));
        for what in all {
            let s = what.setting();
            self.own.remove(s.id);
            // Values of one's own are kept meanwhile.
            if off {
                self.put(*what, 0);
            } else if s.knobs().any(|e| self.custom.contains_key(e.id)) {
                self.own.insert(s.id.into(), CUSTOM.into());
            } else if !self.on(*what) {
                self.put(*what, s.most());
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
        let taste = |w: What| matches!(w.setting().usual, Usual::Always(_));
        self.own.retain(|id, _| What::find(id).is_some_and(taste));
        self.custom
            .retain(|id, _| Knob::find(id).is_some_and(|k| taste(k.entry().of)));
        Ok(())
    }

    /// Makes a choice as it is written: `shadows=off`, or `lamp-strength=40%` for a knob, which makes its setting one's
    /// own.
    ///
    /// # Errors
    /// When there is no such setting, knob or choice.
    pub fn say(&mut self, text: &str) -> Result<What, String> {
        let (id, choice) = text
            .split_once('=')
            .ok_or_else(|| format!("\"{text}\" should be like shadows=off"))?;
        if let Some(k) = Knob::find(id) {
            self.tune(k, k.entry().read(choice)?);
            return Ok(k.entry().of);
        }
        let what = What::find(id).ok_or_else(|| {
            let all: Vec<&str> = ALL.iter().map(|s| s.id).collect();
            format!(
                "no setting \"{id}\"; there are {}, and what `view knobs` lists",
                all.join(", ")
            )
        })?;
        let i = what.setting().named(choice).ok_or_else(|| {
            let all: Vec<&str> = what.setting().names().collect();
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
        Switches {
            grain: self.value(What::Grain) as u32,
            halved: self.value(What::Zoomed),
            view: self.at(What::Debug),
            ..Switches::of(self.knobs())
        }
    }

    /// What is shown in place of the picture, if anything is.
    pub fn view(&self) -> Option<&'static View> {
        views::view(self.at(What::Debug))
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
        for (i, name) in s.names().enumerate() {
            let star = if i == best.at(s.what) { "*" } else { "" };
            let _ = write!(choices, "{name}{star} ");
        }
        let _ = write!(out, "    {:<14}{choices:<37}{}", s.id, s.name);
        if s.cost > 0 {
            let _ = write!(out, ", up to {}% of the work", s.cost);
        }
        out.push('\n');
    }
    out +=
        "  --set KNOB=VALUE makes the setting it belongs to one's own; `view knobs` lists them\n";
    out
}

/// At which zooms shadows get coarser, for a value of [`What::Zoomed`].
fn halvings(much: f32) -> String {
    let switches = Switches {
        halved: much,
        ..Switches::default()
    };
    let mut was = 1;
    let mut out = Vec::new();
    for zoom in ZOOMS.iter().rev() {
        let Zoom::Near(n) = zoom else { continue };
        let spot = switches.spot(*n);
        if spot > was {
            out.push(format!("1/{spot} at {n}x"));
        }
        was = spot;
    }
    if out.is_empty() {
        return "never".into();
    }
    out.join(", ")
}

/// The settings with their knobs, as the page makes its rows from it.
pub fn told() -> serde_json::Value {
    let all = ALL.iter().map(|s| {
        let knobs = s.knobs().map(|e| {
            let mut told = serde_json::json!({ "id": e.id, "name": e.name, "hint": e.hint });
            match e.kind {
                Kind::Choice(names) => told["choices"] = names.into(),
                Kind::Amount(least, most, step, _) => {
                    told["amount"] = [least, most, step].map(round).as_slice().into();
                }
            }
            told
        });
        let names: Vec<&str> = s.names().collect();
        serde_json::json!({
            "id": s.id, "name": s.name, "icon": s.icon, "cost": s.cost, "choices": names, "steps": s.steps(),
            "section": s.what.section(),
            "knobs": serde_json::Value::from_iter(knobs),
        })
    });
    serde_json::json!({ "presets": PRESETS, "settings": serde_json::Value::from_iter(all) })
}

/// A value without the last digits of its float, for pages that count in larger ones.
pub fn round(v: f32) -> f64 {
    (f64::from(v) * 1e4).round() / 1e4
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

/// What a line of the [`Panel`] is about.
#[derive(Clone, Copy)]
enum Row {
    All,
    One(&'static Setting),
    Knob(&'static Entry),
}

impl Panel {
    /// The knobs of a setting are only listed while it has values of its own.
    fn rows(g: &Graphics) -> Vec<Row> {
        let mut out = vec![Row::All];
        let mut settings: Vec<_> = ALL.iter().filter(|s| g.visible(s.what)).collect();
        settings.sort_by_key(|s| s.what.section().0);
        for s in settings {
            out.push(Row::One(s));
            if g.is_custom(s.what) {
                out.extend(s.knobs().map(Row::Knob));
            }
        }
        out
    }

    pub fn lines(&self, g: &Graphics) -> Vec<String> {
        let mut out = Vec::new();
        let mut section = "";
        for (i, row) in Self::rows(g).into_iter().enumerate() {
            let text = match row {
                Row::All if g.adapts() => {
                    format!("all  {}, now {}", g.preset(), g.level().name())
                }
                Row::All => format!("all  {}", g.preset()),
                Row::One(s) => {
                    let heading = s.what.section().1;
                    if section != heading {
                        section = heading;
                        out.push(heading.to_uppercase());
                    }
                    let own = if g.is_own(s.what) { "!" } else { "" };
                    let name = s.names().nth(g.at(s.what)).unwrap_or_default();
                    format!("{}  {name}{own}", s.name)
                }
                Row::Knob(e) => format!("  {}  {}", e.name, e.say(g.knob(e.knob))),
            };
            out.push(if i == self.row {
                format!("[{text}]")
            } else {
                format!(" {text}")
            });
        }
        out.push("arrows choose and change   c closes".into());
        out
    }

    pub fn press(&mut self, key: Press, g: &mut Graphics) {
        let all = Self::rows(g);
        let rows = all.len();
        // A choice may have taken away the rows below.
        self.row = self.row.min(rows - 1);
        let by = match key {
            Press::Up => return self.row = (self.row + rows - 1) % rows,
            Press::Down => return self.row = (self.row + 1) % rows,
            Press::Less => -1,
            Press::More => 1,
        };
        match all[self.row] {
            Row::One(s) => g.turn(s.what, by),
            Row::Knob(e) => {
                let now = g.knob(e.knob);
                let next = match e.kind {
                    Kind::Choice(names) => (now as i32 + by).rem_euclid(names.len() as i32) as f32,
                    // Twenty presses from end to end.
                    Kind::Amount(least, most, step, _) => {
                        let much = ((most - least) / 20.0 / step).round().max(1.0) * step;
                        round((now + much * by as f32).clamp(least, most)) as f32
                    }
                };
                g.tune(e.knob, next);
            }
            Row::All => {
                let n = PRESETS.len() as i32;
                let now = PRESETS.iter().position(|p| p.0 == g.preset());
                let next = (now.unwrap_or(0) as i32 + by).rem_euclid(n) as usize;
                // It comes from the list of those there are.
                let _ = g.choose(PRESETS[next].0);
            }
        }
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
            for (k, name) in s.names().enumerate() {
                assert_eq!(s.named(name), Some(k), "{} has two {name}", s.id);
            }
            match s.usual {
                Usual::By(l) => {
                    assert!(l.is_sorted(), "{}: a higher level does less", s.id);
                    let all = usize::from(l[3]) == s.most();
                    assert!(
                        all || s.what == What::Motion,
                        "{}: the best is not all",
                        s.id
                    );
                }
                Usual::Always(n) => assert!(usize::from(n) <= s.most()),
            }
        }
        for l in Level::ALL {
            assert_eq!(PRESETS[l as usize].0, l.name());
        }
    }

    #[test]
    fn each_step_halves_shadows_sooner_than_the_next() {
        let all = What::Zoomed.setting().choices;
        let spots = |c: &Choice| {
            let halved = c.value;
            [8, 6, 4, 3, 2, 1].map(|zoom| {
                Switches {
                    halved,
                    ..Switches::default()
                }
                .spot(zoom)
            })
        };
        assert_eq!(spots(&all[all.len() - 1]), [1; 6]);
        for two in all.windows(2) {
            let [sooner, later] = [&two[0], &two[1]].map(spots);
            assert_eq!(sooner[0], 1, "the closest is as fine as was chosen");
            assert!(sooner != later, "{} is {}", two[0].name, two[1].name);
            assert!(sooner.iter().zip(later).all(|(s, l)| *s >= l));
        }
        assert_eq!(halvings(1.0), "1/2 at 4x, 1/4 at 2x, 1/8 at 1x");
        assert_eq!(halvings(0.0), "never");
    }

    #[test]
    fn inactive_raster_choices_are_saved_but_share_the_same_picture() {
        let mut g = Graphics::default();
        let usual = art::Raster::default();
        assert_eq!(g.raster(), usual);
        for choice in ["raster-trim=off", "raster-balance=on", "raster-local=off"] {
            let what = g.say(choice).unwrap();
            assert!(!g.visible(what));
            assert_eq!(g.raster(), usual);
        }
        g.choose("low").unwrap();
        let mut g: Graphics = ron::from_str(&ron::to_string(&g).unwrap()).unwrap();
        g.say("raster-area=on").unwrap();
        assert!(g.visible(What::Local));
        assert_eq!(
            g.raster(),
            art::Raster {
                area: true,
                trim: false,
                balance: true,
                local: false,
                ..usual
            }
        );
        g.say("raster-balance=off").unwrap();
        assert!(!g.visible(What::Local));
        assert!(g.raster().local && !g.on(What::Local));
    }

    #[test]
    fn snapping_categories_inherit_then_vary_independently() {
        use crate::Mover;
        let mut g = Graphics::default();
        g.say("rig-rotation=15").unwrap();
        g.say("rig-pixels=1-px").unwrap();
        let base = g.rig_snap();
        g.say("rig-rotation=custom").unwrap();
        g.say("rig-pixels=custom").unwrap();
        assert_eq!(base, g.rig_snap());
        g.say("rig-rotation-plants=5").unwrap();
        g.say("rig-pixels-plants=off").unwrap();
        g.say("rig-rotation-bosses=30").unwrap();
        let snap = g.rig_snap();
        assert_eq!(snap.at(Mover::Plants).degrees, 5.);
        assert_eq!(snap.at(Mover::Plants).pixels, Some(false));
        assert_eq!(snap.at(Mover::Bosses).degrees, 30.);
        assert_eq!(snap.at(Mover::Bosses).pixels, Some(true));
        assert_eq!(snap.at(Mover::Enemies), base.at(Mover::Enemies));
        assert_eq!(snap.at(Mover::Folk).degrees, 15.);
    }

    #[test]
    fn a_choice_of_ones_own_begins_as_what_it_was() {
        for l in Level::ALL {
            for s in ALL.iter().filter(|s| s.tunable()) {
                for i in 0..s.choices.len() {
                    let mut g = Graphics::default();
                    g.choose(l.name()).expect("a preset");
                    g.set(s.what, i);
                    let mut was = g.knobs();
                    // What is off begins as something that can be seen.
                    if i == 0 && s.choices[0].name == OFF {
                        let mut on = g.clone();
                        on.set(
                            s.what,
                            Some(g.usual(s.what)).filter(|u| *u > 0).unwrap_or(s.most()),
                        );
                        was = on.knobs();
                    }
                    g.say(&format!("{}=custom", s.id)).expect("it");
                    assert!(g.is_custom(s.what) && g.knobs() == was, "{}", s.id);
                    // One of them, and nothing else.
                    for e in s.knobs() {
                        let mut other = g.clone();
                        let Kind::Amount(least, most, ..) = e.kind else {
                            continue;
                        };
                        let new = if was[e.knob] == least { most } else { least };
                        other.tune(e.knob, new);
                        let mut should = was;
                        should.set(e.knob, new);
                        assert!(other.knobs() == should, "{}", e.id);
                    }
                    g.set(s.what, i);
                    assert!(g.custom.is_empty());
                }
            }
        }
        assert!(Graphics::default().say("rate=custom").is_err());
    }

    /// The numbers that the levels had before there were knobs.
    #[test]
    fn levels_are_what_they_were() {
        use Knob as K;
        let of = |l: &str| {
            let mut g = Graphics::default();
            g.choose(l).expect("a preset");
            g.knobs()
        };
        let [low, medium, high, best] = ["low", "medium", "high", "best"].map(of);
        for (k, was) in [
            (K::ShadowStrength, [0.0, 1.0, 1.0, 1.0]),
            (K::ShadowLand, [150.0, 48.0, 48.0, 150.0]),
            (K::LampStrength, [1.0; 4]),
            (K::LampLeast, [2.9, 0.0, 0.0, 0.0]),
            (K::LampShadowWhere, [0.0, 2.0, 2.0, 2.0]),
            (K::LampShadowOf, [0.0; 4]),
            (K::BloomStrength, [0.0, 1.0, 1.0, 1.0]),
            (K::ParticleAmount, [0.4, 0.4, 1.0, 1.0]),
            (K::ReflectionStrength, [0.0, 0.8, 0.8, 0.8]),
            (K::ReflectionLamps, [0.0, 1.0, 1.0, 1.0]),
            (K::FoamStrength, [0.0, 0.0, 1.0, 1.0]),
            (K::SnowAmount, [0.0, 1.0, 1.0, 1.0]),
            (K::WetGround, [0.0, 1.0, 1.0, 1.0]),
            (K::FineContact, [0.0, 0.0, 1.0, 1.0]),
            (K::ShadowBlur, [0.0, 0.5, 1.0, 1.0]),
            (K::ShadowSpread, [0.0, 0.06, 0.12, 0.12]),
            (K::FineCorners, [0.0, 0.0, 1.0, 1.0]),
        ] {
            assert_eq!([low[k], medium[k], high[k], best[k]], was, "{k:?}");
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
    fn nothing_floats_where_the_system_asks_for_less_motion() {
        let mut g = Graphics::default();
        assert!(g.on(What::Float));
        g.calm = true;
        assert!(!g.on(What::Float) && !g.is_own(What::Float));
        // Who wants it all the same has it, also the next time.
        g.say("float=on").expect("a choice");
        assert!(g.on(What::Float));
        let text = ron::to_string(&g).expect("text");
        let mut back: Graphics = ron::from_str(&text).expect("the same");
        assert!(!back.calm, "{text}");
        back.calm = true;
        assert_eq!(back, g);
    }

    #[test]
    fn lamps_throw_kept_shadows_on_a_device_in_a_hand() {
        assert_eq!(What::LampShadows.setting().choices[STORED].name, "still");
        let mut g = Graphics::default();
        assert_eq!(g.knob(Knob::LampShadowOf), 0.0);
        g.hand = true;
        for (level, still) in [("low", false), ("medium", true), ("best", true)] {
            g.choose(level).expect("a preset");
            assert_eq!(g.on(What::LampShadows), still, "{level}");
            assert_eq!(g.knob(Knob::LampShadowOf) == 2.0, still, "{level}");
        }
        assert!(!g.is_own(What::LampShadows));
        assert_eq!(g.knob(Knob::LampShadowWhere), 2.0);
        // Who chose something keeps it, also the next time.
        for own in ["on", "indoors", "off"] {
            g.say(&format!("lamp-shadows={own}")).expect("a choice");
            let text = ron::to_string(&g).expect("text");
            let mut back: Graphics = ron::from_str(&text).expect("the same");
            back.hand = true;
            assert_eq!(back.at(What::LampShadows), g.at(What::LampShadows));
            assert!(back.is_own(What::LampShadows), "{own}");
        }
    }

    #[test]
    fn every_choice_is_remembered() {
        for s in ALL {
            for i in 0..s.names().count() {
                let mut g = Graphics::default();
                g.set(s.what, i);
                let own = g.is_custom(s.what);
                for e in s.knobs().take(usize::from(own)) {
                    g.custom.insert(e.id.into(), e.at[0]);
                }
                let text = ron::to_string(&g).expect("text");
                let back: Graphics = ron::from_str(&text).expect("the same");
                assert_eq!(back.at(s.what), i, "{text}");
                assert_eq!(back, g, "{text}");
            }
        }
        // Written by a version that had more to choose from.
        let old = "(preset:Some(Low),own:{\"warp\":\"on\",\"lamps\":\"pink\"})";
        let g: Graphics = ron::from_str(old).expect("the rest");
        assert_eq!(g.level(), Level::Low);
        assert!(g.on(What::Lamps));
        // There was only on and off.
        for (was, is) in [("on", 1.0), ("off", 0.0)] {
            let old = format!("(preset:Some(Low),own:{{\"lamps\":\"{was}\"}})");
            let g: Graphics = ron::from_str(&old).expect("lamps");
            assert_eq!(g.knob(Knob::LampStrength), is);
        }
        // Damaged, or by a version that had other ends.
        let odd = "(own:{\"lamps\":\"custom\",\"fine\":\"custom\"},custom:{\"lamp-strength\":99.0,\"fine-width\":NaN,\"warp\":1.0})";
        let g: Graphics = ron::from_str(odd).expect("the rest");
        assert_eq!(g.knob(Knob::LampStrength), 2.0);
        assert_eq!(g.knob(Knob::FineWidth), 12.0);
        assert_eq!(g.knob(Knob::FineRagged), 1.0);
    }

    #[test]
    fn flipping_twice_changes_nothing() {
        for l in Level::ALL {
            let mut g = Graphics::default();
            g.choose(l.name()).expect("a preset");
            g.say("lamp-strength=30%").expect("a knob");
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
        g.say("raster-area=on").unwrap();
        g.say("raster-balance=on").unwrap();
        for _ in 0..=ALL.len() {
            let before = p.lines(&g);
            let row = before
                .iter()
                .position(|line| line.starts_with('['))
                .unwrap();
            p.press(Press::More, &mut g);
            assert_ne!(before[row], p.lines(&g)[row]);
            p.press(Press::Less, &mut g);
            assert_eq!(before[row], p.lines(&g)[row]);
            p.press(Press::Down, &mut g);
        }
        assert_eq!(p.row, 0);
    }
}
