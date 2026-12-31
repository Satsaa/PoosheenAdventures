//! What the page's script calls.

use crate::book::bytes;
use crate::canvas::Contexts;
use crate::crew::{Workers, hire, keep_world};
use crate::wire;
use content::{Content, Recipe, dial};
use core_::Point;
use js_sys::{Array, Uint8Array};
use pa_view::about::Card;
use pa_view::app::{self, Host};
use pa_view::export::{self, Category};
use pa_view::knobs::Knob;
use pa_view::notes::{self, Pick};
use pa_view::settings::{self, Graphics};
use pa_view::{
    Found, Lettering, Maker, Settings, Side, Sort, Switch, Took, Viewer, Who, Worlds, ZOOMS, kept,
};
use serde::Serialize;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use store::Name;
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, MessageEvent, Storage, Window as Browser, Worker};
use web_time::Instant;
use winit::platform::web::WindowAttributesExtWebSys as _;
use winit::window::{Window, WindowAttributes};

const KEPT: &str = "poosheen.view.2";
/// The seed the page is making a world of by itself. Found at the next start, it ended the program.
const TRIED: &str = "poosheen.view.tried";

/// The one place that says whose worlds are shown.
fn maker(content: Arc<Content>) -> Arc<dyn Maker> {
    Arc::new(Worlds::new(content))
}

/// Read once by the page and once by each worker, as they share no memory.
pub(crate) fn content() -> Result<Arc<Content>, JsError> {
    thread_local! {
        static CONTENT: OnceCell<Arc<Content>> = const { OnceCell::new() };
    }
    CONTENT.with(|known| {
        if let Some(c) = known.get() {
            return Ok(c.clone());
        }
        let c = Content::embedded().map_err(|p| JsError::new(&p.join("\n")))?;
        Ok(known.get_or_init(|| Arc::new(c)).clone())
    })
}

/// Reads the content ahead, in a worker that does not yet know what it will be asked for. What is wrong with it is
/// said when it is needed.
#[wasm_bindgen]
pub fn warm() {
    console_error_panic_hook::set_once();
    let _ = content();
}

/// What the worker says.
enum Word {
    /// What it does, and how much of all is done.
    Doing(String, f32),
    /// With the bytes it came in, for those who make its pictures.
    Done((Box<Found>, Rc<Vec<u8>>)),
    /// It ended without a world.
    Broke(Recipe),
}

#[derive(Default)]
struct Shared {
    stage: Option<Arc<dyn pact::stage::Stage>>,
    generation: u64,
    journal_origin: Option<(u32, Point)>,
    wishes: Vec<(String, String)>,
    state: String,
    /// What is wrong, and whether that is the end of the picture.
    trouble: Option<(String, bool)>,
    places: String,
    world: Rc<Vec<u8>>,
    /// The settings that hold and where one is, for who wants them as text.
    now: Settings,
    place: Option<(usize, Point)>,
    /// What [`measured`] says, and whether that still changes.
    measured: (String, bool),
    /// The small map and its number.
    mini: (u64, Vec<u8>),
    /// Changes only when the effective constraints of the book's pictures change.
    animation: u32,
    /// Pictures of items that a card told of, by their entry.
    portraits: BTreeMap<String, Vec<u8>>,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::default();
    /// See [`turns`]. By itself, as it is asked for when all else may be broken.
    static TURNS: Cell<u32> = const { Cell::new(0) };
}

/// What holds of the graphics settings.
#[derive(Serialize, Default)]
struct Chosen {
    preset: &'static str,
    level: &'static str,
    /// Each choice, whether it was made on its own, its knobs and whether it is visible.
    at: Vec<(usize, bool, Vec<Turned>, bool)>,
}

/// A knob: its value as a number and in words, and whether that is the usual one.
type Turned = (f64, String, bool);

impl Chosen {
    fn of(g: &Graphics) -> Self {
        let at = settings::ALL.iter().map(|s| {
            let own = s.knobs().filter(|_| g.is_custom(s.what)).map(|e| {
                let v = g.knob(e.knob);
                let usual = (v - g.knob_usual(e.knob)).abs() < 1e-5;
                (settings::round(v), e.say(v), usual)
            });
            (
                g.at(s.what),
                g.is_own(s.what),
                own.collect(),
                g.visible(s.what),
            )
        });
        Self {
            preset: g.preset(),
            level: g.level().name(),
            at: at.collect(),
        }
    }
}

