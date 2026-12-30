//! The desktop's side of the window: settings in a file, worlds made on a thread, and what the page has as buttons
//! drawn as a small overlay.

use crate::app::Host;
use crate::book::Image;
use crate::chart::{Banner, Lettering, Side};
use crate::frame::Overlay;
use crate::guide::Sort;
use crate::kept;
use crate::maker::{Found, Maker, Say};
use crate::settings::{Panel, Press, What};
use crate::viewer::{Settings, Took, Viewer, Zoom};
use crate::views::View;
use ::store::Folder;
use content::{Content, Recipe};
use core_::wire;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use winit::keyboard::KeyCode;
use winit::window::{Window, WindowAttributes};

struct Making {
    word: Arc<Mutex<(String, f32)>>,
    stop: Arc<AtomicBool>,
    done: Receiver<Option<Found>>,
}

pub struct Desktop {
    maker: Arc<dyn Maker>,
    making: Option<Making>,
    file: Option<PathBuf>,
    /// Worlds and pictures of earlier days.
    store: Option<Arc<Folder>>,
    saved: Settings,
    help: bool,
    /// The first of the places that are listed, while they are.
    places: Option<usize>,
    typing: Option<String>,
    /// The graphics settings, while they are listed.
    panel: Option<Panel>,
    shown: (Vec<String>, (Vec<Label>, Vec<Banner>)),
    /// The small map that is drawn on it.
    mini: Option<u64>,
    overlay: Overlay,
    took: Took,
    /// Smoothed, in milliseconds.
    cpu: f64,
}

fn env(name: &str) -> Option<PathBuf> {
    let set = std::env::var_os(name).filter(|v| !v.is_empty());
    set.map(PathBuf::from)
}

/// Bytes that worlds and pictures of earlier days may take on the disk.
const KEPT: u64 = 512 << 20;

/// What was kept for this program with this content, in the folder of the user for what may be thrown away any time.
pub fn store(content: &Content) -> Option<Arc<Folder>> {
    let folder = env("XDG_CACHE_HOME")
        .or_else(|| env("LOCALAPPDATA"))
        .or_else(|| env("HOME").map(|h| h.join(".cache")))?;
    let folder = folder.join("poosheen");
    Some(Arc::new(Folder::open(
        folder,
        kept::mark(content.mark),
        KEPT,
    )))
}

/// A world of an earlier day, or a new one, which is then kept.
fn kept_or_made(
    maker: &dyn Maker,
    store: Option<&Folder>,
    recipe: &Recipe,
    say: Say,
) -> Option<Found> {
    let place = store.and_then(|s| Some((s, kept::world(&maker.recipe(recipe)?))));
    let found = place.and_then(|(s, name)| wire::read(&s.find(name)?));
    if found.is_some() {
        return found;
    }
    let made = maker.follow(recipe, say);
    if let (Some(made), Some((store, name))) = (&made, place) {
        store.put(name, &wire::write(made), 1);
        store.flush();
    }
    made
}

/// Whether the system asks for less motion. Only desktops that keep it where GNOME does are asked; elsewhere there is the
/// setting itself.
fn calm() -> bool {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        .is_ok_and(|o| o.stdout.trim_ascii() == b"false")
}

fn settings_file() -> Option<PathBuf> {
    let folder = env("XDG_CONFIG_HOME")
        .or_else(|| env("APPDATA"))
        .or_else(|| env("HOME").map(|h| h.join(".config")))?;
    Some(folder.join("poosheen").join("view.ron"))
}

