//! Port of `demo/src/content/props.ts`.
//!
//! THE PROP REGISTRY. One entry per prop (the D.* ids of a dimension's deco array): what it is to the
//! rules (solid, tall, where it belongs, what it needs), its model and looks, whether it is a flat
//! decal or stands up, how it shows in the overview and the lights it carries. Code asks
//! `prop(d)?.<property>`; it never compares a prop against a list of ids.

use crate::ids::D;
use crate::tiles::tile;
use canon::Canon;
use pcore::types::DimKind;
use std::sync::LazyLock;

type Rgb = [f64; 3];

/// `NeedId` of `core/tileset.ts` (`'level' | 'view' | 'footing'`). Defined here because the registry
/// needs it and `core/tileset.ts` itself asks the registry (so its port sits above this crate).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum NeedId {
    Level,
    View,
    Footing,
}

/// colours of crystal light (and of crystals in the overview), by variant
pub const CRYSTAL_LIGHT: &[Rgb] = &[[0.3, 0.85, 1.0], [0.95, 0.35, 1.0]];

/// A point light a prop carries, at (x + at[0], y + at[1], ground + at[2]).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct PropLight {
    pub at: [f64; 3],
    pub r: f64,
    /** a fixed colour, or (colors) the colour of the prop's variant scaled by k */
    pub c: Option<Rgb>,
    pub colors: Option<&'static [Rgb]>,
    pub k: Option<f64>,
    pub pulse: f64,
    /** only lit underground (underworld, interiors) */
    #[canon(flag)]
    pub under: bool,
}

/// `Partial<Record<NeedId, number>>`: what a prop becomes where a need is not met.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instead {
    pub level: Option<u8>,
    pub view: Option<u8>,
    pub footing: Option<u8>,
}

impl Instead {
    /// `instead[need]`
    pub fn get(&self, need: NeedId) -> Option<u8> {
        match need {
            NeedId::Level => self.level,
            NeedId::View => self.view,
            NeedId::Footing => self.footing,
        }
    }
}

/// An extra look: `n` variants, baked with `salt`.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct ExtraLook {
    pub n: f64,
    pub salt: f64,
}

/// What a prop emits in the overview: a fixed colour, or (crystal) its light's colour.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct PropEmit {
    pub rgb: Option<Rgb>,
    #[canon(flag)]
    pub crystal: bool,
    #[canon(flag)]
    pub under: bool,
}

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct PropDef {
    pub id: u8,
    pub name: &'static str,
    /** blocks the way */
    pub solid: bool,
    /** stands well above its tile */
    #[canon(flag)]
    pub tall: bool,
    pub on: &'static [DimKind],
    pub needs: &'static [NeedId],
    /** what it becomes where a need is not met (default: it is removed) */
    pub instead: Option<Instead>,
    /** its model (render/bake/models.ts DECO_MODELS) and how many variants are baked */
    pub model: Option<&'static str>,
    pub variants: Option<f64>,
    /// Multiplier for baked material emission; point lights remain independently authored above.
    pub emission_scale: f64,
    /** extra looks: `d:<id>:snow` on snowy ground, `d:<id>:glow` underground (n variants, bake salt) */
    pub snow: Option<ExtraLook>,
    pub glow: Option<ExtraLook>,
    /** flat on the ground, baked into the terrain chunks (standing props are drawn one by one) */
    #[canon(flag)]
    pub decal: bool,
    /** a building piece: drawn from the building's own modular pieces, lit windows */
    #[canon(flag)]
    pub building: bool,
    /** how far it pokes above its tile in the far-zoom overview (tiles) */
    pub pokes: Option<f64>,
    /** how many tiles across it stands in the far-zoom overview, where it is wider than its tile (a
    castle tower's drum): drawn there as an upright column of that width, `pokes` tall */
    pub spans: Option<f64>,
    /** its colour in the overview where it is not taken from its sprite */
    pub overview_color: Option<Rgb>,
    /** what it emits in the overview: a fixed colour, or (crystal) its light's colour */
    pub emit: Option<PropEmit>,
    pub light: Option<PropLight>,
    /** sparkles (render/particles.ts) */
    #[canon(flag)]
    pub glints: bool,
    /** trees: fireflies and falling leaves around it */
    #[canon(flag)]
    pub forest: bool,
}

use DimKind::{Interior, Overworld, Sky, Underworld};
const ANY: &[DimKind] = &[Overworld, Underworld, Sky, Interior];
const LEVEL: &[NeedId] = &[NeedId::Level];

