//! Looking at a world: camera, clock, choices. Knows neither window nor page; both only pass on what is wished.

use crate::about::{Card, Hit, Telling};
use crate::book::{Image, portrait};
use crate::chart::{self, Banner, Country, Lettering, Sign, Wish};
use crate::coming::Eyes;
use crate::country;
use crate::drift::{Air, Blaze, Moment, drift, thrown};
use crate::export;
use crate::frame::{Dot, Fetch, Frame, Lamp, Light, Overlay, Sprite, StripId, Supply};
use crate::gauge::{self, Gauge};
use crate::guide::{Guide, Mark};
use crate::kiln::Store;
use crate::knobs::{Knob, Knobs};
use crate::maker::{Found, Maker};
use crate::mini::{self, Mini};
use crate::mood;
use crate::notes::{self, Note, Notes, Pick, Spot, What as Meant};
use crate::overview::Overview;
use crate::render::{Renderer, Stats, Times};
use crate::rig::Rig;
use crate::room::Room;
use crate::rule;
use crate::scene::{Base, Clip, Scene, Studio, Who};
use crate::settings::{self, Graphics, Pace, What};
use crate::shade::Shades;
use crate::sheets::Sheets;
use crate::sky;
use crate::snow::{Ask, Sky, Snow};
use crate::tempo::{Paces, Smooth};
use crate::views::Stage as Shown;
use crate::work::{self, Part};
use content::mood::{Flashes, Over};
use content::storeys;
use content::{Content, Kind, Mood, Particle, Recipe, Ref, Thing};
use core_::{AreaKind, Dir8, Placed, Point, World};
use pact::stage::{Act, Clock, Stage, Time};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

/// Seconds a day takes while the clock runs.
const DAY: f64 = 240.0;
/// Seconds an event takes to come or go.
const EVENT: f32 = 3.0;
/// The line round what is noted, as round people and things.
const PICKED: [u8; 3] = [255, 226, 150];
/// Areas whose [`Base`] is kept, so that a house, its cellar and the surface are gone between without a wait.
const BASES: usize = 4;

/// What is remembered from one visit to the next.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub seed: u64,
    /// How the world is made beside that: see [`Recipe::dials`].
    pub dials: BTreeMap<String, String>,
    pub hour: f32,
    /// Since the world began.
    pub day: u32,
    pub playing: bool,
    pub graphics: Graphics,
    /// By its number in [`ZOOMS`], but kept by how large it makes things, as there may be others some day.
    #[serde(with = "times")]
    pub zoom: usize,
    pub events: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 1,
            dials: BTreeMap::new(),
            hour: 17.5,
            day: 0,
            playing: false,
            graphics: Graphics::default(),
            zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(2)).unwrap_or(0),
            events: Vec::new(),
        }
    }
}

impl Settings {
    pub fn read(text: &str) -> Self {
        let whole = ron::from_str(text);
        let mut s: Self = whole.unwrap_or_else(|_| {
            let kept = readable(text, &|t| ron::from_str::<Self>(t).is_ok());
            ron::from_str(&kept).unwrap_or_default()
        });
        if !matches!(ZOOMS.get(s.zoom), Some(Zoom::Near(_))) {
            s.zoom = Self::default().zoom;
        }
        s
    }

    /// Leaves the world of a seed that could not be made for the usual one. Whether that is another.
    pub fn leave(&mut self, seed: u64) -> bool {
        let usual = Self::default();
        if self.seed != seed || self.recipe() == usual.recipe() {
            return false;
        }
        (self.seed, self.dials) = (usual.seed, usual.dials);
        true
    }

    pub fn recipe(&self) -> Recipe {
        Recipe {
            seed: self.seed,
            dials: self.dials.clone(),
        }
    }

    /// Pixels per tile.
    pub fn density(&self) -> i32 {
        self.graphics.value(What::Density) as i32
    }

    pub fn write(&self) -> String {
        ron::to_string(self).unwrap_or_default()
    }
}

/// A zoom as it is kept.
mod times {
    use super::{Settings, ZOOMS, Zoom};
    use serde::{Deserialize, Deserializer, Serializer};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Kept {
        Times(String),
        /// As it was kept at first.
        Number(usize),
    }

    pub fn serialize<S: Serializer>(at: &usize, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&match ZOOMS.get(*at) {
            Some(Zoom::Near(n)) => n.to_string(),
            // The map is not come back to.
            _ => String::new(),
        })
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<usize, D::Error> {
        Ok(match Kept::deserialize(from)? {
            Kept::Number(i) => i,
            Kept::Times(t) => ZOOMS
                .iter()
                .position(|z| matches!(z, Zoom::Near(n) if n.to_string() == t))
                .unwrap_or_else(|| Settings::default().zoom),
        })
    }
}

/// The fields of a struct in RON without those that `fits` cannot read, as a struct again. Where only a part of a field
/// cannot be read, the rest of it stays.
fn readable(text: &str, fits: &dyn Fn(&str) -> bool) -> String {
    let mut kept = String::new();
    for field in fields(text) {
        let whole = |f: &str| format!("({kept}{f},)");
        let good = if fits(&whole(field)) {
            Some(field.to_owned())
        } else {
            field
                .split_once(':')
                .filter(|(_, of)| of.starts_with('('))
                .map(|(name, of)| {
                    let of = readable(of, &|of| fits(&whole(&format!("{name}:{of}"))));
                    format!("{name}:{of}")
                })
                .filter(|f| fits(&whole(f)))
        };
        if let Some(good) = good {
            kept = format!("{kept}{good},");
        }
    }
    format!("({kept})")
}

