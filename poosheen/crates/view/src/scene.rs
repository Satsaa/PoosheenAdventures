//! From an area of a world to what the renderer draws. The looks come from an [`Art`]; everything that follows
//! from the map alone (lamps, particles, what is in view) is worked out here.

use crate::about::{Mask, has_mask};
use crate::atlas::Beat;
use crate::coming::{self, Eyes, Way};
use crate::drift::{Around, Blaze, Flying, Ground, Source};
use crate::frame::{
    CHUNK, Dot, DotShape, Fetch, Fires, Home, Lamp, Piece, Pose, Raised, Shore, Spell, Sprite,
    StripId, Supply, dusk, is_lit,
};
use crate::guide::{Guide, Part, Parts};
use crate::kiln::{Kiln, Store};
use crate::orders::Orders;
use crate::rig::Rig;
use crate::shade::{self, Memory, Shades, Spot};
use crate::snow::Stander;
use crate::tempo::{Mover, Pace, Paces};
use art::Palette;
use content::mood::{Mood, Origin};
use content::storeys::Leads;
use content::{Content, Kind, Ref, Role, Snowy, Thing};
use core_::{Area, Cell, Dir8, Form, Placed, Point, Rng, Tile, Tri, World};
use pact::stage::{Act, Actor, Time};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

mod alive;
mod doors;
mod gates;
mod held;
mod tide;
use alive::Alive;
use held::Held;
use tide::Tide;

/// How a thing looks and shines.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub strip: StripId,
    /// Where its pivot goes, in pixels from the north-west corner of the tile it was placed at.
    pub at: Point,
    /// Pixels it is raised above its level, as on a bridge.
    pub up: i32,
    /// See [`Sprite::sort`].
    pub sort: i16,
    pub pose: Pose,
    pub swap: u16,
    pub light: Option<content::Light>,
    /// Its light instead once it is set.
    pub lit: Option<content::Light>,
    /// Where its light hangs: pixels from `at`, over the ground. How high is said by the light, and what hangs before
    /// `at` is raised by as much, so that on the picture it stays where the flame is.
    pub light_at: Point,
    /// Half its width in tiles where it stands, if it throws shadows in the light of lamps. What shines itself, or is only
    /// looked at, throws none.
    pub casts: Option<f32>,
    /// Tiles from its middle that it keeps snow off the ground.
    pub crown: f32,
    /// See [`Sprite::snow`].
    pub snow: f32,
    /// See [`Sprite::floats`].
    pub floats: bool,
}

/// What somebody is seen doing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Clip {
    Idle,
    Walk,
    Sleep,
    /// Any other its model has: see [`Clip::named`].
    Named(&'static str),
}

impl Clip {
    pub const ALL: [Self; 3] = [Self::Idle, Self::Walk, Self::Sleep];

    /// As models call it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Sleep => "sleep",
            Self::Named(name) => name,
        }
    }

    /// Whether it does nothing by which more light than usual would come from it.
    fn calm(self) -> bool {
        let (clip, form) = self.name().split_once('@').unwrap_or((self.name(), ""));
        !form.starts_with("shot-") && Self::ALL.iter().any(|c| c.name() == clip)
    }

    /// A clip by the name models call it. After an `@` may come the form a creature has for it: `walk@phase-2` as
    /// it is in its second phase, `idle@shot-1` what its first attack sends flying.
    pub fn named(name: &str) -> Self {
        if let Some(known) = Self::ALL.into_iter().find(|c| c.name() == name) {
            return known;
        }
        // There are only so many, and each is kept once.
        static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        let own = names.get(name).copied().unwrap_or_else(|| {
            let own: &'static str = Box::leak(name.into());
            names.insert(own);
            own
        });
        Self::Named(own)
    }
}

/// A clip that plays once.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Once {
    pub strip: StripId,
    pub frames: u16,
    pub seconds: f32,
}

/// How a thing gets into a state, is in it, and leaves it: see [`content::State`].
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Acts {
    pub enters: Option<Once>,
    pub stays: Option<StripId>,
    pub leaves: Option<Once>,
}

/// The looks of a world at one density: the one thing a maker of pictures has to provide.
///
/// Called from several threads at once, and must answer the same question the same way.
pub trait Art: Send + Sync {
    /// Set once on fresh art, before any rooms, fires or strips have been measured.
    fn rig_snap(&mut self, _snap: crate::settings::RigSnaps) {}
    /// Sampling and outlines for model pictures, including the ones in buildings.
    fn raster(&mut self, _raster: art::Raster) {}
    /// Pixels per tile.
    fn px(&self) -> i32;
    fn palette(&self) -> &Palette;
    /// Makes a picture. May take its time: windows call it on other threads where there are any.
    fn strip(&self, id: StripId) -> Fetch;
    /// What the picture is made from, as the bytes of a [`Recipe`](crate::Recipe). Without one only this very art can make
    /// it, and it is not kept for another day.
    fn recipe(&self, _id: StripId) -> Option<Vec<u8>> {
        None
    }
    /// See [`Supply::told`].
    fn told(&self, _id: StripId) -> (String, Vec<(&'static str, String)>) {
        Default::default()
    }
    /// A number that pictures share which are best made together.
    fn kin(&self, _id: StripId) -> Option<u64> {
        None
    }
    /// How far a picture reaches from its pivot, before it is made: left, up, right, down. Asked in every frame.
    fn room(&self, _id: StripId) -> Option<[i32; 4]> {
        None
    }
    /// The same for who has only so much time, and may ask again: `None` when that was not enough.
    fn room_soon(&self, id: StripId, _patience: Duration) -> Option<Option<[i32; 4]>> {
        Some(self.room(id))
    }
    /// Whether it is part of a building that stands in water.
    fn wades(&self, _id: StripId) -> bool {
        false
    }
    /// The ground of a chunk of [`CHUNK`] tiles, placed in pixels of the area.
    fn pieces(&self, area: &Area, chunk: Point) -> Vec<Piece>;
    /// The same bit by bit: does a little of it, about so many rows of tiles, and has it all once nothing is left to do.
    /// With the number of the area's ground, which is another one whenever anything of that is.
    fn some_pieces(&self, area: &Area, _land: u64, chunk: Point, _rows: i32) -> Option<Vec<Piece>> {
        Some(self.pieces(area, chunk))
    }
    /// As above, with individual wall pieces replaced by their number in the area.
    fn with_walls(
        &self,
        area: &Area,
        land: u64,
        chunk: Point,
        rows: i32,
        _walls: &BTreeMap<usize, core_::Building>,
    ) -> Option<Vec<Piece>> {
        self.some_pieces(area, land, chunk, rows)
    }
    /// Gives pieces of the ground as many drawings as what moves of them is to have.
    fn pace(&self, _pieces: &mut [Piece], _paces: &Paces) {}
    /// Does a cached picture still have the requested motion?
    fn current(&self, _strip: StripId, _paces: Paces) -> bool {
        true
    }
    /// Release cached measurements and fires for motion that has changed.
    fn retire(&self, _paces: Paces) {}
    /// Whether a thing goes on to its neighbour that way, if it is one that joins: to another of its kind.
    fn meets(&self, thing: &Placed, _way: Dir8, other: &Placed) -> bool {
        thing.thing == other.thing
    }
    /// A thing, or `None` for one that is not seen. `beside` says on which sides something stands that it [meets](
    /// Self::meets), `signs` which signs it shows, `leads` where one gets by it if it is joined to something.
    fn body(
        &self,
        area: &Area,
        thing: &Placed,
        beside: &[Dir8],
        signs: &[u8],
        leads: Option<Leads>,
    ) -> Option<Body>;
    /// The tiles a thing is seen at. One that spans several may have its picture on each.
    fn spread(&self, thing: &Placed, part: Option<&Part>) -> Vec<Point> {
        vec![part.and_then(|p| p.at).unwrap_or(thing.at)]
    }
    /// How many drawings a picture has, and how many seconds they last, before it is made.
    fn lasts(&self, _strip: StripId) -> Option<(u16, f32)> {
        None
    }
    /// What burns on a picture, if anything does. It is not drawn there.
    fn fires(&self, _strip: StripId) -> Option<Arc<Fires>> {
        None
    }
    /// What whatever a picture is of can do about a state, if it shows it at all.
    fn states(&self, _strip: StripId, _state: &str) -> Option<Acts> {
        None
    }
    /// The same picture with an item peeping out of whatever it is of, if one can see into that.
    fn filled(&self, _strip: StripId, _item: Ref<Thing>) -> Option<StripId> {
        None
    }
    /// The light a thing sends out, on a tile it crosses in some ways, a bit each by [`Dir8`].
    fn beam(&self, _lamp: &Placed, _ways: u8) -> Option<StripId> {
        None
    }
    /// Somebody who moves about, wherever that is: [`Body::up`] is for others to say.
    fn actor(&self, _who: &Placed, _clip: Clip) -> Option<Body> {
        None
    }
    fn swap(&self, _id: u16) -> Vec<(u16, u16)> {
        Vec::new()
    }
    /// Pixels a bridge raises whoever stands on a spot, given in pixels of the area.
    fn lift(&self, _area: &Area, _at: Point) -> i32 {
        0
    }
    /// See [`Supply::mirrored`].
    fn mirrored(&self, _id: StripId, _deep: bool) -> Option<StripId> {
        None
    }
    /// See [`Supply::decks`].
    fn decks(&self, _area: &Area, _chunk: Point) -> Vec<Point> {
        Vec::new()
    }
    /// Steady lamps that are no things, such as lit windows, placed in pixels of the area.
    fn lamps(&self, _area: &Area) -> Vec<Ember> {
        Vec::new()
    }
    /// Where the smoke of houses comes out, with their numbers.
    fn chimneys(&self, _area: &Area) -> Vec<(u16, Source)> {
        Vec::new()
    }
    /// Ramp and tone of ground on the overview. Without an answer, the material's own ramp.
    fn dab(&self, _cell: &Cell) -> Option<(u16, u8)> {
        None
    }
    /// The same for things worth seeing from afar, such as trees and houses.
    fn dab_thing(&self, _thing: &Placed) -> Option<(u16, u8)> {
        None
    }
}

/// A lamp that is no thing. One behind a window is lit with it: see [`tiles::Pane::wakes`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ember {
    pub lamp: Lamp,
    pub house: Option<(Home, u8)>,
}

/// One of the things of an area, by its number there, or one of those that act on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Who {
    Thing(usize),
    Actor(u64),
}

#[derive(Clone)]
struct Standing {
    who: Who,
    thing: u16,
    /// Not to be seen now.
    gone: bool,
    /// What it stood on is gone, see `Scene::float`, or has sunk by so many pixels.
    lost: bool,
    sunk: i32,
    body: Body,
    at: Point,
    z: i32,
    ahead: f32,
    seed: u64,
    /// Has been moved, and may be again.
    roams: bool,
    /// Its picture while it is in no state.
    idle: StripId,
    /// This drawing only.
    hold: Option<u16>,
    /// Its light is out.
    dark: bool,
    /// A part of a puzzle that is set.
    set: bool,
    /// Its [`dusk`], if it is only lit when it is dark.
    dusk: Option<u8>,
    /// Whoever keeps its light burning is away: see `keeps` of a thing's posts.
    left: bool,
    /// What it sheds now lights up what is around: see [`Scene::flash`].
    flashes: bool,
    /// What is in it or on it, if it is for that.
    held: Option<Arc<Held>>,
    /// When it was last opened or shut.
    turned: f64,
}

/// A thing on its way from one state to another.
struct Turning {
    /// Its number among those that stand here.
    who: usize,
    since: f64,
    /// Clips, and whether each runs backward.
    steps: Vec<(Once, bool)>,
}

