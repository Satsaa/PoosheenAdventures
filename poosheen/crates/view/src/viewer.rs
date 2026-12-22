//! Looking at a world: camera, clock, choices. Knows neither window nor page; both only pass on what is wished.

use crate::drift::{Moment, drift};
use crate::frame::{Dot, Frame, Lamp, Light, Overlay, Sprite, Supply, Switches};
use crate::maker::Maker;
use crate::mood;
use crate::overview::Overview;
use crate::render::{Renderer, Stats};
use crate::scene::{Scene, Studio, Who};
use crate::shade::Shades;
use content::mood::Over;
use content::{Content, Mood, Particle, Ref};
use core_::{Point, World};
use pact::stage::{Act, Stage, Time};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

/// Seconds a day takes while the clock runs.
const DAY: f64 = 240.0;
/// Seconds an event takes to come or go.
const EVENT: f32 = 3.0;

/// What is remembered from one visit to the next.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub seed: u64,
    pub density: i32,
    pub hour: f32,
    /// Since the world began.
    pub day: u32,
    pub playing: bool,
    pub lamps: bool,
    pub shadows: bool,
    pub particles: bool,
    pub zoom: usize,
    pub events: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 1,
            density: 32,
            hour: 10.0,
            day: 0,
            playing: false,
            lamps: true,
            shadows: false,
            particles: true,
            zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(2)).unwrap_or(0),
            events: Vec::new(),
        }
    }
}

impl Settings {
    pub fn read(text: &str) -> Self {
        let mut s: Self = ron::from_str(text).unwrap_or_default();
        s.zoom = s.zoom.min(ZOOMS.len() - 1);
        if !matches!(s.density, 16 | 32) {
            s.density = 32;
        }
        s
    }

    pub fn write(&self) -> String {
        ron::to_string(self).unwrap_or_default()
    }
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
    pub stats: Stats,
}

/// A box of tiles: its north-west one, and how wide and high it is.
type Sight = (Point, (u16, u16));

pub struct Viewer {
    pub settings: Settings,
    content: Arc<Content>,
    maker: Arc<dyn Maker>,
    world: Option<Arc<World>>,
    studio: Option<Studio>,
    scene: Option<Scene>,
    overviews: Vec<Overview>,
    /// In tiles.
    centre: (f64, f64),
    trail: Vec<(usize, (f64, f64))>,
    follow: Option<Who>,
    window: (u32, u32),
    /// What a new world is looked at first, until somebody looks elsewhere.
    opening: Option<Sight>,
    /// A zoom that nobody chose, until somebody does.
    near: Option<usize>,
    seconds: f64,
    /// Time spent since the last picture on what happens.
    asked: Duration,
    events: Vec<(Ref<Mood>, f32)>,
    stage: Option<Arc<dyn Stage>>,
    /// What is seen now, and in which area.
    act: Option<(usize, Act)>,
    /// Names and titles of what can happen.
    calendar: Vec<pact::stage::Event>,
    /// Those of them that go on here.
    on: Vec<usize>,
    page: usize,
    /// Zoom asked for by gestures and not yet a whole step.
    pinch: f64,
    /// What the maker is doing, while it is.
    progress: Option<String>,
    wish: Option<u64>,
    stop: bool,
    sprites: Vec<Sprite>,
    lamps: Vec<Lamp>,
    shades: Shades,
    dots: Vec<Dot>,
    /// Pictures are made at once rather than over the next frames, and nothing takes time to come or go.
    pub patient: bool,
    /// Everything stays as it was made, whatever anybody tells of it.
    pub still: bool,
    /// Pictures are made by someone else, who watches [`Viewer::studio`].
    away: bool,
}

impl Viewer {
    pub fn new(content: Arc<Content>, maker: Arc<dyn Maker>, settings: Settings) -> Self {
        let events = settings
            .events
            .iter()
            .filter_map(|n| content.moods.find(n))
            .map(|r| (r, 1.0))
            .collect();
        Self {
            wish: Some(settings.seed),
            settings,
            content,
            maker,
            world: None,
            studio: None,
            scene: None,
            overviews: Vec::new(),
            centre: (0.0, 0.0),
            trail: Vec::new(),
            follow: None,
            window: (1, 1),
            opening: None,
            near: None,
            seconds: 0.0,
            asked: Duration::ZERO,
            events,
            stage: None,
            act: None,
            calendar: Vec::new(),
            on: Vec::new(),
            page: 0,
            pinch: 0.0,
            progress: None,
            stop: false,
            sprites: Vec::new(),
            lamps: Vec::new(),
            shades: Shades::default(),
            dots: Vec::new(),
            patient: false,
            still: false,
            away: false,
        }
    }