#[derive(Serialize, Default)]
struct State<'a> {
    areas: Vec<&'a str>,
    area: usize,
    back: bool,
    zoom: usize,
    zooms: usize,
    hour: f32,
    /// Hours since the world began.
    time: f64,
    date: Option<String>,
    playing: bool,
    /// Of the settings in the order of [`graphics`].
    graphics: Chosen,
    /// A fresh atlas must finish drawing the ground before it is revealed.
    studio: u64,
    animation: u32,
    /// What is shown in place of the picture: its name, and what the colors mean.
    legend: Option<(&'a str, &'a str)>,
    /// The atlas, while it is looked at.
    sheets: Option<pa_view::sheets::Panel<'a>>,
    density: i32,
    seed: String,
    /// What was chosen of [`dials`] for the world that is shown.
    dials: Option<&'a BTreeMap<String, String>>,
    events: Vec<(&'a str, &'a str, bool)>,
    progress: Option<&'a str>,
    /// Hundredths.
    share: u8,
    following: bool,
    card: &'a str,
    /// Thousandths of a second this side of the card, smoothed.
    cpu: f64,
    things: usize,
    lights: usize,
    waiting: usize,
    /// Grows with each world: then [`places`] says something else.
    made: u32,
    /// Whether the last one could not be made.
    broke: bool,
    map: bool,
    /// Marks on the map: which, where in the window, and on which side its name is, if there is room.
    signs: Vec<(usize, i32, i32, &'a str)>,
    /// The names of countries: their lines, and the middle of them in the window.
    countries: Vec<(Vec<String>, i32, i32)>,
    here: Option<(i32, i32)>,
    /// Changes when the small map does. None while there is none.
    mini: Option<String>,
    /// What is pointed at, and what was picked.
    pointed: Option<(&'a str, &'a str, String)>,
    picked: Option<&'a Card>,
    /// What is picked for a note, while one is being taken.
    noting: Option<&'a [Pick]>,
    /// The last note that was taken: the name it was asked for with, and its text.
    noted: Option<&'a (String, String)>,
}

/// A worker at work, and the ears that must live as long as it does.
type Busy = (
    Worker,
    Closure<dyn FnMut(MessageEvent)>,
    Closure<dyn FnMut()>,
);

struct Page {
    canvas: HtmlCanvasElement,
    contexts: Contexts,
    storage: Option<Storage>,
    saved: Settings,
    /// Compiled, for workers.
    program: JsValue,
    /// Begins a worker by the name of its file, where the page may have any.
    hire: Option<js_sys::Function>,
    /// A world the page has to make by itself, and after how many more frames, so that it can say so first.
    alone: Option<(Recipe, u8)>,
    worker: Option<Busy>,
    words: Rc<RefCell<Vec<Word>>>,
    /// The world that is shown, as it came.
    world: Rc<Vec<u8>>,
    workers: Workers,
    /// A world that may be there from an earlier day, and since when one looks for it.
    seeking: Option<(Recipe, Name, Instant)>,
    maker: Arc<dyn Maker>,
    made: u32,
    /// The last world that was asked for could not be made.
    broke: bool,
    cpu: f64,
}

/// Seconds after which a world is rather made than looked for any longer.
const LOOKING: f64 = 4.0;

impl Page {
    fn name(&self, recipe: &Recipe) -> Option<Name> {
        self.maker.recipe(recipe).map(|r| kept::world(&r))
    }

    /// Looks for a world, and makes it if nobody has it.
    fn start(&mut self, recipe: Recipe) {
        self.broke = false;
        match self.name(&recipe).filter(|n| self.workers.seek(*n)) {
            Some(name) => self.seeking = Some((recipe, name, Instant::now())),
            None => self.make(recipe),
        }
    }