impl Desktop {
    /// The settings of last time, and a host that keeps them.
    pub fn new(maker: Arc<dyn Maker>, store: Option<Arc<Folder>>) -> (Self, Settings) {
        let file = settings_file();
        let mut saved = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Settings::default, |t| Settings::read(&t));
        saved.graphics.calm = calm();
        (
            Self {
                maker,
                making: None,
                file,
                store,
                saved: saved.clone(),
                help: false,
                places: None,
                typing: None,
                panel: None,
                shown: Default::default(),
                mini: None,
                overlay: Overlay::default(),
                took: Took::default(),
                cpu: 0.0,
            },
            saved,
        )
    }

    fn save(&mut self, now: &Settings) {
        self.saved = now.clone();
        let Some(file) = &self.file else { return };
        let kept = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, now.write()));
        if let Err(e) = kept {
            eprintln!("{}: {e}", file.display());
            self.file = None;
        }
    }

    fn start(&mut self, recipe: Recipe) {
        let (send, done) = channel();
        let making = Making {
            word: Arc::default(),
            stop: Arc::default(),
            done,
        };
        let store = self.store.clone();
        let (word, stop, maker) = (making.word.clone(), making.stop.clone(), self.maker.clone());
        let work = move || {
            let say = |w: &str, share: f32| {
                *word.lock().unwrap_or_else(PoisonError::into_inner) = (w.into(), share);
                !stop.load(Ordering::Relaxed)
            };
            // Nobody listens any more when the window is closed meanwhile.
            let _ = send.send(kept_or_made(&*maker, store.as_deref(), &recipe, &say));
        };
        // Without a thread the channel closes, which reads as given up.
        if let Err(e) = std::thread::Builder::new().name("maker".into()).spawn(work) {
            eprintln!("{e}");
        }
        self.making = Some(making);
    }

    fn lines(&self, v: &Viewer) -> Vec<String> {
        let s = &v.settings;
        let mut out = Vec::new();
        if let Some(t) = &self.typing {
            out.push(format!("seed {t}_"));
        } else if let Some(word) = v.progress() {
            out.push(format!("{word} {:.0}%   esc stops", v.share() * 100.0));
        }
        let (areas, now) = v.areas();
        let clock = format!("{:02}:{:02}", s.hour as u32, (s.hour.fract() * 60.0) as u32);
        let name = areas.get(now).copied().unwrap_or("");
        out.push(format!("{name}  {clock}  m map  o places  ? keys"));
        if let Some((what, at, of)) = v.gauge.told().step {
            out.push(format!("measuring {at}/{of}  {}", what.replace('=', " ")));
        }
        out.extend(v.date());
        out.extend(s.graphics.view().into_iter().flat_map(legend));
        if let Some(from) = self.places {
            out.push(String::new());
            let marks = v.marks();
            for (i, m) in marks.iter().skip(from).enumerate().take(9) {
                let about = if m.about.is_empty() {
                    String::new()
                } else {
                    format!(", {}", m.about)
                };
                out.push(format!("{}  {:<8} {}{about}", i + 1, m.sort.name(), m.name));
            }
            if marks.len() > 9 {
                out.push(format!(
                    "0  more, {} to {} of {}",
                    from + 1,
                    (from + 9).min(marks.len()),
                    marks.len()
                ));
            }
            return out;
        }
        if let Some(p) = &self.panel {
            out.push(String::new());
            out.extend(p.lines(&s.graphics));
            return out;
        }
        if !self.help {
            return out;
        }
        let on = |b: bool| if b { "+" } else { "-" };
        let zoom = match v.zoom() {
            Zoom::Near(n) => format!("{n}"),
            Zoom::Far(t, by) => format!("map {t}/{by}"),
        };
        out.extend([
            String::new(),
            "wasd   move, or drag".into(),
            format!("+ -    zoom, or wheel: {zoom}"),
            "click  gate, door, switch, or follow".into(),
            format!("f      follow {}", on(v.following().is_some())),
            "b      back".into(),
            "m      map; click to go there".into(),
            "o      places".into(),
            format!("pgdn   next area {}/{}", now + 1, areas.len()),
            format!("[ ]    hour {clock}"),
            format!("n v    day {}", s.day),
            format!("space  clock runs {}", on(s.playing)),
            format!("c      graphics {}", s.graphics.preset()),
            format!("l      lights {}", on(s.graphics.on(What::Lamps))),
            format!("h      shadows {}", on(s.graphics.on(What::Sun))),
            format!("p      particles {}", on(s.graphics.on(What::Particles))),
            format!("x      density {}", s.density()),
            format!("g      seed {}", s.seed),
            "t      measure what graphics cost".into(),
            "r      another seed".into(),
        ]);
        let all = v.events();
        for (i, (_, title, is)) in all.iter().skip(v.page()).enumerate().take(9) {
            out.push(format!("{}      {title} {}", i + 1, on(*is)));
        }
        if all.len() > 9 {
            out.push("0      more events".into());
        }
        let t = self.took.stats;
        out.push(String::new());
        out.push(format!(
            "{:.1} ms  {} things  {} lamps  {} dots",
            self.cpu, t.sprites, t.lamps, t.dots
        ));
        out
    }
}