/// An entry with what every prop must say (id, name, solid, on, needs); the rest is left out.
const fn def(id: u8, name: &'static str, solid: bool, on: &'static [DimKind], needs: &'static [NeedId]) -> PropDef {
    PropDef {
        id,
        name,
        solid,
        tall: false,
        on,
        needs,
        instead: None,
        model: None,
        variants: None,
        emission_scale: 1.0,
        snow: None,
        glow: None,
        decal: false,
        building: false,
        pokes: None,
        spans: None,
        overview_color: None,
        emit: None,
        light: None,
        glints: false,
        forest: false,
    }
}

/// `tree(name, extra)`: a tall solid overworld prop that needs a level spot and the view kept; a rock where the view is not.
const fn tree(id: u8, name: &'static str) -> PropDef {
    PropDef {
        tall: true,
        instead: Some(Instead { level: None, view: Some(D::ROCK), footing: None }),
        ..def(id, name, true, &[Overworld], &[NeedId::Level, NeedId::View])
    }
}

/// `DEFS`, in the TS's order (`PROPS` lists them by id).
static DEFS: [PropDef; 29] = [
    PropDef {
        model: Some("crystal"), variants: Some(2.0), emission_scale: 0.1,
        light: Some(PropLight { at: [0.5, 0.55, 0.45], r: 1.4, c: None, colors: Some(CRYSTAL_LIGHT), k: Some(0.25), pulse: 1.1, under: false }),
        ..def(D::SHARD, "Crystal cluster", true, &[Interior], LEVEL)
    },
    PropDef { model: Some("pot"), variants: Some(1.0), ..def(D::POT, "Pot", true, &[Interior], LEVEL) },
    PropDef { model: Some("crate"), variants: Some(1.0), ..def(D::CRATE, "Crate", true, &[Interior], LEVEL) },
    PropDef { model: Some("bed"), variants: Some(1.0), ..def(D::BED, "Bed", true, &[Interior], LEVEL) },
    PropDef { model: Some("table"), variants: Some(1.0), ..def(D::TABLE, "Table", true, &[Interior], LEVEL) },
    PropDef { model: Some("shelf"), variants: Some(1.0), ..def(D::SHELF, "Shelves", true, &[Interior], LEVEL) },
    PropDef { model: Some("rug"), variants: Some(1.0), decal: true, ..def(D::RUG, "Rug", false, &[Interior], LEVEL) },
    PropDef { model: Some("counter"), variants: Some(1.0), ..def(D::COUNTER, "Counter", true, &[Interior], LEVEL) },
    PropDef { model: Some("statue"), variants: Some(1.0), ..def(D::STATUE, "Cat statue", true, &[Interior], LEVEL) },
    PropDef { model: Some("brazier"), variants: Some(1.0), emission_scale: 0.3, light: Some(PropLight { at: [0.5, 0.5, 0.7], r: 1.8, c: Some([0.65, 0.3, 0.1]), colors: None, k: None, pulse: 1.0, under: false }), ..def(D::BRAZIER, "Brazier", true, &[Interior], LEVEL) },
    PropDef { model: Some("rubble"), variants: Some(1.0), decal: true, ..def(D::RUBBLE, "Rubble", false, &[Interior], LEVEL) },
    PropDef { model: Some("bones"), variants: Some(1.0), decal: true, ..def(D::BONES, "Bones", false, &[Interior], LEVEL) },

    PropDef { model: Some("tree"), variants: Some(5.0), pokes: Some(0.4), forest: true, ..tree(D::TREE, "Tree") },
    PropDef {
        model: Some("pine"),
        variants: Some(3.0),
        pokes: Some(0.6),
        forest: true,
        snow: Some(ExtraLook { n: 2.0, salt: 3.0 }),
        ..tree(D::PINE, "Pine")
    },
    PropDef { model: Some("palm"), variants: Some(2.0), pokes: Some(0.4), ..tree(D::PALM, "Palm") },
    PropDef { model: Some("deadtree"), variants: Some(1.0), pokes: Some(0.4), ..tree(D::DEADTREE, "Dead tree") },
    PropDef { model: Some("cactus"), variants: Some(1.0), pokes: Some(0.4), ..tree(D::CACTUS, "Cactus") },
    PropDef { model: Some("rock"), variants: Some(3.0), ..def(D::ROCK, "Rock", true, ANY, LEVEL) },
    PropDef { model: Some("tuft"), variants: Some(3.0), decal: true, ..def(D::TUFT, "Grass tuft", false, &[Overworld, Underworld], LEVEL) },
    PropDef { model: Some("flower"), variants: Some(5.0), decal: true, ..def(D::FLOWER, "Flower", false, &[Overworld, Interior], LEVEL) },
    PropDef { model: Some("reed"), variants: Some(2.0), ..def(D::REED, "Reeds", false, &[Overworld, Interior], LEVEL) },
    PropDef {
        model: Some("mushroom"),
        variants: Some(3.0),
        glow: Some(ExtraLook { n: 3.0, salt: 5.0 }),
        emit: Some(PropEmit { rgb: Some([20.0, 90.0, 180.0]), crystal: false, under: true }),
        light: Some(PropLight { at: [0.5, 0.6, 0.3], r: 2.2, c: Some([0.25, 0.6, 1.2]), colors: None, k: None, pulse: 0.8, under: true }),
        ..def(D::MUSHROOM, "Mushroom", false, &[Overworld, Underworld, Interior], LEVEL)
    },
    PropDef {
        model: Some("crystal"),
        variants: Some(2.0),
        glints: true,
        emit: Some(PropEmit { rgb: None, crystal: true, under: false }),
        light: Some(PropLight { at: [0.5, 0.55, 0.45], r: 3.4, c: None, colors: Some(CRYSTAL_LIGHT), k: Some(1.5), pulse: 1.1, under: false }),
        ..def(D::CRYSTAL, "Crystal", true, &[Underworld, Interior], LEVEL)
    },
    PropDef { overview_color: Some([109.0, 100.0, 108.0]), ..def(D::GATEHOUSE, "Raised portcullis", false, &[Overworld], &[]) },
    PropDef { pokes: Some(1.5), spans: Some(3.0), overview_color: Some([150.0, 140.0, 146.0]), ..def(D::TURRET, "Watchtower", false, &[Overworld], &[]) },
    PropDef { pokes: Some(1.0), spans: Some(2.0), overview_color: Some([150.0, 140.0, 146.0]), ..def(D::BARTIZAN, "Bartizan", false, &[Overworld], &[]) },
    PropDef { model: Some("stalag"), variants: Some(2.0), pokes: Some(0.4), ..def(D::STALAG, "Stalagmite", true, &[Underworld, Interior], LEVEL) },
    PropDef { tall: true, model: Some("pillar"), variants: Some(1.0), pokes: Some(0.6), ..def(D::PILLAR, "Pillar", true, &[Overworld, Sky, Interior], LEVEL) },
    PropDef {
        tall: true,
        building: true,
        pokes: Some(0.6),
        overview_color: Some([120.0, 36.0, 28.0]),
        emit: Some(PropEmit { rgb: Some([90.0, 55.0, 18.0]), crystal: false, under: false }),
        ..def(D::HOUSE, "Building", true, &[Overworld], LEVEL)
    },
];

