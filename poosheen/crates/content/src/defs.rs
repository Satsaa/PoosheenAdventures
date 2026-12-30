//! The kinds of entries that several parts of the program share.

use crate::storeys::Climb;
use crate::{Kind, Make, Model, Ref, Tag, Wanted};
use serde::Deserialize;

/// Something the player can do: cut, lift, float, light the dark. Items grant them, obstacles need them.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Ability {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// How it moves the player, for the ones that do.
    #[serde(default)]
    pub moves: Vec<Ref<Move>>,
    /// Works from afar, along a straight line this many tiles long. Without it one stands beside.
    #[serde(default)]
    pub aim: Option<f32>,
    /// Things carried can be thrown up to this many tiles.
    #[serde(default)]
    pub throws: Option<f32>,
    /// How heavy the player can choose to be with it. See [`Trigger::Weight`].
    #[serde(default)]
    pub body: Option<u8>,
}
impl Kind for Ability {
    const FOLDER: &'static str = "abilities";
}

/// A way across that is not walking. One reach function serves planning, puzzles and later play, so
/// what the generator proves is what the player can do.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub name: String,
    pub reach: Reach,
    /// Tiers it can climb, and the share of the range left for each tier climbed.
    #[serde(default)]
    pub climbs: u8,
    #[serde(default = "one")]
    pub climb_range: f32,
    /// Where it starts: tags of things. Empty for anywhere the player stands.
    #[serde(default)]
    pub from: Vec<Wanted>,
    /// Where it may end: tags of things. Empty for any free floor.
    #[serde(default)]
    pub to: Vec<Wanted>,
    /// Passes over void and liquid, and is stopped by walls.
    #[serde(default)]
    pub flies: bool,
}
impl Kind for Move {
    const FOLDER: &'static str = "moves";
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// Any bearing, exactly this far.
    Ring(f32),
    /// Any bearing, up to this far.
    Disc(f32),
    /// Straight north, east, south or west, up to this far.
    Cross(f32),
    /// Over liquid, for as long as it lasts.
    Swim,
}

/// What must hold for a way to open.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Need {
    Can(Ref<Ability>),
    /// Using a thing with this tag: gone for good or found again, as its [`Uses`] say.
    Spend(Wanted),
    /// Only at this time.
    During(Hour),
    /// The mechanisms wired to it say so.
    Signal,
    All(Vec<Self>),
    Any(Vec<Self>),
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hour {
    Day,
    Night,
}

/// Colors of one substance from deepest shadow to highlight. Five to seven steps. Shadows lean toward
/// purple and lights toward yellow rather than to black and white.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Ramp {
    /// `0xRRGGBB`, dark to light. The middle one is the substance in plain daylight.
    pub steps: Vec<u32>,
    /// The line drawn around it.
    pub ink: u32,
}
impl Kind for Ramp {
    const FOLDER: &'static str = "ramps";
    fn problems(&self, out: &mut Vec<String>) {
        if !(3..=9).contains(&self.steps.len()) {
            out.push("a ramp has 3 to 9 steps".into());
        }
        let light = |c: u32| 299 * (c >> 16 & 255) + 587 * (c >> 8 & 255) + 114 * (c & 255);
        if self.steps.windows(2).any(|w| light(w[0]) >= light(w[1])) {
            out.push("steps must go from dark to light".into());
        }
    }
}

/// One of the signs by which things that must be set in an order are told apart, the same on a flame, a bell and
/// the plaque that shows them. Which is which number is their place by name; past the last it begins again.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    pub ramp: Ref<Ramp>,
    /// Solids that make its shape, by which it is known without its color: upright, looking south, from -1
    /// to 1 in x and z. Their skin and bone are those of the model that shows it.
    pub shape: Vec<crate::model::Part>,
}
impl Kind for Sign {
    const FOLDER: &'static str = "signs";
    fn problems(&self, out: &mut Vec<String>) {
        if self.shape.is_empty() {
            out.push("a sign needs a shape, to be known without its color".into());
        }
    }
}

/// What ground, walls and liquids are made of. How it is drawn is [`Look`], built from general patterns.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    pub ramp: Ref<Ramp>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub ground: Look,
    /// Its cliffs and walls. Without one it cannot be raised.
    #[serde(default)]
    pub wall: Option<Look>,
    /// How it ends over a cliff. Left out, it breaks off in thin plates.
    #[serde(default)]
    pub brow: Option<Brow>,
    /// Which of two materials grows over the other where they meet. Higher covers lower.
    pub covers: i16,
    /// How far, in tiles, the edge wanders where it covers, 0 for laid stone. The tile corners stay put.
    #[serde(default)]
    pub ragged: f32,
    #[serde(default)]
    pub liquid: Option<Liquid>,
    /// Weight for wet reflections, 0 to 1.
    #[serde(default)]
    pub shine: f32,
    #[serde(default)]
    pub glow: f32,
    /// How high, in tiles, its bank stands over liquid beside it. 0 for a beach that runs out into it.
    #[serde(default = "bank")]
    pub bank: f32,
    /// How readily rain stands on it, 0 to 1. 0 for what lets it through.
    #[serde(default = "puddles")]
    pub puddles: f32,
    /// How well fallen snow stays on it: 1 for most, less where many tread or stones are warm, 0 for none. Of a
    /// liquid, how readily it freezes over along its shore. On what glows it never stays.
    #[serde(default = "one")]
    pub snow: f32,
    /// What it has along its edge where another ground grows over it. Makes a path of a patch.
    #[serde(default)]
    pub verge: Option<Verge>,
    /// Joinery on the walls of rooms made of it. Houses have their own, see [`Shell`].
    #[serde(default)]
    pub dress: Option<Dress>,
    /// Tags of grounds it passes into bit by bit: no line is drawn between the two, and scraps and tufts of each lie
    /// in the other. Said by one of the two it holds for both.
    #[serde(default)]
    pub passes: Vec<Wanted>,
    /// Other ground that shows in its midst, and how many patches of that to a tile. Only what it passes into.
    #[serde(default)]
    pub bares: Vec<(Ref<Material>, f32)>,
    /// What becomes of it where a way is walked through the wild.
    #[serde(default)]
    pub treads: Option<Ref<Material>>,
    /// The pieces it is laid in on a sloping roof. Left out, they follow from the first pattern of its ground.
    #[serde(default)]
    pub cover: Option<Cover>,
}

/// Solid pieces on a roof, in tiles.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    pub form: CoverForm,
    /// How wide a piece is, how much of its length is seen, and how thick it is. Where that leaves too few pixels to
    /// tell its shape, as on slopes seen from the side, pieces are laid larger.
    pub w: f32,
    pub h: f32,
    pub thick: f32,
    /// How many are chipped or narrow, 0 to 1. More than 0.3 are not laid in any order.
    #[serde(default)]
    pub uneven: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverForm {
    /// Flat with a round end.
    Round,
    Square,
    /// Half a pipe.
    Barrel,
    /// Bundles, cut to different lengths.
    Straw,
    /// No pieces: moss, grass or snow in soft lumps.
    Turf,
}
impl Material {
    /// Loose soil, sand and soft turf, including the moss on floating islands.
    pub fn growable(&self) -> bool {
        self.liquid.is_none()
            && self
                .tags
                .iter()
                .any(|t| matches!(t.0.as_str(), "soft" | "sand" | "soil"))
            && !self
                .tags
                .iter()
                .any(|t| matches!(t.0.as_str(), "hard" | "laid" | "built"))
    }

    /// The floating islands have no earth beneath their moss.
    pub fn burrowable(&self) -> bool {
        self.growable()
            && !self
                .tags
                .iter()
                .any(|t| matches!(t.0.as_str(), "aloft" | "sky"))
    }

    /// Whether walls of it were made by somebody, in courses, boards or plaster, rather than grown as rock.
    pub fn laid(&self) -> bool {
        let first = self.wall.as_ref().unwrap_or(&self.ground).layers.first();
        self.tags.iter().any(|t| t.0 == "built")
            || first.is_some_and(|l| {
                matches!(l.pattern, Pattern::Slabs { .. } | Pattern::Planks { .. })
            })
    }

    /// Whether two grounds have no edge between them.
    pub fn passes_into(&self, other: &Self) -> bool {
        let says = |a: &Self, b: &Self| a.passes.iter().any(|w| b.tags.iter().any(|t| t.0 == w.0));
        says(self, other) || says(other, self)
    }
}