    fn seek(&mut self) {
        let Some((recipe, name, since)) = self.seeking.take() else {
            return;
        };
        let found = match self.workers.sought(name) {
            Some(found) => found.map(|b| b.to_vec()),
            None if since.elapsed().as_secs_f64() < LOOKING => {
                self.seeking = Some((recipe, name, since));
                return;
            }
            None => None,
        };
        match found.and_then(|bytes| Some((wire::read(&bytes)?, bytes))) {
            // Moving in takes a while too, and gets a frame of its own.
            Some((world, bytes)) => {
                let word = Word::Done((Box::new(world), Rc::new(bytes)));
                self.words.borrow_mut().push(word);
            }
            None => self.make(recipe),
        }
    }

    fn make(&mut self, recipe: Recipe) {
        let Some(worker) = hire(self.hire.as_ref(), "worker.js") else {
            self.alone = Some((recipe, 3));
            return;
        };
        let words = self.words.clone();
        let keeps = self.name(&recipe).zip(self.workers.keeper());
        let asked = recipe.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let data = e.data();
            let word = if let Some(said) = data.dyn_ref::<Array>() {
                let share = said.get(1).as_f64().unwrap_or(0.0);
                Word::Doing(said.get(0).as_string().unwrap_or_default(), share as f32)
            } else if let Some(bytes) = data.dyn_ref::<Uint8Array>() {
                let own = bytes.to_vec();
                let world = wire::read(&own);
                if let (Some(_), Some((name, keeper))) = (&world, &keeps) {
                    keep_world(keeper, *name, bytes);
                }
                world.map_or_else(
                    || Word::Broke(asked.clone()),
                    |w| Word::Done((Box::new(w), Rc::new(own))),
                )
            } else {
                // Only that it is there.
                return;
            };
            words.borrow_mut().push(word);
        });
        let words = self.words.clone();
        let asked = recipe.clone();
        let broke = Closure::<dyn FnMut()>::new(move || {
            words.borrow_mut().push(Word::Broke(asked.clone()));
        });
        worker.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        worker.set_onerror(Some(broke.as_ref().unchecked_ref()));
        let told = worker
            .post_message(&self.program)
            .and_then(|()| worker.post_message(&recipe.to_string().into()));
        if told.is_err() {
            self.words.borrow_mut().push(Word::Broke(recipe));
        }
        self.worker = Some((worker, heard, broke));
    }

    /// Makes a world where no worker may, which stops the picture meanwhile.
    fn alone(&mut self, v: &mut Viewer) {
        let Some((recipe, wait)) = self.alone.take() else {
            return;
        };
        if wait > 0 {
            v.said("Making a world", 0.0);
            self.alone = Some((recipe, wait - 1));
            return;
        }
        if let Some(s) = &self.storage {
            let _ = s.set_item(TRIED, &recipe.seed.to_string());
        }
        let found = self.maker.follow(&recipe, &|_, _| true);
        if let Some(s) = &self.storage {
            let _ = s.remove_item(TRIED);
        }
        self.world = Rc::new(found.as_ref().map_or_else(Vec::new, wire::write));
        v.made(found);
        self.tell(v);
    }

    /// Tells the page where one can go.
    fn tell(&mut self, v: &Viewer) {
        let marks: Vec<_> = v
            .marks()
            .iter()
            .map(|m| (m.sort.name(), m.name.as_str(), m.about.as_str()))
            .collect();
        let sorts = Sort::ALL.map(Sort::name);
        let text = serde_json::json!({ "marks": marks, "sorts": sorts, "lands": v.lands() });
        SHARED.with_borrow_mut(|s| {
            s.places = text.to_string();
            s.stage = v.known().1;
            s.journal_origin = None;
            s.generation = s.generation.wrapping_add(1);
            s.world = self.world.clone();
        });
        crate::graph::keep(v);
        self.made += 1;
    }

    fn end(&mut self) {
        if let Some((worker, ..)) = self.worker.take() {
            worker.terminate();
        }
    }
}