/// What lies between the commas of a struct in RON.
fn fields(text: &str) -> Vec<&str> {
    let text = text.trim();
    let text = text.strip_prefix('(').unwrap_or(text);
    let text = text.strip_suffix(')').unwrap_or(text);
    let (mut deep, mut quoted, mut escaped) = (0, false, false);
    let mut out = Vec::new();
    let mut from = 0;
    for (i, c) in text.char_indices() {
        if quoted {
            quoted = escaped || c != '"';
            escaped = c == '\\' && !escaped;
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' | '[' | '{' => deep += 1,
            ')' | ']' | '}' => deep -= 1,
            ',' if deep == 0 => {
                out.push(text[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(text[from..].trim());
    out.retain(|f| !f.is_empty());
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zoom {
    /// The map: tiles per pixel of it, and how often that pixel is enlarged.
    Far(i32, u32),
    /// The world itself, enlarged this often.
    Near(u32),
}

pub const ZOOMS: [Zoom; 13] = [
    Zoom::Far(8, 1),
    Zoom::Far(4, 1),
    Zoom::Far(2, 1),
    Zoom::Far(1, 1),
    Zoom::Far(1, 2),
    Zoom::Far(1, 4),
    Zoom::Far(1, 8),
    Zoom::Near(1),
    Zoom::Near(2),
    Zoom::Near(3),
    Zoom::Near(4),
    Zoom::Near(6),
    Zoom::Near(8),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Switch {
    Lamps,
    Shadows,
    Particles,
    Playing,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Took {
    /// Everything on this side of the card: what is in view, particles, light, recording.
    pub cpu: Duration,
    /// What went into asking what happens and putting everybody where they are.
    pub stage: Duration,
    /// Waiting for the window to hand out a picture to draw on and to take it back. None of it is in `cpu`.
    pub wait: Duration,
    pub stats: Stats,
}

struct Left {
    area: usize,
    centre: (f64, f64),
    near: Option<usize>,
    opening: Option<Sight>,
}

/// A box of tiles: its north-west one, and how wide and high it is.
type Sight = (Point, (u16, u16));

pub struct Viewer {
    pub settings: Settings,
    pace: Pace,
    smooth: Smooth,
    pub gauge: Gauge,
    /// What was known when the card was last lost, for the next report.
    pub lost: Option<String>,
    /// See [`Renderer::covered`].
    pub covered: bool,
    /// Something else is looked at in front of the world, which then only needs to be drawn now and then.
    pub behind: bool,
    content: Arc<Content>,
    maker: Arc<dyn Maker>,
    world: Option<Arc<World>>,
    guide: Arc<Guide>,
    /// How the parts of areas were left.
    rigs: BTreeMap<usize, Rig>,
    /// Of the areas one was in last, that of now at the end.
    bases: Vec<Arc<Base>>,
    studio: Option<Studio>,
    scene: Option<Scene>,
    overviews: Vec<Overview>,
    /// Of the area that is shown, for the map.
    countries: Vec<Country>,
    mini: Option<Mini>,
    /// In tiles.
    centre: (f64, f64),
    trail: Vec<(usize, (f64, f64))>,
    follow: Option<Who>,
    window: (u32, u32),
    /// Asked for before there was a world.
    going: Option<export::Place>,
    /// What a new world is looked at first, until somebody looks elsewhere.
    opening: Option<Sight>,
    /// A zoom that nobody chose, until somebody does.
    near: Option<usize>,
    seconds: f64,
    /// The zoom at which the world itself was seen last, for coming back from the map.
    close: Option<usize>,
    /// Where one was when the map was opened.
    left: Option<Left>,
    /// The part of the window that is drawn, for pictures too large to be drawn at once: its corner in window pixels,
    /// a whole number of world pixels from that of the window, and its size.
    pub part: Option<((u32, u32), (u32, u32))>,
    /// Time spent since the last picture on what happens.
    asked: Duration,
    events: Vec<(Ref<Mood>, f32)>,
    /// How wet the ground is by now, and how white with snow that was laid by hand. Both take their time to come and
    /// go. All other snow follows from the weather there was.
    ground: [f32; 2],
    snow: Snow,
    stage: Option<Arc<dyn Stage>>,
    /// What is seen now, and in which area.
    act: Option<(usize, Act)>,
    /// When and where nature was looked at last: area, hour and second.
    lived: Option<(usize, Time, f64)>,
    /// Clips everybody shows in turn, instead of what they would do.
    pub show: Vec<String>,
    /// Names and titles of what can happen.
    calendar: Vec<pact::stage::Event>,
    /// Those of them that go on here.
    on: Vec<usize>,
    page: usize,
    /// Zoom asked for by gestures and not yet a whole step.
    pinch: f64,
    /// What the maker is doing, while it is.
    progress: Option<String>,
    /// How much of it is done, 0 to 1.
    share: f32,
    wish: Option<Recipe>,
    /// What the maker is at work on.
    making: Option<Recipe>,
    stop: bool,
    sprites: Vec<Sprite>,
    soon: Vec<StripId>,
    lamps: Vec<Lamp>,
    shades: Shades,
    walls: rule::Walls,
    dots: Vec<Dot>,
    air: Air,
    blazes: Vec<Blaze>,
    /// Pictures are made at once rather than over the next frames, and nothing takes time to come or go.
    pub patient: bool,
    /// Everything stays as it was made, whatever anybody tells of it.
    pub still: bool,
    /// Pictures are made by someone else, who watches [`Viewer::studio`].
    away: bool,
    store: Option<Store>,
    /// Where in the window somebody points without pressing.
    pointer: Option<(f64, f64)>,
    pointed: Option<Hit>,
    /// What there is to be told of.
    picked: Option<Hit>,
    pub notes: Notes,
    pub sheets: Sheets,
    /// What was switched, in which areas.
    switched: Vec<(usize, u32)>,
    /// Cards told so far, for a quarter of an hour of the world. Growing a creature takes a while.
    told: HashMap<Hit, Card>,
    told_at: (usize, i64),
}

/// How wet and how white the moods of a moment make the ground.
fn weathered(content: &Content, events: &[(Ref<Mood>, f32)]) -> [f32; 2] {
    events.iter().fold([0.0; 2], |[wet, white], (m, s)| {
        let m = &content.moods[*m];
        [f32::max(wet, m.wets * s), f32::max(white, m.whitens * s)]
    })
}

impl Viewer {
    pub fn new(content: Arc<Content>, maker: Arc<dyn Maker>, settings: Settings) -> Self {
        let events: Vec<(Ref<Mood>, f32)> = settings
            .events
            .iter()
            .filter_map(|n| content.moods.find(n))
            .map(|r| (r, 1.0))
            .collect();
        let ground = weathered(&content, &events);
        Self {
            wish: Some(settings.recipe().sound(&content)),
            making: None,
            settings,
            pace: Pace::default(),
            smooth: Smooth::default(),
            covered: false,
            behind: false,
            content,
            maker,
            world: None,
            guide: Arc::default(),
            rigs: BTreeMap::new(),
            bases: Vec::new(),
            studio: None,
            scene: None,
            overviews: Vec::new(),
            countries: Vec::new(),
            mini: None,
            centre: (0.0, 0.0),
            trail: Vec::new(),
            follow: None,
            window: (1, 1),
            opening: None,
            going: None,
            near: None,
            close: None,
            left: None,
            part: None,
            seconds: 0.0,
            asked: Duration::ZERO,
            ground,
            snow: Snow::default(),
            events,
            stage: None,
            act: None,
            lived: None,
            show: Vec::new(),
            calendar: Vec::new(),
            on: Vec::new(),
            page: 0,
            pinch: 0.0,
            progress: None,
            share: 0.0,
            stop: false,
            gauge: Gauge::default(),
            lost: None,
            sprites: Vec::new(),
            soon: Vec::new(),
            lamps: Vec::new(),
            shades: Shades::default(),
            walls: rule::Walls::default(),
            dots: Vec::new(),
            air: Air::default(),
            blazes: Vec::new(),
            patient: false,
            still: false,
            away: false,
            store: None,
            pointer: None,
            pointed: None,
            picked: None,
            notes: Notes::default(),
            sheets: Sheets::default(),
            switched: Vec::new(),
            told: HashMap::new(),
            told_at: (0, 0),
        }
    }

    // Making worlds. The owner of the threads (or of the page's worker) asks `wanted` and answers with the rest.

    /// What someone should make a world by, once.
    pub fn wanted(&mut self) -> Option<Recipe> {
        let w = self.wish.take();
        if w.is_some() {
            self.making.clone_from(&w);
            self.progress = Some("Starting".into());
            self.share = 0.0;
            self.stop = false;
        }
        w
    }

    pub const fn stopping(&self) -> bool {
        self.stop
    }

    pub fn said(&mut self, word: &str, share: f32) {
        if self.progress.is_some() {
            self.progress = Some(word.into());
            self.share = share;
        }
    }

    /// The world is made, or was given up.
    pub fn made(&mut self, found: Option<Found>) {
        self.progress = None;
        let asked = self.making.take();
        let Some(Found { world, guide }) = found.filter(|f| !f.world.areas.is_empty()) else {
            return;
        };
        self.guide = Arc::new(guide);
        self.scene = None;
        self.rigs.clear();
        self.switched.clear();
        self.settings.seed = world.seed;
        if let Some(r) = asked {
            self.settings.dials = r.dials;
        }
        self.centre = (
            f64::from(world.start.x) + 0.5,
            f64::from(world.start.y) + 0.5,
        );
        let sight = world.sight;
        let world = Arc::new(world);
        let maker = &self.maker;
        self.stage = (!self.still).then(|| maker.stage(&world)).flatten();
        self.calendar = self.stage.iter().flat_map(|s| s.events()).collect();
        if self.stage.is_some() && !self.patient {
            // Laid over some other world by hand, and here nobody could take them off again.
            self.settings.events.clear();
        }
        self.world = Some(world);
        self.trail.clear();
        self.near = None;
        self.left = None;
        self.paint_again();
        self.enter(0);
        if let Some(note) = self.notes.next.take() {
            self.see_note(note);
            return;
        }
        if let Some((area, at)) = self.going.take() {
            self.go(area, at);
            return;
        }
        self.opening = sight;
        if let Some(s) = sight {
            self.show(s);
        }
    }

    /// Where to be once there is a world, instead of where it begins.
    pub const fn begin_at(&mut self, place: Option<export::Place>) {
        self.going = place;
    }

    /// Looks at a box of tiles, from further away than chosen where the window is too small for all of it. The choice
    /// itself stays as it is.
    fn show(&mut self, sight: Sight) {
        let (at, (w, h)) = sight;
        self.centre = (
            f64::from(at.x) + f64::from(w) / 2.0,
            f64::from(at.y) + f64::from(h) / 2.0,
        );
        self.near = Some(self.zoom_for((w, h)));
    }

    /// The largest zoom, up to the chosen one, at which a box of tiles is seen whole. The world itself is never left
    /// for the map.
    pub fn zoom_for(&self, (w, h): (u16, u16)) -> usize {
        let chosen = self.settings.zoom.min(ZOOMS.len() - 1);
        let fits = |i: &usize| {
            let s = self.scale_of(ZOOMS[*i]);
            f64::from(w) * s <= f64::from(self.window.0)
                && f64::from(h) * s <= f64::from(self.window.1)
        };
        let near = (0..=chosen).filter(|i| matches!(ZOOMS[*i], Zoom::Near(_)));
        near.clone()
            .rev()
            .find(fits)
            .or_else(|| near.min())
            .unwrap_or(chosen)
    }

    /// Another seed, and all else as it is.
    pub fn rebuild(&mut self, seed: u64) {
        self.wish = Some(Recipe {
            seed,
            ..self.settings.recipe()
        });
    }

    pub fn remake(&mut self, recipe: Recipe) {
        self.notes.picks.clear();
        self.wish = Some(recipe.sound(&self.content));
    }

    pub const fn give_up(&mut self) {
        self.stop = true;
    }

    pub fn progress(&self) -> Option<&str> {
        self.progress.as_deref()
    }

    /// How much of what the maker does is done, 0 to 1.
    pub const fn share(&self) -> f32 {
        self.share
    }

    /// Everything worth going to.
    pub fn marks(&self) -> &[Mark] {
        &self.guide.marks
    }

    /// All that is known of the world beside its map, and who tells its tale.
    pub fn known(&self) -> (Arc<Guide>, Option<Arc<dyn Stage>>) {
        (self.guide.clone(), self.stage.clone())
    }

    // Looking around.

    fn paint_again(&mut self) {
        let Some(world) = &self.world else { return };
        let mut art = self.maker.art(world, self.settings.density());
        if let Some(fresh) = Arc::get_mut(&mut art) {
            fresh.rig_snap(self.settings.graphics.rig_snap());
            fresh.raster(self.settings.graphics.raster());
        }
        self.bases.clear();
        self.studio = Some(if self.away {
            Studio::away(art)
        } else if self.patient {
            Studio::patient(art)
        } else {
            Studio::new(art, self.store.clone())
        });
    }

    fn enter(&mut self, index: usize) {
        let (Some(world), Some(studio)) = (&self.world, &self.studio) else {
            return;
        };
        if index >= world.areas.len() {
            return;
        }
        if let Some(s) = self.scene.take() {
            let (index, rig) = s.leave();
            self.rigs.insert(index, rig);
        }
        let base = self.bases.iter().position(|b| b.index == index);
        let base = base.map(|i| self.bases.remove(i)).unwrap_or_else(|| {
            let base = Base::of(world, &self.guide, index, studio, &self.content);
            Arc::new(base)
        });
        self.bases.push(base.clone());
        // The surface takes longest and is always come back to.
        if self.bases.len() > BASES
            && let Some(i) = self.bases.iter().position(|b| b.index != 0)
        {
            self.bases.remove(i);
        }
        let scene = Scene::on(
            base,
            world.clone(),
            &self.guide,
            studio.clone(),
            self.content.clone(),
            self.rigs.remove(&index),
        );
        self.overviews.clear();
        self.countries = chart::countries(scene.area());
        self.follow = None;
        self.picked = None;
        self.pointed = None;
        self.told.clear();
        self.act = None;
        self.snow.clear();
        self.lived = None;
        self.scene = Some(scene);
    }

    /// Names of all areas, and which one is shown.
    pub fn areas(&self) -> (Vec<&str>, usize) {
        let names = self
            .world
            .iter()
            .flat_map(|w| &w.areas)
            .map(|a| a.name.as_str())
            .collect();
        (names, self.scene.as_ref().map_or(0, |s| s.index))
    }

    /// Goes to an area: to a tile of it, or its middle.
    pub fn go(&mut self, index: usize, to: Option<Point>) {
        let Some(area) = self.world.as_ref().and_then(|w| w.areas.get(index)) else {
            return;
        };
        let to = to.map_or((f64::from(area.w) / 2.0, f64::from(area.h) / 2.0), |p| {
            (f64::from(p.x) + 0.5, f64::from(p.y) + 0.5)
        });
        if let Some(s) = &self.scene
            && s.index != index
        {
            self.trail.push((s.index, self.centre));
        }
        self.look_around();
        self.enter(index);
        self.centre = to;
    }

    /// Whoever moves has seen what there was to see at first.
    const fn look_around(&mut self) {
        self.opening = None;
    }

    pub fn back(&mut self) {
        if let Some((index, centre)) = self.trail.pop() {
            self.enter(index);
            self.centre = centre;
        }
    }

    pub const fn can_go_back(&self) -> bool {
        !self.trail.is_empty()
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let old = std::mem::replace(&mut self.window, (w.max(1), h.max(1)));
        if let Some(s) = self.opening.filter(|_| old != self.window) {
            self.show(s);
        }
    }

    pub const fn window(&self) -> (u32, u32) {
        self.window
    }

    pub fn zoom(&self) -> Zoom {
        ZOOMS[self.near.unwrap_or(self.settings.zoom).min(ZOOMS.len() - 1)]
    }

    /// Window pixels per tile.
    fn scale(&self) -> f64 {
        self.scale_of(self.zoom())
    }

    fn scale_of(&self, zoom: Zoom) -> f64 {
        match zoom {
            Zoom::Far(tiles, by) => f64::from(by) / f64::from(tiles),
            Zoom::Near(n) => f64::from(n) * f64::from(self.settings.density()),
        }
    }

    /// The tile under a window pixel, with its fraction.
    pub fn tile_under(&self, x: f64, y: f64) -> (f64, f64) {
        let s = self.scale();
        (
            self.centre.0 + (x - f64::from(self.window.0) / 2.0) / s,
            self.centre.1 + (y - f64::from(self.window.1) / 2.0) / s,
        )
    }

    /// Whether the atlas is looked at. Then moving and enlarging is for that, and the world stays as it is.
    pub fn on_sheets(&self) -> bool {
        let view = self.graphics().view();
        view.is_some_and(|v| v.stage == Shown::Sheets)
    }

    /// Goes back from the atlas to the world. Whether it was looked at.
    pub fn leave_sheets(&mut self) -> bool {
        let on = self.on_sheets();
        if on {
            self.draw_by(|g| g.set(What::Debug, 0));
        }
        on
    }

    pub fn drag(&mut self, dx: f64, dy: f64) {
        if self.on_sheets() {
            self.sheets.drag(dx, dy);
            return;
        }
        let s = self.scale();
        self.follow = None;
        self.look_around();
        self.centre.0 -= dx / s;
        self.centre.1 -= dy / s;
        self.stay_inside();
    }

    fn stay_inside(&mut self) {
        if let Some(s) = &self.scene {
            self.centre.0 = self.centre.0.clamp(0.0, f64::from(s.area().w));
            self.centre.1 = self.centre.1.clamp(0.0, f64::from(s.area().h));
        }
    }

    /// Whole steps in or out, keeping what is under a window pixel where it is.
    pub fn step_zoom(&mut self, steps: i32, x: f64, y: f64) {
        if self.on_sheets() {
            self.sheets.step(steps, x, y);
            return;
        }
        let before = self.tile_under(x, y);
        let from = self.near.take().unwrap_or(self.settings.zoom);
        self.look_around();
        let to = (from as i32 + steps).clamp(0, ZOOMS.len() as i32 - 1) as usize;
        if matches!(ZOOMS[to], Zoom::Near(_)) {
            self.settings.zoom = to;
            self.left = None;
        } else {
            // The map is a visit: what is remembered is how the world itself was seen.
            self.keep_close(from);
            self.near = Some(to);
        }
        if self.follow.is_none() {
            let after = self.tile_under(x, y);
            self.centre.0 += before.0 - after.0;
            self.centre.1 += before.1 - after.1;
            self.stay_inside();
        }
    }

    /// Chooses a zoom, by its number in [`ZOOMS`], whatever would suit the window.
    pub fn zoom_to(&mut self, i: usize) {
        self.near = None;
        self.look_around();
        self.settings.zoom = i.min(ZOOMS.len() - 1);
    }

    /// A gesture that enlarges by a factor. Steps once it has gone most of the way to the next one.
    pub fn pinch(&mut self, factor: f64, x: f64, y: f64) {
        if factor <= 0.0 {
            return;
        }
        self.pinch += factor.log2();
        while self.pinch.abs() > 0.6 {
            let step = self.pinch.signum();
            self.step_zoom(step as i32, x, y);
            self.pinch -= step * 0.9;
        }
    }

    pub const fn pinch_ends(&mut self) {
        self.pinch = 0.0;
    }

    // The map.

    const fn keep_close(&mut self, from: usize) {
        if matches!(ZOOMS[from], Zoom::Near(_)) {
            self.close = Some(from);
        }
    }

    /// Whether the map is seen rather than the world itself.
    pub fn on_map(&self) -> bool {
        matches!(self.zoom(), Zoom::Far(..))
    }

    /// Leaves the map for the world itself, where one looks.
    fn look_close(&mut self) {
        if !self.on_map() {
            return;
        }
        let chosen =
            matches!(ZOOMS[self.settings.zoom], Zoom::Near(_)).then_some(self.settings.zoom);
        let usual = Settings::default().zoom;
        self.near = Some(self.close.or(chosen).unwrap_or(usual));
        self.left = None;
    }

    /// Opens the map of the land, or closes it and goes back to where one was.
    pub fn flip_map(&mut self) {
        let Some(here) = self.scene.as_ref().map(|s| s.index) else {
            return;
        };
        if self.on_map() {
            let left = self.left.take();
            self.look_close();
            if let Some(l) = left {
                if l.area != here {
                    self.enter(l.area);
                }
                self.centre = l.centre;
                self.near = l.near;
                self.opening = l.opening;
            }
            return;
        }
        self.keep_close(self.near.unwrap_or(self.settings.zoom));
        self.left = Some(Left {
            area: here,
            centre: self.centre,
            near: self.near,
            opening: self.opening.take(),
        });
        // Below the ground one wants to know what is above.
        let to = if self.lands().iter().any(|l| l.0 == here) {
            here
        } else {
            0
        };
        self.show_map(to);
    }

    /// The map of an area, as large as fits the window.
    pub fn show_map(&mut self, index: usize) {
        let Some((w, h)) = self
            .world
            .as_ref()
            .and_then(|w| w.areas.get(index))
            .map(|a| (f64::from(a.w), f64::from(a.h)))
        else {
            return;
        };
        self.follow = None;
        self.look_around();
        if self.scene.as_ref().is_none_or(|s| s.index != index) {
            self.enter(index);
        }
        self.centre = (w / 2.0, h / 2.0);
        let far = || (0..ZOOMS.len()).filter(|i| matches!(ZOOMS[*i], Zoom::Far(..)));
        let fits = |i: &usize| {
            let s = self.scale_of(ZOOMS[*i]);
            // At the edges there is only sea, so a little of them may be cut off.
            w * s <= f64::from(self.window.0) * 1.25 && h * s <= f64::from(self.window.1) * 1.25
        };
        self.near = far().rev().find(fits).or_else(|| far().next());
        // Where it does not fit, what there is to go to is what should be seen of it.
        let spots = || {
            self.guide
                .marks
                .iter()
                .filter_map(|m| chart::spot(m, index))
        };
        // Half of it lies on either side, so that a far island does not pull the rest out of sight.
        let middle = |all: &mut dyn Iterator<Item = i32>| {
            let mut all: Vec<i32> = all.collect();
            all.sort_unstable();
            all.get(all.len() / 2).map(|v| f64::from(*v))
        };
        let s = self.scale();
        let mut to = self.centre;
        if w * s > f64::from(self.window.0) {
            to.0 = middle(&mut spots().map(|p| p.x)).unwrap_or(to.0);
        }
        if h * s > f64::from(self.window.1) {
            to.1 = middle(&mut spots().map(|p| p.y)).unwrap_or(to.1);
        }
        self.centre = to;
    }

    /// The areas under the open sky, by number and name.
    pub fn lands(&self) -> Vec<(usize, &str)> {
        let all = self.world.iter().flat_map(|w| &w.areas).enumerate();
        all.filter(|(_, a)| a.dim.is_none())
            .map(|(i, a)| (i, a.name.as_str()))
            .collect()
    }

    fn in_window(&self, p: Point) -> (f64, f64) {
        let s = self.scale();
        (
            (f64::from(p.x) + 0.5 - self.centre.0) * s + f64::from(self.window.0) / 2.0,
            (f64::from(p.y) + 0.5 - self.centre.1) * s + f64::from(self.window.1) / 2.0,
        )
    }

    /// The marks on the map and the names of countries, while it is open.
    pub fn signs(&self, how: Lettering) -> (Vec<Sign>, Vec<Banner>) {
        let Some(scene) = self.scene.as_ref().filter(|_| self.on_map()) else {
            return Default::default();
        };
        let all = self.guide.marks.iter().enumerate();
        let wishes = all.filter_map(|(i, m)| {
            Some(Wish {
                mark: i,
                sort: m.sort,
                letters: m.name.chars().count(),
                at: self.in_window(chart::spot(m, scene.index)?),
            })
        });
        let at = |p: Point| self.in_window(p);
        chart::lay(
            wishes,
            &self.countries,
            (self.scale(), at),
            self.window,
            how,
        )
    }

    /// Where in the window one was before the map was opened, if that is on it.
    pub fn was_here(&self) -> Option<(f64, f64)> {
        let l = self.left.as_ref().filter(|_| self.on_map())?;
        let here = self.scene.as_ref()?.index == l.area;
        here.then(|| self.in_window(Point::new(l.centre.0 as i32, l.centre.1 as i32)))
    }

    /// Goes to one of [`Viewer::marks`] and looks at it closely.
    pub fn visit(&mut self, mark: usize) {
        if let Some(at) = self.guide.marks.get(mark).map(|m| m.at) {
            self.visit_at(at, None);
        }
    }

    /// Goes to a tile of an area and looks at it closely, and tells of whoever is to be seen there.
    pub fn visit_at(&mut self, at: (u32, Point), who: Option<Who>) {
        if self
            .world
            .as_ref()
            .is_none_or(|w| w.areas.len() <= at.0 as usize)
        {
            return;
        }
        // Coming back means to where one was before the map.
        if let Some(l) = self.left.take() {
            self.enter(l.area);
            self.centre = l.centre;
        }
        self.look_close();
        self.go(at.0 as usize, Some(at.1));
        self.picked = who.map(Hit::Who);
    }

    /// Opens or closes a gate, goes through a door or hole, or changes what is followed. On the map, goes where it points.
    pub fn click(&mut self, x: f64, y: f64) {
        if self.on_sheets() {
            self.sheets.tap(x, y);
            return;
        }
        if self.on_map() {
            let to = self.tile_under(x, y);
            self.look_close();
            self.look_around();
            self.centre = to;
            self.stay_inside();
            return;
        }
        if self.notes.on {
            if let Some(pick) = self
                .hit_most(x, y)
                .and_then(|h| self.pick_of(Meant::One(h)))
            {
                self.notes.flip(pick);
            }
            return;
        }
        let (Some(world), Some(scene)) = (&self.world, &self.scene) else {
            return;
        };
        let here = self.tile_under(x, y);
        let area = scene.index as u32;
        let hit = self.hit(x, y);
        if let Some(Hit::Gate { at, .. }) = hit {
            if let Some(s) = &mut self.scene {
                s.toggle_gate(at);
            }
            return;
        }
        // A door is drawn above its tile, so clicks up to two tiles higher mean it too.
        let far = |p: Point| {
            let (a, b) = storeys::spread(&world.areas[scene.index], &self.content, p);
            let off = |a: i32, b: i32, x: f64| x.clamp(f64::from(a) + 0.5, f64::from(b) + 0.5) - x;
            let (dx, dy) = (off(a.x, b.x, here.0), off(a.y, b.y, here.1));
            let dy = if dy > 0.0 { dy / 2.0 } else { dy };
            dx * dx + dy * dy
        };
        let reach = (12.0 / self.scale()).max(1.0);
        let way = world
            .links
            .iter()
            .filter(|l| !world.next_room(l))
            .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
            .filter(|(from, _)| from.0 == area && far(from.1) < reach * reach)
            .min_by(|a, b| far(a.0.1).total_cmp(&far(b.0.1)));
        let px = f64::from(self.settings.density());
        let at = Point::new((here.0 * px) as i32, (here.1 * px) as i32);
        if let Some(Hit::Who(who)) = hit
            && scene
                .known_as(who)
                .is_some_and(|k| self.content.grown_of(k.0).is_some())
        {
            self.pick(hit);
            return;
        }
        let part = scene.part_near(at);
        let off = way.map_or(f64::MAX, |w| far(w.0.1).sqrt());
        // What bars a way is opened first, and then lets one through.
        let open = |thing| off < 1.5 && scene.lets_through(thing);
        if let Some((thing, _)) = part.filter(|p| p.1 < off && !open(p.0)) {
            // In a picture everything has come to rest.
            let now = if self.patient { f64::MIN } else { self.seconds };
            if let Some(s) = &mut self.scene {
                s.switch(thing, now);
                self.switched.push((s.index, thing));
            }
            self.picked = Some(Hit::Who(Who::Thing(thing as usize)));
            return;
        }
        if let Some((_, (index, at))) = way {
            self.go(index as usize, Some(at));
            return;
        }
        self.pick(hit);
    }

    /// The small map, unless there is none now, and a number that changes when it does.
    pub fn mini(&self) -> Option<(&Image, u64)> {
        self.small().then(|| self.mini.as_ref().map(Mini::seen))?
    }

    /// Whether it is wanted. The large map says it all.
    fn small(&self) -> bool {
        self.settings.graphics.on(What::MiniMap) && !self.on_map() && self.scene.is_some()
    }

    /// Draws the small map again if what it shows is no longer so.
    pub fn draw_mini(&mut self) {
        let (Some(world), Some(scene)) = (&self.world, &self.scene) else {
            return;
        };
        if !self.small() {
            return;
        }
        if self.mini.as_ref().is_none_or(|m| m.land != scene.soil()) {
            let been = self.mini.take().map(Mini::been).unwrap_or_default();
            self.mini = Some(Mini::new(scene, world, &self.guide, &self.content, been));
        }
        let blink = self.patient || (self.seconds * 2.0) as i64 % 2 == 0;
        let centre = self.centre;
        if let Some(m) = &mut self.mini {
            m.show(centre, blink);
        }
    }

    /// Goes where a pixel of the small map points: to a spot, or to another floor.
    pub fn mini_tap(&mut self, x: i32, y: i32) {
        match self.mini.as_ref().and_then(|m| m.under(x, y)) {
            Some(mini::Goal::Spot(x, y)) => {
                self.follow = None;
                self.look_around();
                self.centre = (x, y);
                self.stay_inside();
            }
            Some(mini::Goal::Floor(i)) => self.go(i, None),
            None => {}
        }
    }

    /// Where in the window the middle of a tile is, or would be if it were as wide.
    pub fn tile_at(&self, at: Point) -> (f64, f64) {
        let s = self.scale();
        (
            (f64::from(at.x) + 0.5 - self.centre.0) * s + f64::from(self.window.0) / 2.0,
            (f64::from(at.y) + 0.5 - self.centre.1) * s + f64::from(self.window.1) / 2.0,
        )
    }

    /// The tile and the pixel of the world under a window pixel.
    fn pixel_under(&self, x: f64, y: f64) -> Point {
        let here = self.tile_under(x, y);
        let px = f64::from(self.settings.density());
        Point::new((here.0 * px).floor() as i32, (here.1 * px).floor() as i32)
    }

    /// What is seen at a window pixel.
    pub fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if self.on_map() {
            return None;
        }
        let (world, scene) = (self.world.as_ref()?, self.scene.as_ref()?);
        let at = self.pixel_under(x, y);
        let area = scene.area();
        let who = scene.under(at, self.seconds);
        if let Some((who, thing, _)) = who
            && (matches!(who, Who::Actor(_)) || self.content.grown_of(thing).is_some())
        {
            return Some(Hit::Who(who));
        }
        let px = self.settings.density();
        let tile = Point::new(at.x.div_euclid(px), at.y.div_euclid(px));
        let way = world
            .links
            .iter()
            .filter(|l| !world.next_room(l))
            .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
            .find(|(from, _)| {
                // Doors are drawn above their tile.
                if from.0 != scene.index as u32 {
                    return false;
                }
                let (a, b) = storeys::spread(&world.areas[scene.index], &self.content, from.1);
                let beside = i32::from(who.is_some());
                (a.x - beside..=b.x + beside).contains(&tile.x) && (a.y - 2..=b.y).contains(&tile.y)
            });
        if let Some((from, to)) = way {
            return Some(Hit::Way(from.1, to));
        }
        if let Some((who, ..)) = who {
            return Some(Hit::Who(who));
        }
        if let Some((wall, at, closed)) = scene.gate_under(at) {
            return Some(if self.notes.on {
                Hit::Building(wall)
            } else {
                Hit::Gate { wall, at, closed }
            });
        }
        // Houses are drawn as much further up as they are high.
        let house = area.buildings.iter().rposition(|b| {
            (0..=i32::from(b.floors) * 2).any(|k| {
                // One that climbs is on each of its levels only where it is that high.
                let levels = b.stands.iter().map(|s| b.level + s.up);
                let mut levels = levels.chain([b.level]);
                levels.any(|l| {
                    let (x, y) = (tile.x - b.at.x, tile.y + k + i32::from(l) - b.at.y);
                    b.cell(x, y) != 0 && b.level_at(x, y) == l
                })
            })
        });
        Some(house.map_or(Hit::Ground(tile), Hit::Building))
    }

    /// The same, but whoever is seen there comes before the way they stand in.
    fn hit_most(&self, x: f64, y: f64) -> Option<Hit> {
        let scene = self.scene.as_ref().filter(|_| !self.on_map())?;
        let who = scene.under(self.pixel_under(x, y), self.seconds);
        who.map(|w| Hit::Who(w.0)).or_else(|| self.hit(x, y))
    }

    // Notes on what is seen.

    /// Taps pick what is noted from now on, or no longer.
    pub fn note(&mut self, on: bool) {
        if on {
            // What is noted is in the world.
            self.leave_sheets();
        }
        self.notes.on = on;
        self.notes.picks.clear();
        self.picked = None;
    }

    /// Picks all between two window pixels.
    pub fn pick_box(&mut self, a: (f64, f64), b: (f64, f64)) {
        if self.on_map() || !self.notes.on {
            return;
        }
        let tile = |x: f64, y: f64| {
            let t = self.tile_under(x, y);
            Point::new(t.0.floor() as i32, t.1.floor() as i32)
        };
        let from = tile(a.0.min(b.0), a.1.min(b.1));
        let to = tile(a.0.max(b.0), a.1.max(b.1));
        if let Some(pick) = self.pick_of(Meant::Within(from, to)) {
            self.notes.flip(pick);
        }
    }

    /// Something here, with all that says how it was made.
    fn pick_of(&self, what: Meant) -> Option<Pick> {
        let scene = self.scene.as_ref()?;
        let area = scene.area();
        let card = match what {
            Meant::One(hit) => self.card(hit).unwrap_or_default(),
            Meant::Within(..) => Card::default(),
        };
        let made = match what {
            Meant::One(Hit::Who(Who::Thing(i))) => {
                let p = area.things.get(i)?;
                let role = p.role.map_or_else(String::new, |r| format!(" role {r}"));
                format!(
                    "at {},{} level {} facing {:?} span {}x{} seed {}{role}",
                    p.at.x, p.at.y, p.level, p.facing, p.span.0, p.span.1, p.seed
                )
            }
            Meant::One(Hit::Who(who)) => {
                let (at, known) = (scene.spot(who)?, scene.known_as(who)?);
                let px = self.settings.density();
                let (x, y) = (at.x.div_euclid(px), at.y.div_euclid(px));
                format!("at {x},{y} seed {}", known.1)
            }
            Meant::One(Hit::Building(i) | Hit::Gate { wall: i, .. }) => {
                let b = area.buildings.get(i)?;
                format!(
                    "at {},{} level {} size {}x{} floors {} seed {} family {} ruin {}",
                    b.at.x, b.at.y, b.level, b.w, b.h, b.floors, b.seed, b.family, b.ruin
                )
            }
            Meant::One(Hit::Ground(p)) => {
                // Its four triangles are mostly the same.
                let mut cells: Vec<String> = Vec::new();
                for c in area.tile(p)?.cells {
                    let name = &self.content.materials[Ref::new(c.material)].name;
                    let cell = format!("{:?} level {} of {name}", c.form, c.level);
                    if !cells.contains(&cell) {
                        cells.push(cell);
                    }
                }
                cells.join(" and ")
            }
            Meant::One(Hit::Way(..)) | Meant::Within(..) => String::new(),
        };
        Some(Pick {
            what,
            area: scene.index,
            name: match what {
                Meant::One(Hit::Ground(_)) if card.name.is_empty() => "Ground".into(),
                Meant::Within(..) => "Marked area".into(),
                Meant::One(_) => card.name,
            },
            entry: card.entry,
            made,
            alike: false,
        })
    }

    /// Where one is and what one sees, so that somebody else can see the same.
    pub fn seen_from(&self) -> Option<Spot> {
        let scene = self.scene.as_ref().filter(|_| !self.on_map())?;
        let mut settings = self.settings.clone();
        // It may be seen from further away than was chosen.
        settings.zoom = self.near.unwrap_or(settings.zoom);
        Some(Spot {
            name: scene.area().name.clone(),
            area: scene.index,
            at: self.centre,
            window: self.window,
            seconds: self.seconds,
            switched: self
                .switched
                .iter()
                .filter(|s| s.0 == scene.index)
                .map(|s| s.1)
                .collect(),
            settings,
        })
    }

    /// Writes down what is picked under a name, and is ready for more. Whether there was anything.
    pub fn take_note(&mut self, name: &str) -> bool {
        let Some(spot) = self.seen_from().filter(|_| !self.notes.picks.is_empty()) else {
            return false;
        };
        let picks = std::mem::take(&mut self.notes.picks);
        self.notes.taken = Some((name.into(), notes::write(&spot, &picks)));
        true
    }

    /// Goes to where a note was taken, with what was picked. Its world is made first if it is another.
    pub fn see_note(&mut self, note: Note) {
        let spot = &note.spot;
        if self.world.is_none() || spot.settings.recipe() != self.settings.recipe() {
            self.remake(spot.settings.recipe());
            self.notes.next = Some(note);
            return;
        }
        self.left = None;
        self.look_around();
        self.zoom_to(spot.settings.zoom);
        self.go(spot.area, None);
        self.centre = spot.at;
        self.settings.day = spot.settings.day;
        self.set_hour(spot.settings.hour);
        self.notes.picks = note.picks;
    }

    /// What there is now where something was picked, a line each. Another program may have made another world.
    pub fn now_of(&self, pick: &Pick) -> Vec<String> {
        let Some(scene) = self.scene.as_ref().filter(|s| s.index == pick.area) else {
            return Vec::new();
        };
        let area = scene.area();
        let mut out = Vec::new();
        let told = |hit: Hit| self.pick_of(Meant::One(hit));
        match pick.what {
            Meant::One(hit) => {
                let now = told(hit).filter(|n| n.entry == pick.entry);
                if now.as_ref().is_some_and(|n| n.made == pick.made) {
                    out.push("is still the same".into());
                } else {
                    out.push(now.map_or_else(
                        || "is no longer there under its number".into(),
                        |n| format!("is now {}", n.made),
                    ));
                }
                if let Some(card) = self
                    .card(hit)
                    .filter(|_| !out[0].starts_with("is no longer"))
                {
                    let facts = card
                        .facts
                        .iter()
                        .map(|(what, that)| format!("{what}: {that}"));
                    out.extend(facts);
                    out.extend(card.holds.is_some().then(|| card.held()).flatten());
                }
            }
            Meant::Within(..) => {}
        }
        // Whatever stands there tells most of why something is odd.
        let tiles = pick.tiles(area);
        for (i, t) in area.things.iter().enumerate() {
            if tiles.contains(&t.at)
                && let Some(n) = told(Hit::Who(Who::Thing(i)))
            {
                out.push(format!("has thing {i}: {} {}", n.entry, n.made));
            }
        }
        for (i, b) in area.buildings.iter().enumerate() {
            if matches!(pick.what, Meant::Within(..))
                && tiles
                    .iter()
                    .any(|t| b.cell(t.x - b.at.x, t.y - b.at.y) != 0)
                && let Some(n) = told(Hit::Building(i))
            {
                out.push(format!("has building {i}: {} {}", n.entry, n.made));
            }
        }
        out
    }

    /// Switches all that was switched where a note was taken. Only as good as the world is new.
    pub fn switch_all(&mut self, spot: &Spot) {
        if let Some(s) = self.scene.as_mut().filter(|s| s.index == spot.area) {
            for thing in &spot.switched {
                s.switch(*thing, f64::MIN);
            }
        }
    }

    /// Tells of something, and no more when it is asked again. The plain ground only ends it.
    fn pick(&mut self, hit: Option<Hit>) {
        let ground = matches!(hit, Some(Hit::Ground(_)));
        let same = hit == self.picked || ground && self.picked.is_some();
        self.picked = hit.filter(|_| !same);
    }

    pub fn unpick(&mut self) {
        self.picked = None;
    }

    /// Follows whoever is told of, or no longer.
    pub fn follow_picked(&mut self) {
        let who = match self.picked {
            Some(Hit::Who(w)) => Some(w),
            _ => None,
        };
        self.follow = who.filter(|_| self.follow != who);
    }

    /// Where in the window somebody points, while they do.
    pub fn point(&mut self, at: Option<(f64, f64)>) {
        self.pointer = at;
    }

    /// Of what is pointed at, and of what was picked.
    pub fn pointed(&self) -> Option<&Card> {
        self.told.get(&self.pointed?).filter(|c| !c.name.is_empty())
    }

    pub fn picked(&self) -> Option<&Card> {
        self.told.get(&self.picked?).filter(|c| !c.name.is_empty())
    }

    /// A small picture of an item on a [`Card`], by its entry there. None while it is being made.
    pub fn portrait(&self, entry: &str) -> Option<Image> {
        let name = entry.strip_prefix(<Thing as Kind>::FOLDER)?;
        let thing = self.content.things.find(name.strip_prefix('/')?)?;
        let art = &self.scene.as_ref()?.studio.art;
        let placed = Placed {
            thing: thing.index,
            at: Point::new(0, 0),
            level: 0,
            facing: Dir8::S,
            span: (1, 1),
            seed: 0,
            role: None,
        };
        let body = art.actor(&placed, Clip::Idle)?;
        let pace = self
            .graphics()
            .paces()
            .at(crate::Mover::of(&self.content.things[thing]));
        match art.strip(body.strip.paced(pace)) {
            Fetch::Ready(s) => Some(portrait(s.frames.first()?, art.palette())),
            _ => None,
        }
    }

    /// Finds out what is pointed at now, as it may have walked on, and what there is to tell.
    fn look_up(&mut self) {
        self.draw_mini();
        // Nobody points out plain ground.
        self.pointed = self
            .pointer
            .filter(|_| !self.on_sheets())
            .and_then(|(x, y)| self.hit(x, y))
            .filter(|h| !matches!(h, Hit::Ground(_)));
        let Some(scene) = &self.scene else {
            return;
        };
        let now = (scene.index, (self.time() * 4.0) as i64);
        if self.told_at != now || self.told.len() > 64 {
            self.told.clear();
            self.told_at = now;
        }
        for hit in [self.pointed, self.picked].into_iter().flatten() {
            if self.told.contains_key(&hit) {
                continue;
            }
            if let Some(card) = self.card(hit) {
                self.told.insert(hit, card);
            }
        }
    }

    /// The world that is looked at.
    pub fn world(&self) -> Option<&World> {
        self.world.as_deref()
    }

    /// What there is to tell of something here now.
    pub fn card(&self, hit: Hit) -> Option<Card> {
        let (world, scene) = (self.world.as_ref()?, self.scene.as_ref()?);
        let telling = Telling {
            content: &self.content,
            world,
            guide: &self.guide,
            stage: self.stage.as_deref(),
            area: scene.index,
            time: self.time(),
        };
        let (who, holds) = match hit {
            Hit::Who(w) => (scene.known_as(w), scene.contents(w)),
            _ => (None, None),
        };
        Some(telling.card(hit, who, holds))
    }

    /// The same as [`Viewer::click`] on a tile, wherever one looks. Whether there was anything to switch.
    pub fn tap(&mut self, at: Point) -> bool {
        self.tap_at(at, if self.patient { f64::MIN } else { self.seconds })
    }

    /// The same at a moment of the clock everything moves by.
    pub fn tap_at(&mut self, at: Point, now: f64) -> bool {
        let px = self.settings.density();
        let Some(s) = &mut self.scene else {
            return false;
        };
        if s.toggle_gate(at) {
            return true;
        }
        let part = s.part_near(Point::new(at.x * px + px / 2, at.y * px));
        if let Some((thing, _)) = part {
            s.switch(thing, now);
            self.switched.push((s.index, thing));
        }
        part.is_some()
    }

    /// Follows whatever is close to a window pixel.
    pub fn follow_near(&mut self, x: f64, y: f64) {
        let here = self.tile_under(x, y);
        let px = f64::from(self.settings.density());
        let at = Point::new((here.0 * px) as i32, (here.1 * px) as i32);
        self.follow = self.scene.as_ref().and_then(|s| s.thing_near(at, 8));
    }

    pub fn follow(&mut self, who: Option<Who>) {
        self.follow = who;
    }

    pub const fn following(&self) -> Option<Who> {
        self.follow
    }

    // Choices.

    pub fn flip(&mut self, what: Switch) {
        let all: &[What] = match what {
            Switch::Lamps => &[What::Lamps],
            Switch::Shadows => &[What::Sun, What::LampShadows],
            Switch::Particles => &[What::Particles],
            Switch::Playing => {
                self.settings.playing = !self.settings.playing;
                return;
            }
        };
        self.draw_by(|g| g.flip(all));
    }

    /// Changes how pictures are drawn.
    pub fn draw_by<T>(&mut self, change: impl FnOnce(&mut Graphics) -> T) -> T {
        // Who chooses something wants to see that and not what is being tried.
        self.gauge.stop();
        let before = self.settings.density();
        let snap = self.settings.graphics.rig_snap();
        let raster = self.settings.graphics.raster();
        let done = change(&mut self.settings.graphics);
        if self.settings.density() != before
            || self.settings.graphics.rig_snap() != snap
            || self.settings.graphics.raster() != raster
        {
            self.begin_again();
        }
        self.pace.pause();
        done
    }

    /// Takes in a text that [`export::write`] wrote, or somebody after it. A world is not made by that: its recipe is
    /// the second of what is answered.
    pub fn take(&mut self, text: &str) -> (export::Taken, Recipe) {
        let mut s = self.settings.clone();
        let got = export::read(text, &mut s, &self.content);
        self.draw_by(|g| g.clone_from(&s.graphics));
        if got.of.contains(&export::Category::View) {
            self.settings.playing = s.playing;
            self.settings.day = s.day;
            self.set_hour(s.hour);
            let changed = |e: &String| s.events.contains(e) != self.settings.events.contains(e);
            let all = s.events.iter().chain(&self.settings.events);
            // Where they come by themselves, nobody could take them off again.
            let by_hand = self.stage.is_none();
            for name in all
                .filter(|e| by_hand && changed(e))
                .cloned()
                .collect::<Vec<_>>()
            {
                self.flip_event(&name);
            }
            if let Some((area, at)) = got.place {
                self.go(area, at);
            }
            if s.zoom != self.settings.zoom {
                self.zoom_to(s.zoom);
            }
        }
        (got, s.recipe())
    }

    /// Writes the settings of a category, with where one is.
    pub fn told(&self, of: export::Category) -> String {
        export::write(of, &self.settings, self.place(), &self.content)
    }

    /// The area that is shown, and the tile in the middle of the window.
    pub fn place(&self) -> Option<(usize, Point)> {
        Some((self.scene.as_ref()?.index, self.middle()))
    }

    /// Hears how long the last picture took, as [`Pace::step`] wants it, and draws more or less if that is wished.
    pub fn paced(&mut self, took: f64, held: f64, resting: bool) {
        let adapts = self.settings.graphics.adapts() && !self.gauge.busy();
        if !adapts || self.covered || self.world.is_none() {
            self.pace.pause();
            return;
        }
        let by = self.pace.step(took, held, resting);
        self.settings.graphics.shift(by);
    }

    /// What pictures are drawn by now: what was chosen, or what is being tried.
    pub fn graphics(&self) -> &Graphics {
        self.gauge.trial().unwrap_or(&self.settings.graphics)
    }

    /// How many drawings everything that moves is to have now.
    fn paces(&mut self) -> Paces {
        let asked = self.graphics().paces();
        let realm = self.studio.as_ref().map_or(0, |s| s.realm);
        self.smooth.now(asked, realm)
    }

    /// Begins to measure what each graphics setting costs in this view. `page` is what the host has to say of itself.
    pub fn measure(&mut self, page: &str) {
        if self.scene.is_some() {
            let spot = self.spot();
            self.gauge.begin(&self.settings.graphics, page, spot);
        }
    }

    /// The area that is shown.
    pub fn area_shown(&self) -> Option<usize> {
        self.scene.as_ref().map(|s| s.index)
    }

    /// Where one is and with which settings, in a line.
    pub fn whereabouts(&self) -> String {
        let (area, seed, at, _, window, hour) = self.spot();
        let g = &self.settings.graphics;
        let zoom = match self.zoom() {
            Zoom::Near(n) => format!("zoom {n}"),
            Zoom::Far(..) => "map".into(),
        };
        format!(
            "seed {seed}, area {area} at {:.0},{:.0}, hour {hour:.1}, {zoom}, {}x{}, {} ({})",
            at.0,
            at.1,
            window.0,
            window.1,
            g.preset(),
            g.level().name()
        )
    }

    fn spot(&self) -> gauge::Spot {
        let s = &self.settings;
        let area = self.scene.as_ref().map_or(0, |s| s.index);
        let zoom = self.near.unwrap_or(s.zoom);
        (area, s.seed, self.centre, zoom, self.window, s.hour)
    }

    /// Hears how long the last picture took, while [`Gauge::wants`] to: seconds since the one before, and what the card
    /// says by now. `card` is its name, and `ratio` how many pixels a window has to one that pages count in.
    pub fn timed(
        &mut self,
        seconds: f64,
        took: &Took,
        times: Option<Times>,
        (card, ratio): (&str, f64),
    ) {
        self.gauge.smooth(seconds, took, times);
        let spot = self.spot();
        if self.covered || self.behind || !self.gauge.hear(seconds, took, times, spot) {
            return;
        }
        let g = &self.settings.graphics;
        let own = settings::ALL.iter().filter(|s| g.is_own(s.what));
        let own = own.map(|s| {
            let name = s.names().nth(g.at(s.what)).unwrap_or_default();
            format!(", {}={name}", s.id)
        });
        let zoom = match self.zoom() {
            Zoom::Near(n) => format!("{n} window pixels to a pixel"),
            Zoom::Far(tiles, by) => format!("map, {tiles} tiles to {by} window pixels"),
        };
        let (areas, at) = self.areas();
        let (held, most) = crate::owned::held();
        let about = [
            ("card", card.trim().to_owned()),
            ("memory", format!("{held} MB on the card, {most} at most")),
            (
                "window",
                format!(
                    "{}x{}, device pixel ratio {ratio:.2}",
                    self.window.0, self.window.1
                ),
            ),
            (
                "zoom",
                format!("{zoom}, {} pixels to a tile", self.settings.density()),
            ),
            (
                "view",
                format!(
                    "{}, {:.0} east, {:.0} south, hour {:.1} (the clock is held), seed {}",
                    areas.get(at).copied().unwrap_or_default(),
                    self.centre.0,
                    self.centre.1,
                    self.settings.hour,
                    self.settings.seed
                ),
            ),
            (
                "settings",
                format!(
                    "preset {}, level {}{}",
                    g.preset(),
                    g.level().name(),
                    own.collect::<String>()
                ),
            ),
        ];
        let lost = self.lost.iter().map(|l| ("lost before", l.clone()));
        let about: Vec<_> = about.into_iter().chain(lost).collect();
        self.gauge.end(&about);
    }

    /// Beyond midnight it is another day, though never one before the first.
    pub fn set_hour(&mut self, hour: f32) {
        let days = hour.div_euclid(24.0) as i64;
        let day = i64::from(self.settings.day) + days;
        self.settings.day = u32::try_from(day.max(0)).unwrap_or(u32::MAX);
        self.settings.hour = hour.rem_euclid(24.0);
    }

    /// Hours since the first midnight.
    pub fn time(&self) -> Time {
        f64::from(self.settings.day) * 24.0 + f64::from(self.settings.hour)
    }

    fn set_time(&mut self, t: Time) {
        self.settings.day = (t / 24.0).max(0.0) as u32;
        self.settings.hour = (t.max(0.0) - f64::from(self.settings.day) * 24.0) as f32;
    }

    /// The day in words, where days differ.
    pub fn date(&self) -> Option<String> {
        self.stage.as_ref().map(|s| s.date(self.time()))
    }

    pub const fn studio(&self) -> Option<&Studio> {
        self.studio.as_ref()
    }

    /// Where pictures made here are kept for another day.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn keep_in(&mut self, store: Store) {
        self.store = Some(store);
        self.begin_again();
    }

    /// Whether someone else makes the pictures.
    pub fn leave_pictures(&mut self, away: bool) {
        if self.away != away {
            self.away = away;
            self.begin_again();
        }
    }

    fn begin_again(&mut self) {
        self.paint_again();
        if let Some(s) = &self.scene {
            let follow = self.follow;
            self.enter(s.index);
            self.follow = follow;
        }
    }

    /// Names, titles and whether they are on, of all events.
    pub fn events(&self) -> Vec<(&str, &str, bool)> {
        if self.stage.is_some() {
            let all = self.calendar.iter().enumerate();
            let show = all.map(|(i, e)| (e.name.as_str(), e.title.as_str(), self.on.contains(&i)));
            return show.collect();
        }
        self.content
            .moods
            .iter()
            .filter(|(_, _, m)| m.over == Over::Event)
            .map(|(_, name, m)| {
                let on = self.settings.events.iter().any(|e| e == name);
                (name, m.name.as_str(), on)
            })
            .collect()
    }

    /// The first of the nine events that keys stand for.
    pub const fn page(&self) -> usize {
        self.page
    }

    pub fn turn_page(&mut self) {
        self.page += 9;
        if self.page >= self.events().len() {
            self.page = 0;
        }
    }

    /// Turns an event on or off, or, where they come by themselves, goes to when it next does.
    pub fn press_event(&mut self, name: &str) -> bool {
        if self.stage.is_none() {
            return self.flip_event(name);
        }
        self.jump(name)
    }

    /// Goes to when an event next is, and to where, if it does not come here soon.
    pub fn jump(&mut self, name: &str) -> bool {
        let Some((stage, i)) = self
            .stage
            .clone()
            .zip(self.calendar.iter().position(|e| e.name == name))
        else {
            return false;
        };
        let here = self.scene.as_ref().map_or(0, |s| s.index);
        let Some((t, area, at)) = stage.next(i, here as u32, self.middle(), self.time()) else {
            return false;
        };
        self.set_time(t);
        if (area as usize, at) != (here, self.middle()) {
            self.go(area as usize, Some(at));
        }
        true
    }

    /// The tile in the middle of the window.
    const fn middle(&self) -> Point {
        Point::new(self.centre.0 as i32, self.centre.1 as i32)
    }

    /// Whether an event of that name exists.
    pub fn flip_event(&mut self, name: &str) -> bool {
        let Some(r) = self.content.moods.find(name) else {
            return false;
        };
        let on = &mut self.settings.events;
        if let Some(i) = on.iter().position(|e| e == name) {
            on.remove(i);
        } else {
            on.push(name.into());
            if !self.events.iter().any(|e| e.0 == r) {
                self.events.push((r, 0.0));
            }
        }
        true
    }

    // Time and picture.

    pub fn advance(&mut self, seconds: f64) {
        // After a pause of the whole program things go on where they were.
        let seconds = seconds.clamp(0.0, 0.25);
        self.seconds += seconds;
        // A day is short, and all that is measured should be of the same hour.
        if self.settings.playing && !self.gauge.busy() {
            self.set_hour(self.settings.hour + (seconds * 24.0 / DAY) as f32);
        }
        let started = Instant::now();
        self.settle(seconds as f32 / EVENT);
        self.asked = started.elapsed();
    }

    /// Lets moods come and go, by so much at most.
    fn settle(&mut self, step: f32) {
        let named = self.settings.events.iter();
        let mut to: Vec<(Ref<Mood>, f32)> = named
            .filter_map(|n| Some((self.content.moods.find(n)?, 1.0)))
            .collect();
        if let (Some(stage), Some(scene)) = (&self.stage, &self.scene) {
            let (area, at, t) = (scene.index as u32, self.middle(), self.time());
            for (mood, s) in stage.moods(area, at, t) {
                match to.iter_mut().find(|m| m.0 == mood) {
                    Some(m) => m.1 = m.1.max(s),
                    None => to.push((mood, s)),
                }
            }
            self.on = stage.on(area, at, t);
        }
        for (mood, _) in &to {
            if !self.events.iter().any(|e| e.0 == *mood) {
                self.events.push((*mood, 0.0));
            }
        }
        self.events.retain_mut(|(r, strength)| {
            let goal = to.iter().find(|m| m.0 == *r).map_or(0.0, |m| m.1);
            *strength += (goal - *strength).clamp(-step, step);
            goal > 0.0 || *strength > 0.0
        });
        let laid = |m: Ref<Mood>| {
            self.settings
                .events
                .iter()
                .any(|n| self.content.moods.find(n) == Some(m))
        };
        let by_hand: Vec<_> = self.events.iter().copied().filter(|e| laid(e.0)).collect();
        let to = [
            weathered(&self.content, &self.events)[0],
            weathered(&self.content, &by_hand)[1],
        ];
        for (is, goal) in self.ground.iter_mut().zip(to) {
            *is += (goal - *is).clamp(-step * 0.15, step * 0.4);
        }
    }

    /// Puts everybody where they are at this moment.
    fn perform(&mut self) {
        let t = self.time();
        let Some((stage, scene)) = self.stage.as_ref().zip(self.scene.as_mut()) else {
            return;
        };
        let index = scene.index;
        // On the map, and in a picture of a moment, there is nobody to be surprised.
        let near = matches!(
            ZOOMS[self.near.unwrap_or(self.settings.zoom)],
            Zoom::Near(_)
        );
        let s = match ZOOMS[self.near.unwrap_or(self.settings.zoom)] {
            Zoom::Near(n) | Zoom::Far(_, n) => f64::from(n) * f64::from(self.settings.density()),
        };
        let (w, h) = (
            f64::from(self.window.0) / s / 2.0,
            f64::from(self.window.1) / s / 2.0,
        );
        let (x, y) = self.centre;
        // The great reach over the edge of the picture with their bodies.
        let eyes = Eyes {
            from: Point::new((x - w) as i32 - 2, (y - h) as i32 - 2),
            to: Point::new((x + w) as i32 + 2, (y + h) as i32 + 3),
        };
        let watched = (near && !self.patient).then_some((eyes, self.seconds));
        let holds = |(area, a): &(usize, Act)| *area == index && t >= a.from && t < a.until;
        if !self.act.as_ref().is_some_and(holds) {
            let act = stage.act(index as u32, t);
            let land = scene.land();
            // Only what follows on what was seen a moment ago is a surprise.
            let follows = self
                .act
                .as_ref()
                .is_some_and(|(area, a)| *area == index && t >= a.until && t < a.until + 0.25);
            scene.play(&act, watched.filter(|_| follows));
            if scene.land() != land {
                self.overviews.clear();
            }
            self.act = Some((index, act));
        }
        scene.walk(t, self.settings.playing || self.patient, watched);
        scene.show(&self.show);
        if near {
            let clock = Clock {
                hour: t,
                seconds: self.seconds,
                pace: if self.settings.playing {
                    24.0 / DAY
                } else {
                    0.0
                },
            };
            // Only what follows on what was seen a moment ago is a surprise.
            let lived = self.lived.replace((index, t, self.seconds));
            let follows = lived.is_some_and(|(area, hour, seconds)| {
                area == index
                    && (0.0..0.25).contains(&(t - hour))
                    && (0.0..1.0).contains(&(self.seconds - seconds))
            });
            let follows = follows && watched.is_some();
            scene.live(&**stage, &clock, eyes, follows, !self.patient);
        }
        scene.pose_people(self.seconds);
    }

    /// Works out where snow lies in a picture, and how much of it there is at most.
    fn snows(&mut self, corner: Point, end: Point, px: i32, far: Option<i32>) -> f32 {
        let time = self.time();
        let Some(scene) = self.scene.as_ref().filter(|s| s.area().dim.is_none()) else {
            return 0.0;
        };
        let ask = Ask {
            corner,
            end,
            px,
            far,
            time,
            laid: self.ground[1],
        };
        let country = |at: Point| scene.snowy(at);
        let falls = |at: Point, t: Time| {
            let moods = self.stage.as_ref().filter(|_| t >= 0.0);
            let moods = moods.map(|s| s.moods(scene.index as u32, at, t));
            let [wet, white] = weathered(&self.content, &moods.unwrap_or_default());
            [white, wet]
        };
        let sky = Sky {
            country: &country,
            falls: &falls,
        };
        let near = |a, b| scene.standers(a, b);
        let land = (scene.area(), scene.land());
        let sheet = self.snow.sheet(&ask, land, &self.content, &near, &sky);
        sheet.map_or(0.0, |s| s.most)
    }

    /// Sets the clock that everything moves by.
    pub const fn set_seconds(&mut self, s: f64) {
        self.seconds = s;
    }

    /// The countries in view. None below the ground or on a map.
    fn country(&self) -> country::Around {
        let open = self.scene.as_ref().filter(|s| s.area().dim.is_none());
        let (Some(scene), Zoom::Near(zoom)) = (open, self.zoom()) else {
            return country::Around::default();
        };
        let half = |v: u32| v as f32 / (zoom as i32 * scene.px() * 2) as f32;
        country::Around::of(
            scene.area(),
            (self.centre.0 as f32, self.centre.1 as f32),
            (half(self.window.0), half(self.window.1)),
        )
    }

    /// The light of the place one is in, where it has one of its own.
    fn within(&self) -> Option<Ref<Mood>> {
        self.scene.as_ref()?.area().mood.map(Ref::new)
    }

    pub fn light(&self) -> Light {
        let dim = self.scene.as_ref().and_then(|s| s.area().dim);
        if dim.is_some() {
            let own = self.within().map(|m| (m, 1.0));
            mood::dimmed(
                mood::light(
                    &self.content.moods,
                    Over::Under,
                    self.settings.hour,
                    own.as_slice(),
                ),
                dim,
            )
        } else {
            let [wet, white] = self.ground;
            let light = mood::light(
                &self.content.moods,
                Over::Sky,
                self.settings.hour,
                &self.events,
            );
            let tint = self.country().tint(&self.content);
            let dyed = |c: [f32; 3]| std::array::from_fn(|k| c[k] * tint[k]);
            let light = Light {
                wet,
                white,
                rain: weathered(&self.content, &self.events)[0],
                sun: dyed(light.sun),
                sky: dyed(light.sky),
                ..light
            };
            match self.flash() {
                Some((f, now, s)) => sky::lit(light, f, now, s),
                None => light,
            }
        }
    }

    /// The lightning of this moment.
    fn flash(&self) -> Option<(&Flashes, sky::Flash, f32)> {
        let moods = &self.content.moods;
        let (f, s) = sky::strongest(moods, &self.events, |m| m.flashes.as_ref())?;
        Some((f, sky::flash(f, self.seconds)?, s))
    }

    /// Everything small in the air of a box of pixels, with the light and the pictures that belong to it.
    fn drift(&mut self, light: &Light, room: &Room, knobs: &Knobs) {
        let (from, to) = (room.lit.from, room.lit.to);
        let air = self.country().air(&self.content);
        let calm = !self.graphics().on(What::Float);
        let Some(mut scene) = self.scene.take() else {
            return;
        };
        let (a, b) = (room.drawn.from, room.drawn.to);
        let sun = light.casts(knobs[Knob::ShadowStrength] > 0.0);
        let far = room.throws(sun, knobs[Knob::ShadowLength]);
        scene.sprites(far.from, far.to, &mut self.sprites);
        scene.calm = calm;
        scene.floating(a, b, self.seconds, &mut self.sprites, &mut self.dots);
        self.blazes.clear();
        scene.blazes(from, to, self.seconds, &mut self.blazes);
        let brought: Vec<(Ref<Particle>, f32)> = self
            .events
            .iter()
            .copied()
            .chain(self.within().map(|m| (m, 1.0)))
            .flat_map(|(m, s)| {
                let brings = &self.content.moods[m].brings;
                brings.iter().map(move |(p, many)| (*p, many * s))
            })
            .chain(air)
            .collect();
        let now = Moment {
            seconds: self.seconds,
            hour: self.settings.hour,
            light,
            brought: &brought,
            spells: scene.spells(),
            fires: &self.blazes,
            share: knobs[Knob::ParticleAmount],
            only: None,
        };
        let mut air = std::mem::take(&mut self.air);
        air.clear();
        let kinds = &self.content.particles;
        drift(kinds, &scene, &now, from, to, &mut air);
        if let Some((f, flash, _)) = self.flash().filter(|_| light.open) {
            // Its light reaches in from beyond the edge, and a bolt is far taller than a tree.
            let px = scene.px();
            let (a, b) = (
                Point::new(from.x - 10 * px, from.y - 10 * px),
                Point::new(to.x + 10 * px, to.y + 16 * px),
            );
            for s in sky::strikes(f, flash, px, a, b) {
                let Some(g) = crate::drift::Around::ground(&scene, s.at) else {
                    continue;
                };
                sky::bolt(f, flash, &s, (g.z, px), &mut air.dots, &mut air.lamps);
                if now.share > 0.0 {
                    for (n, what) in f.throws.iter().enumerate() {
                        let spot = (s.at, g.z, flash.since, s.seed.nth(n as u64));
                        thrown(kinds, &scene, &now, *what, spot, &mut air);
                    }
                }
            }
        }
        scene.flying(&air.flying, &mut self.sprites);
        let (cover, glow) = (knobs[Knob::ParticleCover], knobs[Knob::ParticleGlow]);
        for d in &mut air.dots {
            // No more than all of it, which the renderer sees to.
            d.cover *= cover;
            d.glow *= glow;
            d.emits *= glow;
        }
        self.dots.append(&mut air.dots);
        let least = knobs[Knob::LampLeast];
        air.lamps.retain(|l| l.reach >= least * scene.px() as f32);
        for l in &mut air.lamps {
            l.widen(knobs[Knob::LampReach]);
        }
        self.lamps.append(&mut air.lamps);
        self.air = air;
        self.scene = Some(scene);
    }

    /// Draws the moment. `None` while there is no world.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        view: &wgpu::TextureView,
        overlay: Option<&Overlay>,
    ) -> Option<Took> {
        let started = Instant::now();
        renderer.covered = self.covered;
        if self.patient {
            self.settle(1.0);
        }
        let paces = self.paces();
        let studio = self.studio.as_ref()?;
        if let Some(o) = &studio.orders {
            o.turn();
        }
        let watch = work::watch(Part::Stage);
        renderer.studio(studio, paces);
        if let Some(s) = &mut self.scene {
            s.set_paces(paces);
        }
        self.perform();
        let t = self.time();
        if let Some(s) = &mut self.scene {
            s.turn(self.seconds);
            s.wake(t, &self.events);
        }
        self.look_up();
        drop(watch);
        let stage = self.asked + started.elapsed();
        let on_sheets = self.on_sheets();
        let mut switches = self.graphics().switches();
        if self.on_map() {
            // Which is no cave, though it has no sky.
            switches.knobs.set(Knob::CaveLight, 1.0);
        }
        let knobs = switches.knobs;
        let least = knobs[Knob::LampLeast];
        let mut light = if self.on_map() {
            // A map is there to be read, in any weather and below the ground too.
            let moods = &self.content.moods;
            Light {
                open: false,
                ..mood::light(moods, Over::Map, self.settings.hour, &[])
            }
        } else {
            let mut light = self.light();
            let up_to_all = |v: &mut f32, much: f32| *v = (*v * much).min(v.max(1.0));
            up_to_all(&mut light.wet, knobs[Knob::WetGround]);
            up_to_all(&mut light.deep, knobs[Knob::DuskDepth]);
            up_to_all(&mut light.soak, knobs[Knob::ColorSoak]);
            light.rain *= knobs[Knob::RainRings];
            light.own *= knobs[Knob::ColorOwn];
            light.haze *= knobs[Knob::HazeStrength];
            light.lamps *= knobs[Knob::LampStrength];
            light
        };
        let scene = self.scene.as_mut()?;
        scene.darken(light.dusk);
        let scene = self.scene.as_ref()?;
        let px = scene.px();
        if let Some(p) = self.follow.and_then(|f| scene.spot(f)) {
            self.centre = (
                f64::from(p.x) / f64::from(px),
                f64::from(p.y) / f64::from(px) - 0.5,
            );
        }
        self.sprites.clear();
        self.lamps.clear();
        self.dots.clear();
        let (zoom, per_tile, far) = match self.zoom() {
            Zoom::Near(n) => (n, f64::from(px), None),
            Zoom::Far(tiles, by) => (by, 1.0 / f64::from(tiles), Some(tiles)),
        };
        let in_world =
            |(w, h): (u32, u32)| Point::new(w.div_ceil(zoom) as i32, h.div_ceil(zoom) as i32);
        let whole = in_world(self.window);
        let (from, window) = self.part.unwrap_or(((0, 0), self.window));
        let size = in_world(window);
        let corner = Point::new(
            (self.centre.0 * per_tile).round() as i32 - whole.x / 2 + (from.0 / zoom) as i32,
            (self.centre.1 * per_tile).round() as i32 - whole.y / 2 + (from.1 / zoom) as i32,
        );
        let end = Point::new(corner.x + size.x, corner.y + size.y);
        // What is just outside still throws its shadow and its light into the window.
        let room = Room::new(
            corner,
            (size.x as u32, size.y as u32),
            light.casts(switches.shadows),
            if far.is_none() { px } else { 1 },
            renderer.largest(),
        );
        let (lit_from, lit_to) = (room.lit.from, room.lit.to);
        let lit = switches.lamps && light.lamps > 0.0;
        let indoors = self.scene.as_ref()?.area().kind != AreaKind::Surface;
        let there = match knobs.choice(Knob::LampShadowWhere) {
            0 => false,
            1 => indoors,
            _ => true,
        };
        let shaded = lit && there && knobs[Knob::LampShadowStrength] > 0.0 && far.is_none();
        let reach = knobs[Knob::LampReach];
        if lit && far.is_none() {
            let _watch = work::watch(Part::Lamps);
            let scene = self.scene.as_mut()?;
            // Those that would not get here by themselves.
            let more = (scene.farthest() as f32 * (reach - 1.0).max(0.0)).ceil() as i32;
            let (a, b) = (
                Point::new(lit_from.x - more, lit_from.y - more),
                Point::new(lit_to.x + more, lit_to.y + more),
            );
            scene.lamps(a, b, self.seconds, least, &mut self.lamps);
            for l in &mut self.lamps {
                l.widen(reach);
            }
            if shaded {
                scene.shade(
                    lit_from,
                    lit_to,
                    self.seconds,
                    reach,
                    &mut self.lamps,
                    &mut self.shades,
                );
            }
        }
        // Lit, so that what is only seen by its glow or its shadow has the snow it has when one looks there.
        light.white = if knobs[Knob::SnowAmount] > 0.0 {
            let _watch = work::watch(Part::Snow);
            self.snows(lit_from, lit_to, px, far)
        } else {
            0.0
        };
        if far.is_none() {
            let _watch = work::watch(Part::Air);
            self.drift(&light, &room, &knobs);
        }
        let still = match knobs.choice(Knob::LampShadowOf) {
            0 => false,
            1 => indoors,
            _ => true,
        };
        switches.kept = still;
        if shaded && still {
            // Who has no width throws none in the light of lamps.
            for s in self.sprites.iter_mut().filter(|s| s.alive) {
                s.girth = 0.0;
            }
        }
        self.soon.clear();
        let world_dots = self.dots.len();
        let mut guides = 0;
        let grid = self.graphics().on(What::Grid);
        let walls = self.graphics().on(What::Outlines);
        let scene = self.scene.as_mut()?;
        scene.highlights.clear();
        self.soon.extend(scene.soon());
        let supply: &dyn Supply = if let Some(tiles) = far {
            self.overviews.retain(|o| o.land == scene.soil());
            if !self.overviews.iter().any(|o| o.tiles == tiles) {
                self.overviews
                    .push(Overview::new(scene, &self.content, tiles));
            }
            let map = self.overviews.iter().find(|o| o.tiles == tiles)?;
            if lit {
                let wide = |v: i32| v.saturating_mul(tiles * px);
                let (a, b) = (
                    Point::new(wide(lit_from.x), wide(lit_from.y)),
                    Point::new(wide(lit_to.x), wide(lit_to.y)),
                );
                scene.lamps(a, b, 0.0, least, &mut self.lamps);
                map.lamps(px, &mut self.lamps);
                for l in &mut self.lamps {
                    l.widen(reach);
                }
            }
            // From further away they are only specks on the picture.
            if tiles == 1 && zoom >= 4 {
                scene.living(&self.content, tiles, corner, end, &mut self.dots);
            }
            map
        } else {
            if grid {
                rule::grid(scene.area(), px, corner, end, &mut self.dots);
            }
            if walls {
                let land = (scene.area(), scene.land());
                self.walls.show(land, px, (corner, end), &mut self.dots);
            }
            for h in [self.pointed, self.picked] {
                if let Some(Hit::Who(w)) = h {
                    scene.mark(w);
                }
            }
            let index = scene.index;
            for p in self.notes.picks.iter().filter(|p| p.area == index) {
                rule::round(&p.tiles(scene.area()), px, PICKED, &mut self.dots);
                if let Meant::One(Hit::Who(w)) = p.what {
                    let sort = scene.known_as(w).filter(|_| p.alike);
                    let all = sort.map_or_else(|| vec![w], |k| scene.alike(k.0, corner, end));
                    for w in all {
                        scene.mark(w);
                    }
                }
            }
            guides = self.dots.len() - world_dots;
            &*scene
        };
        let sheets = on_sheets.then(|| self.sheets.lay(renderer, supply, self.window, from));
        let stats = renderer.render(
            &Frame {
                supply,
                corner,
                sight: (
                    Point::new(
                        corner.x - (from.0 / zoom) as i32,
                        corner.y - (from.1 / zoom) as i32,
                    ),
                    (whole.x as u32, whole.y as u32),
                ),
                zoom,
                seconds: self.seconds,
                light,
                sprites: &self.sprites,
                soon: if far.is_none() { &self.soon } else { &[] },
                lamps: &self.lamps,
                shades: shaded.then_some(&self.shades),
                snow: (light.white > 0.0).then(|| self.snow.known()),
                dots: &self.dots,
                guides,
                spells: scene.spells(),
                switches,
                open: scene.floats(),
                overlay,
                sheets,
            },
            view,
            window,
        );
        if far.is_none() && stats.waiting == 0 {
            renderer.settled(&scene.studio);
        }
        if self.smooth.hear(&stats) {
            renderer.loosen();
        }
        Some(Took {
            cpu: started.elapsed(),
            stage,
            wait: Duration::ZERO,
            stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen() -> Settings {
        let mut s = Settings {
            seed: 77,
            hour: 3.25,
            zoom: ZOOMS.len() - 1,
            events: vec!["a \"b\", (c".into(), "rain".into()],
            ..Settings::default()
        };
        s.dials.insert("woods".into(), "many".into());
        s.graphics.choose("low").expect("a preset");
        s.graphics.say("shadows=short").expect("a choice");
        s
    }

    #[test]
    fn both_halves_of_a_town_gate_switch_across_a_chunk_boundary() {
        use crate::frame::CHUNK;
        use core_::{Area, Building, Cell, Form, Gate, Opening, Stand, Tile};

        let content = Arc::new(Content::embedded().unwrap());
        let maker = Arc::new(crate::demo::Demo {
            content: content.clone(),
        });
        let mut v = Viewer::new(content.clone(), maker, Settings::default());
        v.patient = true;
        v.resize(640, 400);
        let mut area = Area::new("town", AreaKind::Surface, CHUNK * 3, CHUNK);
        area.tiles.fill(Tile::all(Cell {
            form: Form::Floor,
            ..Cell::default()
        }));
        let left = Point::new(CHUNK - 1, 16);
        let right = left.step(Dir8::E);
        let side = right.step(Dir8::E);
        let shell = content.shells.find("town_wall").unwrap();
        for (at, kind) in [
            (left, Opening::Doors),
            (right, Opening::Doors),
            (side, Opening::Postern),
        ] {
            area.buildings.push(Building {
                shell: shell.index,
                at,
                w: 1,
                h: 1,
                floors: 1,
                cells: vec![0],
                doors: vec![],
                level: 0,
                family: 1,
                seed: 7,
                ruin: 0,
                stands: vec![Stand {
                    gate: Some(Gate {
                        kind,
                        row: true,
                        ..Gate::default()
                    }),
                    walk: [144; 2],
                    ..Stand::default()
                }],
            });
        }
        core_::join(&mut area.buildings);
        v.made(Some(
            World {
                areas: vec![area],
                start: left,
                ..World::default()
            }
            .into(),
        ));
        let strips = |v: &Viewer| {
            let scene = v.scene.as_ref().unwrap();
            [0, 1].map(|i| {
                scene
                    .pieces(Point::new(i, 0))
                    .into_iter()
                    .find(|p| p.house.is_some_and(|h| i32::from(h.index) == i))
                    .unwrap()
                    .strip
            })
        };
        let open = strips(&v);
        let (x, y) = v.tile_at(right.step(Dir8::N));
        v.point(Some((x, y)));
        v.look_up();
        assert_eq!(v.pointed().unwrap().name, "Close gate");
        v.click(x, y);
        v.look_up();
        assert_eq!(v.pointed().unwrap().name, "Open gate");
        let closed = strips(&v);
        assert!(open.iter().zip(closed).all(|(a, b)| *a != b));
        let changed = v.scene.as_ref().unwrap().patches().unwrap().clone();
        assert_eq!(changed.len(), 2);
        v.go(0, Some(left));
        assert_eq!(strips(&v), closed);
        assert!(!v.tap(side));
        assert!(v.tap(left));
        assert!(v.scene.as_ref().unwrap().patches().is_none());
        assert_eq!(strips(&v), open);
        let (x, y) = v.tile_at(right);
        v.click(x, y);
        assert_eq!(v.scene.as_ref().unwrap().patches(), Some(&changed));
        assert_eq!(strips(&v), closed);
    }

    #[test]
    fn settings_come_back() {
        let s = chosen();
        assert_eq!(Settings::read(&s.write()), s);
        assert_eq!(Settings::read("no settings at all"), Settings::default());
    }

    #[test]
    fn one_word_nobody_knows_any_more_does_not_take_the_rest_along() {
        let s = chosen();
        let text = s.write();
        assert!(text.contains("Some(Low)"), "{text}");
        let got = Settings::read(&text.replace("Some(Low)", "Some(Poor)"));
        assert_eq!((got.seed, &got.dials), (s.seed, &s.dials));
        assert_eq!((got.hour, &got.events), (s.hour, &s.events));
        assert_eq!(got.zoom, s.zoom);
        // The choices beside the one that is gone hold too.
        assert_eq!(got.graphics.at(What::Sun), 1);
        let got = Settings::read(&text.replace("seed:77", "seed:many"));
        assert_eq!(got.seed, Settings::default().seed);
        assert_eq!(got.graphics, s.graphics);
    }

    #[test]
    fn a_zoom_is_kept_by_how_large_it_makes_things() {
        let text = chosen().write();
        assert!(text.contains("zoom:\"8\""), "{text}");
        // As it was kept before.
        let old = Settings::read("(seed:5,zoom:9)");
        assert_eq!((old.seed, ZOOMS[old.zoom]), (5, Zoom::Near(3)));
        let gone = Settings::read("(seed:5,zoom:\"7\")");
        assert_eq!((gone.seed, gone.zoom), (5, Settings::default().zoom));
    }

    #[test]
    fn a_seed_that_cannot_be_made_is_left() {
        let mut s = chosen();
        assert!(!s.leave(78), "that was another one");
        assert!(s.leave(77));
        assert_eq!(s.recipe(), Settings::default().recipe());
        assert_eq!(s.hour, 3.25);
        assert!(!s.leave(s.seed), "there is no other");
    }
}