impl Host for Desktop {
    fn window(&self) -> WindowAttributes {
        Window::default_attributes()
            .with_title("Poosheen")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 800))
    }

    fn turn(&mut self, v: &mut Viewer) {
        if let Some(text) = v.gauge.found.take() {
            println!("{text}");
        }
        if v.stopping()
            && let Some(m) = &self.making
        {
            m.stop.store(true, Ordering::Relaxed);
        }
        if let Some(m) = &self.making {
            let word = m.word.lock().unwrap_or_else(PoisonError::into_inner);
            v.said(&word.0, word.1);
            drop(word);
            match m.done.try_recv() {
                Ok(world) => {
                    v.made(world);
                    self.making = None;
                }
                Err(TryRecvError::Disconnected) => {
                    v.made(None);
                    self.making = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        } else if let Some(recipe) = v.wanted() {
            self.start(recipe);
        }
        // Not while the clock runs, which would write a file every frame.
        let quiet = Settings {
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
        if quiet != self.saved && self.making.is_none() {
            self.save(&quiet);
        }
    }

    fn drawn(&mut self, _: &Viewer, took: Option<Took>, _: &str) {
        if let Some(t) = took {
            self.took = t;
            self.cpu += (t.cpu.as_secs_f64() * 1e3 - self.cpu) * 0.05;
        }
    }

    fn overlay(&mut self, v: &Viewer, window: (u32, u32)) -> Option<&Overlay> {
        let lines = self.lines(v);
        let scale = lettering(window.1);
        let labels = labels(v, scale);
        let size = (window.0 / scale, window.1 / scale);
        let bare = labels.0.is_empty() && labels.1.is_empty();
        let mini = v.mini();
        let fits = bare || size == (self.overlay.w, self.overlay.h);
        if (&lines, &labels) != (&self.shown.0, &self.shown.1)
            || mini.map(|m| m.1) != self.mini
            || scale != self.overlay.scale
            || !fits
        {
            let version = self.overlay.version + 1;
            self.overlay = write(&lines, &labels, size, scale, version);
            if let Some((m, _)) = mini {
                beneath(&mut self.overlay, m);
            }
            self.mini = mini.map(|m| m.1);
            self.shown = (lines, labels);
        }
        // With labels it covers the whole window.
        let edge = if self.shown.1.0.is_empty() && self.shown.1.1.is_empty() {
            scale * 2
        } else {
            0
        };
        self.overlay.at = (edge, edge);
        Some(&self.overlay)
    }

    fn key(&mut self, key: KeyCode, text: Option<&str>, v: &mut Viewer) -> bool {
        if let Some(t) = &mut self.typing {
            match key {
                KeyCode::Escape => self.typing = None,
                KeyCode::Backspace => {
                    t.pop();
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Ok(seed) = t.parse() {
                        v.rebuild(seed);
                    }
                    self.typing = None;
                }
                _ => t.extend(
                    text.unwrap_or("")
                        .chars()
                        .filter(char::is_ascii_digit)
                        .take(19usize.saturating_sub(t.len())),
                ),
            }
            return true;
        }
        if let Some(from) = self.places {
            let digits = [
                KeyCode::Digit0,
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
            ];
            match digits.iter().position(|d| *d == key) {
                Some(0) => {
                    let next = from + 9;
                    self.places = Some(if next < v.marks().len() { next } else { 0 });
                    return true;
                }
                Some(n) => {
                    v.visit(from + n - 1);
                    self.places = None;
                    return true;
                }
                None if key == KeyCode::Escape => {
                    self.places = None;
                    return true;
                }
                None => {}
            }
        }
        if let Some(p) = &mut self.panel {
            let press = match key {
                KeyCode::ArrowUp => Some(Press::Up),
                KeyCode::ArrowDown => Some(Press::Down),
                KeyCode::ArrowLeft => Some(Press::Less),
                KeyCode::ArrowRight => Some(Press::More),
                KeyCode::Escape => {
                    self.panel = None;
                    return true;
                }
                _ => None,
            };
            if let Some(press) = press {
                v.draw_by(|g| p.press(press, g));
                return true;
            }
        }
        match key {
            KeyCode::KeyC => {
                self.panel = self
                    .panel
                    .take()
                    .map_or_else(|| Some(Panel::default()), |_| None);
            }
            KeyCode::KeyO => self.places = if self.places.is_some() { None } else { Some(0) },
            KeyCode::KeyG => self.typing = Some(String::new()),
            KeyCode::KeyT if v.gauge.busy() => v.gauge.stop(),
            KeyCode::KeyT => v.measure(concat!("window ", env!("CARGO_PKG_VERSION"))),
            KeyCode::KeyR => v.rebuild(another(v.settings.seed)),
            KeyCode::Slash | KeyCode::F1 | KeyCode::Tab => self.help = !self.help,
            _ => return false,
        }
        true
    }

    fn failed(&mut self, why: &str) {
        eprintln!("no picture: {why}");
    }

    fn trouble(&mut self, says: Option<&str>) {
        if let Some(says) = says {
            eprintln!("{says}");
        }
    }
}

/// Another seed, short enough to say aloud.
fn another(seed: u64) -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    core_::Rng::new(now ^ seed).below(100_000) as u64
}

/// Three by five pixels each, a row in three bits from the top.
fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_lowercase() {
        'a' => [2, 5, 7, 5, 5],
        'b' => [6, 5, 6, 5, 6],
        'c' => [3, 4, 4, 4, 3],
        'd' => [6, 5, 5, 5, 6],
        'e' => [7, 4, 6, 4, 7],
        'f' => [7, 4, 6, 4, 4],
        'g' => [3, 4, 5, 5, 3],
        'h' => [5, 5, 7, 5, 5],
        'i' => [7, 2, 2, 2, 7],
        'j' => [1, 1, 1, 5, 2],
        'k' => [5, 5, 6, 5, 5],
        'l' => [4, 4, 4, 4, 7],
        'm' => [5, 7, 7, 5, 5],
        'n' => [6, 5, 5, 5, 5],
        'o' => [2, 5, 5, 5, 2],
        'p' => [6, 5, 6, 4, 4],
        'q' => [2, 5, 5, 6, 3],
        'r' => [6, 5, 6, 5, 5],
        's' => [3, 4, 2, 1, 6],
        't' => [7, 2, 2, 2, 2],
        'u' => [5, 5, 5, 5, 3],
        'v' => [5, 5, 5, 5, 2],
        'w' => [5, 5, 7, 7, 5],
        'x' => [5, 5, 2, 5, 5],
        'y' => [5, 5, 2, 2, 2],
        'z' => [7, 1, 2, 4, 7],
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [6, 1, 2, 4, 7],
        '3' => [6, 1, 2, 1, 6],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 6, 1, 6],
        '6' => [3, 4, 6, 5, 2],
        '7' => [7, 1, 2, 2, 2],
        '8' => [2, 5, 2, 5, 2],
        '9' => [2, 5, 3, 1, 6],
        '.' => [0, 0, 0, 0, 2],
        ',' => [0, 0, 0, 2, 4],
        ':' => [0, 2, 0, 2, 0],
        '-' => [0, 0, 7, 0, 0],
        '+' => [0, 2, 7, 2, 0],
        '/' => [1, 1, 2, 4, 4],
        '\'' => [2, 2, 0, 0, 0],
        '?' => [6, 1, 2, 0, 2],
        '!' => [2, 2, 2, 0, 2],
        '[' => [6, 4, 4, 4, 6],
        ']' => [3, 1, 1, 1, 3],
        '(' => [1, 2, 2, 2, 1],
        ')' => [4, 2, 2, 2, 4],
        '_' => [0, 0, 0, 0, 7],
        ' ' => [0; 5],
        // Anything else shows that something is there.
        _ => [7, 7, 7, 7, 7],
    }
}

