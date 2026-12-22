use core_::Point;
use pa_view::app;
use pa_view::demo::{self, Demo};
use pa_view::desktop::Desktop;
use pa_view::offscreen::{Offscreen, save};
use pa_view::{Maker, Settings, Viewer, ZOOMS, Zoom};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "\
view                          open a window
view shot [choices] out.png   write a picture
view bench [choices]          measure

  --seed N          world
  --area N          0 is the surface
  --at X,Y          tile in the middle
  --zoom N          2 enlarges twice; 0 is the map at a pixel per tile, -1 at two tiles, -2 at four
  --hour H          0 to 24
  --size WxH        of the picture
  --px 16|32        pixels per tile
  --seconds S       moment of all motion
  --mood NAME       lay an event over the light, such as blood_moon; may be repeated
  --shadows         cast shadows
  --no-lamps        without point lights
  --no-particles    without particles
  --things N        bench: things in view
  --lamps N         bench: lamps in view
  --frames N        bench: frames to time";

struct Choices {
    settings: Settings,
    area: usize,
    at: Option<Point>,
    size: (u32, u32),
    seconds: f64,
    out: Option<String>,
    things: usize,
    lamps: usize,
    frames: usize,
}

fn number<T: std::str::FromStr>(name: &str, v: &str) -> Result<T, String> {
    v.trim()
        .parse()
        .map_err(|_| format!("{name}: \"{v}\" is not a number"))
}

fn pair<T: std::str::FromStr>(name: &str, v: &str, by: char) -> Result<(T, T), String> {
    let (a, b) = v
        .split_once(by)
        .ok_or_else(|| format!("{name}: \"{v}\" needs two numbers with {by} between"))?;
    Ok((number(name, a)?, number(name, b)?))
}

fn read(args: &[String]) -> Result<Choices, String> {
    let mut c = Choices {
        settings: Settings::default(),
        area: 0,
        at: None,
        size: (960, 540),
        seconds: 3.0,
        out: None,
        things: 2000,
        lamps: 200,
        frames: 120,
    };
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut next = || args.next().ok_or_else(|| format!("{a} needs a value"));
        let s = &mut c.settings;
        match a.as_str() {
            "--seed" => s.seed = number(a, next()?)?,
            "--area" => c.area = number(a, next()?)?,
            "--at" => {
                let (x, y) = pair(a, next()?, ',')?;
                c.at = Some(Point::new(x, y));
            }
            "--zoom" => {
                let n: i32 = number(a, next()?)?;
                let want = if n > 0 {
                    Zoom::Near(n as u32)
                } else {
                    Zoom::Far(1 << -n.max(-8), 1)
                };
                s.zoom = ZOOMS
                    .iter()
                    .position(|z| *z == want)
                    .ok_or_else(|| format!("no such zoom; there are {ZOOMS:?}"))?;
            }
            "--hour" => s.hour = number(a, next()?)?,
            "--size" => c.size = pair(a, next()?, 'x')?,
            "--px" => s.density = number(a, next()?)?,
            "--seconds" => c.seconds = number(a, next()?)?,
            "--mood" => s.events.push(next()?.clone()),
            "--shadows" => s.shadows = true,
            "--no-lamps" => s.lamps = false,
            "--no-particles" => s.particles = false,
            "--things" => c.things = number(a, next()?)?,
            "--lamps" => c.lamps = number(a, next()?)?,
            "--frames" => c.frames = number(a, next()?)?,
            other if other.starts_with("--") => return Err(format!("{other}?\n\n{HELP}")),
            other => c.out = Some(other.into()),
        }
    }
    if c.size.0 == 0 || c.size.1 == 0 || !matches!(c.settings.density, 16 | 32) {
        return Err(HELP.into());
    }
    Ok(c)
}

fn viewer(c: &Choices, maker: Arc<dyn Maker>) -> Result<Viewer, String> {
    let content = content::Content::embedded().map_err(|p| p.join("\n"))?;
    for e in &c.settings.events {
        if content.moods.find(e).is_none() {
            return Err(format!("no mood \"{e}\""));
        }
    }
    let mut v = Viewer::new(Arc::new(content), maker.clone(), c.settings.clone());
    v.patient = true;
    v.resize(c.size.0, c.size.1);
    v.wanted();
    v.made(maker.make(c.settings.seed, &|_| true));
    if c.area >= v.areas().0.len() {
        return Err(format!("there are areas 0 to {}", v.areas().0.len() - 1));
    }
    if c.area != 0 || c.at.is_some() {
        v.go(c.area, c.at);
    }
    v.set_seconds(c.seconds);
    Ok(v)
}