impl Standing {
    const fn is_hidden(&self) -> bool {
        self.gone || self.lost
    }

    /// Where it is seen.
    const fn seen_at(&self) -> Point {
        Point::new(self.at.x, self.at.y + self.sunk)
    }

    /// The light it gives as it is now.
    fn light(&self) -> Option<content::Light> {
        if self.set {
            self.body
                .lit
                .or_else(|| self.body.light.filter(|l| !l.ends))
        } else {
            self.body.light
        }
    }

    /// Looks otherwise from now on, but as before until the new picture is made.
    fn wear(&mut self, body: Body) {
        if self.body.strip != body.strip {
            self.idle = self.body.strip;
        }
        self.body = body;
    }
}

/// Somebody on the stage, and how they look at the moment.
struct Acting {
    actor: Actor,
    now: Standing,
    /// A way nobody told of: to where the actor stands, or away from there.
    way: Option<Way>,
}

/// The number of an actor that plays a thing on its way in or out.
const fn plays(thing: u32) -> u64 {
    4 << 32 | thing as u64
}

/// Pieces of a size needed to cover a length, at least one.
pub fn cuts(length: i32, size: i32) -> i32 {
    ((length + size - 1) / size).max(1)
}

/// The light a tile of glowing ground gives, with its reach in tiles.
fn ember(content: &Content, palette: &Palette, cell: &Cell) -> Option<Lamp> {
    if cell.form == Form::Void || usize::from(cell.material) >= content.materials.len() {
        return None;
    }
    let m = &content.materials[Ref::new(cell.material)];
    let color = palette.rows.get(usize::from(m.ramp.index))?[4];
    (m.glow > 0.5).then(|| Lamp {
        at: Point::new(0, 0),
        z: 0,
        up: 0,
        reach: 3.6,
        steady: 3.6,
        color: [0, 1, 2].map(|i| f32::from(color[i]) / 255.0),
        power: m.glow * 0.6,
        moves: false,
        before: 0,
    })
}

/// When something is lit, if it is not always: lamps that say so, and those that people carry.
fn evening(world: &World, content: &Content, thing: u16, seed: u64) -> Option<u8> {
    let own = match content.grown_of(thing) {
        Some(i) => world.grown.get(i)?.rank == Role::Folk as u8,
        None => {
            let known = usize::from(thing) < content.things.len();
            known
                && content.things[Ref::new(thing)]
                    .light
                    .is_some_and(|l| l.dusk)
        }
    };
    own.then(|| dusk(seed))
}

pub(crate) fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// An [`Art`] shared by the areas of a world, with the workers that make its pictures.
#[derive(Clone)]
pub struct Studio {
    pub art: Arc<dyn Art>,
    pub realm: u64,
    /// What is wanted of others. Without them pictures are made the moment they are asked for.
    pub orders: Option<Arc<Orders>>,
    /// Lives as long as anybody wants pictures.
    _kiln: Option<Arc<Kiln>>,
    /// Of all pictures of things handed out so far.
    masks: Arc<Mutex<HashMap<StripId, Arc<Mask>>>>,
}

impl Studio {
    pub(crate) fn keep_masks(&self, keep: impl Fn(StripId) -> bool) {
        let mut known = self.masks.lock().unwrap_or_else(PoisonError::into_inner);
        known.retain(|id, _| keep(*id));
    }

    /// Makes pictures on other threads, where there are threads, or finds them in a store.
    pub fn new(art: Arc<dyn Art>, store: Option<Store>) -> Self {
        let orders = Arc::default();
        let kiln = Kiln::new(&art, &orders, store).map(Arc::new);
        Self {
            orders: kiln.is_some().then_some(orders),
            _kiln: kiln,
            ..Self::patient(art)
        }
    }

    /// Makes every picture the moment it is asked for, and waits.
    pub fn patient(art: Arc<dyn Art>) -> Self {
        Self {
            art,
            realm: next_id(),
            orders: None,
            _kiln: None,
            masks: Arc::default(),
        }
    }

    /// Leaves all pictures to someone else, who watches the orders.
    pub fn away(art: Arc<dyn Art>) -> Self {
        Self {
            orders: Some(Arc::default()),
            ..Self::patient(art)
        }
    }
}

/// An area with some tiles otherwise and some things gone.
fn turned(area: &Area, tiles: &[(Point, Tile)], gone: &[u32]) -> Area {
    let mut out = area.clone();
    for (p, t) in tiles {
        if let Some(own) = out.tile_mut(*p) {
            *own = *t;
        }
    }
    for i in gone {
        // Its place in the list stays, so that all others keep their numbers.
        if let Some(t) = out.things.get_mut(*i as usize) {
            t.thing = u16::MAX;
        }
    }
    out
}

/// Everything that is seen of an area's things, with its index there, once for each tile it is seen at. `ways`: see
/// [`content::storeys::ways`].
pub fn bodies<'a>(
    area: &'a Area,
    art: &'a dyn Art,
    parts: &'a Parts,
    ways: &'a HashMap<Point, Leads>,
) -> impl Iterator<Item = (usize, Placed, Body)> {
    let all: Vec<(usize, Point)> = area
        .things
        .iter()
        .enumerate()
        .flat_map(|(i, t)| {
            let tiles = art.spread(t, parts.get(&(i as u32)));
            tiles.into_iter().map(move |p| (i, p))
        })
        .collect();
    let spots: HashMap<(Point, i8), &Placed> = all
        .iter()
        .map(|(i, p)| ((*p, area.things[*i].level), &area.things[*i]))
        .collect();
    all.into_iter().filter_map(move |(i, at)| {
        let t = Placed {
            at,
            ..area.things[i].clone()
        };
        let beside: Vec<Dir8> = Dir8::ALL
            .into_iter()
            .filter(|d| {
                let other = spots.get(&(at.step(*d), t.level));
                !d.diagonal() && other.is_some_and(|o| art.meets(&t, *d, o))
            })
            .collect();
        let signs = parts.get(&(i as u32)).map_or(&[][..], |p| &p.signs);
        // One goes in anywhere along what is wider than a tile.
        let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
        let mut tiles = (0..w * h).map(|i| Point::new(at.x + i % w, at.y + i / w));
        let leads = tiles.find_map(|p| ways.get(&p)).copied();
        let body = art.body(area, &t, &beside, signs, leads)?;
        Some((i, t, body))
    })
}

/// Tiles that are otherwise, and things that are gone.
type Laid = (Arc<Vec<(Point, Tile)>>, Vec<u32>);
/// Grounds whose names are remembered.
const NAMES: usize = 32;

/// What takes long to find out about an area, and is the same each time somebody comes to it.
pub(crate) struct Base {
    pub index: usize,
    /// The name of the ground as the map has it.
    land: u64,
    /// See [`Supply::shore`]. Of that ground, once somebody asked for it.
    shore: OnceLock<Option<Arc<Shore>>>,
    /// How dark which rooms are, see [`crate::gloom`].
    gloom: Vec<f32>,
    /// How much magic lies on each tile, and which, see [`content::magic::auras`], and how high the tile is.
    aura: Vec<[u8; 4]>,
    /// Which kinds there are at all, and how each is at first.
    here: Vec<bool>,
    spells: Vec<Spell>,
    /// Everything before anybody touched it.
    things: Vec<Standing>,
    grid: Vec<Vec<u32>>,
    across: i32,
    roaming: Vec<u32>,
    farthest: i32,
    falls: Vec<Source>,
    /// Light that glowing ground and lit windows give, sorted by row.
    embers: Vec<Ember>,
    chimneys: Vec<(u16, Source)>,
    doors: doors::Doors,
}

/// One area, ready to be looked at.
pub struct Scene {
    base: Arc<Base>,
    /// How each kind of magic is just now.
    spells: Vec<Spell>,
    pub world: Arc<World>,
    pub index: usize,
    pub studio: Studio,
    content: Arc<Content>,
    land: u64,
    things: Vec<Standing>,
    /// Things by chunk of their spot.
    grid: Vec<Vec<u32>>,
    /// See [`Supply::homes`].
    homes: (u64, Vec<u8>),
    /// See [`Light::dusk`].
    night: f32,
    farthest: i32,
    /// The things that roam.
    roaming: Vec<u32>,
    memory: Memory,
    cast: Vec<Acting>,
    hides: Arc<Vec<u32>>,
    rig: Rig,
    /// Chunks that show one of the changed walls, keyed by the states of their gates.
    patches: Option<Arc<BTreeMap<Point, u64>>>,
    turning: Vec<Turning>,
    /// Tiles of beams, with the light on each.
    beams: Vec<(Point, i32, StripId)>,
    /// Tiles the stage has changed, before those the parts of puzzles change.
    staged: Arc<Vec<(Point, Tile)>>,
    /// Tiles that are otherwise now, bridges that are gone, and the area with both.
    turn: Laid,
    turned: Option<Area>,
    /// Ground on its way up or down, and the last [`Tide::turn`] whose pictures are all there.
    tide: Tide,
    seen: AtomicU64,
    /// Things that stand where the ground changes.
    afloat: Vec<usize>,
    /// Stays the same for as long as this is looked at, whatever becomes of its ground.
    place: u64,
    /// The names of the grounds there were, so that one that comes again is known.
    names: Vec<(Laid, u64)>,
    /// Pictures that those who walk will need, and where one looked when they were found out.
    soon: Vec<StripId>,
    soon_at: Option<Eyes>,
    /// Tiles nobody walks over.
    blocked: Option<BTreeSet<Point>>,
    /// Actors as they were seen before.
    known: HashMap<(u16, u64, Clip, Dir8), Option<Body>>,
    alive: Alive,
    /// See [`Scene::show`].
    show: Vec<Clip>,
    /// Items stay where they rest and do not float.
    pub calm: bool,
    /// Sprites to outline, by the requested picture and where it stands.
    pub(crate) highlights: BTreeSet<(StripId, Point)>,
    /// See [`Scene::set_paces`].
    paces: Paces,
}