fn grant(v: &mut Viewer, what: &str, value: &str) {
    let number = || value.parse::<f64>().ok();
    let middle = |v: &Viewer| {
        let (w, h) = v.window();
        (f64::from(w) / 2.0, f64::from(h) / 2.0)
    };
    match what {
        // Words the page made up from what it was told do exist.
        "preset" => _ = v.draw_by(|g| g.choose(value)),
        "set" => _ = v.draw_by(|g| g.say(value)),
        "usual" => {
            if let Some(k) = Knob::find(value) {
                v.draw_by(|g| g.untune(k));
            }
        }
        // What it says of a world is for whoever asked for it: see [`check`].
        "take" => _ = v.take(value),
        "measure" => v.measure(value),
        "measure-stop" => v.gauge.stop(),
        "times" => v.gauge.live = !value.is_empty(),
        "playing" => v.flip(Switch::Playing),
        "covered" => v.covered = !value.is_empty(),
        "behind" => v.behind = !value.is_empty(),
        "event" => {
            v.press_event(value);
        }
        "hour" => {
            if let Some(h) = number() {
                // The end of the slider is still today.
                v.set_hour((h as f32).min(23.99));
            }
        }
        "day" => v.set_hour(v.settings.hour + 24.0 * number().unwrap_or(0.0) as f32),
        "zoom" => {
            let (x, y) = middle(v);
            v.step_zoom(number().unwrap_or(0.0) as i32, x, y);
        }
        "area" => {
            if let Ok(i) = value.parse() {
                v.go(i, None);
            }
        }
        "back" => v.back(),
        "unpick" => v.unpick(),
        "follow-picked" => v.follow_picked(),
        "map" => v.flip_map(),
        "mini" => {
            let mut at = value.split(',').filter_map(|n| n.parse().ok());
            if let (Some(x), Some(y)) = (at.next(), at.next()) {
                v.mini_tap(x, y);
            }
        }
        "land" => {
            if let Ok(i) = value.parse() {
                v.show_map(i);
            }
        }
        "visit" => {
            if let Ok(i) = value.parse() {
                v.visit(i);
            }
        }
        "goto" => {
            // Area, east, south, and who is there, as the book gives them.
            let mut of = value.split(',');
            let mut next = || of.next().unwrap_or_default();
            let (area, x, y, who) = (next().parse(), next().parse(), next().parse(), next());
            let who = match who.split_at_checked(1) {
                Some(("t", n)) => n.parse().ok().map(Who::Thing),
                Some(("a", n)) => n.parse().ok().map(Who::Actor),
                _ => None,
            };
            if let (Ok(area), Ok(x), Ok(y)) = (area, x, y) {
                v.visit_at((area, Point::new(x, y)), who);
            }
        }
        "note" => v.note(!value.is_empty()),
        // From one corner to the other, in pixels of the picture.
        "note-box" => {
            let at: Vec<f64> = value.split(',').filter_map(|n| n.parse().ok()).collect();
            if let [x, y, to_x, to_y] = at[..] {
                v.pick_box((x, y), (to_x, to_y));
            }
        }
        "note-alike" => {
            if let Some(p) = value
                .parse()
                .ok()
                .and_then(|i: usize| v.notes.picks.get_mut(i))
            {
                p.alike = !p.alike;
            }
        }
        "note-drop" => {
            if let Ok(i) = value.parse()
                && i < v.notes.picks.len()
            {
                v.notes.picks.remove(i);
            }
        }
        "note-take" => _ = v.take_note(value),
        "note-see" => {
            if let Some(note) = notes::read(value).0.pop() {
                v.see_note(note);
            }
        }
        // Of the atlas: all pages without a number.
        "sheet-page" => v.sheets.turn_to(value.parse().ok()),
        "sheet-fit" => v.sheets.fit(),
        "sheet-zoom" => v.sheets.step_here(number().unwrap_or(0.0) as i32),
        "sheet-layer" => {
            if let Ok(i) = value.parse() {
                v.sheets.choose(i);
            }
        }
        "sheet-let-go" => v.sheets.let_go(),
        // What the page lays over the picture, in pixels of that: left, top, right, bottom.
        "sheet-under" => {
            let at: Vec<u32> = value.split(',').filter_map(|n| n.parse().ok()).collect();
            if let [l, t, r, b] = at[..] {
                v.sheets.covered([l, t, r, b]);
            }
        }
        "follow" => {
            if v.following().is_some() {
                v.follow(None);
            } else {
                let (x, y) = middle(v);
                v.follow_near(x, y);
            }
        }
        "seed" => {
            if let Ok(seed) = value.parse() {
                v.rebuild(seed);
            }
        }
        "make" => {
            if let Some(recipe) = Recipe::read(value) {
                v.remake(recipe);
            }
        }
        "stop" => v.give_up(),
        _ => {}
    }
}