/// Something on the map with its name: where, in pixels of the overlay, its color, and the name where there is room.
#[derive(Clone, PartialEq, Debug)]
struct Label {
    city: bool,
    at: (i32, i32),
    color: [u8; 3],
    name: Option<(Side, String)>,
}

/// Side of a mark in pixels of the overlay.
const MARK: i32 = 5;
/// A letter of the name of a country, with the room around it.
const LARGE: (i32, i32) = (8, 13);

const fn color(sort: Sort) -> [u8; 3] {
    match sort {
        Sort::Town => [255, 200, 96],
        Sort::City => [255, 229, 143],
        Sort::Dungeon => [255, 112, 100],
        Sort::Cave => [140, 190, 255],
        Sort::Boss => [255, 80, 180],
        Sort::Landmark => [170, 220, 150],
    }
}

fn labels(v: &Viewer, scale: u32) -> (Vec<Label>, Vec<Banner>) {
    let s = f64::from(scale);
    let how = Lettering {
        letter: (4.0 * s, 8.0 * s),
        mark: f64::from(MARK + 2) * s,
        large: (f64::from(LARGE.0) * s, f64::from(LARGE.1) * s),
    };
    let to = |x: f64, y: f64| ((x / s) as i32, (y / s) as i32);
    let (signs, mut banners) = v.signs(how);
    let mut out: Vec<Label> = signs
        .iter()
        .map(|g| {
            let m = &v.marks()[g.mark];
            Label {
                city: m.sort == Sort::City,
                at: to(g.x, g.y),
                color: color(m.sort),
                name: g.name.map(|side| (side, m.name.clone())),
            }
        })
        .collect();
    out.extend(v.was_here().map(|(x, y)| Label {
        city: false,
        at: to(x, y),
        color: [255; 3],
        name: None,
    }));
    for b in &mut banners {
        (b.x, b.y) = (b.x / scale as i32, b.y / scale as i32);
    }
    (out, banners)
}

