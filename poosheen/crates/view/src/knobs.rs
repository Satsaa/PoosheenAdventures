//! What a look is made of: every number and choice behind the graphics settings, each described once in the list below.
//! A setting's choices are named sets of these values, and "custom" is a set of one's own. The page's sliders, what is
//! remembered, exported and read back, the command line and the uniform of the shaders are all made from that list, so a
//! new knob is one entry in it and the place that asks for it: `l.k.fine_width` in light.wgsl and what goes with it,
//! `s.k.` in bloom.wgsl and show.wgsl, `knobs[Knob::FineWidth]` in Rust.

use crate::settings::What;
use std::fmt::Write as _;
use std::ops::Index;

/// How an amount is written, and what of it is a whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    /// Written in hundredths: 0.4 is 40%.
    Share,
    Pixels,
    Tiles,
    /// Things that are counted.
    Number,
    /// So many times as much as usual.
    Times,
}

impl Unit {
    const fn word(self) -> &'static str {
        match self {
            Self::Share => "%",
            Self::Pixels => " px",
            Self::Tiles => " tiles",
            Self::Number => "",
            Self::Times => "x",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// From the least to the most, by steps.
    Amount(f32, f32, f32, Unit),
    /// One of several, told to the shaders by its number.
    Choice(&'static [&'static str]),
}

const fn share(least: f32, most: f32) -> Kind {
    Kind::Amount(least, most, 0.01, Unit::Share)
}

/// How many drawings a motion has: see [`crate::Pace`].
const PACE: Kind = Kind::Amount(0.0, 3.0, 0.5, Unit::Times);

/// One thing that can be set about a look.
#[derive(Debug)]
pub struct Entry {
    pub knob: Knob,
    /// What it goes by everywhere. The shaders write it with `_`.
    pub id: &'static str,
    /// The setting it belongs to.
    pub of: What,
    pub name: &'static str,
    /// One line about what it does.
    pub hint: &'static str,
    pub kind: Kind,
    /// Its value for each choice of its setting. The last one holds for all further choices.
    pub at: &'static [f32],
}

macro_rules! knobs {
    ($($knob:ident { $($field:ident: $value:expr),* $(,)? })*) => {
        /// Names an [`Entry`].
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Knob { $($knob),* }
        pub const KNOBS: &[Entry] = &[$(Entry { knob: Knob::$knob, $($field: $value),* }),*];
    };
}