impl Base {
    pub fn of(
        world: &World,
        guide: &Guide,
        index: usize,
        studio: &Studio,
        content: &Content,
    ) -> Self {
        let area = &world.areas[index];
        let px = studio.art.px();
        // The pictures of walls are a tile high for each tier, however deep they lie.
        let tier = px;
        let across = cuts(area.w, CHUNK);
        let mut grid = vec![Vec::new(); (across * cuts(area.h, CHUNK)) as usize];
        let mut things = Vec::new();
        let mut farthest = 0;
        let mut roaming = Vec::new();
        let mut inside: HashMap<usize, Vec<Ref<Thing>>> = HashMap::new();
        for s in guide.spots.iter().filter(|s| s.at.0 as usize == index) {
            if let Some(i) = s.thing.filter(|_| s.folder == <Thing as Kind>::FOLDER) {
                let own = inside.entry(i as usize).or_default();
                own.push(Ref::new(s.entry));
            }
        }
        let ways = content::storeys::ways(world, content, index);
        for (i, t, body) in bodies(area, &*studio.art, guide.parts(index), &ways) {
            let at = Point::new(t.at.x * px + body.at.x, t.at.y * px + body.at.y - body.up);
            let chunk = (at.y.div_euclid(px * CHUNK) * across + at.x.div_euclid(px * CHUNK))
                .clamp(0, grid.len() as i32 - 1);
            grid[chunk as usize].push(things.len() as u32);
            for l in [body.light, body.lit].into_iter().flatten() {
                farthest = farthest.max(((l.reach * 1.5 + l.height) * px as f32) as i32 + 1);
            }
            // Whatever is wild goes about, so its shadow is never one to be remembered.
            let roams = content.grown_of(t.thing).is_some();
            if roams {
                roaming.push(things.len() as u32);
            }
            let items = inside.get(&i).map_or(&[][..], |v| v);
            let held = Held::of(&*studio.art, content, &t, body.strip, items);
            things.push(Standing {
                who: Who::Thing(i),
                thing: t.thing,
                gone: false,
                lost: false,
                sunk: 0,
                body,
                at,
                z: i32::from(t.level) * tier + body.up,
                ahead: Rng::new(t.seed).fork("clock").range(0.0, 16.0) as f32,
                seed: t.seed,
                roams,
                idle: body.strip,
                hold: None,
                dark: false,
                set: false,
                dusk: evening(world, content, t.thing, t.seed),
                left: false,
                flashes: false,
                held: held.map(Arc::new),
                turned: f64::MIN,
            });
        }
        let mut falls = Vec::new();
        let mut embers = Vec::new();
        for y in 0..area.h {
            for x in 0..area.w {
                let p = Point::new(x, y);
                // One lamp for a few tiles of lava is enough, as they reach over each other.
                if (x + y / 2 * 2) % 4 == 0
                    && y % 2 == 0
                    && let Some(l) = area
                        .tile(p)
                        .and_then(Tile::whole)
                        .and_then(|c| ember(content, studio.art.palette(), &c))
                {
                    let l = Lamp {
                        at: Point::new(x * px + px / 2, y * px + px / 2),
                        reach: l.reach * px as f32,
                        steady: l.reach * px as f32,
                        up: px / 2,
                        z: area
                            .cell(p, Tri::S)
                            .map_or(0, |c| i32::from(c.level) * tier),
                        ..l
                    };
                    farthest = farthest.max((l.reach * 1.5) as i32 + px);
                    embers.push(Ember {
                        lamp: l,
                        house: None,
                    });
                }
                if let Some(Form::Fall { row: 0, .. }) = area.cell(p, Tri::S).map(|c| c.form) {
                    let level = area.cell(p, Tri::S).map_or(0, |c| c.level);
                    falls.push(Source {
                        at: Point::new(x * px + px / 2, y * px + px),
                        z: i32::from(level) * tier,
                        up: 0,
                        seed: 1,
                    });
                }
            }
        }
        for l in studio.art.lamps(area) {
            farthest = farthest.max((l.lamp.reach * 1.5) as i32 + px);
            embers.push(l);
        }
        embers.sort_by_key(|l| (l.lamp.at.y, l.lamp.at.x));
        let chimneys = studio.art.chimneys(area);
        let aura = content::magic::auras(area, &content.things);
        let mut spells = vec![Spell::default(); content.magics.len()];
        for (much, of) in &aura {
            if *much > 0 {
                spells[usize::from(*of)].much = 1.0;
            }
        }
        let high = |i: usize| {
            let p = Point::new(i as i32 % area.w, i as i32 / area.w);
            let level = area.cell(p, Tri::S).map_or(0, |c| i32::from(c.level));
            (level + 128).clamp(0, 255) as u8
        };
        let aura = aura
            .iter()
            .enumerate()
            .map(|(i, a)| [a.0, a.1, high(i), 0])
            .collect();
        // Of what is not here nothing needs to be looked for.
        let here = spells.iter().map(|s| s.much > 0.0).collect();
        Self {
            index,
            land: next_id(),
            shore: OnceLock::new(),
            gloom: crate::gloom::of(area),
            aura,
            here,
            spells,
            doors: doors::Doors::of(world, index, content, &things, px),
            things,
            grid,
            across,
            roaming,
            farthest,
            falls,
            embers,
            chimneys,
        }
    }
}

impl Scene {
    pub fn new(world: Arc<World>, index: usize, studio: Studio, content: Arc<Content>) -> Self {
        Self::known(world, &Guide::default(), index, studio, content, None)
    }

    /// With what is known of its puzzles. `rig` is how their parts were left, if somebody has been here.
    pub(crate) fn known(
        world: Arc<World>,
        guide: &Guide,
        index: usize,
        studio: Studio,
        content: Arc<Content>,
        rig: Option<Rig>,
    ) -> Self {
        let base = Base::of(&world, guide, index, &studio, &content);
        Self::on(Arc::new(base), world, guide, studio, content, rig)
    }

    /// The same where the most of it was found out before, for this world and studio.
    pub(crate) fn on(
        base: Arc<Base>,
        world: Arc<World>,
        guide: &Guide,
        studio: Studio,
        content: Arc<Content>,
        rig: Option<Rig>,
    ) -> Self {
        let rig = rig.unwrap_or_else(|| {
            let area = &world.areas[base.index];
            let works: BTreeSet<u32> = base
                .things
                .iter()
                .filter(|t| t.thing < content.things.len() as u16)
                .filter(|t| {
                    let shows = |state| studio.art.states(t.idle, state).is_some();
                    let opens = |h: &Arc<Held>| !h.shown && !h.items.is_empty();
                    shows("set") || shows("unset") || t.held.as_ref().is_some_and(opens)
                })
                .filter_map(|t| match t.who {
                    Who::Thing(i) => Some(i as u32),
                    Who::Actor(_) => None,
                })
                .collect();
            let mut rig = Rig::new(area, guide.parts(base.index), &content, |i| {
                works.contains(&i)
            });
            let here =
                |l: &&core_::Link| l.from.0 as usize == base.index && l.to.0 as usize == base.index;
            let ends = world.links.iter().filter(here);
            rig.join(area, ends.map(|l| (l.from.1, l.to.1)));
            rig
        });
        let mut scene = Self {
            tide: Tide::default(),
            seen: AtomicU64::new(0),
            afloat: Vec::new(),
            place: next_id(),
            names: vec![(Laid::default(), base.land)],
            alive: Alive::new(&content),
            show: Vec::new(),
            calm: false,
            highlights: BTreeSet::new(),
            paces: Paces::default(),
            index: base.index,
            spells: base.spells.clone(),
            studio,
            land: base.land,
            things: base.things.clone(),
            grid: base.grid.clone(),
            homes: (0, Vec::new()),
            night: f32::MAX,
            farthest: base.farthest,
            roaming: base.roaming.clone(),
            memory: Memory::default(),
            cast: Vec::new(),
            hides: Arc::default(),
            turn: Default::default(),
            turned: None,
            known: HashMap::new(),
            soon: Vec::new(),
            soon_at: None,
            blocked: None,
            patches: gates::patches(&content, &rig.gates),
            content,
            rig,
            turning: Vec::new(),
            beams: Vec::new(),
            staged: Arc::default(),
            world,
            base,
        };
        for k in 0..scene.things.len() {
            scene.rest(k);
        }
        scene.lay(None);
        scene.ebb(f64::MIN);
        scene.shine();
        scene
    }

    /// Says how many drawings everything that moves is to have. What is seen stays until its new picture is there.
    pub fn set_paces(&mut self, paces: Paces) {
        if self.paces == paces {
            return;
        }
        self.paces = paces;
        self.known.clear();
        self.soon.clear();
        self.soon_at = None;
        self.alive.forget_pace();
        let mut things = std::mem::take(&mut self.things);
        let mut cast = std::mem::take(&mut self.cast);
        let mut others = std::mem::take(&mut self.alive.others);
        let all = things.iter_mut().chain(others.values_mut());
        for t in all.chain(cast.iter_mut().map(|a| &mut a.now)) {
            self.pace(t);
        }
        (self.things, self.cast, self.alive.others) = (things, cast, others);
        // The next turn uses these saved steps again, including their drawing counts.
        for t in &mut self.turning {
            let pace = self.things[t.who].idle.pace();
            for (step, _) in &mut t.steps {
                step.strip = step.strip.paced(pace);
                if let Some((frames, _)) = self.studio.art.lasts(step.strip) {
                    step.frames = frames;
                }
            }
        }
        let turning: BTreeSet<usize> = self.turning.iter().map(|t| t.who).collect();
        for k in (0..self.things.len()).filter(|k| !turning.contains(k)) {
            self.rest(k);
        }
        self.shine();
        self.lay_tide();
    }

    fn pace_of(&self, thing: u16) -> Pace {
        let mover = Mover::find(&self.content, &self.world.grown, thing);
        self.paces.at(mover)
    }

    fn pace(&self, t: &mut Standing) {
        let own = self.pace_of(t.thing);
        t.body.strip = t.body.strip.paced(own);
        t.idle = t.idle.paced(own);
        let held = t.held.as_ref();
        t.held = held.map(|h| Arc::new(h.paced(own, |i| self.pace_of(i.index))));
    }

    /// The name of the ground, however it moves.
    pub(crate) const fn soil(&self) -> u64 {
        self.land
    }

    /// Whether the land hangs in the sky, so that one sees that around it.
    pub fn floats(&self) -> bool {
        let area = self.area();
        let corner = area.cell(Point::new(0, 0), Tri::N).map(|c| c.form);
        area.dim.is_none() && corner == Some(Form::Void)
    }

    pub fn area(&self) -> &Area {
        let own = || &self.world.areas[self.index];
        self.turned.as_ref().unwrap_or_else(own)
    }

    /// What stands in chunks that touch a box of pixels, and who acts in the box.
    fn near(&self, from: Point, to: Point) -> impl Iterator<Item = &Standing> {
        let wild = self.alive.others.values();
        let acting = self
            .cast
            .iter()
            .map(|a| &a.now)
            .chain(wild)
            .filter(move |t| {
                let inside =
                    t.at.x >= from.x && t.at.x <= to.x && t.at.y >= from.y && t.at.y <= to.y;
                inside && !t.is_hidden() && !self.hangs(t)
            });
        self.still(from, to)
            .filter(|t| !t.is_hidden())
            .chain(acting)
    }

    fn still(&self, from: Point, to: Point) -> impl Iterator<Item = &Standing> {
        let side = self.studio.art.px() * CHUNK;
        let down = self.grid.len() as i32 / self.base.across;
        let ys =
            from.y.div_euclid(side).clamp(0, down - 1)..=to.y.div_euclid(side).clamp(0, down - 1);
        let xs = from.x.div_euclid(side).clamp(0, self.base.across - 1)
            ..=to.x.div_euclid(side).clamp(0, self.base.across - 1);
        ys.flat_map(move |y| xs.clone().map(move |x| (y * self.base.across + x) as usize))
            .flat_map(|c| &self.grid[c])
            .map(|&i| &self.things[i as usize])
    }

    /// What of the things in a box of tiles matters to snow. Whoever walks about does not.
    pub fn standers(&self, from: Point, to: Point) -> Vec<Stander> {
        let px = self.studio.art.px();
        let wide = |p: Point| Point::new(p.x * px, p.y * px);
        let (from, to) = (wide(from), wide(to));
        let tiles = |v: i32| v as f32 / px as f32;
        self.still(from, to)
            .filter(|t| !t.roams && !t.is_hidden())
            .filter(|t| t.at.x >= from.x && t.at.x < to.x && t.at.y >= from.y && t.at.y < to.y)
            .map(|t| {
                // Flames are warm, and what else shines is not.
                let fire = t.light().filter(|l| {
                    let [r, b] = [l.color >> 16 & 255, l.color & 255];
                    l.flicker > 0.1 && r > b + b / 3
                });
                Stander {
                    at: (tiles(t.at.x), tiles(t.at.y + t.body.up)),
                    level: (t.z - t.body.up).div_euclid(px) as i8,
                    foot: t.body.casts.unwrap_or(0.0),
                    crown: t.body.crown,
                    warmth: fire.map_or(0.0, |l| l.reach * 0.35),
                }
            })
            .filter(|s| s.foot + s.crown + s.warmth > 0.0)
            .collect()
    }