/// Large ones that can be touched are computers more often than not.
fn in_hand() -> bool {
    web_sys::window().is_some_and(|w| w.navigator().max_touch_points() > 0 && is_small(&w))
}

pub(crate) fn is_small(w: &Browser) -> bool {
    let side = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64());
    let sides = [side(w.inner_width()), side(w.inner_height())];
    sides.iter().flatten().any(|s| *s < 600.0)
}

/// Pixels of the screen to one of the page.
fn screen() -> f64 {
    web_sys::window().map_or(1.0, |w| w.device_pixel_ratio())
}

impl Page {
    /// Pixels of the picture to one of the page.
    fn dots(&self) -> f64 {
        match self.canvas.client_width() {
            0 => screen(),
            wide => f64::from(self.canvas.width()) / f64::from(wide),
        }
    }
}

impl Host for Page {
    fn stretch(&self) -> f64 {
        self.dots() / screen()
    }

    fn window(&self) -> WindowAttributes {
        Window::default_attributes().with_canvas(Some(self.canvas.clone()))
    }

    fn turn(&mut self, v: &mut Viewer) {
        TURNS.set(TURNS.get().wrapping_add(1));
        let wishes = SHARED.with_borrow_mut(|s| std::mem::take(&mut s.wishes));
        for (what, value) in wishes {
            grant(v, &what, &value);
        }
        // A worker busy with a world hears nothing, so stopping ends it. Before the first world there is nothing to go
        // back to.
        let busy = self.worker.is_some() || self.seeking.is_some();
        if v.stopping() && self.made > 0 && (busy || self.alone.take().is_some()) {
            self.seeking = None;
            self.end();
            v.made(None);
        }
        let words = std::mem::take(&mut *self.words.borrow_mut());
        for word in words {
            match word {
                Word::Doing(w, share) => v.said(&w, share),
                Word::Done((world, bytes)) => {
                    self.end();
                    self.world = bytes;
                    v.made(Some(*world));
                    self.tell(v);
                }
                Word::Broke(recipe) => {
                    self.end();
                    // Where nothing is shown yet the page tries by itself. If that ends badly too, the next start
                    // makes another world.
                    if self.made == 0 {
                        self.alone = Some((recipe, 3));
                    } else {
                        self.broke = true;
                        v.made(None);
                    }
                }
            }
        }
        self.workers.turn(v);
        self.seek();
        self.alone(v);
        if self.worker.is_none()
            && self.alone.is_none()
            && self.seeking.is_none()
            && let Some(recipe) = v.wanted()
        {
            self.start(recipe);
        }
        let now = Settings {
            hour: if v.settings.playing {
                self.saved.hour
            } else {
                v.settings.hour
            },
            day: if v.settings.playing {
                self.saved.day
            } else {
                v.settings.day
            },
            ..v.settings.clone()
        };
        if now != self.saved {
            if let Some(s) = &self.storage {
                // Full or forbidden: then it is not remembered.
                let _ = s.set_item(KEPT, &now.write());
            }
            self.saved = now;
        }
    }