    // Making worlds. The owner of the threads (or of the page's worker) asks `wanted` and answers with the rest.

    /// A seed someone should make a world of, once.
    pub fn wanted(&mut self) -> Option<u64> {
        let w = self.wish.take();
        if w.is_some() {
            self.progress = Some("Starting".into());
            self.stop = false;
        }
        w
    }

    pub const fn stopping(&self) -> bool {
        self.stop
    }

    pub fn said(&mut self, word: &str) {
        if self.progress.is_some() {
            self.progress = Some(word.into());
        }
    }

    /// The world is made, or was given up.
    pub fn made(&mut self, world: Option<World>) {
        self.progress = None;
        let Some(world) = world.filter(|w| !w.areas.is_empty()) else {
            return;
        };
        self.settings.seed = world.seed;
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
        self.paint_again();
        self.enter(0);
        self.opening = sight;
        if let Some(s) = sight {
            self.show(s);
        }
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

    pub fn rebuild(&mut self, seed: u64) {
        self.wish = Some(seed);
    }

    pub const fn give_up(&mut self) {
        self.stop = true;
    }

    pub fn progress(&self) -> Option<&str> {
        self.progress.as_deref()
    }

    // Looking around.

    fn paint_again(&mut self) {
        let Some(world) = &self.world else { return };
        let art = self.maker.art(world, self.settings.density);
        self.studio = Some(if self.away {
            Studio::away(art)
        } else if self.patient {
            Studio::patient(art)
        } else {
            Studio::new(art)
        });
    }

    fn enter(&mut self, index: usize) {
        let (Some(world), Some(studio)) = (&self.world, &self.studio) else {
            return;
        };
        if index >= world.areas.len() {
            return;
        }
        let scene = Scene::new(world.clone(), index, studio.clone(), self.content.clone());
        self.overviews.clear();
        self.follow = None;
        self.act = None;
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
            Zoom::Near(n) => f64::from(n) * f64::from(self.settings.density),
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

    pub fn drag(&mut self, dx: f64, dy: f64) {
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
        let before = self.tile_under(x, y);
        let to = self.near.take().unwrap_or(self.settings.zoom) as i32 + steps;
        self.look_around();
        self.settings.zoom = to.clamp(0, ZOOMS.len() as i32 - 1) as usize;
        if self.follow.is_none() {
            let after = self.tile_under(x, y);
            self.centre.0 += before.0 - after.0;
            self.centre.1 += before.1 - after.1;
            self.stay_inside();
        }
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

    /// Goes through a door or hole, or follows a thing, or stops following.
    pub fn click(&mut self, x: f64, y: f64) {
        let (Some(world), Some(scene)) = (&self.world, &self.scene) else {
            return;
        };
        let here = self.tile_under(x, y);
        let area = scene.index as u32;
        // A door is drawn above its tile, so clicks up to two tiles higher mean it too.
        let far = |p: Point| {
            let (dx, dy) = (f64::from(p.x) + 0.5 - here.0, f64::from(p.y) + 0.5 - here.1);
            let dy = if dy > 0.0 { dy / 2.0 } else { dy };
            dx * dx + dy * dy
        };
        let reach = (12.0 / self.scale()).max(1.0);
        let way = world
            .links
            .iter()
            .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
            .filter(|(from, _)| from.0 == area && far(from.1) < reach * reach)
            .min_by(|a, b| far(a.0.1).total_cmp(&far(b.0.1)));
        if let Some((_, (index, at))) = way {
            self.go(index as usize, Some(at));
            return;
        }
        let px = f64::from(self.settings.density);
        let hit = matches!(self.zoom(), Zoom::Near(_))
            .then(|| scene.thing_near(Point::new((here.0 * px) as i32, (here.1 * px) as i32), 1))
            .flatten();
        self.follow = if hit == self.follow { None } else { hit };
    }

    /// Follows whatever is close to a window pixel.
    pub fn follow_near(&mut self, x: f64, y: f64) {
        let here = self.tile_under(x, y);
        let px = f64::from(self.settings.density);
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

    pub const fn flip(&mut self, what: Switch) {
        let s = &mut self.settings;
        let it = match what {
            Switch::Lamps => &mut s.lamps,
            Switch::Shadows => &mut s.shadows,
            Switch::Particles => &mut s.particles,
            Switch::Playing => &mut s.playing,
        };
        *it = !*it;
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

    pub fn set_density(&mut self, px: i32) {
        if px == self.settings.density || !matches!(px, 16 | 32) {
            return;
        }
        self.settings.density = px;
        self.begin_again();
    }

    pub const fn studio(&self) -> Option<&Studio> {
        self.studio.as_ref()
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
        if self.settings.playing {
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
    }

    /// Puts everybody where they are at this moment.
    fn perform(&mut self) {
        let t = self.time();
        let Some((stage, scene)) = self.stage.as_ref().zip(self.scene.as_mut()) else {
            return;
        };
        let index = scene.index;
        let holds = |(area, a): &(usize, Act)| *area == index && t >= a.from && t < a.until;
        if !self.act.as_ref().is_some_and(holds) {
            let act = stage.act(index as u32, t);
            let land = scene.land();
            scene.play(&act);
            if scene.land() != land {
                self.overviews.clear();
            }
            self.act = Some((index, act));
        }
        scene.walk(t, self.settings.playing || self.patient);
    }

    /// Sets the clock that everything moves by.
    pub const fn set_seconds(&mut self, s: f64) {
        self.seconds = s;
    }

    pub fn light(&self) -> Light {
        let dim = self.scene.as_ref().and_then(|s| s.area().dim);
        if dim.is_some() {
            mood::dimmed(
                mood::light(&self.content.moods, Over::Under, self.settings.hour, &[]),
                dim,
            )
        } else {
            mood::light(
                &self.content.moods,
                Over::Sky,
                self.settings.hour,
                &self.events,
            )
        }
    }

    /// Draws the moment. `None` while there is no world.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        view: &wgpu::TextureView,
        overlay: Option<&Overlay>,
    ) -> Option<Took> {
        let started = Instant::now();
        if self.patient {
            self.settle(1.0);
        }
        self.perform();
        let stage = self.asked + started.elapsed();
        let light = self.light();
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
        let size = Point::new(
            self.window.0.div_ceil(zoom) as i32,
            self.window.1.div_ceil(zoom) as i32,
        );
        let corner = Point::new(
            (self.centre.0 * per_tile).round() as i32 - size.x / 2,
            (self.centre.1 * per_tile).round() as i32 - size.y / 2,
        );
        let end = Point::new(corner.x + size.x, corner.y + size.y);
        let lit = self.settings.lamps && light.lamps > 0.0;
        let shaded = lit && self.settings.shadows && far.is_none();
        if lit && far.is_none() {
            let scene = self.scene.as_mut()?;
            scene.lamps(corner, end, self.seconds, &mut self.lamps);
            if shaded {
                scene.shade(corner, end, &mut self.lamps, &mut self.shades);
            }
        }
        let scene = self.scene.as_ref()?;
        let supply: &dyn Supply = if let Some(tiles) = far {
            if !self.overviews.iter().any(|o| o.tiles == tiles) {
                self.overviews
                    .push(Overview::new(scene, &self.content, tiles));
            }
            let map = self.overviews.iter().find(|o| o.tiles == tiles)?;
            if lit {
                let wide = |v: i32| v.saturating_mul(tiles * px);
                let (a, b) = (
                    Point::new(wide(corner.x), wide(corner.y)),
                    Point::new(wide(end.x), wide(end.y)),
                );
                scene.lamps(a, b, 0.0, &mut self.lamps);
                map.lamps(px, &mut self.lamps);
            }
            map
        } else {
            scene.sprites(corner, end, &mut self.sprites);
            if self.settings.particles {
                let brought: Vec<(Ref<Particle>, f32)> = self
                    .events
                    .iter()
                    .flat_map(|(m, s)| {
                        let brings = &self.content.moods[*m].brings;
                        brings.iter().map(move |(p, many)| (*p, many * s))
                    })
                    .collect();
                let now = Moment {
                    seconds: self.seconds,
                    hour: self.settings.hour,
                    light: &light,
                    brought: &brought,
                };
                drift(
                    &self.content.particles,
                    scene,
                    &now,
                    corner,
                    end,
                    &mut self.dots,
                );
            }
            scene
        };
        let stats = renderer.render(
            &Frame {
                supply,
                corner,
                zoom,
                seconds: self.seconds,
                light,
                sprites: &self.sprites,
                lamps: &self.lamps,
                shades: shaded.then_some(&self.shades),
                dots: &self.dots,
                switches: Switches {
                    lamps: self.settings.lamps,
                    shadows: self.settings.shadows,
                },
                open: self.scene.as_ref().is_some_and(Scene::floats),
                overlay,
            },
            view,
            self.window,
        );
        Some(Took {
            cpu: started.elapsed(),
            stage,
            stats,
        })
    }
}