    /// What the country at a tile does with snow.
    pub fn snowy(&self, at: Point) -> Snowy {
        let area = self.area();
        let owner = || {
            let owner = area.has(at).then(|| area.owner.get(area.index(at)))??;
            let biome = area.regions.get(usize::from(owner[0]))?.biome;
            let known = usize::from(biome) < self.content.biomes.len();
            known.then(|| self.content.biomes[Ref::new(biome)].snow)
        };
        owner().unwrap_or_default()
    }

    /// Things that may show in a box of pixels.
    pub fn sprites(&self, from: Point, to: Point, out: &mut Vec<Sprite>) {
        // Tall things show above their spot, wide ones beside it.
        let px = self.studio.art.px();
        let (a, b) = (
            // What is farther north may still be seen in water.
            Point::new(from.x - 8 * px, from.y - 7 * px),
            Point::new(to.x + 8 * px, to.y + 14 * px),
        );
        let light = self.beams.iter().filter(|(p, ..)| {
            p.x >= from.x - px && p.x <= to.x + px && p.y >= from.y - px && p.y <= to.y + px
        });
        out.extend(light.map(|(at, z, strip)| Sprite {
            // Over what stands on the same tile.
            sort: 1,
            ..Sprite::new(*strip, *at, *z)
        }));
        out.extend(self.near(a, b).map(|t| Sprite {
            strip: t.body.strip,
            at: t.seen_at(),
            z: t.z,
            floats: t.body.floats,
            sort: t.body.sort,
            pose: t.body.pose,
            swap: t.body.swap,
            hold: t.hold,
            ahead: t.ahead,
            before: (t.idle != t.body.strip).then_some(t.idle),
            out: self.is_out(t),
            snow: t.body.snow,
            girth: t.body.casts.map_or(0.0, |r| r * px as f32),
            alive: self.walks(t),
        }));
    }

    /// Whether it may walk about.
    fn walks(&self, t: &Standing) -> bool {
        let things = &self.content.things;
        let actor = |k: u16| things[Ref::new(k)].actor.is_some();
        t.roams || usize::from(t.thing) < things.len() && actor(t.thing)
    }

    /// Things that hang in the air.
    pub fn flying(&mut self, all: &[Flying], out: &mut Vec<Sprite>) {
        for f in all {
            let placed = Placed {
                thing: f.thing.index,
                at: Point::new(0, 0),
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                // A few looks are enough for what comes and goes, and all are remembered.
                seed: f.seed & 7,
                role: None,
            };
            let Some(body) = self.actor(&placed, Clip::Idle, Dir8::S) else {
                continue;
            };
            out.push(Sprite {
                sort: f.up as i16,
                ahead: (f.seed & 15) as f32,
                ..Sprite::new(body.strip, Point::new(f.at.x, f.at.y - f.up), f.z + f.up)
            });
        }
    }

    /// Everything that burns and may show in a box of pixels.
    pub fn blazes(&self, from: Point, to: Point, seconds: f64, out: &mut Vec<Blaze>) {
        // Held before the picture it burns on, by as much as it is raised for it.
        const BEFORE: i32 = 6;
        let px = self.studio.art.px();
        let (a, b) = (
            Point::new(from.x - 4 * px, from.y - 4 * px),
            Point::new(to.x + 4 * px, to.y + 8 * px),
        );
        let rows = &self.studio.art.palette().rows;
        let stands = self
            .near(a, b)
            .filter(|t| !self.is_out(t))
            .map(|t| (t.body.strip, t.seen_at(), t.z, t.seed, t.ahead, t.hold));
        // Light on its way sheds as well, each tile of it on its own.
        let rays = self
            .beams
            .iter()
            .filter(|(p, ..)| p.x >= a.x && p.x <= b.x && p.y >= a.y && p.y <= b.y)
            .map(|(at, z, strip)| {
                let seed = Rng::new(0).at(at.x, at.y).next_u64();
                (*strip, *at, *z, seed, 0.0, None)
            });
        for (strip, at, z, seed, ahead, hold) in stands.chain(rays) {
            let Some(fires) = self.studio.art.fires(strip) else {
                continue;
            };
            let i = Beat::index(fires.frames.len(), fires.rate, seconds, ahead, hold);
            for (n, f) in fires.frames[i].iter().enumerate() {
                let Some(colors) = rows.get(usize::from(f.ramp.index)) else {
                    continue;
                };
                out.push(Blaze {
                    from: Source {
                        at: Point::new(at.x + f.foot.x, at.y + BEFORE),
                        z,
                        up: BEFORE - f.foot.y,
                        seed: seed.wrapping_add(n as u64),
                    },
                    sheds: f.sheds.as_ref().map(|s| s.0.as_str().into()),
                    half: f.half,
                    beam: f.beam.then_some(f.high),
                    colors: *colors,
                });
            }
        }
    }

    /// Whoever lives in a box of a map with so many tiles to a pixel, as dots on it. From far away only the great
    /// ones are seen.
    pub fn living(
        &self,
        content: &Content,
        tiles: i32,
        from: Point,
        to: Point,
        out: &mut Vec<Dot>,
    ) {
        let per = tiles * self.studio.art.px();
        let wide = |p: Point| Point::new(p.x.saturating_mul(per), p.y.saturating_mul(per));
        for t in self.near(wide(from), wide(to)) {
            let grown = content
                .grown_of(t.thing)
                .and_then(|i| self.world.grown.get(i));
            let acts = usize::from(t.thing) < content.things.len()
                && content.things[Ref::new(t.thing)].actor.is_some();
            let (color, great) = match grown.map(|g| g.rank) {
                Some(r) if r == Role::Boss as u8 || r == Role::Miniboss as u8 => {
                    ([255, 70, 90], true)
                }
                Some(r) if r == Role::Enemy as u8 => ([255, 130, 70], false),
                Some(r) if r == Role::Critter as u8 => ([190, 230, 150], false),
                Some(_) => ([255, 240, 200], false),
                None if acts => ([255, 240, 200], false),
                None => continue,
            };
            if tiles > 2 && !great {
                continue;
            }
            out.push(Dot {
                at: Point::new(t.at.x.div_euclid(per), t.at.y.div_euclid(per)),
                // Over any mountain.
                z: 8000,
                up: 0,
                color,
                cover: 1.0,
                glow: 0.0,
                emits: 0.0,
                shape: if great {
                    DotShape::Spark
                } else {
                    DotShape::Row(1)
                },
            });
        }
    }

    /// Tells what hour it is and what goes on, for all magic that goes by it.
    pub fn wake(&mut self, t: Time, events: &[(Ref<Mood>, f32)]) {
        let px = self.studio.art.px() as f32;
        let now = self.content.magics.iter().map(|(r, _, m)| {
            if !self.base.here[usize::from(r.index)] {
                return Spell::default();
            }
            let v = &m.veil;
            let stirred = events.iter().filter_map(|(e, share)| {
                let (of, much) = self.content.moods[*e].stirs?;
                (of == r).then_some(much * share)
            });
            Spell {
                color: [16, 8, 0].map(|s| (m.colors.glow >> s & 255) as f32 / 255.0),
                much: stirred.fold(m.strength(t), f32::max),
                veins: v.veins,
                wide: v.wide * px,
                rings: v.rings,
                beats: v.beats,
                creeps: v.creeps * px,
                pad: [0.0; 3],
            }
        });
        self.spells = now.collect();
    }

    /// Tells how dark people find it, see [`Light::dusk`].
    pub const fn darken(&mut self, night: f32) {
        self.night = night;
    }

    fn is_out(&self, t: &Standing) -> bool {
        t.left || t.dusk.is_some_and(|d| !is_lit(d, self.night))
    }

    /// Whether a window is lit.
    fn shines(&self, home: Home, wakes: u8) -> bool {
        let up = self.homes.1.get(usize::from(home.index));
        is_lit(home.dusk, self.night) && up.is_none_or(|up| *up >= wakes)
    }

    /// How each magic is just now, if it is here at all.
    pub fn spells(&self) -> &[Spell] {
        &self.spells
    }

    /// How bright a thing shines by the magic in it. It never goes out for good.
    fn awake(&self, thing: u16) -> f32 {
        const ASLEEP: f32 = 0.3;
        let known = usize::from(thing) < self.content.things.len();
        let aura = known
            .then(|| self.content.things[Ref::new(thing)].aura)
            .flatten();
        aura.map_or(1.0, |a| {
            ASLEEP + (1.0 - ASLEEP) * self.spells[usize::from(a.of.index)].much
        })
    }

    /// Pixels the farthest lamp reaches, or more.
    pub(crate) const fn farthest(&self) -> i32 {
        self.farthest
    }

    /// Those that reach at least so many tiles when they burn steadily.
    pub fn lamps(&self, from: Point, to: Point, seconds: f64, least: f32, out: &mut Vec<Lamp>) {
        let px = self.studio.art.px() as f32;
        let first = self
            .base
            .embers
            .partition_point(|l| l.lamp.at.y < from.y - self.farthest);
        out.extend(
            self.base.embers[first..]
                .iter()
                .take_while(|l| l.lamp.at.y <= to.y + self.farthest)
                .filter(|l| l.house.is_none_or(|(h, wakes)| self.shines(h, wakes)))
                .map(|l| l.lamp)
                .filter(|l| {
                    let r = l.reach as i32;
                    l.reach >= least * px && l.at.x + r >= from.x && l.at.x - r <= to.x
                }),
        );
        self.through_doors(from, to, least * px, out);
        let f = self.farthest;
        let (a, b) = (
            Point::new(from.x - f, from.y - f),
            Point::new(to.x + f, to.y + f),
        );
        for t in self.near(a, b) {
            let Some(l) = t
                .light()
                .filter(|l| !t.dark && !self.is_out(t) && l.reach >= least)
            else {
                out.extend(self.flash(t, seconds));
                continue;
            };
            // An unsteady flame changes a few times a second and is held in between.
            let mut own = Rng::new(t.seed).fork("flame");
            let beat = libm::floor(seconds * 9.0 + own.unit());
            let low = own.nth(beat as i64 as u64).unit() as f32 * l.flicker;
            let reach = l.reach * px * (1.0 - 0.12 * low);
            let seen = t.seen_at();
            let at = Point::new(seen.x + t.body.light_at.x, seen.y + t.body.light_at.y);
            let up = (l.height * px) as i32 + t.body.light_at.y;
            let r = (reach * 1.5) as i32 + up;
            if at.x + r < from.x || at.x - r > to.x || at.y + r < from.y || at.y - r > to.y {
                continue;
            }
            out.push(Lamp {
                at,
                z: t.z,
                up,
                reach,
                steady: l.reach * px,
                color: [16, 8, 0].map(|s| (l.color >> s & 255) as f32 / 255.0),
                power: l.power * (1.0 - 0.4 * low) * self.awake(t.thing),
                moves: self.walks(t),
                before: t.body.light_at.y,
            });
        }
    }