impl crate::Content {
    /// A tunnel needs level ground through the whole tile, including the edge of a path.
    pub fn burrowable(&self, tile: &core_::Tile) -> bool {
        tile.cells.iter().all(|c| {
            c.form == core_::Form::Floor
                && c.level == tile.cells[0].level
                && usize::from(c.material) < self.materials.len()
                && self.materials[Ref::new(c.material)].burrowable()
        })
    }
}

/// What the joiner put on a wall. Heights and widths are in tiles.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Dress {
    /// Of its beams, posts and rails.
    pub ramp: Ref<Ramp>,
    /// A board along the foot.
    #[serde(default)]
    pub foot: f32,
    /// A beam under the ceiling.
    #[serde(default)]
    pub beam: f32,
    /// A post every so many tiles, and how wide it is.
    #[serde(default)]
    pub posts: Option<(u8, f32)>,
    /// Upright boards of this color up to a height, with a rail on them.
    #[serde(default)]
    pub panels: Option<(Ref<Ramp>, f32)>,
    /// A painted row of small diamonds at a height.
    #[serde(default)]
    pub painted: Option<(Ref<Ramp>, f32)>,
    /// What stands around the ways through it, on every side a wall can look. Left out, any archway does.
    #[serde(default)]
    pub doorway: Option<Ref<Thing>>,
}
const fn puddles() -> f32 {
    0.5
}
impl Layer {
    /// Single things that lie or grow about, rather than the surface itself.
    pub fn loose(&self, on_liquid: bool) -> bool {
        match self.pattern {
            Pattern::Tufts { .. } | Pattern::Boulders { .. } | Pattern::Flowers { .. } => true,
            Pattern::Leaves { .. } | Pattern::Bubbles { .. } => true,
            Pattern::Pebbles { .. } => self.cover < 1.0,
            Pattern::Ripples { .. } => self.stirs > 0 || !on_liquid,
            Pattern::Mottle { .. } => self.stirs > 0 || on_liquid,
            Pattern::Cracks { .. } => !on_liquid,
            _ => false,
        }
    }

    /// Whether it is in the surface of dry ground rather than on it: cracks, lines of the wind, patches that stir. Loose
    /// all the same, or it would come back after a few tiles.
    pub fn inlaid(&self) -> bool {
        match self.pattern {
            Pattern::Cracks { .. } | Pattern::Mottle { .. } => true,
            Pattern::Ripples { .. } => self.stirs == 0,
            _ => false,
        }
    }

    /// Whether it lies on water, hides that, and gathers where nothing drives it away.
    pub fn floats(&self) -> bool {
        matches!(self.pattern, Pattern::Leaves { .. })
    }
}
impl Kind for Material {
    const FOLDER: &'static str = "materials";