/// Every prop, in id order (`Object.entries` of the TS record: integer keys ascending). D.NONE,
/// nothing, has no entry.
pub static PROPS: LazyLock<Vec<&'static PropDef>> = LazyLock::new(|| {
    let mut v: Vec<&'static PropDef> = DEFS.iter().collect();
    v.sort_by_key(|p| p.id);
    v
});

/// `PROPS[d]`, by id
static BY_ID: LazyLock<[Option<&'static PropDef>; 256]> = LazyLock::new(|| {
    let mut t = [None; 256];
    for p in DEFS.iter() {
        t[usize::from(p.id)] = Some(p);
    }
    t
});

/// The registry entry of prop d (None for nothing or an unknown id).
pub fn prop(d: u8) -> Option<&'static PropDef> {
    BY_ID[usize::from(d)]
}

/// The drum a castle tower carries, by the narrowest walk it needs (the tiles across the tower's
/// walk, widest first): a watchtower on a tower that stands out of the wall on a foundation of its
/// own, a bartizan corbelled out over the corner of a plain curtain ring, whose walk is one tile.
pub const TOWER_DRUMS: &[(usize, u8)] = &[(3, D::TURRET), (1, D::BARTIZAN)];

/// The drum for a tower whose walk is `walk` tiles across (None if the walk is too narrow for any).
pub fn tower_drum(walk: usize) -> Option<u8> {
    TOWER_DRUMS.iter().find(|&&(need, _)| need <= walk).map(|&(_, d)| d)
}

/// every prop, in id order
pub static PROP_IDS: LazyLock<Vec<u8>> = LazyLock::new(|| PROPS.iter().map(|p| p.id).collect());

/// a prop that stands up (drawn one by one), not nothing and not a flat decal
pub fn is_standing(d: u8) -> bool {
    d != D::NONE && !prop(d).is_some_and(|p| p.decal)
}

/// a building piece
pub fn is_building(d: u8) -> bool {
    prop(d).is_some_and(|p| p.building)
}

/// Sheet key of prop d's look on ground g: a snowy look on snowy ground, a glowing one underground.
pub fn prop_key(d: u8, g: u8, under: bool) -> String {
    let p = prop(d);
    let mut key = format!("d:{d}");
    if p.is_some_and(|p| p.snow.is_some()) && tile(g).snowy {
        key += ":snow";
    }
    if p.is_some_and(|p| p.glow.is_some()) && under {
        key += ":glow";
    }
    key
}