    /// Works out what land takes of the light of lamps as [`Scene::lamps`] gave them. If there are too many, those
    /// farthest from the middle of a box have none. `reach` is how far they do beside the usual.
    pub fn shade(
        &mut self,
        from: Point,
        to: Point,
        seconds: f64,
        reach: f32,
        lamps: &mut [Lamp],
        out: &mut Shades,
    ) {
        let mut memory = std::mem::take(&mut self.memory);
        let px = self.studio.art.px();
        let middle = Point::new((from.x + to.x) / 2, (from.y + to.y) / 2);
        let off = |l: &Lamp| (l.at.x - middle.x).pow(2) + (l.at.y - middle.y).pow(2);
        if lamps.len() > shade::MOST {
            lamps.select_nth_unstable_by_key(shade::MOST, |l| (off(l), l.at.y, l.at.x));
        }
        // By where they are, not by where one looks: light is added up in this order, and has to come to the same.
        let many = lamps.len().min(shade::MOST);
        lamps[..many].sort_by_key(|l| (l.at.y, l.at.x, l.up));
        // Only lamps that move have to be found out about, as all others are remembered.
        let roaming = || {
            let own = self.roaming.iter().map(|&i| &self.things[i as usize]);
            let all = own.chain(self.cast.iter().map(|a| &a.now));
            let all = all.chain(self.alive.others.values());
            all.filter(|t| !t.is_hidden())
        };
        // Whoever carries one is only looked for when a lamp is where none was before.
        let find_carried = || -> Vec<Point> {
            roaming()
                .filter_map(|t| {
                    let own = t.light().filter(|_| !self.is_out(t));
                    let own = own.map(|_| t.body.light_at);
                    let seen = t.seen_at();
                    let own = own.map(|l| Point::new(seen.x + l.x, seen.y + l.y));
                    own.or_else(|| self.flash(t, seconds).map(|l| l.at))
                })
                .collect()
        };
        let mut carried = None;
        let stays = |l: Spot| !carried.get_or_insert_with(find_carried).contains(&l.at);
        let spots = lamps.iter().take(shade::MOST).map(|l| {
            let spot = Spot {
                at: l.at,
                z: l.z,
                up: l.up,
            };
            // Flames shrink by an eighth at most, see above.
            (spot, l.reach * 1.15 + 1.0)
        });
        let spots: Vec<_> = spots.collect();
        memory.suit(reach);
        memory.rows(self.area(), px, &spots, stays, out);
        self.memory = memory;
    }

    fn mask(
        &self,
        strip: StripId,
        before: Option<StripId>,
        hold: Option<u16>,
    ) -> Option<(Arc<Mask>, Option<u16>)> {
        let known = self
            .studio
            .masks
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(m) = known.get(&strip) {
            return Some((m.clone(), hold));
        }
        if let Some(m) = before.and_then(|id| known.get(&id)) {
            return Some((m.clone(), None));
        }
        let (other, held) = strip.fallback(self, hold, |id| known.contains_key(id))?;
        Some((known.get(&other)?.clone(), held))
    }

    /// Who is seen at a pixel, in front of all others there, with what it is and its seed.
    pub fn under(&self, p: Point, seconds: f64) -> Option<(Who, u16, u64)> {
        let px = self.studio.art.px();
        let (a, b) = (
            Point::new(p.x - 8 * px, p.y - 4 * px),
            Point::new(p.x + 8 * px, p.y + 14 * px),
        );
        // An item is as good as what holds it.
        let covers = |strip: StripId, at: Point, ahead: f32| {
            self.mask(strip, None, None)
                .is_some_and(|(m, _)| m.covers_at(at, seconds, ahead, None))
        };
        self.near(a, b)
            .filter(|t| {
                let seen = t.seen_at();
                let at = Point::new(p.x - seen.x, p.y - seen.y);
                self.mask(t.body.strip, Some(t.idle), t.hold)
                    .is_some_and(|(m, hold)| m.covers_at(at, seconds, t.ahead, hold))
                    || t.held.is_some() && t.holds_up((px, seconds, self.calm), covers, p)
            })
            .max_by_key(|t| {
                (
                    t.body.pose == Pose::Stands,
                    t.at.y + t.z + i32::from(t.body.sort),
                )
            })
            .map(|t| (t.who, t.thing, t.seed))
    }

    fn visible(&self, who: Who) -> impl Iterator<Item = &Standing> {
        let cast = self.cast.iter().map(|a| &a.now);
        let cast = cast.chain(self.alive.others.values());
        self.things
            .iter()
            .chain(cast)
            .filter(move |t| t.who == who && !t.is_hidden())
    }

    /// Draws a line round somebody using the pictures available so far.
    pub fn outline(&self, who: Who, seconds: f64, out: &mut Vec<Dot>) {
        for t in self.visible(who) {
            if let Some((m, hold)) = self.mask(t.body.strip, Some(t.idle), t.hold) {
                m.outline_at(t.seen_at(), seconds, t.ahead, hold, out);
            }
        }
    }

    /// Ask for an outline once the renderer knows the actual strip and drawing.
    pub(crate) fn mark(&mut self, who: Who) {
        let mut marks = std::mem::take(&mut self.highlights);
        marks.extend(self.visible(who).map(|t| (t.body.strip, t.seen_at())));
        self.highlights = marks;
    }

    /// Everybody of a sort that is seen within a box of pixels.
    pub fn alike(&self, thing: u16, from: Point, to: Point) -> Vec<Who> {
        let all = self.near(from, to).filter(|t| t.thing == thing);
        all.map(|t| t.who).collect()
    }

    /// Whoever's spot is nearest to a pixel, within about so many tiles.
    pub fn thing_near(&self, p: Point, tiles: i32) -> Option<Who> {
        let px = self.studio.art.px();
        let far = |t: &&Standing| {
            // People point at the body, which is drawn above the spot.
            let (dx, dy) = (t.at.x - p.x, t.at.y - px / 2 - p.y);
            dx * dx + dy * dy
        };
        let r = (tiles + 1) * px;
        self.near(Point::new(p.x - r, p.y - r), Point::new(p.x + r, p.y + r))
            .min_by_key(far)
            .filter(|t| far(t) < r * r / 2)
            .map(|t| t.who)
    }

    /// Everywhere a thing is seen, by the numbers of those that stand here.
    fn all_of(&self, index: usize) -> std::ops::Range<usize> {
        let before = |t: &Standing, or: bool| match t.who {
            Who::Thing(i) => i < index || or && i == index,
            Who::Actor(_) => false,
        };
        self.things.partition_point(|t| before(t, false))
            ..self.things.partition_point(|t| before(t, true))
    }

    // Parts of puzzles, locks and chests.

    /// How they stand, for coming back.
    pub(crate) fn leave(self) -> (usize, Rig) {
        (self.index, self.rig)
    }

    /// The nearest thing to a pixel that can be switched, within about a tile, and how far off it is in tiles.
    pub fn part_near(&self, p: Point) -> Option<(u32, f64)> {
        let px = self.studio.art.px();
        let r = 2 * px;
        self.near(Point::new(p.x - r, p.y - r), Point::new(p.x + r, p.y + r))
            .filter_map(|t| match t.who {
                Who::Thing(i) if self.rig.has(i as u32) => {
                    // People point at the body, which is drawn above the spot.
                    let (dx, dy) = (t.at.x - p.x, t.at.y - px / 2 - p.y);
                    let far = f64::from(dx).hypot(f64::from(dy)) / f64::from(px);
                    Some((i as u32, far))
                }
                _ => None,
            })
            .filter(|t| t.1 < 0.9)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Switches one of them at a time, and lets everything wired to it follow.
    pub fn switch(&mut self, thing: u32, now: f64) {
        let own = &self.world.areas[self.index];
        self.rig.switch(own, thing, now);
        self.follow(now);
    }

    /// Whether a thing bars a way when it is told to, and does not now.
    pub fn lets_through(&self, thing: u32) -> bool {
        self.rig.hears(thing) && self.rig.is_set(thing)
    }

    pub fn is_set(&self, thing: u32) -> bool {
        self.rig.is_set(thing)
    }

    /// The states a thing leaves for others and gets into.
    fn state(&self, thing: u32, set: bool) -> Option<&'static str> {
        if set {
            Some("set")
        } else {
            self.rig.hears(thing).then_some("unset")
        }
    }

    /// Shows a thing as it is once all has come to rest.
    fn rest(&mut self, k: usize) {
        let Who::Thing(i) = self.things[k].who else {
            return;
        };
        let i = i as u32;
        if !self.rig.has(i) {
            return;
        }
        let (idle, set) = (self.things[k].idle, self.rig.is_set(i));
        let state = self.state(i, set);
        let acts = state.and_then(|s| self.studio.art.states(idle, s));
        let t = &mut self.things[k];
        t.dark = !set && acts.is_some();
        (t.set, t.flashes) = (set, false);
        (t.body.strip, t.hold) = match acts {
            Some(Acts { stays: Some(s), .. }) => (s, None),
            Some(Acts {
                enters: Some(e), ..
            }) => (e.strip, Some(e.frames.saturating_sub(1))),
            _ => (idle, None),
        };
        // As long as it is not opened, something of what is in it may show.
        if !set && let Some(hint) = t.held.as_ref().and_then(|h| h.hint) {
            t.body.strip = hint;
        }
    }

    fn follow(&mut self, now: f64) {
        let news = self.rig.news();
        if news.is_empty() {
            return;
        }
        for (thing, set) in news {
            for k in self.all_of(thing as usize) {
                // What burns up lights what is around while it does.
                (self.things[k].set, self.things[k].flashes) = (set, true);
                self.things[k].turned = now;
                let idle = self.things[k].idle;
                let acts = |s: Option<&str>| s.and_then(|s| self.studio.art.states(idle, s));
                let (old, new) = (
                    acts(self.state(thing, !set)).unwrap_or_default(),
                    acts(self.state(thing, set)).unwrap_or_default(),
                );
                let out = old.leaves.map(|o| (o, false));
                let out = out.or_else(|| old.enters.map(|o| (o, true)));
                let steps = out.into_iter().chain(new.enters.map(|o| (o, false)));
                if let Some(t) = self.turning.iter_mut().find(|t| t.who == k) {
                    t.steps.extend(steps);
                } else {
                    self.turning.push(Turning {
                        who: k,
                        since: now,
                        steps: steps.collect(),
                    });
                }
            }
        }
        // In a picture everything has come to rest.
        self.lay((now > f64::MIN).then_some(now));
        self.shine();
    }

    /// Everything that is changing takes its steps up to a moment.
    pub fn turn(&mut self, now: f64) {
        if self.rig.pass(&self.world.areas[self.index], now) {
            self.follow(now);
        }
        let mut turning = std::mem::take(&mut self.turning);
        turning.retain(|t| {
            let mut left = (now - t.since) as f32;
            for (o, back) in &t.steps {
                if left < o.seconds {
                    let last = o.frames.saturating_sub(1);
                    let n = ((left / o.seconds * f32::from(o.frames)) as u16).min(last);
                    let s = &mut self.things[t.who];
                    (s.body.strip, s.hold) = (o.strip, Some(if *back { last - n } else { n }));
                    return true;
                }
                left -= o.seconds;
            }
            self.rest(t.who);
            false
        });
        self.turning = turning;
        self.ebb(now);
    }

    /// Lays the ground anew if any of it has changed. What dries or drowns from this moment on takes its time;
    /// without one it is done at once.
    fn lay(&mut self, now: Option<f64>) {
        let own = &self.world.areas[self.index];
        let mine = self.rig.ground(own);
        let turn = self.tide.turn;
        if mine != self.tide.made {
            let waits = self.studio.orders.is_some();
            let px = self.studio.art.px();
            self.tide.follow((own, &self.content), mine, now, waits, px);
        }
        // What is on its way has the liquid below it.
        let mut ground: std::collections::BTreeMap<(i32, i32), (Point, Tile)> =
            std::collections::BTreeMap::new();
        for (p, t) in self.staged.iter().chain(&self.tide.made) {
            ground.insert((p.y, p.x), (*p, *t));
        }
        ground.retain(|_, (p, t)| !self.tide.moves(*p) && own.tile(*p) != Some(&*t));
        let ground: Arc<Vec<(Point, Tile)>> = Arc::new(ground.into_values().collect());
        let spans = |i: &&u32| {
            let thing = own.things.get(**i as usize).map(|t| usize::from(t.thing));
            let thing = thing.and_then(|t| self.content.things.iter().nth(t));
            thing.is_some_and(|t| t.2.span.is_some())
        };
        let gone: Vec<u32> = self.hides.iter().filter(spans).copied().collect();
        if self.turn.0 == ground && self.turn.1 == gone {
            if self.tide.turn != turn {
                self.lay_tide();
            }
            return;
        }
        let bare = ground.is_empty() && gone.is_empty();
        self.turned = (!bare).then(|| turned(own, &ground, &gone));
        self.turn = (ground, gone);
        // The same ground has the same name, whenever it comes.
        let known = self.names.iter().position(|(laid, _)| *laid == self.turn);
        let named = known.map(|i| self.names.remove(i));
        let named = named.unwrap_or_else(|| (self.turn.clone(), next_id()));
        self.land = named.1;
        self.names.push(named);
        if self.names.len() > NAMES {
            self.names.remove(0);
        }
        self.memory.forget();
        self.lay_tide();
    }