    fn drawn(&mut self, v: &Viewer, took: Option<Took>, card: &str) {
        let t = took.unwrap_or_default();
        self.cpu += (t.cpu.as_secs_f64() * 1e3 - self.cpu) * 0.05;
        let (areas, area) = v.areas();
        let s = &v.settings;
        // As large as the page draws them.
        let dots = self.dots();
        // The same width as in style.css.
        let small = self.canvas.client_width() < 600;
        let large = if small { (11.0, 17.0) } else { (15.0, 23.0) };
        let how = Lettering {
            letter: (7.5 * dots, 18.0 * dots),
            mark: 24.0 * dots,
            large: (large.0 * dots, large.1 * dots),
        };
        let (signs, banners) = v.signs(how);
        let state = State {
            areas,
            area,
            back: v.can_go_back(),
            zoom: s.zoom,
            zooms: ZOOMS.len(),
            hour: s.hour,
            time: v.time(),
            date: v.date(),
            playing: s.playing,
            graphics: Chosen::of(&s.graphics),
            studio: v.studio().map_or(0, |studio| studio.realm),
            animation: SHARED.with_borrow_mut(|shared| {
                let previous = &shared.now.graphics;
                let changed = *previous != s.graphics
                    && (previous.rig_snap() != s.graphics.rig_snap()
                        || previous.raster() != s.graphics.raster()
                        || previous.paces() != s.graphics.paces());
                if changed {
                    shared.animation = shared.animation.wrapping_add(1);
                }
                if changed || shared.now.density() != s.density() {
                    shared.portraits.clear();
                }
                shared.animation
            }),
            legend: s.graphics.view().map(|v| (v.name, v.says)),
            sheets: v.on_sheets().then(|| v.sheets.panel()),
            density: s.density(),
            seed: s.seed.to_string(),
            dials: Some(&s.dials),
            events: v.events(),
            progress: v.progress(),
            share: (v.share() * 100.0) as u8,
            following: v.following().is_some(),
            card,
            cpu: (self.cpu * 10.0).round() / 10.0,
            things: t.stats.sprites,
            lights: t.stats.lamps,
            waiting: t.stats.waiting,
            made: self.made,
            broke: self.broke,
            map: v.on_map(),
            signs: signs
                .into_iter()
                .map(|s| {
                    let side = s.name.map_or("", Side::name);
                    (s.mark, s.x as i32, s.y as i32, side)
                })
                .collect(),
            countries: banners.into_iter().map(|b| (b.lines, b.x, b.y)).collect(),
            here: v.was_here().map(|(x, y)| (x as i32, y as i32)),
            mini: v.mini().map(|m| m.1.to_string()),
            pointed: v.pointed().map(|c| {
                let holds = c.held().unwrap_or_default();
                (c.name.as_str(), c.kind.as_str(), holds)
            }),
            picked: v.picked(),
            noting: v.notes.on.then_some(v.notes.picks.as_slice()),
            noted: v.notes.taken.as_ref(),
        };
        let text = serde_json::to_string(&state).unwrap_or_default();
        let items = v.picked().and_then(|c| c.holds.as_ref());
        SHARED.with_borrow_mut(|s| {
            for i in items.into_iter().flatten() {
                if !s.portraits.contains_key(&i.entry)
                    && let Some(p) = v.portrait(&i.entry)
                {
                    s.portraits.insert(i.entry.clone(), bytes(&p));
                }
            }
            s.state = text;
            if let Some((i, n)) = v.mini()
                && s.mini.0 != n
            {
                s.mini = (n, bytes(i));
            }
            let wants = v.gauge.wants();
            if wants || s.measured.1 {
                let told = serde_json::to_string(&v.gauge.told()).unwrap_or_default();
                s.measured = (told, wants);
            }
            s.place = v.place();
            if s.now != v.settings {
                s.now.clone_from(&v.settings);
            }
        });
    }

    fn hand(&self) -> bool {
        in_hand()
    }

    fn wished(&self) -> bool {
        SHARED.with_borrow(|s| !s.wishes.is_empty())
    }

    fn failed(&mut self, why: &str) {
        let says = format!("Nothing can be drawn here: {why}");
        SHARED.with_borrow_mut(|s| s.trouble = Some((says, true)));
    }

    fn trouble(&mut self, says: Option<&str>) {
        SHARED.with_borrow_mut(|s| s.trouble = says.map(|t| (t.to_owned(), false)));
    }

    fn context(&self) -> Option<u32> {
        self.contexts.now()
    }

    fn at_most(&mut self, side: u32) {
        // Larger than that it would be stretched.
        let most = format!("{}px", (f64::from(side) / screen()).floor());
        let style = self.canvas.style();
        for of in ["max-width", "max-height"] {
            let _ = style.set_property(of, &most);
        }
    }
}