fn shot(c: &Choices) -> Result<(), String> {
    let out = c.out.as_deref().ok_or("where to? Name a .png file")?;
    let mut v = viewer(c, Arc::new(Demo))?;
    let mut off = Offscreen::new()?;
    let canvas = off.canvas(c.size.0, c.size.1);
    let took = v
        .draw(
            &mut off.renderer,
            &canvas.create_view(&Default::default()),
            None,
        )
        .ok_or("no world")?;
    save(Path::new(out), c.size.0, c.size.1, &off.read(&canvas)?)?;
    let s = took.stats;
    println!(
        "{out}: {} sprites, {} pieces, {} lamps, {} dots, drawn by {}",
        s.sprites, s.pieces, s.lamps, s.dots, off.adapter.name
    );
    Ok(())
}

struct Crowd(Choices);

impl Maker for Crowd {
    fn make(&self, _: u64, _: pa_view::Say) -> Option<core_::World> {
        let c = &self.0;
        let scale = c.settings.density as u32
            * match ZOOMS[c.settings.zoom] {
                Zoom::Near(n) => n,
                Zoom::Far(..) => 1,
            };
        let (w, h) = (c.size.0 / scale, c.size.1 / scale);
        Some(demo::crowd(w as i32, h as i32, c.things, c.lamps))
    }

    fn art(&self, _: &Arc<core_::World>, px: i32) -> Arc<dyn pa_view::Art> {
        Arc::new(demo::Looks::new(px))
    }
}

fn bench(mut c: Choices) -> Result<(), String> {
    if !std::env::args().any(|a| a == "--size") {
        c.size = (1920, 1080);
    }
    if !std::env::args().any(|a| a == "--hour") {
        c.settings.hour = 22.0;
    }
    let frames = c.frames.max(10);
    let c = Crowd(c);
    let mut v = viewer(&c.0, Arc::new(Crowd(read(&[])?.with(&c.0))))?;
    let area = v.areas().0.len();
    debug_assert_eq!(area, 1);
    v.go(0, None);
    let mut off = Offscreen::new()?;
    let canvas = off.canvas(c.0.size.0, c.0.size.1);
    let view = canvas.create_view(&Default::default());
    let (mut cpu, mut card, mut all) = (Vec::new(), Vec::new(), Vec::new());
    let mut last = None;
    for i in 0..frames {
        let start = std::time::Instant::now();
        v.advance(1.0 / 60.0);
        let took = v.draw(&mut off.renderer, &view, None).ok_or("no world")?;
        let times = off.renderer.card_time();
        if times.is_none() {
            off.renderer
                .device()
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| e.to_string())?;
        }
        // The first frames make and pack all pictures.
        if i >= 5 {
            all.push(start.elapsed());
            cpu.push(took.cpu);
            card.push(times.unwrap_or_default());
        }
        last = Some(took.stats);
    }
    let middle = |mut v: Vec<Duration>| {
        v.sort_unstable();
        let ms = |i: usize| v[i].as_secs_f64() * 1e3;
        (ms(v.len() / 2), ms(v.len() * 95 / 100))
    };
    let s = last.unwrap_or_default();
    let info = &off.adapter;
    println!(
        "adapter    {} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    );
    if info.device_type == wgpu::DeviceType::Cpu {
        println!("           draws in software: its times say nothing about a graphics card");
    }
    println!(
        "picture    {}x{}, {} world pixels lit",
        c.0.size.0, c.0.size.1, s.pixels
    );
    println!(
        "instances  {} pieces in {} chunks, {} sprites, {} lamps, {} dots, {} atlas pages",
        s.pieces, s.chunks, s.sprites, s.lamps, s.dots, s.pages
    );
    let show = |name: &str, (mid, high): (f64, f64)| {
        println!("{name:<10} {mid:.2} ms median, {high:.2} ms at the 95th percentile");
    };
    show("cpu", middle(cpu));
    for (i, name) in ["pictures", "light", "enlarge"].iter().enumerate() {
        show(name, middle(card.iter().map(|t| t[i]).collect()));
    }
    show("all", middle(all));
    Ok(())
}

impl Choices {
    fn with(mut self, other: &Self) -> Self {
        self.settings = other.settings.clone();
        (self.size, self.things, self.lamps) = (other.size, other.things, other.lamps);
        self
    }
}

fn window() -> Result<(), String> {
    let content = content::Content::embedded().map_err(|p| p.join("\n"))?;
    let maker = Arc::new(Demo);
    let (host, settings) = Desktop::new(maker.clone());
    app::run(host, Viewer::new(Arc::new(content), maker, settings))
}

pub fn run(args: Vec<String>) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => window(),
        Some("shot") => shot(&read(&args[1..])?),
        Some("bench") => bench(read(&args[1..])?),
        Some("help" | "--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}