    fn shine(&mut self) {
        let own = &self.world.areas[self.index];
        let px = self.studio.art.px();
        let lamp = self.rig.lamp.and_then(|i| own.things.get(i as usize));
        let pace = self.paces.at(Mover::Works);
        self.beams = lamp.map_or_else(Vec::new, |lamp| {
            let tiles = self.rig.beam.iter();
            tiles
                .filter_map(|((y, x), ways)| {
                    let at = Point::new(x * px + px / 2, y * px + px / 2);
                    Some((
                        at,
                        i32::from(lamp.level) * px,
                        self.studio.art.beam(lamp, *ways)?.paced(pace),
                    ))
                })
                .collect()
        });
    }

    fn find(&self, index: usize) -> Option<usize> {
        let number = |t: &Standing| match t.who {
            Who::Thing(i) => i,
            Who::Actor(_) => usize::MAX,
        };
        self.things.binary_search_by_key(&index, number).ok()
    }

    /// What it is, and its seed.
    pub fn known_as(&self, who: Who) -> Option<(u16, u64)> {
        let of = |t: &Standing| (t.thing, t.seed);
        match who {
            Who::Thing(i) => self.find(i).map(|k| of(&self.things[k])),
            Who::Actor(id) => {
                let a = self.cast.iter().find(|a| a.actor.id == id);
                a.map(|a| &a.now).or_else(|| self.alive.other(id)).map(of)
            }
        }
    }

    /// Where it is now, in pixels.
    pub fn spot(&self, who: Who) -> Option<Point> {
        match who {
            Who::Thing(i) => Some(self.things[self.find(i)?].at),
            Who::Actor(id) => {
                let a = self.cast.iter().find(|a| a.actor.id == id);
                let a = a.map(|a| &a.now).or_else(|| self.alive.other(id));
                a.filter(|t| !t.gone).map(|t| t.at)
            }
        }
    }

    // The stage.

    /// Takes what is seen from now on. Until the next, only [`Scene::walk`] is needed. With the eyes of somebody who
    /// has been looking on, nobody comes or goes before them all of a sudden.
    pub fn play(&mut self, act: &Act, watched: Option<(Eyes, f64)>) {
        let (old_hides, mut others) = (self.hides.clone(), Vec::new());
        if self.hides != act.hides {
            for (list, gone) in [(self.hides.clone(), false), (act.hides.clone(), true)] {
                for i in list.iter() {
                    for k in self.all_of(*i as usize) {
                        self.things[k].gone = gone;
                    }
                }
            }
            self.hides = act.hides.clone();
        }
        let last = f32::from(tiles::Pane::LAST);
        let homes: Vec<u8> = act.homes.iter().map(|h| (h * last).ceil() as u8).collect();
        if self.homes.1 != homes {
            self.homes = (next_id(), homes);
        }
        self.staged = act.ground.clone();
        self.lay(watched.map(|w| w.1));
        if let Some((eyes, now)) = watched {
            others = self.swap_hides(&old_hides, &act.hides, eyes, now);
        }
        let before = std::mem::take(&mut self.cast);
        for actor in &act.actors {
            let clip = match &actor.clip {
                Some(name) => Clip::named(name),
                None if actor.asleep => Clip::Sleep,
                None => Clip::Idle,
            };
            let Some(body) = self.actor(&actor.placed, clip, actor.placed.facing) else {
                continue;
            };
            let p = actor.placed.at;
            let px = self.studio.art.px();
            let foot = Point::new(p.x * px + body.at.x, p.y * px + body.at.y);
            if let Some(l) = body.light {
                let far = ((l.reach * 1.5 + l.height) * px as f32) as i32 + 1;
                self.farthest = self.farthest.max(far);
            }
            let held = Held::of(
                &*self.studio.art,
                &self.content,
                &actor.placed,
                body.strip,
                &actor.holds.iter().map(|t| Ref::new(*t)).collect::<Vec<_>>(),
            );
            let held = held.map(|h| h.paced(body.strip.pace(), |i| self.pace_of(i.index)));
            let own = Rng::new(actor.placed.seed);
            let mut now = Standing {
                who: Who::Actor(actor.id),
                thing: actor.placed.thing,
                gone: false,
                lost: false,
                sunk: 0,
                body,
                at: foot,
                z: 0,
                ahead: own.fork("clock").range(0.0, 16.0) as f32,
                seed: actor.placed.seed,
                roams: true,
                idle: body.strip,
                hold: None,
                dark: false,
                set: false,
                dusk: evening(
                    &self.world,
                    &self.content,
                    actor.placed.thing,
                    actor.placed.seed,
                ),
                left: false,
                flashes: false,
                held: held.map(Arc::new),
                turned: f64::MIN,
            };
            self.set_foot(&mut now, foot, actor.placed.level);
            let actor = actor.clone();
            let way = None;
            self.cast.push(Acting { actor, now, way });
        }
        if let Some((eyes, now)) = watched {
            self.meet(before, eyes, now);
            for a in others {
                self.cast.retain(|b| b.actor.id != a.actor.id);
                self.cast.push(a);
            }
        }
        self.tend(act);
        self.soon_at = None;
    }

    /// Puts out the lights that somebody has to keep where nobody does.
    fn tend(&mut self, act: &Act) {
        let content = &self.content;
        let known = content.things.len();
        let area = &self.world.areas[self.index];
        for t in self
            .things
            .iter_mut()
            .filter(|t| usize::from(t.thing) < known)
        {
            let posts = &content.things[Ref::new(t.thing)].posts;
            let (Who::Thing(i), true) = (&t.who, posts.iter().any(|p| p.keeps)) else {
                continue;
            };
            let at = area.things[*i].at;
            let here = |p: &content::Post| {
                let tile = Point::new(at.x + i32::from(p.at.0), at.y + i32::from(p.at.1));
                act.actors.iter().any(|a| {
                    a.placed.at == tile && a.walk.is_none() && a.clip.as_deref() == Some(&p.acts)
                })
            };
            t.left = !posts.iter().filter(|p| p.keeps).any(here);
        }
    }

    fn lives(&self, thing: u16) -> bool {
        self.content.grown_of(thing).is_some()
            || usize::from(thing) < self.content.things.len()
                && self.content.things[Ref::new(thing)].actor.is_some()
    }

    /// A way between a tile and where one does not look, or a door or hole. If there is none, only the tile.
    fn way_out(&mut self, tile: Point, eyes: Eyes) -> Vec<Point> {
        let doors = self.doors();
        self.way_to(tile, |p| !eyes.see(p) || doors.contains(&p))
            .unwrap_or_else(|| vec![tile])
    }

    fn doors(&self) -> BTreeSet<Point> {
        let ends = self.world.links.iter().flat_map(|l| [l.from, l.to]);
        ends.filter(|e| e.0 as usize == self.index)
            .map(|e| e.1)
            .collect()
    }

    fn way_to(&mut self, from: Point, will_do: impl Fn(Point) -> bool) -> Option<Vec<Point>> {
        if self.blocked.is_none() {
            self.blocked = Some(self.solid());
        }
        let blocked = self.blocked.as_ref()?;
        coming::way(self.area(), blocked, &self.doors(), from, will_do)
    }