knobs! {
    ShadowStrength {
        id: "shadow-strength",
        of: What::Sun,
        name: "Strength",
        hint: "How dark a shadow is. At 0 none are looked for",
        kind: share(0.0, 1.8),
        at: &[0.0, 1.0],
    }
    ShadowLength {
        id: "shadow-length",
        of: What::Sun,
        name: "Length",
        hint: "How long a shadow can be. With less than 400 those of tall trees are pale at their end when the sun is low",
        kind: Kind::Amount(8.0, 450.0, 1.0, Unit::Pixels),
        at: &[450.0],
    }
    ShadowLand {
        id: "shadow-land",
        of: What::Sun,
        name: "Length, of land",
        hint: "How long the shadow of a cliff or a wall can be, if Length allows it. Long ones cost most",
        kind: Kind::Amount(8.0, 150.0, 1.0, Unit::Pixels),
        at: &[150.0, 48.0, 150.0],
    }
    ShadowColor {
        id: "shadow-color",
        of: What::Sun,
        name: "Violet",
        hint: "How colored shade is: 0 is plain gray",
        kind: share(0.0, 4.0),
        at: &[1.0],
    }
    ShadowFade {
        id: "shadow-fade",
        of: What::Sun,
        name: "Fading",
        hint: "How much paler a shadow gets away from what throws it",
        kind: share(0.0, 1.0),
        at: &[0.0],
    }

    LampStrength {
        id: "lamp-strength",
        of: What::Lamps,
        name: "Strength",
        hint: "How bright lamps and fires shine on what is near them",
        kind: share(0.0, 2.0),
        at: &[0.0, 1.0],
    }
    LampReach {
        id: "lamp-reach",
        of: What::Lamps,
        name: "Reach",
        hint: "How far their light gets",
        kind: share(0.5, 1.5),
        at: &[1.0],
    }
    LampLeast {
        id: "lamp-least",
        of: What::Lamps,
        name: "Smallest that burns",
        hint: "Lamps that reach less far than this stay out",
        kind: Kind::Amount(0.0, 6.0, 0.1, Unit::Tiles),
        at: &[0.0, 2.9, 0.0],
    }
    LampColor {
        id: "lamp-color",
        of: What::Lamps,
        name: "Color",
        hint: "How much of a flame's own color lies on what it lights",
        kind: share(0.0, 1.8),
        at: &[1.0],
    }
    LampFall {
        id: "lamp-fall",
        of: What::Lamps,
        name: "Falling off",
        hint: "Low is an even pool of light, high a bright middle that fades soon",
        kind: share(0.0, 1.0),
        at: &[0.7],
    }
    LampSteps {
        id: "lamp-steps",
        of: What::Lamps,
        name: "Light steps",
        hint: "How many rings light has around a lamp: few are bold, many run into each other",
        kind: Kind::Amount(2.0, 16.0, 1.0, Unit::Number),
        at: &[5.0],
    }

    LampShadowWhere {
        id: "lamp-shadow-where",
        of: What::LampShadows,
        name: "Where",
        hint: "Indoors is every cave, cellar and house one goes into",
        kind: Kind::Choice(&["nowhere", "indoors", "everywhere"]),
        at: &[0.0, 1.0, 1.0, 2.0],
    }
    LampShadowOf {
        id: "lamp-shadow-of",
        of: What::LampShadows,
        name: "Shadows of",
        hint: "Shadows of still things are drawn once and kept, also where they sway or burn. By lamps whoever is alive then throws none, nor does anything by a lamp that is carried",
        kind: Kind::Choice(&["everything", "still-things-indoors", "still-things"]),
        at: &[0.0, 1.0, 0.0, 2.0, 0.0],
    }
    LampShadowStrength {
        id: "lamp-shadow-strength",
        of: What::LampShadows,
        name: "Strength",
        hint: "How much of a lamp's light is gone behind something. Walls count too",
        kind: share(0.0, 1.0),
        at: &[1.0],
    }
    LampShadowLength {
        id: "lamp-shadow-length",
        of: What::LampShadows,
        name: "Length",
        hint: "How long the shadows of things are; those of walls have no end",
        kind: share(0.2, 3.0),
        at: &[1.0],
    }

    ShadowSpread {
        id: "shadow-spread",
        of: What::Soft,
        name: "Blur with distance",
        hint: "How much softer a shadow gets the farther off it is that throws it, in pixels for each of the way",
        kind: Kind::Amount(0.0, 0.3, 0.01, Unit::Number),
        at: &[0.0, 0.06, 0.12],
    }
    ShadowBlur {
        id: "shadow-blur",
        of: What::Soft,
        name: "Blur everywhere",
        hint: "How soft all shadows are, also right at the foot of what throws them",
        kind: Kind::Amount(0.0, 8.0, 0.1, Unit::Pixels),
        at: &[0.0, 0.5, 1.0],
    }
    ShadowSteps {
        id: "shadow-steps",
        of: What::Soft,
        name: "Steps",
        hint: "In how many steps a blurred edge goes from dark to light. 0 is without any",
        kind: Kind::Amount(0.0, 12.0, 1.0, Unit::Number),
        at: &[5.0],
    }

    BloomStrength {
        id: "bloom-strength",
        of: What::Bloom,
        name: "Strength",
        hint: "How much of what shines spills over into the air",
        kind: share(0.0, 2.5),
        at: &[0.0, 1.0],
    }
    BloomThreshold {
        id: "bloom-threshold",
        of: What::Bloom,
        name: "Only the brightest",
        hint: "How bright something has to be before it glows",
        kind: share(0.0, 0.9),
        at: &[0.0],
    }
    BloomWidth {
        id: "bloom-width",
        of: What::Bloom,
        name: "Width",
        hint: "Low is a tight halo, high a wide veil",
        kind: share(0.3, 3.0),
        at: &[1.0],
    }
    BloomColor {
        id: "bloom-color",
        of: What::Bloom,
        name: "Color",
        hint: "0 is a white glow, 100% has the color of what shines, more is deeper",
        kind: share(0.0, 2.5),
        at: &[1.45],
    }

    ParticleAmount {
        id: "particle-amount",
        of: What::Particles,
        name: "Amount",
        hint: "How many of all there could be. Fires always burn",
        kind: share(0.0, 1.0),
        at: &[0.0, 0.4, 1.0],
    }
    ParticleCover {
        id: "particle-cover",
        of: What::Particles,
        name: "Solidity",
        hint: "Low is thin and see-through",
        kind: share(0.1, 1.5),
        at: &[1.0],
    }
    ParticleGlow {
        id: "particle-glow",
        of: What::Particles,
        name: "Glow",
        hint: "How much sparks, motes and the like shine",
        kind: share(0.0, 2.0),
        at: &[1.0],
    }

    ReflectionStrength {
        id: "reflection-strength",
        of: What::Reflections,
        name: "Strength",
        hint: "How clearly water shows what stands at it",
        kind: share(0.0, 1.0),
        at: &[0.0, 0.8],
    }
    ReflectionHeight {
        id: "reflection-height",
        of: What::Reflections,
        name: "Height",
        hint: "How much of something tall is seen in the water",
        kind: Kind::Amount(0.25, 2.0, 0.05, Unit::Tiles),
        at: &[2.0],
    }
    ReflectionSway {
        id: "reflection-sway",
        of: What::Reflections,
        name: "Ripples",
        hint: "How far waves push an image to and fro. 0 is a mirror",
        kind: Kind::Amount(0.0, 12.0, 0.5, Unit::Pixels),
        at: &[5.0],
    }
    ReflectionLand {
        id: "reflection-land",
        of: What::Reflections,
        name: "Height, on land",
        hint: "How far above the water things on the ground beside it are. More moves their image down",
        kind: Kind::Amount(-16.0, 32.0, 1.0, Unit::Pixels),
        at: &[3.0],
    }
    ReflectionAfloat {
        id: "reflection-afloat",
        of: What::Reflections,
        name: "Height, on water",
        hint: "The same for what floats or stands in it. 0 is right at the water",
        kind: Kind::Amount(-16.0, 32.0, 1.0, Unit::Pixels),
        at: &[0.0],
    }
    ReflectionBridges {
        id: "reflection-bridges",
        of: What::Reflections,
        name: "Height, bridges",
        hint: "The same for bridges and docks, on top of how high they are built",
        kind: Kind::Amount(-16.0, 32.0, 1.0, Unit::Pixels),
        at: &[0.0],
    }
    ReflectionHouses {
        id: "reflection-houses",
        of: What::Reflections,
        name: "Height, houses",
        hint: "The same for houses that stand at the water",
        kind: Kind::Amount(-16.0, 32.0, 1.0, Unit::Pixels),
        at: &[3.0],
    }
    ReflectionLamps {
        id: "reflection-lamps",
        of: What::Reflections,
        name: "Lamps in water",
        hint: "How brightly lamps are drawn out over water and puddles",
        kind: share(0.0, 2.0),
        at: &[0.0, 1.0],
    }

    FoamStrength {
        id: "foam-strength",
        of: What::Shores,
        name: "Strength",
        hint: "How white it is",
        kind: share(0.0, 1.0),
        at: &[0.0, 1.0],
    }
    FoamWidth {
        id: "foam-width",
        of: What::Shores,
        name: "Width",
        hint: "How broad a wave is, and the line around what stands in water",
        kind: share(0.25, 4.0),
        at: &[1.0],
    }
    FoamAmount {
        id: "foam-amount",
        of: What::Shores,
        name: "Amount",
        hint: "How much of a wave is foam",
        kind: share(0.0, 1.8),
        at: &[1.0],
    }
    FoamSpeed {
        id: "foam-speed",
        of: What::Shores,
        name: "Speed",
        hint: "How fast waves come in",
        kind: share(0.0, 4.0),
        at: &[1.0],
    }

    SnowAmount {
        id: "snow-amount",
        of: What::Weather,
        name: "Snow",
        hint: "How much of the snow that fell is shown",
        kind: share(0.0, 1.5),
        at: &[0.0, 1.0],
    }
    SnowGlints {
        id: "snow-glints",
        of: What::Weather,
        name: "Glints in snow",
        hint: "How many crystals catch the light",
        kind: share(0.0, 6.0),
        at: &[1.0],
    }
    WetGround {
        id: "wet-ground",
        of: What::Weather,
        name: "Wet ground",
        hint: "How much darker rain makes the ground, and how soon there are puddles",
        kind: share(0.0, 2.0),
        at: &[0.0, 1.0],
    }
    Puddles {
        id: "puddles",
        of: What::Weather,
        name: "Puddles",
        hint: "How large they get",
        kind: share(0.0, 2.0),
        at: &[1.0],
    }
    RainRings {
        id: "rain-rings",
        of: What::Weather,
        name: "Rings of drops",
        hint: "How many rings rain makes on water",
        kind: share(0.0, 2.5),
        at: &[0.0, 1.0],
    }

    FineContact {
        id: "fine-contact",
        of: What::Fine,
        name: "Shade in corners",
        hint: "How dark the ground gets toward the foot of a wall or of whatever stands on it",
        kind: share(0.0, 1.5),
        at: &[0.0, 1.0],
    }
    FineWidth {
        id: "fine-width",
        of: What::Fine,
        name: "How far it goes",
        hint: "How far from its corner that shade is seen, where a tile has 32 pixels",
        kind: Kind::Amount(4.0, 16.0, 1.0, Unit::Pixels),
        at: &[12.0],
    }
    FineCorners {
        id: "fine-corners",
        of: What::Fine,
        name: "Round corners",
        hint: "How softly light goes around the bends of a cliff",
        kind: share(0.0, 2.0),
        at: &[0.0, 1.0],
    }
    FineRagged {
        id: "fine-ragged",
        of: What::Fine,
        name: "Ragged borders",
        hint: "How much the borders between light and dark wander. 0 are smooth rings",
        kind: share(0.0, 2.0),
        at: &[1.0],
    }

    RigRotationBosses {
        id: "rig-rotation-bosses",
        of: What::RigRotation,
        name: "Bosses",
        hint: "Bosses and minibosses",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigRotationEnemies {
        id: "rig-rotation-enemies",
        of: What::RigRotation,
        name: "Enemies",
        hint: "Regular enemies",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigRotationFolk {
        id: "rig-rotation-folk",
        of: What::RigRotation,
        name: "People and animals",
        hint: "Travellers, townspeople and critters",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigRotationPlants {
        id: "rig-rotation-plants",
        of: What::RigRotation,
        name: "Vegetation",
        hint: "Trees, shrubs, flowers and other plant models",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigRotationWorks {
        id: "rig-rotation-works",
        of: What::RigRotation,
        name: "Interactive objects",
        hint: "Lamps, items, doors and mechanisms",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigRotationClutter {
        id: "rig-rotation-clutter",
        of: What::RigRotation,
        name: "Scenery",
        hint: "Banners, decorations and other props",
        kind: Kind::Choice(&["0", "5", "10", "15", "30", "45"]),
        at: &[0., 1., 2., 3., 4., 5.],
    }
    RigPixelsBosses {
        id: "rig-pixels-bosses",
        of: What::RigPixels,
        name: "Bosses",
        hint: "Bosses and minibosses",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }
    RigPixelsEnemies {
        id: "rig-pixels-enemies",
        of: What::RigPixels,
        name: "Enemies",
        hint: "Regular enemies",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }
    RigPixelsFolk {
        id: "rig-pixels-folk",
        of: What::RigPixels,
        name: "People and animals",
        hint: "Travellers, townspeople and critters",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }
    RigPixelsPlants {
        id: "rig-pixels-plants",
        of: What::RigPixels,
        name: "Vegetation",
        hint: "Trees, shrubs, flowers and other plant models",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }
    RigPixelsWorks {
        id: "rig-pixels-works",
        of: What::RigPixels,
        name: "Interactive objects",
        hint: "Lamps, items, doors and mechanisms",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }
    RigPixelsClutter {
        id: "rig-pixels-clutter",
        of: What::RigPixels,
        name: "Scenery",
        hint: "Banners, decorations and other props",
        kind: Kind::Choice(&["usual", "off", "1-px"]),
        at: &[0., 1., 2.],
    }

    MotionAll {
        id: "motion-all",
        of: What::Motion,
        name: "Everything",
        hint: "How many times as many drawings all that moves has: more is smoother, and as fast. Works together with those below, which it is multiplied by",
        kind: PACE,
        at: &[0.0, 0.5, 1.0, 1.0, 1.5, 2.0, 3.0],
    }
    MotionBosses {
        id: "motion-bosses",
        of: What::Motion,
        name: "Bosses",
        hint: "Great enemies",
        kind: PACE,
        at: &[1.0],
    }
    MotionEnemies {
        id: "motion-enemies",
        of: What::Motion,
        name: "Enemies",
        hint: "All others that fight",
        kind: PACE,
        at: &[1.0],
    }
    MotionFolk {
        id: "motion-folk",
        of: What::Motion,
        name: "People and animals",
        hint: "The hero as well",
        kind: PACE,
        at: &[1.0],
    }
    MotionPlants {
        id: "motion-plants",
        of: What::Motion,
        name: "Plants",
        hint: "Trees, bushes, flowers, and the grass on the ground",
        kind: PACE,
        at: &[1.0],
    }
    MotionWorks {
        id: "motion-works",
        of: What::Motion,
        name: "Water and whatever works",
        hint: "Lamps and fires, doors, levers, items, water and falls",
        kind: PACE,
        at: &[1.0],
    }
    MotionClutter {
        id: "motion-clutter",
        of: What::Motion,
        name: "Clutter",
        hint: "All the rest, such as banners, cobwebs and washing. At 0 it stands still, which saves time and room on the card",
        kind: PACE,
        at: &[1.0, 1.0, 0.0, 1.0],
    }

    NightLight {
        id: "night-light",
        of: What::Darkness,
        name: "Nights",
        hint: "How bright the darkest hours are",
        kind: share(0.4, 2.0),
        at: &[1.35, 1.0, 0.7],
    }
    DayLight {
        id: "day-light",
        of: What::Darkness,
        name: "Days",
        hint: "How bright noon is",
        kind: share(0.5, 1.4),
        at: &[1.1, 1.0, 0.9],
    }
    CaveLight {
        id: "cave-light",
        of: What::Darkness,
        name: "Caves",
        hint: "How bright it is below the ground, away from lamps",
        kind: share(0.2, 2.5),
        at: &[1.35, 1.0, 0.7],
    }
    DuskDepth {
        id: "dusk-depth",
        of: What::Darkness,
        name: "Depth",
        hint: "How far the land steps back into dusk behind whoever stands on it",
        kind: share(0.0, 1.8),
        at: &[0.5, 1.0, 1.3],
    }
    DarkCorners {
        id: "dark-corners",
        of: What::Darkness,
        name: "Corners of the picture",
        hint: "How much darker the picture gets away from its middle",
        kind: share(0.0, 1.0),
        at: &[0.2, 0.42, 0.55],
    }
    UnlitRooms {
        id: "unlit-rooms",
        of: What::Darkness,
        name: "Unlit rooms",
        hint: "How much is seen of a place no light gets to",
        kind: share(0.0, 0.6),
        at: &[0.3, 0.12, 0.06],
    }

    CloudShade {
        id: "cloud-shade",
        of: What::Clouds,
        name: "Strength",
        hint: "How dark the land is between the patches of sun that drift over it",
        kind: share(0.0, 1.0),
        at: &[0.0, 1.0],
    }

    HazeStrength {
        id: "haze-strength",
        of: What::Haze,
        name: "Strength",
        hint: "How thick the lit air around a lamp is",
        kind: share(0.0, 3.0),
        at: &[0.0, 1.0, 2.0],
    }
    HazeSize {
        id: "haze-size",
        of: What::Haze,
        name: "Size",
        hint: "How far around a lamp it is seen",
        kind: share(0.4, 1.8),
        at: &[1.0, 1.0, 1.2],
    }

    ColorSaturation {
        id: "color-saturation",
        of: What::Color,
        name: "Saturation",
        hint: "0 is a gray picture",
        kind: share(0.0, 2.0),
        at: &[0.7, 1.0, 1.2],
    }
    ColorContrast {
        id: "color-contrast",
        of: What::Color,
        name: "Contrast",
        hint: "How far bright and dark lie apart",
        kind: share(0.5, 1.6),
        at: &[0.95, 1.0, 1.1],
    }
    ColorBrightness {
        id: "color-brightness",
        of: What::Color,
        name: "Brightness",
        hint: "Of the whole picture, after all light",
        kind: share(0.5, 1.6),
        at: &[1.0],
    }
    ColorWarmth {
        id: "color-warmth",
        of: What::Color,
        name: "Warmth",
        hint: "Below 0 the picture turns blue, above it golden",
        kind: share(-1.0, 1.0),
        at: &[0.0],
    }
    ColorOwn {
        id: "color-own",
        of: What::Color,
        name: "Own colors",
        hint: "How much things keep their own color in colored light, as grass under a red moon",
        kind: share(0.0, 3.0),
        at: &[0.8, 1.0, 1.2],
    }
    ColorSoak {
        id: "color-soak",
        of: What::Color,
        name: "Color of the hour",
        hint: "How much the light of the hour colors all it falls on",
        kind: share(0.0, 2.0),
        at: &[1.0],
    }
}

/// Uniforms come in fours.
const MANY: usize = KNOBS.len().next_multiple_of(4);

/// A value for each knob. The shaders have the same as `Knobs`, by their names.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Knobs([f32; MANY]);

impl Knobs {
    pub fn by(mut value: impl FnMut(&'static Entry) -> f32) -> Self {
        let mut all = [0.0; MANY];
        for (v, e) in all.iter_mut().zip(KNOBS) {
            *v = value(e);
        }
        Self(all)
    }

    pub const fn set(&mut self, k: Knob, value: f32) {
        self.0[k as usize] = value;
    }

    /// The number of what was chosen of several.
    pub fn choice(&self, k: Knob) -> usize {
        self[k] as usize
    }
}

impl Default for Knobs {
    /// The best picture.
    fn default() -> Self {
        crate::settings::Graphics::default().knobs()
    }
}

impl Index<Knob> for Knobs {
    type Output = f32;
    fn index(&self, k: Knob) -> &f32 {
        &self.0[k as usize]
    }
}

/// The struct by which shaders know the values.
pub fn wgsl() -> String {
    let mut out = String::from("struct Knobs {\n");
    for e in KNOBS {
        let _ = writeln!(out, "    {}: f32,", e.id.replace('-', "_"));
    }
    for i in KNOBS.len()..MANY {
        let _ = writeln!(out, "    pad_{i}: f32,");
    }
    out + "};\n"
}

impl Knob {
    pub const fn entry(self) -> &'static Entry {
        &KNOBS[self as usize]
    }

    pub fn find(id: &str) -> Option<Self> {
        KNOBS.iter().find(|e| e.id == id).map(|e| e.knob)
    }
}

impl Entry {
    /// Its value for a choice of its setting.
    pub fn level(&self, choice: usize) -> f32 {
        self.at[choice.min(self.at.len() - 1)]
    }

    /// The nearest it can be. What is no number is `None`.
    pub fn sound(&self, value: f32) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        Some(match self.kind {
            Kind::Amount(least, most, ..) => value.clamp(least, most),
            Kind::Choice(names) => value.round().clamp(0.0, (names.len() - 1) as f32),
        })
    }

    /// Puts a value into words, which [`Self::read`] understands.
    pub fn say(&self, value: f32) -> String {
        match self.kind {
            Kind::Choice(names) => names[(value as usize).min(names.len() - 1)].into(),
            Kind::Amount(.., unit) => {
                let times = if unit == Unit::Share { 100.0 } else { 1.0 };
                // As short as it was given: the ends of what a small float cannot hold are no digits of anybody's.
                let text = format!("{:.4}", f64::from(value) * times);
                let text = text.trim_end_matches('0').trim_end_matches('.');
                let text = if text == "-0" { "0" } else { text };
                format!("{text}{}", unit.word())
            }
        }
    }

    /// Reads a value as somebody may write it: `40%`, `0.4`, `3 px`, `main light`. Too much or too little becomes the
    /// nearest there can be.
    ///
    /// # Errors
    /// When it is none.
    pub fn read(&self, text: &str) -> Result<f32, String> {
        let told = self.told(text)?;
        Ok(self.sound(told).unwrap_or(told))
    }

    /// The same, but also more or less than there can be.
    ///
    /// # Errors
    /// When it is none.
    pub fn told(&self, text: &str) -> Result<f32, String> {
        let text = text.trim().to_lowercase();
        let value = match self.kind {
            Kind::Choice(names) => {
                let word = text.replace([' ', '_'], "-");
                names.iter().position(|n| *n == word).map(|i| i as f32)
            }
            Kind::Amount(.., unit) => {
                let told = match text.strip_suffix('%') {
                    // A hundredth is no float, but a hundred is.
                    Some(t) if unit == Unit::Share => number(t).map(|v| v / 100.0),
                    Some(_) => None,
                    None => number(text.strip_suffix(unit.word().trim()).unwrap_or(&text)),
                };
                told.map(|v| v as f32)
            }
        };
        let some = value.filter(|v| v.is_finite());
        some.ok_or_else(|| {
            let text: String = text.chars().take(40).collect();
            format!("{} cannot be \"{text}\", only {}", self.id, self.range())
        })
    }

    /// What it can be, in words.
    pub fn range(&self) -> String {
        match self.kind {
            Kind::Amount(least, most, ..) => format!("{} to {}", self.say(least), self.say(most)),
            Kind::Choice(names) => names.join(", "),
        }
    }
}

/// Digits, and nothing else that some would take for a number.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let plain = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'));
    text.parse().ok().filter(|_| plain)
}

/// All of them under their settings, for the command line. With each goes what holds at best.
pub fn list() -> String {
    let best = Knobs::default();
    let mut out = String::new();
    let mut last = None;
    for e in KNOBS {
        if last.replace(e.of) != Some(e.of) {
            let s = e.of.setting();
            let _ = writeln!(out, "{}: {}", s.id, s.name);
        }
        let _ = writeln!(
            out,
            "  {:<22}{}, of {}\n      {}",
            e.id,
            e.say(best[e.knob]),
            e.range(),
            e.hint
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_makes_sense() {
        for (i, e) in KNOBS.iter().enumerate() {
            assert_eq!(e.knob as usize, i);
            assert!(KNOBS[..i].iter().all(|o| o.id != e.id), "two are {}", e.id);
            assert_eq!(Knob::find(e.id), Some(e.knob));
            assert!(What::find(e.id).is_none(), "{} is a setting too", e.id);
            assert!(!e.name.is_empty() && !e.hint.is_empty() && !e.hint.contains('\n'));
            let choices = e.of.setting().choices.len();
            assert!((1..=choices).contains(&e.at.len()), "{}", e.id);
            for v in e.at {
                assert_eq!(e.sound(*v), Some(*v), "{} cannot be {v}", e.id);
                if let Kind::Amount(least, _, step, _) = e.kind {
                    let steps = f64::from(v - least) / f64::from(step);
                    let off = (steps - steps.round()).abs();
                    assert!(off < 1e-3, "{}: no slider can say {v}", e.id);
                }
            }
        }
    }

    #[test]
    fn each_has_somebody_who_asks_for_it() {
        let shaders = [
            include_str!("light.wgsl"),
            include_str!("water.wgsl"),
            include_str!("snow.wgsl"),
            include_str!("bloom.wgsl"),
            include_str!("show.wgsl"),
        ]
        .concat();
        let viewer = [
            include_str!("viewer.rs"),
            include_str!("render.rs"),
            include_str!("settings.rs"),
        ]
        .concat();
        for e in KNOBS {
            let there = shaders.contains(&format!(".k.{}", e.id.replace('-', "_")));
            let here = viewer.contains(&format!("Knob::{:?}]", e.knob))
                || ["choice", "over", "knob"]
                    .map(|f| format!("{f}(Knob::{:?})", e.knob))
                    .iter()
                    .any(|w| viewer.contains(w));
            assert!(there || here, "nobody asks for {}", e.id);
        }
    }

    #[test]
    fn values_are_what_they_are_said_to_be() {
        for e in KNOBS {
            let mut some = e.at.to_vec();
            match e.kind {
                Kind::Choice(names) => some.extend((0..names.len()).map(|i| i as f32)),
                Kind::Amount(least, most, step, _) => {
                    let many = ((most - least) / step).round() as i32;
                    let to = |i| (f64::from(least) + f64::from(step) * f64::from(i)) as f32;
                    some.extend(
                        (0..=many).map(|i| ((to(i) * 1e3).round() / 1e3).clamp(least, most)),
                    );
                }
            }
            for v in some {
                assert_eq!(e.read(&e.say(v)), Ok(v), "{} {}", e.id, e.say(v));
            }
        }
        let strong = Knob::LampStrength.entry();
        assert_eq!(strong.read("40%"), strong.read(" 0.4 "));
        assert_eq!(strong.read("9000%"), Ok(2.0));
        assert_eq!(strong.read("-1"), Ok(0.0));
        assert_eq!(Knob::FineWidth.entry().read("5px"), Ok(5.0));
        assert_eq!(Knob::LampShadowOf.entry().read("Still things"), Ok(2.0));
        for bad in [
            "", "much", "NaN", "inf", "%", "1e99999", "1 2", "2 px", "٣", "0x10", "--1",
        ] {
            assert!(strong.read(bad).is_err(), "{bad}");
        }
    }
}
