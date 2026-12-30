//! Settlements and the roads between them, grown on finished land.
//!
//! [`plan`] says where settlements lie, joins them and other goals by roads, and grows each one: streets,
//! then lots and buildings, then what lies about. It changes nothing; [`Towns::put`] writes it all into an
//! area. Everything it knows beyond that is in the plain types below, for whoever fills the places with life.
//!
//! Which kinds of settlement, building, garden, road and street furniture there are is said by the content's
//! `settlements`, `uses`, `plots`, `roads` and `dressings`. Nothing here knows one of them.

mod dress;
mod even;
mod folk;
mod ground;
mod grow;
mod lots;
mod par;
pub mod pen;
mod pieces;
mod plots;
mod put;
mod rise;
mod roads;
mod route;
mod shapes;
mod shore;
mod sites;
mod streets;
mod walls;
mod work;

pub use content::hidden;
pub use ground::{Bounds, Held, May, NOBODYS, Over, Strip};

use content::settle::{Character, Dressing, Road as Making, Settlement, Use};
use content::{Content, Ref};
use core_::{Building, Placed, Point, Rng};
use land::Land;

/// Densities and tendencies: 1 is usual, 2 twice as much on average.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Settlements for the land there is.
    pub density: f32,
    /// Homes in each.
    pub size: f32,
    /// How common ruined ones are among them.
    pub ruins: f32,
    /// Roads beyond those that are needed to get everywhere.
    pub loops: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            density: 1.0,
            size: 1.0,
            ruins: 1.0,
            loops: 1.0,
        }
    }
}

/// A place a road should lead to that is not a settlement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// A free tile one can stand on, such as the one before an entrance.
    pub at: Point,
    /// How much it is visited: a village is about 10.
    pub draws: f32,
}

/// Where a settlement lies and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub kind: Ref<Settlement>,
    pub name: String,
    /// A tile corner in its middle.
    pub at: Point,
    pub level: i8,
    /// Homes it would have with all the room it wants.
    pub homes: f32,
    /// The part of the country it lies in, in the area's regions.
    pub region: Option<u16>,
    /// How far it has fallen in, in percent. Nobody lives where this is above 0.
    pub ruin: u8,
    /// 0 to 1: how well off people are, and how much care they take.
    pub wealth: f32,
    pub care: f32,
    pub seed: u64,
}

/// A building and what it is for.
#[derive(Clone, Debug, PartialEq)]
pub struct House {
    pub building: Building,
    /// None for walls and towers.
    pub purpose: Option<Ref<Use>>,
    /// The free tile before each door.
    pub fronts: Vec<Point>,
}

/// Someone who should live in a town.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folk {
    /// The word its place of work has for it, if it works.
    pub job: Option<String>,
    /// Houses of its town, by number.
    pub home: u32,
    pub work: Option<u32>,
}

/// A garden, field, graveyard or other piece of ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    pub plot: Ref<content::settle::Plot>,
    /// North-west tile and size.
    pub at: Point,
    pub w: u8,
    pub h: u8,
    /// Tile where one goes in.
    pub gate: Point,
    /// The house it belongs to.
    pub house: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Town {
    pub site: Site,
    /// What sets it apart.
    pub character: Option<Ref<Character>>,
    /// Habits shared with the surrounding country, including across a border.
    pub customs: Vec<content::Tag>,
    pub houses: Vec<House>,
    pub folk: Vec<Folk>,
    pub lots: Vec<Lot>,
    /// North-west tile and size of its square, free to walk on except for what stands there.
    pub square: Option<(Point, u8, u8)>,
    /// Tiles of the square with nothing on them and no way over them, the middle ones first: for people to
    /// meet and stalls to be put up.
    pub meet: Vec<Point>,
    /// Where it can be entered: the last corner of its streets on each road that leads in.
    pub gates: Vec<Point>,
    pub docks: Vec<Placed>,
    /// Everything standing about in it.
    pub things: Vec<Placed>,
    /// Its streets as lines over tile corners, with their widths.
    pub streets: Vec<Way>,
}

/// A stretch of road or street of one make, at most from one meeting of roads to the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub line: Vec<Point>,
    /// Tiles across. Where there is room a road may be wider.
    pub wide: u8,
    pub made: Ref<Making>,
    /// How much it is travelled. A road between two villages is about 10. 0 for streets.
    pub travel: f32,
}

/// A bridge or stairs a road or street needs. A world that wants one shut, broken or hidden has only to
/// change it before [`Towns::put`].
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    pub over: Over,
    pub placed: Placed,
    /// Corners of the line at both ends, and their levels.
    pub from: Point,
    pub to: Point,
    pub levels: (i8, i8),
    /// The town it belongs to, or none for one on a road.
    pub town: Option<u32>,
    /// It was in the area already, so it is not put there again.
    pub known: bool,
}

/// Everything.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Towns {
    pub towns: Vec<Town>,
    /// Roads between places, but for what towns lay of them as streets of their own.
    pub roads: Vec<Way>,
    pub crossings: Vec<Crossing>,
    /// What stands beside the roads.
    pub things: Vec<Placed>,
    /// Goals no road could be made to, by number.
    pub cut_off: Vec<u32>,
    /// Grounds to lay, later over earlier: tile, triangles, material.
    pub paint: Vec<(Point, u8, u16)>,
    /// Where each dressing put something.
    pub dressed: Vec<(Ref<Dressing>, Point)>,
}

/// Plans settlements and roads for a surface. What stands on it already is left alone, and bridges and
/// stairs that are there are used.
pub fn plan(
    seed: u64,
    land: &Land,
    content: &Content,
    settings: &Settings,
    goals: &[Goal],
) -> Towns {
    let rng = Rng::new(seed).fork("towns");
    let sites = sites::find(&rng.fork("sites"), land, content, settings);
    plan_at(seed, land, content, settings, goals, sites)
}

/// The same for settlements whose places are chosen already.
pub fn plan_at(
    seed: u64,
    land: &Land,
    content: &Content,
    settings: &Settings,
    goals: &[Goal],
    sites: Vec<Site>,
) -> Towns {
    plan_in(
        seed,
        land,
        content,
        settings,
        goals,
        sites,
        None,
        Held::default(),
    )
}

/// The same in a world where not all ground is joined yet, and must not be. Roads go only where they may cross, so
/// every bridge and all stairs planned here have to be built: without them a road ends at a cliff. `held` is
/// what else it asks for.
pub fn plan_in(
    seed: u64,
    land: &Land,
    content: &Content,
    settings: &Settings,
    goals: &[Goal],
    sites: Vec<Site>,
    bounds: Option<Bounds>,
    held: Held,
) -> Towns {
    let rng = Rng::new(seed).fork("towns");
    let mut ground = put::survey(&land.area, content);
    if let Some(b) = bounds {
        ground.within(b);
    }
    ground.held = held;
    let net = roads::join(&rng.fork("roads"), &mut ground, settings, &sites, goals);
    grow::all(&rng, land, content, &ground, &net, goals, sites)
}

/// Where settlements would lie, without growing them.
pub fn sites(seed: u64, land: &Land, content: &Content, settings: &Settings) -> Vec<Site> {
    sites::find(
        &Rng::new(seed).fork("towns").fork("sites"),
        land,
        content,
        settings,
    )
}