    /// Tiles taken by houses and by what stops feet.
    fn solid(&self) -> BTreeSet<Point> {
        let area = &self.world.areas[self.index];
        let mut out = BTreeSet::new();
        for t in &area.things {
            let known = usize::from(t.thing) < self.content.things.len();
            if !known || !self.content.things[Ref::new(t.thing)].solid {
                continue;
            }
            let size = self.content.things[Ref::new(t.thing)].size;
            for y in 0..i32::from(t.span.1).max(i32::from(size.1)) {
                for x in 0..i32::from(t.span.0).max(i32::from(size.0)) {
                    out.insert(Point::new(t.at.x + x, t.at.y + y));
                }
            }
        }
        for (index, b) in area.buildings.iter().enumerate() {
            let b = self.rig.gates.get(&index).unwrap_or(b);
            for (y, x) in (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (y, x)))
            {
                if b.cell(x, y) != 0 {
                    out.insert(Point::new(b.at.x + x, b.at.y + y));
                }
            }
        }
        out
    }

    /// Lets those who are new come, those who are somewhere else go there, and those who are no more leave.
    fn meet(&mut self, before: Vec<Acting>, eyes: Eyes, now: f64) {
        let mut cast = std::mem::take(&mut self.cast);
        for a in &mut cast {
            if a.actor.walk.is_some() || !self.lives(a.now.thing) {
                continue;
            }
            let at = a.actor.placed.at;
            let tiles = match before.iter().find(|b| b.actor.id == a.actor.id) {
                Some(b) if b.actor.walk.is_none() => {
                    let was = b.actor.placed.at;
                    if was == at {
                        a.way = b.way.clone().filter(|w| !w.leaves);
                        continue;
                    }
                    if !eyes.see(at) && !eyes.see(was) {
                        continue;
                    }
                    self.way_to(was, |p| p == at)
                }
                // Whoever had a way was told where it ends.
                Some(_) => continue,
                None if !eyes.see(at) => continue,
                None => {
                    let mut way = self.way_out(at, eyes);
                    way.reverse();
                    Some(way)
                }
            };
            a.way = tiles.map(|tiles| Way {
                tiles,
                since: now,
                leaves: false,
            });
        }
        for mut b in before {
            let stays = cast.iter().any(|a| a.actor.id == b.actor.id);
            if stays || b.now.gone || !self.lives(b.now.thing) {
                continue;
            }
            if b.way.as_ref().is_none_or(|w| !w.leaves) {
                // Those who act a thing are done with by `swap_hides`.
                let px = self.studio.art.px();
                let foot = Point::new(b.now.at.x.div_euclid(px), (b.now.at.y - 1).div_euclid(px));
                if !eyes.see(foot) || b.actor.id >> 32 == 4 {
                    continue;
                }
                b.actor.walk = None;
                b.actor.placed.at = foot;
                b.way = Some(Way {
                    tiles: self.way_out(foot, eyes),
                    since: now,
                    leaves: true,
                });
            }
            cast.push(b);
        }
        self.cast = cast;
    }

    /// The living among the things that go or come back are played by actors until they are out of sight, or there.
    fn swap_hides(&mut self, old: &[u32], new: &[u32], eyes: Eyes, now: f64) -> Vec<Acting> {
        let world = self.world.clone();
        let mut out = Vec::new();
        let mut change = |s: &mut Self, i: u32, leaves: bool| {
            let Some(t) = world.areas[s.index].things.get(i as usize) else {
                return;
            };
            if !eyes.see(t.at) || !s.lives(t.thing) {
                return;
            }
            let range = s.all_of(i as usize);
            let Some(k) = range.clone().next() else {
                return;
            };
            let mut tiles = s.way_out(t.at, eyes);
            if !leaves {
                tiles.reverse();
                // It is there once it has arrived.
                for k in range {
                    s.things[k].gone = true;
                }
            }
            let own = s.things[k].clone();
            out.push(Acting {
                actor: Actor {
                    id: plays(i),
                    placed: t.clone(),
                    holds: Vec::new(),
                    asleep: false,
                    clip: None,
                    walk: None,
                },
                now: Standing {
                    who: Who::Actor(plays(i)),
                    gone: false,
                    ..own
                },
                way: Some(Way {
                    tiles,
                    since: now,
                    leaves,
                }),
            });
        };
        for i in new.iter().filter(|i| old.binary_search(i).is_err()) {
            change(self, *i, true);
        }
        for i in old.iter().filter(|i| new.binary_search(i).is_err()) {
            change(self, *i, false);
        }
        out
    }

    /// Takes the steps of those who come and go. Whoever is not looked at is there, or gone, at once.
    fn come_and_go(&mut self, cast: &mut Vec<Acting>, watched: Option<(Eyes, f64)>) {
        let px = self.studio.art.px();
        cast.retain_mut(|a| {
            let Some(w) = a.way.clone() else { return true };
            let at = a.actor.placed.at;
            let step = watched.and_then(|(_, now)| w.at(now));
            let over = match watched {
                None => true,
                Some((eyes, _)) if w.waits() => !eyes.see(at),
                Some(_) => step.is_none(),
            };
            if over {
                if w.leaves {
                    return false;
                }
                a.way = None;
                a.now.gone = false;
                let id = a.actor.id;
                if id >> 32 == 4 {
                    for k in self.all_of(id as u32 as usize) {
                        self.things[k].gone = false;
                    }
                    return false;
                }
            }
            let facing = step.and_then(|(p, q, _)| {
                let way = (q.x - p.x, q.y - p.y);
                Dir8::ALL.into_iter().find(|d| d.delta() == way)
            });
            let (clip, facing) = match facing {
                Some(f) if !over => (Clip::Walk, f),
                _ => (Clip::Idle, a.actor.placed.facing),
            };
            // One who waits to come is not seen yet.
            a.now.gone = !over && w.waits() && !w.leaves;
            let Some(body) = self.actor(&a.actor.placed, clip, facing) else {
                return true;
            };
            a.now.wear(body);
            let (p, q, part) = step.unwrap_or((at, at, 0.0));
            let along = |a: i32, b: i32| {
                libm::round((f64::from(a) + f64::from(b - a) * part) * f64::from(px)) as i32
            };
            let foot = Point::new(along(p.x, q.x) + body.at.x, along(p.y, q.y) + body.at.y);
            let level = self.area().cell(at, Tri::S).map_or(0, |c| c.level);
            self.set_foot(&mut a.now, foot, level);
            true
        });
    }

    /// Finds out which pictures those who walk near by will need, before they do.
    fn look_ahead(&mut self, eyes: Eyes) {
        let far = eyes.wider(12);
        let mut soon = BTreeSet::new();
        let cast = std::mem::take(&mut self.cast);
        for a in &cast {
            let told = a
                .actor
                .walk
                .iter()
                .flat_map(|w| w.tiles.iter().map(|t| t.0));
            let own = a.way.iter().flat_map(|w| w.tiles.iter().copied());
            let tiles: Vec<Point> = told.chain(own).collect();
            let mut ways = BTreeSet::new();
            for t in tiles.windows(2).filter(|t| far.see(t[0])) {
                let by = (t[1].x - t[0].x, t[1].y - t[0].y);
                ways.extend(Dir8::ALL.into_iter().position(|d| d.delta() == by));
            }
            for i in &ways {
                let body = self.actor(&a.actor.placed, Clip::Walk, Dir8::ALL[*i]);
                soon.extend(body.map(|b| b.strip));
            }
            if tiles.last().is_some_and(|p| far.see(*p)) {
                let body = self.actor(&a.actor.placed, Clip::Idle, a.actor.placed.facing);
                soon.extend(body.map(|b| b.strip));
            }
        }
        self.cast = cast;
        self.soon = soon.into_iter().collect();
        self.soon_at = Some(eyes);
    }

    fn set_foot(&self, who: &mut Standing, foot: Point, level: i8) {
        let up = self.studio.art.lift(self.area(), foot);
        who.at = Point::new(foot.x, foot.y - up);
        who.z = i32::from(level) * self.studio.art.px() + up;
    }

    fn actor(&mut self, who: &Placed, clip: Clip, facing: Dir8) -> Option<Body> {
        let key = (who.thing, who.seed, clip, facing);
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let who = Placed {
            facing,
            ..who.clone()
        };
        let pace = self.pace_of(who.thing);
        let body = self.studio.art.actor(&who, clip).map(|b| Body {
            strip: b.strip.paced(pace),
            ..b
        });
        self.known.insert(key, body);
        body
    }

    /// Everybody who is on their way takes their steps up to a time. While it stands still, so do they.
    pub fn walk(&mut self, t: Time, runs: bool, watched: Option<(Eyes, f64)>) {
        let px = self.studio.art.px();
        if let Some((eyes, _)) = watched {
            let moved =
                |o: Eyes| (o.from.x - eyes.from.x).abs() + (o.from.y - eyes.from.y).abs() > 6;
            if self.soon_at.is_none_or(moved) {
                self.look_ahead(eyes);
            }
        }
        let mut cast = std::mem::take(&mut self.cast);
        self.come_and_go(&mut cast, watched);
        for a in &mut cast {
            let Some(w) = &a.actor.walk else { continue };
            a.now.gone = t < w.from || w.passes && t > w.to || w.tiles.is_empty();
            if a.now.gone {
                continue;
            }
            let last = w.tiles.len() - 1;
            let share = ((t - w.from) / (w.to - w.from).max(1e-9)).clamp(0.0, 1.0);
            let far = share * last as f64;
            let i = (far as usize).min(last.saturating_sub(1));
            let (from, to) = (w.tiles[i], w.tiles[(i + 1).min(last)]);
            let part = far - i as f64;
            let there = share >= 1.0;
            let facing = if there {
                a.actor.placed.facing
            } else {
                let (dx, dy) = (to.0.x - from.0.x, to.0.y - from.0.y);
                let way = Dir8::ALL.into_iter().find(|d| d.delta() == (dx, dy));
                way.unwrap_or(a.actor.placed.facing)
            };
            let clip = if there || !runs {
                Clip::Idle
            } else {
                Clip::Walk
            };
            let Some(body) = self.actor(&a.actor.placed, clip, facing) else {
                continue;
            };
            a.now.wear(body);
            let along = |a: i32, b: i32| {
                let own = f64::from(a) + f64::from(b - a) * part;
                libm::round(own * f64::from(px)) as i32
            };
            let foot = Point::new(
                along(from.0.x, to.0.x) + body.at.x,
                along(from.0.y, to.0.y) + body.at.y,
            );
            let level = if part < 0.5 { from.1 } else { to.1 };
            self.set_foot(&mut a.now, foot, level);
            if self.area().kind != core_::AreaKind::Surface {
                a.now.z -= doors::under(self.area(), from.0, to.0, part, px);
            }
        }
        self.cast = cast;
    }

    /// Puts a thing on another spot of the map, for whoever moves the living.
    pub fn put(&mut self, index: usize, at: Point, level: i8) {
        let Some(i) = self.find(index) else { return };
        let up = self.studio.art.lift(self.area(), at);
        let at = Point::new(at.x, at.y - up);
        self.moves(i, at);
        if !std::mem::replace(&mut self.things[i].roams, true) {
            self.roaming.push(i as u32);
        }
        self.things[i].at = at;
        self.things[i].z = i32::from(level) * self.studio.art.px() + up;
    }

    /// Finds something of the map under the chunk of where it will be, by its number here.
    fn moves(&mut self, i: usize, at: Point) {
        let side = self.studio.art.px() * CHUNK;
        let (across, last) = (self.base.across, self.grid.len() as i32 - 1);
        let chunk = |p: Point| {
            (p.y.div_euclid(side) * across + p.x.div_euclid(side)).clamp(0, last) as usize
        };
        let (old, new) = (chunk(self.things[i].at), chunk(at));
        if old != new {
            self.grid[old].retain(|&k| k as usize != i);
            self.grid[new].push(i as u32);
        }
    }
}

impl Supply for Scene {
    fn realm(&self) -> u64 {
        self.studio.realm
    }

    fn told(&self, id: StripId) -> (String, Vec<(&'static str, String)>) {
        self.studio.art.told(id)
    }

    fn land(&self) -> u64 {
        self.land | self.paces.ground() << 40
    }

    fn patches(&self) -> Option<&Arc<BTreeMap<Point, u64>>> {
        self.patches.as_ref()
    }

    fn place(&self) -> u64 {
        self.place
    }

    fn tide(&self) -> &[Raised] {
        &self.tide.shown
    }

    fn shown(&self) {
        self.seen.store(self.tide.turn, Ordering::Relaxed);
    }

    fn gloom(&self) -> Option<(u32, &[f32])> {
        let across = self.area().w * crate::gloom::FINE;
        (!self.base.gloom.is_empty()).then_some((across as u32, &self.base.gloom))
    }

    fn aura(&self) -> Option<(u32, &[[u8; 4]])> {
        (!self.base.aura.is_empty()).then_some((self.area().w as u32, &self.base.aura))
    }

    fn shore(&self) -> Option<Arc<Shore>> {
        let whole = |area: &Area| Shore::of(area, &self.content).map(Arc::new);
        let own = || whole(&self.world.areas[self.index]);
        let own = self.base.shore.get_or_init(own).as_ref();
        let Some(turned) = &self.turned else {
            return own.cloned();
        };
        // Where there was no liquid at all, there may be some now.
        own.map_or_else(
            || whole(turned),
            |s| {
                let tiles = self.turn.0.iter().map(|t| t.0);
                s.changed(turned, &self.content, tiles).map(Arc::new)
            },
        )
    }

    fn px(&self) -> i32 {
        self.studio.art.px()
    }

    fn reach(&self) -> i32 {
        tiles::NEAR
    }

    fn palette(&self) -> &Palette {
        self.studio.art.palette()
    }

    fn room(&self, id: StripId) -> Option<[i32; 4]> {
        self.studio.art.room(id)
    }

    fn room_soon(&self, id: StripId, patience: Duration) -> Option<Option<[i32; 4]>> {
        self.studio.art.room_soon(id, patience)
    }

    fn wades(&self, id: StripId) -> bool {
        self.studio.art.wades(id)
    }

    fn strip(&self, id: StripId) -> Fetch {
        self.wanted(id, 0)
    }

    fn highlight(&self, sprite: &Sprite, strip: StripId, drawing: u16, out: &mut Vec<Dot>) {
        if self.highlights.contains(&(sprite.strip, sprite.at)) {
            let known = self
                .studio
                .masks
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(mask) = known.get(&strip) {
                mask.outline(sprite.at, 0.0, Some(drawing), out);
            }
        }
    }

    fn drawings(&self, id: StripId) -> Option<u16> {
        self.studio.art.lasts(id).map(|l| l.0)
    }

    fn wanted(&self, id: StripId, far: i32) -> Fetch {
        let s = &self.studio;
        let got = match &s.orders {
            Some(o) => o.ask(id, far, || s.art.kin(id)),
            None => s.art.strip(id),
        };
        if let Fetch::Ready(strip) = &got
            && has_mask(id)
        {
            let mut known = s.masks.lock().unwrap_or_else(PoisonError::into_inner);
            known.entry(id).or_insert_with(|| Arc::new(Mask::of(strip)));
        }
        got
    }

    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        self.some_pieces(chunk, CHUNK).unwrap_or_default()
    }

