//! The desktop's side of the window: settings in a file, worlds made on a thread, and what the page has as buttons
//! drawn as a small overlay.

use crate::app::Host;
use crate::frame::Overlay;
use crate::maker::Maker;
use crate::viewer::{Settings, Took, Viewer, Zoom};
use core_::World;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use winit::keyboard::KeyCode;
use winit::window::{Window, WindowAttributes};

struct Making {
    word: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    done: Receiver<Option<World>>,
}

pub struct Desktop {
    maker: Arc<dyn Maker>,
    making: Option<Making>,
    file: Option<PathBuf>,
    saved: Settings,
    help: bool,
    typing: Option<String>,
    shown: Vec<String>,
    overlay: Overlay,
    took: Took,
    /// Smoothed, in milliseconds.
    cpu: f64,
}

fn settings_file() -> Option<PathBuf> {
    let env = |n| {
        std::env::var_os(n)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let folder = env("XDG_CONFIG_HOME")
        .or_else(|| env("APPDATA"))
        .or_else(|| env("HOME").map(|h| h.join(".config")))?;
    Some(folder.join("poosheen").join("view.ron"))
}

impl Desktop {
    /// The settings of last time, and a host that keeps them.
    pub fn new(maker: Arc<dyn Maker>) -> (Self, Settings) {
        let file = settings_file();
        let saved = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Settings::default, |t| Settings::read(&t));
        (
            Self {
                maker,
                making: None,
                file,
                saved: saved.clone(),
                help: false,
                typing: None,
                shown: Vec::new(),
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

    fn start(&mut self, seed: u64) {
        let (send, done) = channel();
        let making = Making {
            word: Arc::default(),
            stop: Arc::default(),
            done,
        };
        let (word, stop, maker) = (making.word.clone(), making.stop.clone(), self.maker.clone());
        let work = move || {
            let say = |w: &str| {
                w.clone_into(&mut word.lock().unwrap_or_else(PoisonError::into_inner));
                !stop.load(Ordering::Relaxed)
            };
            // Nobody listens any more when the window is closed meanwhile.
            let _ = send.send(maker.make(seed, &say));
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
            out.push(format!("{word}   esc stops"));
        }
        let (areas, now) = v.areas();
        let clock = format!("{:02}:{:02}", s.hour as u32, (s.hour.fract() * 60.0) as u32);
        let name = areas.get(now).copied().unwrap_or("");
        out.push(format!("{name}  {clock}  ? keys"));
        out.extend(v.date());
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
            "click  door, or follow".into(),
            format!("f      follow {}", on(v.following().is_some())),
            "b      back".into(),
            format!("pgdn   next area {}/{}", now + 1, areas.len()),
            format!("[ ]    hour {clock}"),
            format!("n v    day {}", s.day),
            format!("space  clock runs {}", on(s.playing)),
            format!("l      lights {}", on(s.lamps)),
            format!("h      shadows {}", on(s.shadows)),
            format!("p      particles {}", on(s.particles)),
            format!("m      density {}", s.density),
            format!("g      seed {}", s.seed),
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
        if v.stopping()
            && let Some(m) = &self.making
        {
            m.stop.store(true, Ordering::Relaxed);
        }
        if let Some(m) = &self.making {
            v.said(&m.word.lock().unwrap_or_else(PoisonError::into_inner));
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
        } else if let Some(seed) = v.wanted() {
            self.start(seed);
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
        let scale = (window.1 / 360).clamp(2, 6);
        if lines != self.shown || scale != self.overlay.scale {
            self.overlay = write(&lines, scale, self.overlay.version + 1);
            self.shown = lines;
        }
        self.overlay.at = (scale * 2, scale * 2);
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
        match key {
            KeyCode::KeyG => self.typing = Some(String::new()),
            KeyCode::KeyR => v.rebuild(another(v.settings.seed)),
            KeyCode::Slash | KeyCode::F1 | KeyCode::Tab => self.help = !self.help,
            _ => return false,
        }
        true
    }

    fn failed(&mut self, why: &str) {
        eprintln!("no picture: {why}");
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

fn write(lines: &[String], scale: u32, version: u64) -> Overlay {
    let across = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as u32;
    let (w, h) = (across * 4 + 5, lines.len() as u32 * 7 + 3);
    let mut rgba = [16u8, 14, 30, 200].repeat((w * h) as usize);
    for (row, line) in lines.iter().enumerate() {
        for (col, c) in line.chars().enumerate() {
            for (dy, bits) in glyph(c).iter().enumerate() {
                for dx in 0..3 {
                    if bits & (4 >> dx) != 0 {
                        let (x, y) = (3 + col * 4 + dx, 2 + row * 7 + dy);
                        let i = (y * w as usize + x) * 4;
                        rgba[i..i + 4].copy_from_slice(&[232, 228, 216, 255]);
                    }
                }
            }
        }
    }
    Overlay {
        w,
        h,
        rgba,
        scale,
        at: (0, 0),
        version,
    }
}