    fn problems(&self, out: &mut Vec<String>) {
        if self.bares.iter().any(|b| !(0.0..=1.0).contains(&b.1)) {
            out.push("`bares` has 0 to 1 patches to a tile".into());
        }
        if self.liquid.is_some() && !(self.passes.is_empty() && self.bares.is_empty()) {
            out.push("only dry ground passes into other ground".into());
        }
        let layers = &self.ground.layers;
        let walls = self.wall.iter().flat_map(|w| &w.layers);
        if walls
            .clone()
            .any(|l| matches!(l.pattern, Pattern::Inlay { .. }))
        {
            out.push("only a ground has an `Inlay`: a wall has `dress`".into());
        }
        if walls.chain(layers).any(|l| !(0.0..=1.0).contains(&l.glow)) {
            out.push("a layer's `glow` goes from 0 to 1".into());
        }
        if self.liquid.is_some() {
            let plain = |l: &Layer| matches!(l.pattern, Pattern::Flat);
            if !layers.first().is_some_and(plain) || !layers[1..].iter().all(|l| l.loose(true)) {
                out.push("a liquid is `Flat`, with loose things on it".into());
            }
        } else if layers
            .iter()
            .any(|l| l.floats() || l.stirs > 0 && matches!(l.pattern, Pattern::Ripples { .. }))
        {
            out.push("only a liquid has leaves afloat or ripples that stir".into());
        }
        if let Some((size, steps)) = self.liquid.and_then(|l| l.murk)
            && !(size >= 1.0 && (0.0..=3.0).contains(&steps))
        {
            out.push("`murk` is a tile wide or more and 0 to 3 steps dark".into());
        }
        if !(0.0..=1.5).contains(&self.snow) {
            out.push("`snow` goes from 0 to 1.5".into());
        }
        if self.ground.form.is_some() {
            out.push("only a wall has a `form`".into());
        }
        if let Some(form) = self.wall.as_ref().and_then(|w| w.form.as_ref()) {
            if self.laid() {
                out.push("a wall that somebody built has no `form`".into());
            }
            let sizes = match form {
                Form::Slabs { w, h } | Form::Boulders { w, h } => vec![*w, *h],
                Form::Columns { w } => vec![*w],
                Form::Beds { h, .. } => vec![*h],
            };
            if sizes.iter().any(|s| !(0.1..=1.0).contains(s)) {
                out.push("the bodies of a wall are 0.1 to 1 tile large".into());
            }
            if let Form::Beds {
                of,
                ledge,
                lumps,
                gullies,
                ..
            } = form
            {
                if of.is_empty() {
                    out.push("beds are of something".into());
                }
                // More would reach over the ground beside it.
                if ledge + lumps > 0.35 || *gullies > 0.3 {
                    out.push("beds stand out 0.35 tiles at most, gullies cut in 0.3".into());
                }
            }
        }
        if let Some(b) = self.brow
            && !((0.04..=0.3).contains(&b.thick)
                && (0.15..=0.5).contains(&b.clump)
                && (0.0..=0.3).contains(&b.over)
                && (0.0..=0.3).contains(&b.blades))
        {
            out.push(
                "a brow is 0.04 to 0.3 thick in clumps of 0.15 to 0.5, and hangs over 0.3 at most"
                    .into(),
            );
        }
        let Some(d) = self.dress else { return };
        if !self.laid() {
            out.push("only a wall that somebody built has joinery on it".into());
        }
        if d.posts.is_some_and(|p| ![1, 2, 4, 8].contains(&p.0)) {
            out.push(
                "posts stand 1, 2, 4 or 8 tiles apart, so that they go on without a seam".into(),
            );
        }
        let highs = [
            Some(d.foot),
            Some(d.beam),
            d.panels.map(|p| p.1),
            d.painted.map(|p| p.1),
        ];
        if highs
            .into_iter()
            .flatten()
            .any(|h| !(0.0..=0.9).contains(&h))
        {
            out.push("a wall is a tile high, and its joinery less".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Verge {
    pub build: Edging,
    /// In tiles.
    pub wide: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edging {
    /// Loose and dark, where few step.
    Trodden,
    /// Stones set on edge.
    Kerb,
    /// A beam laid along it.
    Beam,
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Liquid {
    /// Tiles per second downstream.
    pub speed: f32,
    #[serde(default)]
    pub swimmable: bool,
    /// Foam, froth and the bright line along the shore. Without one the liquid is too thick to foam and
    /// gets a plain edge of its own ramp.
    #[serde(default)]
    pub foam: Option<Ref<Ramp>>,
    /// Steps down the ramp for each tile of depth after the first.
    #[serde(default = "darkens")]
    pub darkens: f32,
    /// Drifts of mud in it, off its banks: how wide they are, in tiles, and how many steps darker. They lie as the map
    /// says and never come back.
    #[serde(default)]
    pub murk: Option<(f32, f32)>,
    /// The ramp of a film that lies on it in ragged patches, most of all in corners where nothing stirs it. The light
    /// draws it by the place in the world, so it never comes back either.
    #[serde(default)]
    pub scum: Option<Ref<Ramp>>,
}

/// A surface as layers of patterns, first at the bottom.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub layers: Vec<Layer>,
    /// What a wall that nobody built has grown from. Left out, it is broken stones as large as its first pattern.
    #[serde(default)]
    pub form: Option<Form>,
}

/// The bodies a natural wall is made of. Sizes are in tiles; a wall is one high.
#[derive(Deserialize, Debug, Clone)]
pub enum Form {
    /// Flat stones lying on one another in even layers.
    Slabs { w: f32, h: f32 },
    /// Worn round.
    Boulders { w: f32, h: f32 },
    /// Six-sided pillars, side by side.
    Columns { w: f32 },
    /// One body in beds that lie on one another: soil, clay, mud, sand or sandstone.
    Beds {
        /// What the beds are of. Each takes one of them by chance.
        of: Vec<Ref<Ramp>>,
        /// How thick a bed is.
        h: f32,
        /// How far hard beds stand out over soft ones.
        #[serde(default)]
        ledge: f32,
        /// How lumpy the face is.
        #[serde(default)]
        lumps: f32,
        /// How deep water has cut into it on its way down.
        #[serde(default)]
        gullies: f32,
        /// Stones that stick in it, and how many of all places have one.
        #[serde(default)]
        stones: Option<(Ref<Ramp>, f32)>,
        /// Roots that come out under its top, and how many of all places have one.
        #[serde(default)]
        roots: Option<(Ref<Ramp>, f32)>,
    },
}

/// The edge of a ground over a drop: bodies of it that roll over and hang down. Sizes are in tiles.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Brow {
    /// How thick it lies.
    pub thick: f32,
    /// How far it reaches out where it reaches farthest.
    pub over: f32,
    /// How wide one of its bodies is.
    pub clump: f32,
    /// Broken plates instead of round cushions.
    #[serde(default)]
    pub hard: bool,
    /// How long the blades are that hang from it.
    #[serde(default)]
    pub blades: f32,
    /// What shows under it, and what hangs out of that.
    #[serde(default)]
    pub under: Option<Ref<Ramp>>,
    #[serde(default)]
    pub roots: Option<Ref<Ramp>>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub pattern: Pattern,
    /// Another substance for this layer.
    #[serde(default)]
    pub ramp: Option<Ref<Ramp>>,
    /// Shift along the ramp.
    #[serde(default)]
    pub shade: f32,
    /// How far it stands out, in tiles. Feeds the normals.
    #[serde(default)]
    pub relief: f32,
    /// Share of the surface it covers.
    #[serde(default = "one")]
    pub cover: f32,
    /// Moves on its own: sways, drifts or shimmers this many times per loop. 0 stands still.
    #[serde(default)]
    pub stirs: u8,
    /// How much it shines by itself, 0 to 1.
    #[serde(default)]
    pub glow: f32,
}

/// General patterns. Sizes are in tiles. On walls and roofs all of them repeat without a seam. Ground never repeats: what
/// is fitted together there has no piece longer than a tile and is chosen by chance for each corner of the map's tiles,
/// and cracks, ripples and all that lies about are strewn. `Strata` and `Thatch` are not for grounds.
#[derive(Deserialize, Debug, Clone, Copy)]
pub enum Pattern {
    Flat,
    Mottle {
        size: f32,
    },
    Tufts {
        size: f32,
        lean: f32,
    },
    Pebbles {
        size: f32,
    },
    Slabs {
        w: f32,
        h: f32,
        gap: f32,
        stagger: f32,
    },
    /// What is set into slabs of this size, laid as those of a layer below: in as many of them as the layer covers, and
    /// each all of it or nothing.
    Inlay {
        w: f32,
        h: f32,
        stagger: f32,
        what: Inlay,
    },
    Planks {
        w: f32,
        length: f32,
    },
    /// Ploughed earth: ridges from west to east, this far from one to the next, with a crest through the middle of
    /// each tile if that divides one.
    Furrows {
        w: f32,
    },
    Strata {
        size: f32,
        wobble: f32,
    },
    Cracks {
        size: f32,
    },
    Ripples {
        size: f32,
    },
    Crystals {
        size: f32,
    },
    /// Tiles or shingles that hang over each other in rows, each round at its lower edge.
    Scales {
        w: f32,
        h: f32,
    },
    /// Straw laid down a roof in thick courses of this height.
    Thatch {
        h: f32,
    },
    /// Rough blocks fitted to each other, as in a cliff.
    Crags {
        w: f32,
        h: f32,
    },
    /// Blossoms on short stalks, which take the color of the ground.
    Flowers {
        size: f32,
    },
    /// Single rocks. In a liquid they stand out of it, with foam around them.
    Boulders {
        size: f32,
    },
    /// Rafts of small leaves on a liquid. They gather along banks, in corners and about what stands there.
    Leaves {
        size: f32,
    },
    /// Gas that comes up here and there.
    Bubbles {
        size: f32,
    },
}

/// Sizes are in tiles, and `from` is how far it keeps off the sides of its slab.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Inlay {
    /// Round heads in the four corners.
    Studs { size: f32, from: f32 },
    /// A line along all four sides.
    Rim { wide: f32, from: f32 },
    /// A round plate in the middle.
    Boss { size: f32 },
    /// A sign of a few strokes in the middle, another in every slab.
    Rune { size: f32 },
}

/// Something that reaches across a gap or up a wall, put together for any length, width and direction.
/// Sizes are in tiles.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub name: String,
    pub deck: Deck,
    #[serde(default)]
    pub rails: Option<Rails>,
    /// What carries it from below.
    #[serde(default)]
    pub support: Option<Support>,
    /// How far the middle hangs down, per tile of length, and at most.
    #[serde(default)]
    pub sag: (f32, f32),
    /// How far the deck climbs above its ends, and over how many tiles it does so.
    #[serde(default)]
    pub rise: (f32, f32),
    /// How high the middle stands above the ends, per tile of length, and at most: one gentle swell from bank to bank.
    #[serde(default)]
    pub bow: (f32, f32),
    /// What it rests on at the banks.
    #[serde(default)]
    pub ends: Option<Ends>,
    /// Ends in the open instead of at another bank, as a dock does.
    #[serde(default)]
    pub open: bool,
}
impl Kind for Span {
    const FOLDER: &'static str = "spans";
    fn problems(&self, out: &mut Vec<String>) {
        if self.rise.0 != 0.0 && !(0.0..=2.5).contains(&self.rise.1) {
            out.push("a deck climbs over 0 to 2.5 tiles".into());
        }
        // Three times the middle's height per tile is its steepest, and one still walks there.
        if !(0.0..=0.15).contains(&self.bow.0) || self.bow.1 < 0.0 {
            out.push("a deck bows 0 to 0.15 for each tile".into());
        }
        if let Build::Setts { row, stone } = self.deck.build
            && (row < 0.1 || stone < 0.1)
        {
            out.push("stones are a tenth of a tile or more".into());
        }
        if self.support.is_some_and(|s| s.every() == 0) {
            out.push("supports stand 1 tile apart or more".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    /// Without one it takes the material of the wall it climbs.
    #[serde(default)]
    pub material: Option<Ref<Material>>,
    pub build: Build,
    #[serde(default = "thick")]
    pub thick: f32,
    /// How unevenly it is made or worn, 0 to 1.
    #[serde(default)]
    pub uneven: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Build {
    /// Boards laid across, this many to a tile, `gap` of each left open.
    Boards { per_tile: u8, gap: f32 },
    /// Trunks laid along, this many to a tile of width.
    Logs { per_tile: u8 },
    /// Stones laid across in rows on one body: a row takes this much of the way, a stone about this much of its width.
    /// Each lies level, so a deck that climbs does so stone by stone.
    Setts { row: f32, stone: f32 },
    /// One body.
    Solid,
    /// Steps up a wall, this many to two tiles of it on the screen. A lower wall has fewer, not lower ones.
    Steps { per_tier: u8 },
    /// Rungs of a ladder, counted in the same way.
    Rungs { per_tier: u8 },
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Rails {
    #[serde(default)]
    pub material: Option<Ref<Material>>,
    pub build: Rail,
    pub height: f32,
    #[serde(default = "thick")]
    pub thick: f32,
    /// Posts to a tile, and how much taller than the rail they are.
    #[serde(default)]
    pub posts: (u8, f32),
    /// Share of the height the rail in front has. It stands between us and the deck, so it is kept low.
    #[serde(default = "half")]
    pub near: f32,
    /// How long the stones of a low wall are.
    #[serde(default = "half")]
    pub stone: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rail {
    /// Hangs between its posts.
    Rope,
    /// Straight beams above each other.
    Beams(u8),
    /// A low wall. On a bridge it stands outside the way, built of single stones.
    Parapet,
}

#[derive(Deserialize, Debug, Clone, Copy)]
pub enum Support {
    /// Pairs of piles, this many tiles apart, `down` below the banks.
    Piles {
        every: u8,
        size: f32,
        down: f32,
        material: Ref<Material>,
    },
    /// Arches this wide between piers, `down` below the banks.
    Arches { every: u8, down: f32 },
}

impl Support {
    pub const fn every(self) -> u8 {
        match self {
            Self::Piles { every, .. } | Self::Arches { every, .. } => every,
        }
    }
}

/// What is at the banks: a block or a post at each corner, a bed for the deck to lie in, or both.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Ends {
    #[serde(default)]
    pub material: Option<Ref<Material>>,
    /// 0 for no blocks.
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub height: f32,
    /// Loose ground heaped where the deck comes to rest.
    #[serde(default)]
    pub bed: Option<Ref<Material>>,
    /// A sill across the whole width, joining the two.
    #[serde(default)]
    pub sill: bool,
}

/// A way to build houses: walls and a roof for any footprint and height. Where there is a choice, the family
/// of a building makes it, so a town has habits. Sizes are in tiles.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub walls: Vec<(Ref<Material>, f32)>,
    /// Walls of the floors above the first, if they are others.
    #[serde(default)]
    pub upper: Vec<(Ref<Material>, f32)>,
    /// What the walls stand on, and how high it is.
    #[serde(default)]
    pub plinth: Option<(Ref<Material>, f32)>,
    /// Beams that show in the walls of the upper floors, or of all.
    #[serde(default)]
    pub frame: Option<Frame>,
    /// What joins the floors within, by weight: a ladder in a hut, stairs in a manor. As the place says where empty.
    #[serde(default)]
    pub climbs: Vec<(Climb, f32)>,
    /// Height of a floor.
    #[serde(default = "storey")]
    pub storey: f32,
    pub roof: Roof,
    /// Color of window frames, gable boards and other woodwork.
    pub trim: Vec<(Ref<Ramp>, f32)>,
    #[serde(default)]
    pub windows: Option<Windows>,
    pub door: DoorLook,
    /// Of what, and how likely.
    #[serde(default)]
    pub chimney: Option<(Ref<Material>, f32)>,
    /// Cloths over the door or the shop window, and how likely one hangs there.
    #[serde(default)]
    pub awning: Option<Awning>,
    /// How likely a sign hangs beside the door.
    #[serde(default)]
    pub sign: f32,
    #[serde(default)]
    pub towers: Option<Towers>,
    /// Footprints it asks for, whatever the building is for: a round house is not built on an L.
    #[serde(default)]
    pub plans: Vec<(crate::settle::Plan, f32)>,
    /// Leaves that climb the walls: their color, and how likely a building has them.
    #[serde(default)]
    pub climbers: Vec<(Ref<Ramp>, f32)>,
    /// How much of it is lit all night, whoever sleeps there, 0 to 1: an inn waits for guests.
    #[serde(default)]
    pub night: f32,
}
impl Kind for Shell {
    const FOLDER: &'static str = "shells";
    fn problems(&self, out: &mut Vec<String>) {
        if self.walls.is_empty() || self.trim.is_empty() || self.roof.forms.is_empty() {
            out.push("a shell needs walls, trim and a roof form".into());
        }
        if self.roof.materials.is_empty() {
            out.push("a roof needs a material".into());
        }
        if !(0.8..=3.0).contains(&self.storey) {
            out.push("a floor is 0.8 to 3 tiles high".into());
        }
        if !(0.2..=1.2).contains(&self.roof.pitch) {
            out.push("a roof rises 0.2 to 1.2 tiles a tile".into());
        }
        if self.roof.lines.is_empty() {
            out.push("a roof needs a line".into());
        }
        if !(0.0..=1.0).contains(&self.night) {
            out.push("0 to 1 of a building is lit at night".into());
        }
        if !(0.0..=0.4).contains(&self.roof.sag) {
            out.push("a roof sags by 0 to 0.4 of its height".into());
        }
        if let Some(t) = &self.roof.top
            && (t.cloths.is_empty() || !(0.0..=1.0).contains(&t.share))
        {
            out.push("a level roof needs cloths, and a share of 0 to 1".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub material: Ref<Material>,
    /// How likely a bay without a window has a brace across it.
    #[serde(default = "half")]
    pub braces: f32,
    #[serde(default)]
    pub ground_too: bool,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Roof {
    pub forms: Vec<(RoofForm, f32)>,
    pub materials: Vec<(Ref<Material>, f32)>,
    /// Tiles it rises for each tile inward.
    #[serde(default = "pitch")]
    pub pitch: f32,
    #[serde(default = "overhang")]
    pub overhang: f32,
    /// How its slopes run from the eaves to the ridge. A town mostly keeps to one of these.
    #[serde(default = "straight")]
    pub lines: Vec<(RoofLine, f32)>,
    /// How far the middle of the ridge has sunk, as a share of the roof's height. Each building has more or less.
    #[serde(default)]
    pub sag: f32,
    /// How likely a bay of a slope to the south has a window of its own in it.
    #[serde(default)]
    pub dormers: f32,
    /// What it was mended with or what grows on it, and the share of the roof that takes.
    #[serde(default)]
    pub patches: Vec<(Ref<Material>, f32)>,
    /// What is on it where it is level.
    #[serde(default)]
    pub top: Option<Top>,
}

/// Life on a level roof.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Top {
    /// A raised walk along the low wall, and how wide it is, where the roof is large enough.
    #[serde(default)]
    pub walk: Option<(Ref<Material>, f32)>,
    /// The way up. Every roof with room has one of these.
    #[serde(default)]
    pub ways: Vec<(Fixture, f32)>,
    #[serde(default)]
    pub things: Vec<(Fixture, f32)>,
    /// How likely a tile of free roof has one of them, so that large roofs have more.
    #[serde(default)]
    pub share: f32,
    pub wood: Ref<Ramp>,
    pub clay: Ref<Ramp>,
    pub leaf: Ref<Ramp>,
    pub cloths: Vec<(Ref<Ramp>, f32)>,
}

/// Something that stands on a level roof.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixture {
    /// A small house over a stair, with a door to the south.
    StairHead,
    Trapdoor,
    /// A cloth on four posts.
    Canopy,
    Crates,
    Jars,
    Rug,
    /// A box with something green in it.
    Planter,
}

fn straight() -> Vec<(RoofLine, f32)> {
    vec![(RoofLine::Straight, 1.0)]
}

/// The outline of a slope.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoofLine {
    Straight,
    /// Steep below and shallow above, with room for another floor.
    Broken,
    /// Shallow at the eaves and ever steeper, as a hat.
    Hat,
    /// Steep at the eaves and level on top, as a loaf.
    Round,
}
impl RoofLine {
    /// The share of its height a roof has at a share of the way from wall to ridge, and how steeply it rises there.
    pub fn at(self, t: f32) -> (f32, f32) {
        // Below the eaves it goes on as it began.
        let t0 = t.clamp(0.0, 1.0);
        let (y, by) = match self {
            Self::Straight => (t0, 1.0),
            Self::Broken if t0 < 0.45 => (1.6 * t0, 1.6),
            Self::Broken => (0.72 + (t0 - 0.45) * 0.28 / 0.55, 0.28 / 0.55),
            Self::Hat => (0.4 * t0 + 0.6 * t0 * t0, 0.4 + 1.2 * t0),
            Self::Round => (t0 * (2.0 - t0), 2.0 * (1.0 - t0)),
        };
        // An overhang is level enough on every roof for the wall below to be seen.
        (y + t.min(0.0) * by.min(1.0), by.max(0.05))
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum RoofForm {
    /// Two slopes to a ridge along the longer way, with upright ends.
    Gable,
    /// A slope from every side.
    Hip,
    /// Level, inside a low wall that may have crenels.
    Flat { parapet: f32, crenels: bool },
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Windows {
    pub size: (f32, f32),
    pub head: Head,
    pub glass: Ref<Ramp>,
    /// Bars across it: upright and level.
    #[serde(default)]
    pub bars: (u8, u8),
    /// Share of the bays that have one.
    #[serde(default = "most")]
    pub share: f32,
    /// Colors of shutters. Empty for none.
    #[serde(default)]
    pub shutters: Vec<(Ref<Ramp>, f32)>,
    /// Colors of what grows in boxes below, and how likely there is one.
    #[serde(default)]
    pub boxes: Vec<(Ref<Ramp>, f32)>,
    /// Color of the leaves in them.
    #[serde(default)]
    pub leaf: Option<Ref<Ramp>>,
    /// Panes that shine in the dark while somebody is up behind them.
    #[serde(default)]
    pub lit: Option<Lit>,
}

/// Windows that shine at night.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Lit {
    pub ramp: Ref<Ramp>,
    /// Share of a building's windows when all who live there are up. Each has more or fewer.
    #[serde(default = "half")]
    pub share: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Head {
    Square,
    Arched,
    /// A circle. A door is one that the ground cuts off.
    Round,
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct DoorLook {
    pub ramp: Ref<Ramp>,
    pub knob: Ref<Ramp>,
    pub head: Head,
    #[serde(default = "door")]
    pub size: (f32, f32),
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Awning {
    pub cloths: Vec<(Ref<Ramp>, f32)>,
    pub likely: f32,
    /// Tiles along the wall.
    pub wide: u8,
}

/// Towers at the corners of large buildings.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Towers {
    /// Share of the corners that have one.
    pub share: f32,
    /// Tiles along their sides.
    pub wide: u8,
    /// How much taller than the walls.
    pub over: f32,
    pub roof: RoofForm,
    /// What covers them. Empty for the same as the building.
    #[serde(default)]
    pub materials: Vec<(Ref<Material>, f32)>,
}

/// A sort of country. Terrain is weighed by it, and things live in it by its tags.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Biome {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Customs of settlements in or close to this country, even across a border.
    #[serde(default)]
    pub neighbours: Vec<Tag>,
    /// Ground, with weights. The first is what one knows it by and lies all over; each other has patches in it.
    pub ground: Vec<(Ref<Material>, f32)>,
    pub cliff: Ref<Material>,
    /// What its lakes and ponds are filled with. Water when not given.
    #[serde(default)]
    pub water: Option<Ref<Material>>,
    /// What plants and stones look like here: each ramp becomes another on their `local` skins, so that one rock is
    /// red in the badlands and under snow in the tundra.
    #[serde(default)]
    pub dyes: Vec<(Ref<Ramp>, Ref<Ramp>)>,
    /// The color its light takes on, at any hour: `0xRRGGBB`, white for none.
    #[serde(default = "white")]
    pub tint: u32,
    /// What drifts in its air, whatever the weather. 1 is the particle's own density.
    #[serde(default)]
    pub air: Vec<(Ref<crate::Particle>, f32)>,
    /// Where it likes to be: each is -1 (dislikes) to 1 (likes), 0 is no opinion.
    #[serde(default)]
    pub likes: Climate,
    /// What it does to the land, as factors on the world's settings. 1 changes nothing.
    #[serde(default)]
    pub shapes: Shapes,
    /// Weight as a whole country. Zero for a biome found only in parts or in the sky.
    #[serde(default = "one")]
    pub weight: f32,
    /// Tags of countries that may contain one part of this biome, and the chance per such country.
    #[serde(default)]
    pub within: Option<(Vec<Wanted>, f32)>,
    /// Words its places are named with.
    pub words: Vec<String>,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub snow: Snowy,
}
const fn white() -> u32 {
    0xff_ffff
}
impl Kind for Biome {
    const FOLDER: &'static str = "biomes";
    fn problems(&self, out: &mut Vec<String>) {
        if let Some((hosts, chance)) = &self.within
            && (hosts.is_empty() || !(0.0..=1.0).contains(chance))
        {
            out.push("within needs a country tag and a chance from 0 to 1".into());
        }
        if !(0.0..=1.0).contains(&self.snow.lies) || self.snow.keeps <= 0.0 {
            out.push("snow `lies` from 0 to 1 and `keeps` for more than 0 hours".into());
        }
    }
}

/// What a country does with snow.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Snowy {
    /// How much always lies there, 0 to 1, whatever the weather.
    pub lies: f32,
    /// Hours until a full cover that fell there has melted.
    pub keeps: f32,
}
impl Default for Snowy {
    fn default() -> Self {
        Self {
            lies: 0.0,
            keeps: 6.0,
        }
    }
}

/// A sort of subregion.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub names: Vec<String>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub likes: Climate,
    #[serde(default)]
    pub shapes: Shapes,
    #[serde(default = "one")]
    pub weight: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Climate {
    pub warm: f32,
    pub wet: f32,
    pub high: f32,
    pub rough: f32,
    pub shore: f32,
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields, default)]
pub struct Shapes {
    pub hilliness: f32,
    pub water: f32,
    pub rivers: f32,
    pub depth: f32,
    pub size: f32,
    /// How much rivers wind. Slow water in soft ground winds most.
    pub winding: f32,
}
impl Default for Shapes {
    fn default() -> Self {
        Self {
            hilliness: 1.0,
            water: 1.0,
            rivers: 1.0,
            depth: 1.0,
            size: 1.0,
            winding: 1.0,
        }
    }
}

/// Anything that can be put in the world. What it is follows from the parts it has: a chest is a thing
/// that `holds`, a lantern one with a `light` and an `item`, a locked door one with a `gate`, a person one
/// with an `actor`. Any mix works, and nothing asks for a thing by name.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// The plan it was grown from, if it is a species of one.
    #[serde(default)]
    pub nature: Option<Ref<crate::Nature>>,
    /// and what it wears besides: its shape, what has become of it, what is on it.
    #[serde(default)]
    pub guises: Vec<Ref<crate::Guise>>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// How it looks, or several to pick from by weight. Creatures grown by the builder have none.
    #[serde(default)]
    pub models: Vec<(Ref<Model>, f32)>,
    /// How it looks on a wall that looks any way but south, where one sees it from above or from behind. Its front is
    /// where one comes out.
    #[serde(default)]
    pub aside: Option<Ref<Model>>,
    /// What it sends out, tile by tile: the model of a beam. On every tile it crosses it links to where it
    /// comes from and where it goes on, so that a mirror bends it. Drawn after what stands on the tile.
    #[serde(default)]
    pub beam: Option<Ref<Model>>,
    /// Tiles it covers.
    #[serde(default = "single")]
    pub size: (u8, u8),
    /// How far from the middle of its tiles it may stand, in tiles: what nobody set down there keeps to no grid.
    /// Half a tile for what one walks through, less for what is in the way. See [`Self::astray`].
    #[serde(default)]
    pub strays: f32,
    /// What the ground about it is covered with, and how many tiles far: leaves under a tree. Only where that ground
    /// passes into it.
    #[serde(default)]
    pub litter: Option<(Ref<Material>, f32)>,
    /// Whether it blocks walking.
    #[serde(default)]
    pub solid: bool,
    /// Knee-high: it stops feet, but nothing that flies or shines.
    #[serde(default)]
    pub low: bool,
    /// A gate in a fence, a hedge or a wall: whatever joins its own kind goes on to the sides of this as well, so its
    /// model has to reach both edges of its tile.
    #[serde(default)]
    pub flanked: bool,
    /// Whether it is part of the ground, with no line around it. Unsaid, what it is decides: see [`Self::is_ground`].
    #[serde(default)]
    pub ground: Option<bool>,
    #[serde(default)]
    pub stands: Stands,
    /// One sees the outside through it, so it is only set into walls with nothing else of the building behind them.
    #[serde(default)]
    pub looks_out: bool,
    /// Where it is found and how readily, by tags of biomes, parts, themes or events.
    #[serde(default)]
    pub lives: Vec<Lives>,
    /// It stands wherever one of these does as well, so many times as often. So a new prop, bridge or bush is one file,
    /// and no room, street or growth has to name it.
    #[serde(default)]
    pub like: Vec<(Ref<Self>, f32)>,
    /// Where it can live at all, for what grows.
    #[serde(default)]
    pub habitat: Option<Habitat>,
    /// Where it looks at home, whoever put it there.
    #[serde(default)]
    pub fits: Option<Fits>,
    /// What comes with it where it grows or lies by itself: ferns under a tree, splinters round a boulder.
    #[serde(default)]
    pub company: Vec<Company>,
    #[serde(default)]
    pub light: Option<Light>,
    /// Its light instead of that once it is set: a brazier that was lit, a switch that turned red. Where it shows a
    /// sign it has the color of that.
    #[serde(default)]
    pub lit: Option<Light>,
    /// Whether some of it stand mirrored, left for right. Unsaid, all do that can: see [`Self::turns_over`].
    #[serde(default)]
    pub flips: Option<bool>,
    /// The sign of a lord with such words, laid into the floor of its hall.
    #[serde(default)]
    pub emblem: Option<crate::creature::Fit>,
    /// Magic that comes from it.
    #[serde(default)]
    pub aura: Option<crate::Aura>,
    #[serde(default)]
    pub item: Option<Item>,
    /// How much magic it gives back to whoever drinks it, picks it or dips a hand in.
    #[serde(default)]
    pub refills: Option<u8>,
    #[serde(default)]
    pub gate: Option<Gate>,
    /// Can contain an item, or show one.
    #[serde(default)]
    pub holds: Option<crate::Holder>,
    /// Where people can be at it, and what they do there: sit on it, look over what is for sale.
    #[serde(default)]
    pub posts: Vec<Post>,
    /// It stands turned to the nearest thing that gathers seats: a chair to its table, an armchair to the fire. With none
    /// about, its back is to the wall it stands at. Give its model `views: 8`, unless it looks alike from all sides.
    #[serde(default)]
    pub turns: bool,
    /// It has a back to lean on, which hides whoever sits on it when it looks away.
    #[serde(default)]
    pub backed: bool,
    /// How many tiles from it seats still turn to it: 1 at a table, more round a fire.
    #[serde(default)]
    pub gathers: u8,
    /// Items that lie on it to be seen. Its model has the bones they lie on.
    #[serde(default)]
    pub shows: Vec<Shows>,
    #[serde(default)]
    pub mechanism: Option<Mechanism>,
    #[serde(default)]
    pub actor: Option<Actor>,
    /// How it is built, for a thing that stands `Across` or `Up`.
    #[serde(default)]
    pub span: Option<Ref<Span>>,
}
impl Thing {
    /// Whether one with this seed, seen from there, stands mirrored. Half of them do, unless something counts on where
    /// its sides are: a neighbour, a mechanism, who sits on it, what lies on it, or the way it faces.
    pub fn turns_over(&self, model: &Model, facing: core_::Dir8, seed: u64) -> bool {
        let bound = !self.posts.is_empty()
            || !self.shows.is_empty()
            || self.actor.is_some()
            || self.span.is_some()
            || self.beam.is_some()
            || self.gate.is_some()
            || self.mechanism.is_some()
            || self.emblem.is_some();
        let written = !model.runes.is_empty() || model.signs.is_some();
        let sideways = model.views > 1 && !matches!(facing, core_::Dir8::N | core_::Dir8::S);
        self.flips.unwrap_or(!bound)
            && !written
            && !sideways
            && !model.joins()
            && core_::Rng::new(seed).fork("flips").below(2) == 1
    }

    /// Where one with this seed stands, in tiles east and south of the middle of its tiles.
    pub fn astray(&self, seed: u64) -> [f32; 2] {
        if self.strays <= 0.0 {
            return [0.0; 2];
        }
        let mut rng = core_::Rng::new(seed).fork("strays");
        [(); 2].map(|()| self.strays * (rng.unit() as f32 * 2.0 - 1.0))
    }
}
impl Kind for Thing {
    const FOLDER: &'static str = "things";
    fn together(all: &crate::Set<Self>, out: &mut Vec<(String, String)>) {
        // Nothing may count on what it is, and ways stay as they are.
        let plain = |t: &Self| {
            t.gate.is_none()
                && t.mechanism.is_none()
                && t.actor.is_none()
                && t.item.is_none()
                && t.span.is_none()
        };
        for (_, name, t) in all.iter() {
            let Some(fits) = &t.fits else { continue };
            if !plain(t) {
                out.push((name.into(), "only what nobody counts on `fits`".into()));
            }
            for (i, _) in &fits.instead {
                let o = &all[*i];
                let alike = (o.size, o.solid, o.stands) == (t.size, t.solid, t.stands);
                if !alike || !plain(o) || o.fits.is_some() {
                    let why = format!(
                        "{} cannot stand there instead: it has to be as wide, as solid and as plain, and fit anywhere",
                        all.name(*i)
                    );
                    out.push((name.into(), why));
                }
            }
        }
    }
    fn problems(&self, out: &mut Vec<String>) {
        if self.posts.iter().any(|p| p.looks > 7) {
            out.push("one looks one of eight ways, 0 to 7".into());
        }
        if let Some(h) = &self.holds {
            h.problems(self.solid, out);
        }
        if self.fits.as_ref().is_some_and(|f| f.instead.is_empty()) {
            out.push("something has to stand where it does not fit".into());
        }
    }
}

/// A tile at a thing for somebody.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Post {
    /// From its own tile, east and south. May be on the thing itself.
    pub at: (i8, i8),
    /// Eighths of a turn clockwise from north that they look: 4 is toward the viewer.
    #[serde(default = "south")]
    pub looks: u8,
    /// The clip they show, as [`crate::creature::Act`] names them.
    pub acts: String,
    /// Its light only burns while somebody is here, or at another post that says so.
    #[serde(default)]
    pub keeps: bool,
}
const fn south() -> u8 {
    4
}

/// A place for an item on a stand, a rack, a table.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Shows {
    pub bone: String,
    /// Items with one of these tags, as likely as each other.
    pub any: Vec<Wanted>,
    /// How often something is there.
    #[serde(default = "one")]
    pub chance: f32,
    /// How big it is there, as a factor.
    #[serde(default = "one")]
    pub size: f32,
    /// Stands as it is made rather than as it lies on the ground: a sword in a rack.
    #[serde(default)]
    pub upright: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stands {
    #[default]
    Floor,
    /// Set into a wall. One that has no look `aside` only into walls that face south.
    Wall,
    Liquid,
    /// Reaches from one side of a gap to the other, as long as it needs to be.
    Across,
    /// Climbs a wall.
    Up,
}

/// Things around another.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Company {
    pub of: Vec<(Ref<Thing>, f32)>,
    /// How many there are on average.
    pub many: f32,
    /// Tiles from it at most.
    #[serde(default = "beside")]
    pub within: u8,
}
const fn beside() -> u8 {
    1
}

/// How well something goes with where it was put. One that does not is made another, so that rooms, scenes and streets
/// may name it freely.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Fits {
    /// How likely it stays, by tags of the country, the ground, the place and its theme, `"inside"` and `"home"`:
    /// all that hold count, 1 is for sure, and so is anywhere that none is said of.
    #[serde(default)]
    pub at: crate::Factors,
    /// Tiles from one to the next at least.
    #[serde(default)]
    pub apart: u8,
    /// What stands there otherwise: as wide and as solid.
    pub instead: Vec<(Ref<Thing>, f32)>,
}

/// What a plant needs. Warmth and wetness go from 0 to 1, as the land has them.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Habitat {
    #[serde(default = "any")]
    pub warm: (f32, f32),
    #[serde(default = "any")]
    pub wet: (f32, f32),
    /// Tags of the ground right under it: one of these, if there are any,
    #[serde(default)]
    pub on: Vec<Wanted>,
    /// and none of these.
    #[serde(default)]
    pub never: Vec<Wanted>,
}
impl Habitat {
    /// How well it does there, 0 to 1. It gets rarer over a while beyond what it likes, so that no wood ends at a line.
    pub fn fit(&self, ground: &[Tag], air: Option<(f32, f32)>) -> f64 {
        const FADES: f32 = 0.07;
        let has = |w: &[Wanted]| w.iter().any(|w| ground.iter().any(|t| t.0 == w.0));
        if !self.on.is_empty() && !has(&self.on) || has(&self.never) {
            return 0.0;
        }
        let within = |v: f32, (a, b): (f32, f32)| {
            let out = (a - v).max(v - b).max(0.0);
            f64::from(1.0 - out / FADES).max(0.0)
        };
        air.map_or(1.0, |(warm, wet)| {
            within(warm, self.warm) * within(wet, self.wet)
        })
    }
}
const fn any() -> (f32, f32) {
    (0.0, 1.0)
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Lives {
    pub at: Wanted,
    pub weight: f32,
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub color: u32,
    /// Tiles it reaches.
    pub reach: f32,
    /// Tiles above the ground.
    #[serde(default = "half")]
    pub height: f32,
    #[serde(default = "one")]
    pub power: f32,
    /// How unsteady it is, 0 to 1.
    #[serde(default)]
    pub flicker: f32,
    /// Lit when it gets dark and put out in the morning, each at its own time. Under a roof and below the ground it
    /// always burns.
    #[serde(default)]
    pub dusk: bool,
    /// Goes out once its thing is set: a vent that has cooled, a seal that is broken.
    #[serde(default)]
    pub ends: bool,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// What it teaches for good. Plans count on it.
    #[serde(default)]
    pub grants: Vec<Ref<Ability>>,
    /// What it does besides, to foes, plants, lamps and the parts of puzzles. Plans never count on it, so no
    /// [`Gate`] heeds it: a knife that breaks must not let anybody in where they cannot get out again.
    #[serde(default)]
    pub does: Vec<Ref<Ability>>,
    /// Worn on the hero, at this bone of their model.
    #[serde(default)]
    pub worn: Option<String>,
    #[serde(default)]
    pub uses: Uses,
    /// Of no use without one of this sort: arrows without a bow. So it teaches nothing.
    #[serde(default)]
    pub with: Option<Ref<crate::Arm>>,
    /// How far it hits, in tiles. This and the next two come from its sort when not said, and are none for what is
    /// no weapon: see [`crate::Arm`].
    #[serde(default)]
    pub reach: Option<f32>,
    /// Blows or shots in a second.
    #[serde(default)]
    pub speed: Option<f32>,
    /// Quarters of a heart one hit takes, as those of an [`crate::creature::Attack`].
    #[serde(default)]
    pub strength: Option<f32>,
    /// What it is worth as a find, if that is not plain from the rest: see [`Thing::worth`].
    #[serde(default)]
    pub worth: Option<crate::Worth>,
    /// How it is made, for one without a model. It may say nothing: then its words decide. With models and this as
    /// well it has both.
    #[serde(default)]
    pub make: Option<Make>,
}

/// What using an item costs.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Uses {
    /// Nothing.
    #[default]
    Kept,
    /// Used up, but found again and again, so it cannot run out for good: bombs, food.
    Refills,
    /// Used up for good: a small key. Plans must hold however badly these are spent.
    Once,
    /// So much magic each time.
    Magic(u8),
    /// It breaks after so many uses, and is gone for good.
    Breaks(u16),
    /// One of these each time, which are found again and again: arrows.
    Spends(Ref<Thing>),
}

/// Bars a way until what it needs is used on it. On a thing that is not solid it is enough to have that:
/// cold only stops who is not dressed for it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    pub needs: Need,
    /// Stays open once opened.
    #[serde(default = "yes")]
    pub stays: bool,
    /// Looks right before a door. What does not only bars ways in the open.
    #[serde(default = "yes")]
    pub doors: bool,
}

/// A part of a puzzle, described only by what sets it and what it does. The puzzle builder wires any
/// that fit together, so a new file takes part without anything else knowing of it.
///
/// A mechanism is either set or not. One with nothing in `on` answers the signal it is wired to.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Mechanism {
    /// What sets it. Any one of these is enough.
    #[serde(default)]
    pub on: Vec<Trigger>,
    #[serde(default)]
    pub does: Vec<Effect>,
    #[serde(default)]
    pub holds: Holds,
    /// Comes in groups that must be set in the right order. A wrong one starts over.
    #[serde(default)]
    pub ordered: bool,
    /// What it weighs when it lies on something. See [`Trigger::Weight`].
    #[serde(default = "plain")]
    pub heavy: u8,
    /// How readily it is picked among those that fit.
    #[serde(default = "one")]
    pub likely: f32,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Trigger {
    /// Something at least this heavy on it: 1 a small Poosheen, 2 a plain one or a pot, 3 a fat one or a block.
    Weight(u8),
    /// Anyone standing beside it: a lever, a mirror to turn.
    Touch,
    /// This ability used on it, from beside or from as far as the ability aims.
    Can(Ref<Ability>),
    /// Hit from afar along a line, by any ability that aims or anything thrown.
    Shot,
    /// A beam of light on it.
    Lit,
    /// Every enemy of the room gone.
    Cleared,
}

/// What becomes of a mechanism once its trigger is over.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Holds {
    /// Stays set.
    #[default]
    Stays,
    /// Set only as long as the trigger lasts.
    While,
    /// Falls back after this many seconds.
    For(f32),
    /// Each time, set turns to unset and back.
    Flips,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Effect {
    /// Tells what is wired to it that it is set.
    Signal,
    /// Bars the way until set.
    Opens,
    /// Is floor over a gap while set.
    Spans,
    /// Changes the liquid around it by this many tiers while set: down to walk, up to drown the floor.
    Level(i8),
    /// Pushed a tile at a time by a body at least this heavy.
    Slides(u8),
    /// Pushed by a body at least this heavy, and on it goes until something stops it.
    Glides(u8),
    /// Picked up and put down by whoever has this.
    Carried(Ref<Ability>),
    /// Falls away under this weight or more: at once, or only when what stood on it has left.
    Crumbles { under: u8, at_once: bool },
    /// Sends out a beam of light the way it faces.
    Shines,
    /// Turns a beam a quarter, to one side or, when set, to the other.
    Reflects,
    /// Throws whoever stands on it, by this move.
    Launches(Ref<Move>),
    /// Shows the right order of what is `ordered`.
    Tells,
    /// Once set, sets everything beside it that the same abilities set: fire along a hedge.
    Spreads,
    /// Liquid that carries a swimmer along the way it faces, or the other way while set.
    Drifts,
}

/// Something alive.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub role: Role,
    #[serde(default)]
    pub says: Vec<String>,
    #[serde(default)]
    pub hours: Option<Hour>,
    /// Tags of what it leaves behind.
    #[serde(default)]
    pub drops: Vec<Wanted>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Hero,
    Folk,
    Critter,
    Enemy,
    Miniboss,
    Boss,
}

const fn one() -> f32 {
    1.0
}
const fn plain() -> u8 {
    2
}
const fn half() -> f32 {
    0.5
}
const fn bank() -> f32 {
    0.15
}
const fn darkens() -> f32 {
    0.8
}
const fn thick() -> f32 {
    0.12
}
const fn storey() -> f32 {
    1.3
}
const fn pitch() -> f32 {
    0.7
}
const fn overhang() -> f32 {
    0.2
}
const fn most() -> f32 {
    0.8
}
const fn door() -> (f32, f32) {
    (0.62, 1.0)
}
const fn yes() -> bool {
    true
}
const fn single() -> (u8, u8) {
    (1, 1)
}

/// A step a plan can take while it grows, for dungeons and for the overworld alike. `find` gives names
/// to places and ways, `then` changes what was found. A step that would leave the plan unsound is
/// undone, so a rule only has to say what it wants, not when it is safe.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// What it brings, for a theme or setting to ask more or less of.
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub find: Vec<Find>,
    #[serde(default = "one")]
    pub weight: f32,
    /// What it looks at. Each multiplies the weight by e^(factor x value): above 0 likes it, below shuns it.
    #[serde(default)]
    pub minds: Vec<(Sense, f32)>,
    pub then: Vec<Do>,
}
impl Kind for Rule {
    const FOLDER: &'static str = "rules";
    fn problems(&self, out: &mut Vec<String>) {
        let (mut places, mut ways): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
        for f in &self.find {
            match f {
                Find::Place(p, _) | Find::Goal(p) | Find::Start(p) => places.push(p),
                Find::Way { way, from, to, .. } => {
                    ways.push(way);
                    places.extend([from.as_str(), to.as_str()]);
                }
                Find::Apart(a, b, _) => need(&places, &[a, b], out),
                Find::Row(p, _) => need(&places, &[p], out),
                Find::Before(p, w) => {
                    need(&places, &[p], out);
                    need(&ways, &[w], out);
                }
            }
        }
        for (s, _) in &self.minds {
            match s {
                Sense::Depth(p) | Sense::Ways(p) | Sense::Near(p, _) | Sense::Holds(p) => {
                    need(&places, &[p], out);
                }
                Sense::Hurdles => {}
            }
        }
        for d in &self.then {
            match d {
                Do::Add(p, _) => places.push(p),
                Do::Split { way, place, .. } => {
                    need(&ways, &[way], out);
                    places.push(place);
                }
                Do::Join { from, to, way, .. } => {
                    need(&places, &[from, to], out);
                    ways.extend(way.as_deref());
                }
                Do::Cut(w) | Do::Hide(w) => need(&ways, &[w], out),
                Do::Lock { way, key, by } => {
                    need(&ways, &[way], out);
                    if let By::Like(other) = by {
                        need(&ways, &[other], out);
                    }
                    if let Some(k) = key {
                        need(&places, &[k], out);
                    }
                }
                Do::Put(p, _) | Do::Mark(p, _) => need(&places, &[p], out),
                Do::Show(a, b) => need(&places, &[a, b], out),
            }
        }
    }
}