const fn lettering(height: u32) -> u32 {
    let n = height / 360;
    if n < 2 {
        2
    } else if n > 6 {
        6
    } else {
        n
    }
}

/// The words for what is shown in place of the picture, in lines short enough for a small window.
fn legend(view: &View) -> Vec<String> {
    const LONG: usize = 64;
    let mut out = vec![format!("{}:", view.name)];
    let mut line = String::new();
    for word in view.says.split(' ') {
        if !line.is_empty() && line.len() + 1 + word.len() > LONG {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    out.push(line);
    out
}

/// What is written on a picture that nobody has a window for: the words for what is shown in its place, and, if they are
/// wanted, the names on the map.
pub fn names(v: &Viewer, window: (u32, u32), map: bool) -> Overlay {
    let scale = lettering(window.1);
    let size = (window.0 / scale, window.1 / scale);
    let labels = if map {
        labels(v, scale)
    } else {
        Default::default()
    };
    let words = v.settings.graphics.view().map(legend).unwrap_or_default();
    let mut out = write(&words, &labels, size, scale, 1);
    if let Some((m, _)) = v.mini().filter(|_| map) {
        beneath(&mut out, m);
    }
    out
}

/// A picture of so many pixels that text and marks are put on.
struct Sheet {
    w: i32,
    h: i32,
    rgba: Vec<u8>,
}

impl Sheet {
    fn fill(&mut self, (x, y): (i32, i32), (w, h): (i32, i32), color: [u8; 4]) {
        for y in y.max(0)..(y + h).min(self.h) {
            for x in x.max(0)..(x + w).min(self.w) {
                let i = (y * self.w + x) as usize * 4;
                self.rgba[i..i + 4].copy_from_slice(&color);
            }
        }
    }

    /// A line of text.
    fn line(&mut self, at: (i32, i32), text: &str) {
        self.letters(at, text, (1, 4), (0, 0), [232, 228, 216, 255]);
    }

    /// Letters whose pixels are so large and which are so far from one to the next, each grown by an edge.
    fn letters(
        &mut self,
        (x, y): (i32, i32),
        text: &str,
        (dot, next): (i32, i32),
        (edge, low): (i32, i32),
        color: [u8; 4],
    ) {
        for (col, c) in text.chars().enumerate() {
            for (dy, bits) in glyph(c).iter().enumerate() {
                for dx in 0..3 {
                    if bits & (4 >> dx) != 0 {
                        let at = (
                            x + col as i32 * next + dx * dot - edge,
                            y + dy as i32 * dot - edge,
                        );
                        let side = dot + 2 * edge;
                        self.fill(at, (side, side + low), color);
                    }
                }
            }
        }
    }

    /// The name of a country: large, wide apart, and without a box, so that the land goes on under it.
    fn banner(&mut self, b: &Banner) {
        let top = b.y - b.lines.len() as i32 * LARGE.1 / 2 + 1;
        for (edge, low, color) in [(1, 1, [26, 20, 48, 140]), (0, 0, [255, 246, 222, 225])] {
            for (i, l) in b.lines.iter().enumerate() {
                let long = l.chars().count() as i32 * LARGE.0 - 2;
                let at = (b.x - long / 2, top + i as i32 * LARGE.1);
                self.letters(at, l, (2, LARGE.0), (edge, low), color);
            }
        }
    }
}

/// Puts a picture under what is written.
fn beneath(o: &mut Overlay, i: &Image) {
    let (w, h) = (i.w as u32, i.h as u32);
    let wide = o.w.max(w);
    let mut rgba = vec![0; (wide * (o.h + 2 + h) * 4) as usize];
    let mut put = |x: u32, y: u32, c: &[u8]| {
        let k = ((y * wide + x) * 4) as usize;
        rgba[k..k + 4].copy_from_slice(c);
    };
    for (k, c) in o.rgba.as_chunks::<4>().0.iter().enumerate() {
        put(k as u32 % o.w, k as u32 / o.w, c);
    }
    let lit = i.rgba.as_chunks::<4>().0.iter().enumerate();
    for (k, c) in lit.filter(|(_, c)| c[3] > 0) {
        put(k as u32 % w, o.h + 2 + k as u32 / w, c);
    }
    (o.w, o.h, o.rgba) = (wide, o.h + 2 + h, rgba);
}

const DARK: [u8; 4] = [16, 14, 30, 200];

/// Lines in the corner, and labels, which need a picture as large as the window.
fn write(
    lines: &[String],
    (labels, banners): &(Vec<Label>, Vec<Banner>),
    window: (u32, u32),
    scale: u32,
    version: u64,
) -> Overlay {
    let across = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as i32;
    let block = (across * 4 + 5, lines.len() as i32 * 7 + 3);
    let (w, h, edge) = if labels.is_empty() && banners.is_empty() {
        (block.0, block.1, 0)
    } else {
        (window.0 as i32, window.1 as i32, 2)
    };
    let mut s = Sheet {
        w,
        h,
        rgba: vec![0; (w * h * 4) as usize],
    };
    for b in banners {
        s.banner(b);
    }
    for l in labels {
        let (x, y) = (l.at.0 - MARK / 2, l.at.1 - MARK / 2);
        s.fill((x - 1, y - 1), (MARK + 2, MARK + 2), [16, 14, 30, 255]);
        let [r, g, b] = l.color;
        s.fill((x, y), (MARK, MARK), [r, g, b, 255]);
        if l.city {
            for dx in [1, 3] {
                s.fill((x + dx, y), (1, 2), [16, 14, 30, 255]);
            }
            s.fill((x + 2, y + 3), (1, 2), [16, 14, 30, 255]);
        }
        if let Some((side, name)) = &l.name {
            let long = name.chars().count() as i32 * 4 + 1;
            let (left, top) = match side {
                Side::East => (x + MARK + 1, l.at.1 - 3),
                Side::West => (x - 1 - long, l.at.1 - 3),
                Side::North => (l.at.0 - long / 2, y - 8),
                Side::South => (l.at.0 - long / 2, y + MARK + 1),
            };
            s.fill((left, top), (long, 7), DARK);
            // The names of a sort are told from the others at a glance.
            let [r, g, b] = l.color.map(|c| ((u16::from(c) + 230) / 2) as u8);
            s.letters((left + 1, top + 1), name, (1, 4), (0, 0), [r, g, b, 255]);
        }
    }
    if !lines.is_empty() {
        s.fill((edge, edge), block, DARK);
    }
    for (row, line) in lines.iter().enumerate() {
        s.line((edge + 3, edge + 2 + row as i32 * 7), line);
    }
    Overlay {
        w: w as u32,
        h: h as u32,
        rgba: s.rgba,
        scale,
        at: (0, 0),
        version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::VIEWS;

    #[test]
    fn the_words_for_views_can_be_read() {
        let unknown = glyph('\u{0}');
        for v in VIEWS {
            let lines = legend(v);
            assert!(lines.len() > 1, "{} is not told", v.id);
            assert_eq!(lines[1..].join(" "), v.says);
            for l in &lines {
                assert!(l.len() <= 64, "{l} is too long");
                assert!(
                    l.chars().all(|c| glyph(c) != unknown),
                    "{l} has odd letters"
                );
            }
        }
    }
}