    fn some_pieces(&self, chunk: Point, rows: i32) -> Option<Vec<Piece>> {
        let area = self.area();
        let some =
            chunk.x >= 0 && chunk.y >= 0 && chunk.x * CHUNK < area.w && chunk.y * CHUNK < area.h;
        if some {
            let art = &self.studio.art;
            let mut all = art.with_walls(area, self.land, chunk, rows, &self.rig.gates)?;
            art.pace(&mut all, &self.paces);
            Some(all)
        } else {
            Some(Vec::new())
        }
    }

    fn mirrored(&self, id: StripId, deep: bool) -> Option<StripId> {
        self.studio.art.mirrored(id, deep)
    }

    fn decks(&self, chunk: Point) -> Vec<Point> {
        self.studio.art.decks(self.area(), chunk)
    }

    fn tier(&self) -> i32 {
        i32::from(self.area().wall_depth(Dir8::S))
    }

    fn homes(&self) -> (u64, &[u8]) {
        (self.homes.0, &self.homes.1)
    }

    fn swap(&self, id: u16) -> Vec<(u16, u16)> {
        self.studio.art.swap(id)
    }
}

impl Around for Scene {
    fn px(&self) -> i32 {
        self.studio.art.px()
    }

    fn ground(&self, at: Point) -> Option<Ground> {
        let px = self.studio.art.px();
        let tile = Point::new(at.x.div_euclid(px), at.y.div_euclid(px));
        let f = |v: i32| (v.rem_euclid(px) as f32 + 0.5) / px as f32;
        let area = self.area();
        let cell = area.cell(tile, Tri::at(f(at.x), f(at.y)))?;
        (cell.form != Form::Void).then(|| Ground {
            z: i32::from(cell.level) * px,
            liquid: matches!(cell.form, Form::Liquid { .. }),
        })
    }

    fn sources(&self, of: &Origin, from: Point, to: Point, out: &mut Vec<Source>) {
        let inside = |p: Point| p.x >= from.x && p.y >= from.y && p.x <= to.x && p.y <= to.y;
        let px = self.studio.art.px() as f32;
        match of {
            Origin::Air | Origin::Liquid | Origin::Mark(_) | Origin::Others => {}
            Origin::Falls => out.extend(self.base.falls.iter().filter(|s| inside(s.at))),
            Origin::Chimneys => {
                let up = |i: u16| self.homes.1.get(usize::from(i)).is_none_or(|up| *up > 1);
                // The smoke is as far up the picture as the roof is high.
                let all = self.base.chimneys.iter().filter(|c| up(c.0)).map(|c| c.1);
                out.extend(all.filter(|s| inside(Point::new(s.at.x, s.at.y - s.up))));
            }
            Origin::Flames(least) => out.extend(self.near(from, to).filter_map(|t| {
                if self.is_out(t) {
                    return None;
                }
                let l = t.light().filter(|l| l.flicker >= *least)?;
                let fires = self.studio.art.fires(t.body.strip)?;
                fires
                    .frames
                    .iter()
                    .flatten()
                    .find(|f| f.sheds.as_ref().is_some_and(|s| s.0 == "fire"))?;
                let at = Point::new(t.at.x + t.body.light_at.x, t.at.y + t.body.light_at.y);
                inside(at).then_some(Source {
                    at,
                    z: t.z,
                    // The particle says how high above a flame of half a tile it starts.
                    up: ((l.height - 0.5) * px) as i32 + t.body.light_at.y,
                    seed: t.seed,
                })
            })),
            Origin::Things(tag) => {
                let carries = |thing: u16| {
                    usize::from(thing) < self.content.things.len()
                        && self.content.things[Ref::new(thing)]
                            .tags
                            .iter()
                            .any(|t| t.0 == tag.0)
                };
                out.extend(self.near(from, to).filter_map(|t| {
                    (inside(t.at) && carries(t.thing)).then_some(Source {
                        at: t.at,
                        z: t.z,
                        up: 0,
                        seed: t.seed,
                    })
                }));
            }
        }
    }

    fn open_sky(&self) -> bool {
        self.area().dim.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks::Looks;
    use core_::AreaKind;
    use pact::stage::Walk;

    /// A pool with a drain on its bank, and something in it that stands on a floor.
    #[test]
    fn all_of_a_pool_drains_and_nothing_floats_on_it() {
        let content = Arc::new(Content::embedded().unwrap());
        let mut area = Area::new("pool", AreaKind::Built, 20, 20);
        area.tiles.fill(Tile::all(Cell {
            form: Form::Floor,
            ..Cell::default()
        }));
        let water = content.materials.iter().find(|m| m.2.liquid.is_some());
        let water = Cell {
            form: Form::Liquid { depth: 1 },
            material: water.unwrap().0.index,
            ..Cell::default()
        };
        let pool: Vec<Point> = (5..9)
            .flat_map(|y| (4..12).map(move |x| Point::new(x, y)))
            .collect();
        for p in &pool {
            *area.tile_mut(*p).unwrap() = Tile::all(water);
        }
        let does = |t: &content::Thing, f: fn(&content::Effect) -> bool| {
            t.mechanism.iter().any(|m| m.does.iter().any(f))
        };
        let drain = |t: &content::Thing| does(t, |e| matches!(e, content::Effect::Level(_)));
        let plain = |t: &content::Thing| {
            t.mechanism.is_none()
                && t.solid
                && t.actor.is_none()
                && t.stands == content::Stands::Floor
                && t.size == (1, 1)
        };
        let find = |f: &dyn Fn(&content::Thing) -> bool| {
            content.things.iter().find(|t| f(t.2)).unwrap().0.index
        };
        for (thing, at) in [
            (find(&drain), Point::new(7, 4)),
            (find(&plain), Point::new(7, 7)),
        ] {
            area.things.push(Placed {
                thing,
                at,
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                seed: 5,
                role: None,
            });
        }
        let world = Arc::new(World {
            areas: vec![area],
            ..World::default()
        });
        let studio = Studio::patient(Arc::new(Looks::new(content.clone(), 16)));
        let guide = Guide::default();
        let base = Arc::new(Base::of(&world, &guide, 0, &studio, &content));
        let come = || {
            let (world, studio) = (world.clone(), studio.clone());
            Scene::on(base.clone(), world, &guide, studio, content.clone(), None)
        };
        let mut scene = come();
        scene.turn(0.0);
        let stands = |s: &Scene| {
            let mut out = Vec::new();
            s.sprites(Point::new(0, 0), Point::new(320, 320), &mut out);
            let there = out.iter().find(|s| s.at.y > 7 * 16);
            there.map(|s| s.at.y)
        };
        let dry = |s: &Scene| {
            let floor = |p: &&Point| s.area().cell(**p, Tri::N).unwrap().form == Form::Floor;
            pool.iter().filter(floor).count()
        };
        assert_eq!((stands(&scene), dry(&scene)), (None, 0));
        let (wet, place) = (scene.land(), scene.place());
        scene.switch(0, 10.0);
        // It comes up a pixel at a time, with what stands on it.
        let mut rows = Vec::new();
        for i in 0..200 {
            scene.turn(10.0 + f64::from(i) * 0.05);
            rows.extend(stands(&scene));
            if i == 10 {
                assert!(scene.tide().len() >= pool.len());
            }
        }
        let steps = rows.windows(2).map(|r| r[0] - r[1]);
        assert!(steps.clone().all(|s| (0..=1).contains(&s)), "{rows:?}");
        assert!(steps.sum::<i32>() > 0);
        assert_eq!(dry(&scene), pool.len());
        assert!(scene.tide().is_empty() && scene.land() != wet);
        // Whoever comes there anew finds it as it was at first.
        let mut anew = come();
        anew.turn(0.0);
        assert_eq!((stands(&anew), dry(&anew)), (None, 0));
        assert!(anew.land() == wet && anew.place() != place);
        let (full, again) = (anew.shore().unwrap(), anew.shore().unwrap());
        assert!(Arc::ptr_eq(&full, &again));
        assert_eq!(scene.shore(), None);
        // Down again, turned back halfway, and down for good.
        scene.switch(0, 30.0);
        scene.turn(30.5);
        let down = scene.tide()[0].down;
        assert!(down > 0);
        scene.switch(0, 30.5);
        scene.turn(30.5);
        assert_eq!(scene.tide()[0].down, down);
        scene.switch(0, 30.6);
        scene.turn(40.0);
        assert_eq!((stands(&scene), dry(&scene)), (None, 0));
        assert_eq!((scene.land(), scene.place()), (wet, place));
    }

    #[test]
    fn nobody_comes_or_goes_before_ones_eyes() {
        let content = Arc::new(Content::embedded().unwrap());
        let floor = Cell {
            form: Form::Floor,
            ..Cell::default()
        };
        let mut area = Area::new("field", AreaKind::Surface, 60, 60);
        area.tiles.fill(Tile::all(floor));
        let world = Arc::new(World {
            areas: vec![area],
            ..World::default()
        });
        let art = Arc::new(Looks::new(content.clone(), 16));
        let mut scene = Scene::new(world, 0, Studio::patient(art), content.clone());
        let folk = content.things.iter().position(|t| t.2.actor.is_some());
        let guest = Actor {
            id: 7,
            placed: Placed {
                thing: folk.unwrap() as u16,
                at: Point::new(30, 30),
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                seed: 5,
                role: None,
            },
            holds: Vec::new(),
            asleep: false,
            clip: None,
            walk: None,
        };
        let with = Act {
            actors: vec![guest],
            ..Act::default()
        };
        let eyes = Eyes {
            from: Point::new(20, 24),
            to: Point::new(40, 36),
        };
        let tile = |s: &Scene| {
            let p = s.spot(Who::Actor(7))?;
            Some(Point::new(p.x.div_euclid(16), (p.y - 1).div_euclid(16)))
        };
        // Follows them for a while and says where they were first and last.
        let follow = |scene: &mut Scene, from: f64| {
            let mut seen: Vec<Option<Point>> = Vec::new();
            for i in 0..600 {
                scene.walk(0.0, true, Some((eyes, from + f64::from(i) / 60.0)));
                let now = tile(scene);
                if let Some(Some(old)) = seen.last() {
                    let step = now.map_or(0, |p| (p.x - old.x).abs().max((p.y - old.y).abs()));
                    assert!(step <= 1, "a leap from {old:?} to {now:?}");
                    assert!(
                        now.is_some() || !eyes.wider(-1).see(*old),
                        "gone at {old:?}"
                    );
                }
                seen.push(now);
            }
            (seen[0], seen[599])
        };

        scene.play(&Act::default(), None);
        scene.play(&with, Some((eyes, 0.0)));
        let (first, last) = follow(&mut scene, 0.0);
        assert!(first.is_some_and(|p| !eyes.wider(-1).see(p)), "{first:?}");
        assert_eq!(last, Some(Point::new(30, 30)));

        scene.play(&Act::default(), Some((eyes, 100.0)));
        let (first, last) = follow(&mut scene, 100.0);
        assert_eq!((first, last), (Some(Point::new(30, 30)), None));

        // Who has not been looking on finds them there.
        scene.play(&with, None);
        assert_eq!(tile(&scene), Some(Point::new(30, 30)));

        // Whoever is still on the way here does not wait at the door until they have come.
        let mut comes = with.clone();
        let tiles = (25..=30).map(|y| (Point::new(30, y), 0)).collect();
        comes.actors[0].walk = Some(Walk {
            from: 10.0,
            to: 11.0,
            tiles: Arc::new(tiles),
            passes: false,
        });
        scene.play(&comes, None);
        let mut at = |t: Time| {
            scene.walk(t, true, None);
            tile(&scene)
        };
        assert_eq!(at(9.0), None);
        assert_eq!(at(10.0), Some(Point::new(30, 25)));
        assert_eq!(at(12.0), Some(Point::new(30, 30)));
    }
}