fn need(have: &[&str], names: &[&str], out: &mut Vec<String>) {
    for n in names {
        if !have.contains(n) {
            out.push(format!("\"{n}\" is used before anything is called that"));
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
pub enum Find {
    /// A place carrying all these words.
    Place(String, Vec<Wanted>),
    Start(String),
    Goal(String),
    /// A way between two places, in the direction it is meant to be taken.
    Way {
        way: String,
        from: String,
        to: String,
        /// Only free ones that are no secret, or only the others.
        #[serde(default)]
        open: Option<bool>,
    },
    /// Two places at least this many ways from each other.
    Apart(String, String, u32),
    /// The place lies between two others, in a row of at least so many where nothing branches off.
    Row(String, u32),
    /// The place can be reached without taking the way.
    Before(String, String),
}

/// What a rule can look at. Shares are 0 to 1.
#[derive(Deserialize, Debug, Clone)]
pub enum Sense {
    /// How far along the plan a place lies, as a share of the longest way in.
    Depth(String),
    /// How many ways meet there.
    Ways(String),
    /// Closeness of a place carrying this word: 1 there, a half one way off, and so on.
    Near(String, Wanted),
    /// How many things lie there.
    Holds(String),
    /// Share of ways that are locked.
    Hurdles,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Do {
    Add(String, Vec<Tag>),
    /// Puts a place into the middle of a way. The far half keeps the lock and the name.
    Split {
        way: String,
        place: String,
        #[serde(default)]
        words: Vec<Tag>,
    },
    Join {
        from: String,
        to: String,
        #[serde(default)]
        way: Option<String>,
        /// Cannot be taken back.
        #[serde(default)]
        drop: bool,
    },
    Cut(String),
    /// The way is a secret. Nothing needed may lie behind it.
    Hide(String),
    /// Shuts a way. What opens it is put at `key`, or somewhere drawn from all that is reached before it.
    Lock {
        way: String,
        by: By,
        #[serde(default)]
        key: Option<String>,
    },
    /// Something carrying this tag lies there.
    Put(String, Wanted),
    Mark(String, Vec<Tag>),
    /// The second can be seen from the first, and not reached that way.
    Show(String, String),
}

#[derive(Deserialize, Debug, Clone)]
pub enum By {
    /// A thing with this tag that is used up for good.
    Key(Wanted),
    /// An ability had by then anyway.
    Held,
    /// An ability not had yet. An item granting it is put before the way.
    New,
    /// Something done elsewhere.
    Signal,
    /// Whatever opens this other way opens this one too. Not for keys, which open only one.
    Like(String),
    Hour(Hour),
}

/// A step a puzzle room can take while it grows. Each breaks the way the room is solved so far, or asks for
/// one more thought. The room is proven anew after every step, and only what makes it better is kept, so
/// a twist only has to say what it wants, not when that works.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Twist {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default = "one")]
    pub weight: f32,
    /// The difficulties it is for. Outside of them it is a last resort.
    #[serde(default = "all_levels")]
    pub level: (f32, f32),
    /// What the player must be able to do for this to have a chance: all of these.
    #[serde(default)]
    pub needs: Vec<Skill>,
    /// Parts already there, by names of the twist's own. Without any it begins a room.
    #[serde(default)]
    pub find: Vec<(String, Vec<Sort>)>,
    pub then: Vec<Turn>,
}
impl Kind for Twist {
    const FOLDER: &'static str = "twists";
    fn problems(&self, out: &mut Vec<String>) {
        let mut parts: Vec<&str> = self.find.iter().map(|f| f.0.as_str()).collect();
        let mut zones = vec!["main", "goal"];
        for t in &self.then {
            match t {
                Turn::Pocket { name, .. } => zones.push(name),
                Turn::Put {
                    name,
                    zone,
                    tells,
                    hears,
                    ..
                } => {
                    need(&zones, &[zone], out);
                    parts.push(name);
                    for of in tells.iter().chain(hears.iter().map(|h| &h.0)) {
                        need(&parts, &[of], out);
                    }
                }
                Turn::Gate {
                    zone, name, hears, ..
                } => {
                    need(&zones, &[zone], out);
                    parts.push(name);
                    if let Some((of, _)) = hears {
                        need(&parts, &[of], out);
                    }
                }
                Turn::Swap(a, _) | Turn::Take(a) | Turn::Stops(a, _) => need(&parts, &[a], out),
                Turn::Move(a, z) => {
                    need(&parts, &[a], out);
                    need(&zones, &[z], out);
                }
                Turn::Beside(a, b) | Turn::Wire(a, b, _) => need(&parts, &[a, b], out),
                Turn::Beam { to, .. } => need(&parts, &[to], out),
                Turn::Branch { name, zone, .. } => {
                    need(&zones, &[zone], out);
                    parts.push(name);
                }
            }
        }
    }
}

/// What abilities come down to in a room, whichever they are.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    /// Hits something from afar.
    Aims,
    Throws,
    /// Gets over a gap without help.
    Flies,
    Swims,
    /// Weighs more or less than usual.
    Heavy,
    Light,
}

/// What a thing is good for in a puzzle. Which things are of a sort is read off their mechanisms.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sort {
    /// Down only while weight is on it.
    Plate,
    /// Down for good under enough weight.
    Catch,
    /// Set by hand and for good.
    Button,
    /// Flips each time.
    Switch,
    /// Set by a shot alone.
    Target,
    /// Falls back after a while.
    Clock,
    /// Several, to be set in the order shown.
    Chime,
    /// Set by light.
    Eye,
    /// Any source of a signal.
    Source,
    /// Picked up and carried.
    Load,
    /// Pushed a tile at a time.
    Block,
    /// Pushed until something stops it.
    Ice,
    /// A mirror that is turned, or one that is pushed about.
    Mirror,
    /// Shuts an opening until its signal comes.
    Door,
    /// Floor over a gap while its signal lasts.
    Steps,
    /// Drains or floods.
    Drain,
    /// Any of the last three: what answers a signal.
    Bar,
    /// Stands in the way until an ability is used on it.
    Rock,
    /// Passes on what sets it to what stands beside it.
    Fuse,
    /// Holds once.
    Crumbler,
    /// Holds in places.
    Grumbler,
    Flower,
    /// Carries swimmers along.
    Current,
    /// Shows an order. One has to have seen it.
    Teller,
    /// Hurts who has no ability against it, wherever it lies.
    Hazard,
    /// A gap an ability shows or makes the way over, for a while or for good.
    Veil,
}

/// What parts a pocket from the rest of the room.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Edge {
    /// Nothing passes.
    Wall,
    /// Nobody passes, but things do that fly or shine.
    Low,
    Chasm,
    Water,
    /// The pocket lies a tier higher: down at any place, up at none.
    Ledge,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Turn {
    /// Cuts off a corner, niche or island, or what lies around the goal when `goal` is set. `open` leaves an
    /// opening for a gate.
    Pocket {
        name: String,
        by: Vec<Edge>,
        #[serde(default)]
        goal: bool,
    },
    /// Closes a pocket, or the goal itself. Without `hears` it opens some other way.
    Gate {
        zone: String,
        name: String,
        what: Vec<Sort>,
        /// The part whose signal it answers, and whether to that being on.
        #[serde(default)]
        hears: Option<(String, bool)>,
    },
    Put {
        name: String,
        what: Vec<Sort>,
        zone: String,
        /// The gate its signal goes to, together with all other sources of that.
        #[serde(default)]
        tells: Option<String>,
        #[serde(default)]
        hears: Option<(String, bool)>,
    },
    /// Something of another sort takes its place and its wires.
    Swap(String, Vec<Sort>),
    Take(String),
    Move(String, String),
    /// The first is set right beside the second, in the zone it is in.
    Beside(String, String),
    /// The first answers the signal the second gives, on or off.
    Wire(String, String, bool),
    /// Up to so many pillars where they could stop or hinder it.
    Stops(String, u8),
    /// A lamp, and mirrors at up to so many corners, for something to be lit.
    Beam {
        to: String,
        mirrors: u8,
    },
    /// Something where a beam goes when one of its mirrors is turned the other way.
    Branch {
        name: String,
        what: Vec<Sort>,
        #[serde(default = "main_zone")]
        zone: String,
    },
}

const fn all_levels() -> (f32, f32) {
    (0.0, 1.0)
}

fn main_zone() -> String {
    "main".into()
}