/// Starts the viewer on a canvas. `hire` begins a worker by the name of its file; without it the page does all by
/// itself.
///
/// # Errors
/// When the content is broken or the page has no window.
#[wasm_bindgen]
pub fn start(
    canvas: HtmlCanvasElement,
    program: JsValue,
    hire: Option<js_sys::Function>,
) -> Result<(), JsError> {
    console_error_panic_hook::set_once();
    let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let mut saved = storage
        .as_ref()
        .and_then(|s| s.get_item(KEPT).ok().flatten())
        .map_or_else(Settings::default, |t| Settings::read(&t));
    let tried: Option<u64> = storage
        .as_ref()
        .and_then(|s| s.get_item(TRIED).ok().flatten())
        .and_then(|t| t.parse().ok());
    if let (Some(s), Some(seed)) = (&storage, tried) {
        let _ = s.remove_item(TRIED);
        if saved.leave(seed) {
            let _ = s.set_item(KEPT, &saved.write());
            let says = format!("The world {seed} could not be made here, so this is another one.");
            SHARED.with_borrow_mut(|s| s.trouble = Some((says, false)));
        }
    }
    saved.graphics.calm = web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok()?)
        .is_some_and(|m| m.matches());
    saved.graphics.hand = in_hand();
    // Before it reads the content, so that they do at the same time.
    let workers = Workers::hire(hire.as_ref(), &program, saved.density());
    let content = content()?;
    let host = Page {
        contexts: Contexts::of(&canvas),
        canvas,
        storage,
        saved: saved.clone(),
        worker: None,
        words: Rc::default(),
        world: Rc::default(),
        workers,
        seeking: None,
        hire,
        alone: None,
        maker: maker(content.clone()),
        program,
        made: 0,
        broke: false,
        cpu: 0.0,
    };
    let mut viewer = Viewer::new(content.clone(), maker(content), saved);
    viewer.leave_pictures(true);
    app::run(host, viewer).map_err(|e| JsError::new(&e))
}

/// The graphics settings there are, and what one can choose as a whole, as JSON.
#[wasm_bindgen]
pub fn graphics() -> String {
    settings::told().to_string()
}

/// The settings of a [`Category`] as text to send to somebody. Those of worlds are of `recipe`, which may be one that
/// nobody has made yet.
///
/// # Errors
/// When there is no such category, or the content is broken.
#[wasm_bindgen]
pub fn written(category: &str, recipe: &str) -> Result<String, JsError> {
    let of = Category::find(category).ok_or_else(|| JsError::new("no such settings"))?;
    let content = content()?;
    SHARED.with_borrow(|s| {
        let mut now = s.now.clone();
        if let (Category::World, Some(r)) = (of, Recipe::read(recipe)) {
            (now.seed, now.dials) = (r.seed, r.dials);
        }
        Ok(export::write(of, &now, s.place, &content))
    })
}

/// Looks through a text of settings before anything is done with it, and says as JSON what there is in it: in a
/// sentence, in remarks about what is left out, whether it is about what is drawn, and the world it asks for.
///
/// # Errors
/// When the content is broken.
#[wasm_bindgen]
pub fn check(text: &str, recipe: &str) -> Result<String, JsError> {
    let mut to = Settings::default();
    if let Some(r) = Recipe::read(recipe) {
        (to.seed, to.dials) = (r.seed, r.dials);
    }
    let got = export::read(text, &mut to, &*content()?);
    let world = got.of.contains(&Category::World);
    let world =
        world.then(|| serde_json::json!({ "seed": to.seed.to_string(), "dials": to.dials }));
    let drawn = got.of.iter().any(|c| *c != Category::World);
    Ok(serde_json::json!({
        "sum": got.sum(), "remarks": got.remarks, "drawn": drawn, "world": world,
    })
    .to_string())
}

/// What one can say about how a world is made, as JSON.
///
/// # Errors
/// When the content is broken.
#[wasm_bindgen]
pub fn dials() -> Result<String, JsError> {
    let content = content()?;
    let all = dial::dials(&content).into_iter().map(|(_, id, d)| {
        serde_json::json!({
            "id": id, "name": d.name, "icon": d.icon, "about": d.about, "under": d.under,
            "choices": d.choices, "usual": d.middle(),
        })
    });
    Ok(serde_json::Value::from_iter(all).to_string())
}

/// Wishes something of the viewer.
#[wasm_bindgen]
pub fn act(what: String, value: String) {
    SHARED.with_borrow_mut(|s| s.wishes.push((what, value)));
}

/// Send the current choices to the book on first use and after animation settings change.
#[wasm_bindgen]
pub fn animation() -> String {
    SHARED.with_borrow(|s| serde_json::to_string(&s.now.graphics).unwrap_or_default())
}

/// The picture of an item on the card, as the book gives pictures. None until it is made.
#[wasm_bindgen]
pub fn portrait(entry: &str) -> Option<Vec<u8>> {
    SHARED.with_borrow(|s| s.portraits.get(entry).cloned())
}

/// Everything the page shows, as JSON.
#[wasm_bindgen]
pub fn state() -> String {
    SHARED.with_borrow(|s| s.state.clone())
}

/// The small map, as [`portrait`] gives its pictures.
#[wasm_bindgen]
pub fn mini() -> Vec<u8> {
    SHARED.with_borrow(|s| s.mini.1.clone())
}

/// How measuring stands and what came of it, as JSON. Empty until somebody wants to know.
#[wasm_bindgen]
pub fn measured() -> String {
    SHARED.with_borrow(|s| s.measured.0.clone())
}

/// What is wrong, as JSON: in a sentence, and whether that is the end of the picture. Empty if nothing is.
#[wasm_bindgen]
pub fn trouble() -> String {
    SHARED.with_borrow(|s| {
        s.trouble
            .as_ref()
            .map_or_else(String::new, |t| serde_json::json!(t).to_string())
    })
}

/// Grows for as long as the program goes on.
#[wasm_bindgen]
pub fn turns() -> u32 {
    TURNS.get()
}

/// Where one can go in the world that is shown, as JSON.
#[wasm_bindgen]
pub fn places() -> String {
    SHARED.with_borrow(|s| s.places.clone())
}

/// The world that is shown, as the book reads it.
#[wasm_bindgen]
pub fn world() -> Vec<u8> {
    SHARED.with_borrow(|s| s.world.to_vec())
}

/// Makes a world by the text of a [`Recipe`], in a worker. `say` hears what is being done.
///
/// # Errors
/// When the content is broken.
#[wasm_bindgen]
pub fn make(recipe: &str, say: &js_sys::Function) -> Result<Vec<u8>, JsError> {
    console_error_panic_hook::set_once();
    let tell = |w: &str, share: f32| {
        let _ = say.call2(&JsValue::NULL, &w.into(), &share.into());
        true
    };
    Ok(maker(content()?)
        .follow(&Recipe::read(recipe).unwrap_or(Recipe::of(1)), &tell)
        .map_or_else(Vec::new, |w| wire::write(&w)))
}

/// Snapshot or advance the conversation in this world's preview. Neither the
/// live viewer clock nor the actor schedules depend on this simulated time.
#[wasm_bindgen]
pub fn journal(action: &str, time: f64, guidance: u8) -> String {
    use pact::stage::{Journal, JournalRequest};
    #[derive(Serialize)]
    struct Snapshot {
        #[serde(flatten)]
        book: Journal,
        time: f64,
        world: String,
    }
    SHARED.with_borrow_mut(|s| {
        // Opening the journal captures the point of reference, even while
        // the viewer keeps following somebody in the background.
        if (time < 0.0 && matches!(action, "back" | "reset") || action.starts_with("speak:"))
            || s.journal_origin.is_none()
        {
            s.journal_origin = s.place.map(|(area, at)| (area as u32, at));
        }
        let time = if time.is_finite() && (0.0..=24_000_000.0).contains(&time) {
            time
        } else {
            f64::from(s.now.day) * 24.0 + f64::from(s.now.hour)
        };
        let request = JournalRequest {
            action: action.to_owned(),
            origin: s.journal_origin.unwrap_or_default(),
            time,
            guidance: guidance.min(3),
        };
        let book = s.stage.as_ref().map_or_else(
            || Journal {
                message: "There is no one to speak with here yet.".into(),
                ..Journal::default()
            },
            |stage| stage.journal(&request),
        );
        serde_json::to_string(&Snapshot {
            book,
            time,
            world: format!("{}-{}", s.now.seed, s.generation),
        })
        .expect("journal contains only finite times")
    })
}
