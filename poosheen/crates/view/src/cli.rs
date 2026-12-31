use crate::start;
use content::{Content, dial};
use core_::Point;
use pa_view::app;
use pa_view::demo;
use pa_view::desktop::{self, Desktop, names};
use pa_view::export::{self, Category};
use pa_view::knobs;
use pa_view::notes;
use pa_view::offscreen::{Offscreen, save};
use pa_view::settings::{self, Graphics, What};
use pa_view::{Found, Maker, PATIENCE, Pass, Settings, Stats, Viewer, Worlds, ZOOMS, Zoom};
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "\
view                          open a window
view shot [choices] out.png   write a picture
view bench [choices]          measure
view places [choices]         where towns, dungeons, bosses and puzzles are
view notes FILE [FOLDER]      go to where each note was taken that the page wrote: what was picked, how it was made and
                              what it is now, and with a folder a picture of each, plain and with lines round it
view check                    what is wrong with the entries, and what is perhaps not as it was meant
view knobs                    all that can be set about the look, one by one
view export [choices] [FILE]  write settings as text, of graphics unless --of says world or view
view shaders FOLDER           write the shaders as the card gets them

  --seed N          world
  --world WxH       tiles of the land
  --dial NAME=CHOICE  how the world is made, of those below; may be repeated
  --area N          0 is the surface
  --at X,Y          tile in the middle
  --zoom N          2 enlarges twice; 0 is the map at a pixel per tile, -1 at two tiles, -2 at four
  --settings FILE   take in what was exported, by the page or by `export`; - reads it from the input. Also for the
                    window. What stands after it changes it further
  --hour H          0 to 24
  --day N           days since the world began
  --map             the map of the area, as large as fits
  --names           names on the map, as the window has them; not in parts
  --event NAME      go to when it next happens, near the middle if it does there soon; may be repeated
  --point X,Y       point at a pixel of the window, and say what is there
  --tap X,Y         switch what stands at a tile, or go through; may be repeated
  --tapped S        the moment of the last of them, to see what follows on its way; otherwise all has come to rest
  --tag NAME        of places: only things with this tag or of this name
  --still           nobody moves and nothing happens
  --size WxH        of the picture
  --px 16|32        pixels per tile
  --seconds S       moment of all motion; S,S,... writes a picture of each, numbered
  --clip NAME       everybody shows this clip: walk, alert, hurt, windup, attack, recover, sleep, threat. NAME,NAME,...
                    one after the other. attack-2 is of its second attack, walk@phase-2 how a boss walks in its second
                    phase, idle@shot-1 what its first attack sends flying
  --mood NAME       lay an event over the light, such as blood_moon; may be repeated
  --shadows         cast shadows, as is usual
  --no-lamps        without point lights
  --no-particles    without particles
  --real            bench: a generated world instead of a crowd
  --play            bench: the clock runs
  --baked           bench: pictures are made within the frames, not beside them as in the window
  --things N        bench: things in view
  --lamps N         bench: lamps in view
  --frames N        bench: frames to time
  --pan N           pixels of the window that the view moves with each picture, or frame of bench
  --each            bench: what each graphics setting and preset costs
  --only NAME       the same of this setting alone, which takes far less long; may be repeated
  --start           bench: what there is to wait for before the first picture

  The folder CONTENT names is read instead of the entries built in, and the shaders in SHADERS likewise.";

/// Side of the parts a large picture is drawn in.
const PART: u32 = 1920;

struct Choices {
    settings: Settings,
    area: usize,
    at: Option<Point>,
    size: (u32, u32),
    seconds: Vec<f64>,
    clips: Vec<String>,
    world: Option<(i32, i32)>,
    dials: Vec<String>,
    out: Option<String>,
    of: Category,
    things: usize,
    lamps: usize,
    frames: usize,
    pan: f64,
    events: Vec<String>,
    taps: Vec<Point>,
    /// When, if not long ago.
    tapped: Option<f64>,
    point: Option<(i32, i32)>,
    tag: Option<String>,
    /// Somebody asked for a zoom, or for a spot to be seen at the usual one.
    zoomed: bool,
    map: bool,
    names: bool,
    /// Pictures are made within the frames.
    baked: bool,
    still: bool,
    real: bool,
    each: bool,
    /// Of these settings alone, or of all.
    only: Vec<String>,
    start: bool,
}

fn help() -> String {
    // The content says itself what is wrong with it, when it is needed.
    let dials = content().map_or_else(|_| String::new(), |c| dial::list(&c));
    format!(
        "{HELP}\n\ndials, a star marks what is usual:\n{dials}\ngraphics, a star marks what is usual here:\n{}",
        settings::list()
    )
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
        seconds: vec![3.0],
        clips: Vec::new(),
        world: None,
        dials: Vec::new(),
        out: None,
        of: Category::Graphics,
        things: 2000,
        lamps: 200,
        frames: 120,
        pan: 0.0,
        events: Vec::new(),
        taps: Vec::new(),
        tapped: None,
        point: None,
        tag: None,
        zoomed: false,
        map: false,
        names: false,
        baked: false,
        still: false,
        real: false,
        each: false,
        only: Vec::new(),
        start: false,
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
                c.zoomed = true;
            }
            "--zoom" => {
                c.zoomed = true;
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
            "--settings" => {
                let got = taken(next()?, s)?;
                if let Some((area, at)) = got.place {
                    c.area = area;
                    c.at = at;
                }
                // It has been told how near.
                c.zoomed |= got.of.contains(&Category::View);
            }
            "--of" => {
                let name = next()?;
                c.of = Category::find(name).ok_or_else(|| format!("no settings of \"{name}\""))?;
            }
            "--hour" => s.hour = number(a, next()?)?,
            "--day" => s.day = number(a, next()?)?,
            "--event" => c.events.push(next()?.clone()),
            "--tap" => {
                let (x, y) = pair(a, next()?, ',')?;
                c.taps.push(Point::new(x, y));
            }
            "--tapped" => c.tapped = Some(number(a, next()?)?),
            "--point" => c.point = Some(pair(a, next()?, ',')?),
            "--tag" => c.tag = Some(next()?.clone()),
            "--names" => c.names = true,
            "--map" => c.map = true,
            "--baked" => c.baked = true,
            "--still" => c.still = true,
            "--real" => c.real = true,
            "--play" => s.playing = true,
            "--size" => c.size = pair(a, next()?, 'x')?,
            "--world" => c.world = Some(pair(a, next()?, 'x')?),
            "--dial" => c.dials.push(next()?.clone()),
            "--px" => {
                s.graphics.say(&format!("density={}", next()?))?;
            }
            "--quality" => s.graphics.choose(next()?)?,
            "--set" => {
                s.graphics.say(next()?)?;
            }
            "--pan" => c.pan = number(a, next()?)?,
            "--each" => c.each = true,
            "--only" => {
                let name = next()?.to_owned();
                if !settings::ALL.iter().any(|s| s.id == name) {
                    return Err(format!("no setting is called {name}"));
                }
                c.each = true;
                c.only.push(name);
            }
            "--start" => c.start = true,
            "--seconds" => {
                let all = next()?.split(',').map(|s| number(a, s));
                c.seconds = all.collect::<Result<_, _>>()?;
            }
            "--clip" => c.clips = next()?.split(',').map(|s| s.trim().into()).collect(),
            "--mood" => s.events.push(next()?.clone()),
            "--shadows" => {
                for what in [What::Sun, What::LampShadows] {
                    s.graphics.set(what, usize::MAX);
                }
            }
            "--no-lamps" => s.graphics.set(What::Lamps, 0),
            "--no-particles" => s.graphics.set(What::Particles, 0),
            "--things" => c.things = number(a, next()?)?,
            "--lamps" => c.lamps = number(a, next()?)?,
            "--frames" => c.frames = number(a, next()?)?,
            other if other.starts_with("--") => return Err(format!("{other}?\n\n{}", help())),
            other => c.out = Some(other.into()),
        }
    }
    if c.size.0 == 0 || c.size.1 == 0 {
        return Err(help());
    }
    Ok(c)
}

/// What a file says, or the input.
fn text_of(file: &str) -> Result<String, String> {
    let bytes = if file == "-" {
        let mut all = Vec::new();
        std::io::stdin().read_to_end(&mut all).map(|_| all)
    } else {
        std::fs::read(file)
    };
    let bytes = bytes.map_err(|e| format!("{file}: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Takes in a file of exported settings, and says what of it could not be.
fn taken(file: &str, s: &mut Settings) -> Result<export::Taken, String> {
    let got = export::read(&text_of(file)?, s, &*content()?);
    eprintln!("{file}: {}", got.sum());
    for r in &got.remarks {
        eprintln!("  {r}");
    }
    Ok(got)
}

/// The files built in, or those of the folder in `CONTENT`.
fn files() -> Result<Vec<(String, String)>, String> {
    let Some(root) = std::env::var_os("CONTENT") else {
        return Ok(Content::embedded_files());
    };
    Content::files(Path::new(&root)).map_err(|p| p.join("\n"))
}

fn content() -> Result<Arc<Content>, String> {
    Content::from_files(&files()?)
        .map(Arc::new)
        .map_err(|p| p.join("\n"))
}

/// Says what is wrong with the content, and what of it is probably not as it was meant.
fn check() -> Result<(), String> {
    let files = files()?;
    Content::from_files(&files).map_err(|p| p.join("\n"))?;
    let doubts = Content::doubts(&files).map_err(|p| p.join("\n"))?;
    println!("{} files, all of them can be read", files.len());
    for d in &doubts {
        println!("perhaps not as meant: {d}");
    }
    Ok(())
}

fn viewer(
    c: &Choices,
    content: Arc<Content>,
    maker: Arc<dyn Maker>,
    patient: bool,
) -> Result<Viewer, String> {
    for e in &c.settings.events {
        if content.moods.find(e).is_none() {
            return Err(format!("no mood \"{e}\""));
        }
    }
    let recipe = c.settings.recipe();
    let mut v = Viewer::new(content, maker.clone(), c.settings.clone());
    v.patient = patient;
    v.still = c.still;
    v.resize(c.size.0, c.size.1);
    v.wanted();
    v.made(maker.follow(&recipe, &|_, _| true));
    if c.area >= v.areas().0.len() {
        return Err(format!("there are areas 0 to {}", v.areas().0.len() - 1));
    }
    if c.area != 0 || c.at.is_some() {
        v.go(c.area, c.at);
    }
    if c.zoomed {
        v.zoom_to(c.settings.zoom);
    }
    if c.map {
        v.show_map(c.area);
    }
    for e in &c.events {
        if !v.jump(e) {
            return Err(format!("\"{e}\" never happens here"));
        }
    }
    for (i, t) in c.taps.iter().enumerate() {
        let tapped = match c.tapped.filter(|_| i + 1 == c.taps.len()) {
            Some(now) => v.tap_at(*t, now),
            None => v.tap(*t),
        };
        if !tapped {
            return Err(format!("nothing to switch at {},{}", t.x, t.y));
        }
    }
    v.show.clone_from(&c.clips);
    v.set_seconds(c.seconds[0]);
    Ok(v)
}

/// Takes in what was said of how the world is made, which only the content knows the words for.
fn turned(mut c: Choices) -> Result<Choices, String> {
    if !c.dials.is_empty() {
        let (content, mut recipe) = (content()?, c.settings.recipe());
        for d in &c.dials {
            recipe.say(d, &content)?;
        }
        c.settings.dials = recipe.dials;
    }
    Ok(c)
}

fn worlds(c: &Choices, content: Arc<Content>) -> Worlds {
    let mut maker = Worlds::new(content);
    if let Some((w, h)) = c.world {
        maker.settings.land = land::Settings::sized(w, h);
    }
    maker
}

fn shot(c: &Choices) -> Result<(), String> {
    let out = c.out.as_deref().ok_or("where to? Name a .png file")?;
    let content = content()?;
    let maker = worlds(c, content.clone());
    let mut v = viewer(c, content, Arc::new(maker), true)?;
    let mut off = Offscreen::new()?;
    // A card holds the pictures of a window's worth of world. What is larger is drawn in parts.
    let zoom = match v.zoom() {
        Zoom::Near(n) | Zoom::Far(_, n) => n,
    };
    let (w, h) = c.size;
    let side = PART.next_multiple_of(zoom);
    if c.point.is_some() || c.names {
        // Only what has been drawn can be pointed at, and be on the small map.
        let canvas = off.canvas(w, h);
        let view = canvas.create_view(&Default::default());
        v.draw(&mut off.renderer, &view, None).ok_or("no world")?;
    }
    if let Some((x, y)) = c.point {
        v.point(Some((f64::from(x), f64::from(y))));
    }
    // A view is nothing without the words for it.
    let over =
        (c.names || v.settings.graphics.view().is_some()).then(|| names(&v, c.size, c.names));
    for (i, seconds) in c.seconds.iter().enumerate() {
        v.set_seconds(*seconds);
        if c.pan != 0.0 {
            v.drag(-c.pan, 0.0);
        }
        let out = match (c.seconds.len(), out.strip_suffix(".png")) {
            (2.., Some(name)) => format!("{name}-{}.png", i + 1),
            _ => out.to_owned(),
        };
        paint(&mut v, &mut off, (w, h), side, over.as_ref(), &out)?;
    }
    if c.point.is_some() {
        println!("{:#?}", v.pointed());
    }
    if let Some(date) = v.date() {
        let on = v.events().into_iter().filter(|e| e.2);
        let on: Vec<&str> = on.map(|e| e.1).collect();
        println!("{date}, {:.1} h: {}", v.settings.hour, on.join(", "));
    }
    Ok(())
}

/// Draws a moment, in parts no larger than `side`, and writes it.
fn paint(
    v: &mut Viewer,
    off: &mut Offscreen,
    (w, h): (u32, u32),
    side: u32,
    over: Option<&pa_view::Overlay>,
    out: &str,
) -> Result<(), String> {
    let mut whole = vec![0; w as usize * h as usize * 4];
    let mut s = Stats::default();
    for y in (0..h).step_by(side as usize) {
        for x in (0..w).step_by(side as usize) {
            let (pw, ph) = (side.min(w - x), side.min(h - y));
            v.part = Some(((x, y), (pw, ph)));
            let canvas = off.canvas(pw, ph);
            let view = canvas.create_view(&Default::default());
            let t = v
                .draw(&mut off.renderer, &view, over)
                .ok_or("no world")?
                .stats;
            s.sprites += t.sprites;
            s.pieces += t.pieces;
            s.lamps += t.lamps;
            s.dots += t.dots;
            let line = pw as usize * 4;
            for (row, own) in off.read(&canvas)?.chunks_exact(line).enumerate() {
                let to = ((y as usize + row) * w as usize + x as usize) * 4;
                whole[to..to + line].copy_from_slice(own);
            }
        }
    }
    save(Path::new(out), w, h, &whole)?;
    println!(
        "{out}: {} sprites, {} pieces, {} lamps, {} dots, drawn by {}",
        s.sprites, s.pieces, s.lamps, s.dots, off.adapter.name
    );
    Ok(())
}

/// Sees again what others noted.
fn noted(args: &[String]) -> Result<(), String> {
    let file = args
        .first()
        .ok_or("which notes? Name a file, or - for the input")?;
    let (notes, wrong) = notes::read(&text_of(file)?);
    for w in &wrong {
        println!("cannot be read: {w}");
    }
    if notes.is_empty() {
        return Err("no notes in this".into());
    }
    let mut off = args.get(1).map(|_| Offscreen::new()).transpose()?;
    let content = content()?;
    let maker: Arc<dyn Maker> = Arc::new(Worlds::new(content.clone()));
    let mut world = None;
    for (i, n) in notes.iter().enumerate() {
        let s = &n.spot;
        println!("\n{}", if n.says.is_empty() { "a note" } else { &n.says });
        println!(
            "  seen with: view shot --seed {} --area {} --at {},{} --hour {:.2} --day {} --size {}x{}",
            s.settings.seed,
            s.area,
            s.at.0.floor(),
            s.at.1.floor(),
            s.settings.hour,
            s.settings.day,
            s.window.0,
            s.window.1
        );
        // The same world is not made twice, but whatever was switched in it is as it was at first.
        let recipe = s.settings.recipe();
        let found = match &world {
            Some((r, f)) if *r == recipe => Found::clone(f),
            _ => {
                let f = maker.follow(&recipe, &|_, _| true).ok_or("no world")?;
                world = Some((recipe.clone(), f.clone()));
                f
            }
        };
        let mut v = Viewer::new(content.clone(), maker.clone(), s.settings.clone());
        v.patient = true;
        v.resize(s.window.0, s.window.1);
        v.wanted();
        v.made(Some(found));
        if s.area >= v.areas().0.len() {
            println!("  there is no area {} any more", s.area);
            continue;
        }
        v.see_note(n.clone());
        v.switch_all(s);
        v.set_seconds(s.seconds);
        if let (Some(off), Some(to)) = (&mut off, args.get(1)) {
            std::fs::create_dir_all(to).map_err(|e| format!("{to}: {e}"))?;
            let picks = std::mem::take(&mut v.notes.picks);
            let out = |what: &str| format!("{to}/{}{what}.png", i + 1);
            paint(
                &mut v,
                off,
                s.window,
                PART.next_multiple_of(8),
                None,
                &out(""),
            )?;
            v.notes.picks = picks;
            paint(
                &mut v,
                off,
                s.window,
                PART.next_multiple_of(8),
                None,
                &out("-picked"),
            )?;
        }
        for p in &n.picks {
            println!(
                "  {}{}",
                if p.name.is_empty() {
                    format!("{:?}", p.what)
                } else {
                    p.name.clone()
                },
                if p.alike { ", and all alike" } else { "" }
            );
            println!("    was    {} {}", p.entry, p.made);
            if p.area != s.area {
                println!("    in area {}, not in the picture", p.area);
                continue;
            }
            for line in v.now_of(p) {
                println!("    {line}");
            }
        }
    }
    Ok(())
}

fn places(c: &Choices) -> Result<(), String> {
    let content = content()?;
    let maker = worlds(c, content.clone());
    let found = maker
        .follow(&c.settings.recipe(), &|_, _| true)
        .ok_or("no world")?;
    if let Some(tag) = &c.tag {
        for (i, a) in found.world.areas.iter().enumerate() {
            for t in &a.things {
                let kind = content.things.iter().nth(usize::from(t.thing));
                if kind.is_some_and(|k| k.1 == tag || k.2.tags.iter().any(|t| t.0 == *tag)) {
                    let name = kind.map_or("", |k| k.1);
                    println!(
                        "--area {i} --at {},{}   {name} {:?}",
                        t.at.x, t.at.y, t.facing
                    );
                }
            }
        }
        return Ok(());
    }
    let spot = |(area, p): (u32, Point)| format!("--area {area} --at {},{}", p.x, p.y);
    for m in &found.guide.marks {
        let door = m
            .door
            .map_or(String::new(), |d| format!("   door {}", spot(d)));
        println!(
            "{:<9} {:<32} {}{door}   {}",
            m.sort.name(),
            m.name,
            spot(m.at),
            m.about
        );
    }
    // Where rivers fall: the first tile of each lip.
    for (i, a) in found.world.areas.iter().enumerate() {
        let falls = |p: Point| {
            if !a.has(p) {
                return None;
            }
            match a.cell(p, core_::Tri::S)?.form {
                core_::Form::Fall { flow, row: 0 } => Some(flow),
                _ => None,
            }
        };
        for y in 0..a.h {
            for x in 0..a.w {
                let Some(flow) = falls(Point::new(x, y)) else {
                    continue;
                };
                if falls(Point::new(x - 1, y)).is_none() && falls(Point::new(x, y - 1)).is_none() {
                    let way = format!("{flow:?}");
                    println!("fall      {way:<32} {}", spot((i as u32, Point::new(x, y))));
                }
            }
        }
    }
    // One spot in the midst of each piece of country.
    for (i, a) in found.world.areas.iter().enumerate() {
        for (n, r) in a.regions.iter().enumerate() {
            let own = |x: i32, y: i32| {
                let p = Point::new(x, y);
                a.has(p) && a.owner.get(a.index(p)).is_some_and(|o| o[2] as usize == n)
            };
            // The one with the most of it around, looked for on a loose grid.
            let spots =
                (0..a.h / 4).flat_map(|y| (0..a.w / 4).map(move |x| (4 * x + 2, 4 * y + 2)));
            let best = spots.filter(|(x, y)| own(*x, *y)).max_by_key(|(x, y)| {
                let round = (0..81).map(|k| (x + (k % 9 - 4) * 3, y + (k / 9 - 4) * 2));
                round.filter(|(x, y)| own(*x, *y)).count()
            });
            let Some((x, y)) = best else { continue };
            let biome = content.biomes.iter().nth(usize::from(r.biome));
            println!(
                "country   {:<32} {}   {}",
                r.name,
                spot((i as u32, Point::new(x, y))),
                biome.map_or("?", |b| b.1)
            );
        }
    }
    for (area, parts) in &found.guide.parts {
        for (thing, part) in parts {
            let t = &found.world.areas[*area as usize].things[*thing as usize];
            let kind = content.things.iter().nth(usize::from(t.thing));
            println!(
                "part      {:<32} {}   facing {:?}, hears {:?}, tells {:?}, turn {}, signs {:?}, tiles {}",
                kind.map_or("?", |k| k.2.name.as_str()),
                spot((*area, part.at.unwrap_or(t.at))),
                t.facing,
                part.hears,
                part.tells,
                part.turn,
                part.signs,
                part.tiles.len()
            );
        }
    }
    Ok(())
}

struct Crowd {
    content: Arc<Content>,
    tiles: (u32, u32),
    things: usize,
    lamps: usize,
}

impl Maker for Crowd {
    fn make(&self, _: u64, _: pa_view::Say) -> Option<pa_view::Found> {
        let (w, h) = (self.tiles.0 as i32, self.tiles.1 as i32);
        Some(demo::crowd(&self.content, w, h, self.things, self.lamps).into())
    }

    fn art(&self, _: &Arc<core_::World>, px: i32) -> Arc<dyn pa_view::Art> {
        Arc::new(pa_view::Looks::new(self.content.clone(), px))
    }
}

#[derive(Default)]
struct Measured {
    cpu: Vec<Duration>,
    stage: Vec<Duration>,
    /// By [`Pass`].
    card: Vec<[Duration; Pass::ALL.len()]>,
    all: Vec<Duration>,
    /// Frames in which a picture was still being made.
    lacking: usize,
    last: Stats,
}

fn measure(
    v: &mut Viewer,
    off: &mut Offscreen,
    view: &wgpu::TextureView,
    frames: usize,
    skip: usize,
    pan: f64,
) -> Result<Measured, String> {
    off.renderer.take_time(true);
    // What is seen at first is made before anything is measured.
    for _ in 0..3000 {
        v.advance(0.0);
        let took = v.draw(&mut off.renderer, view, None).ok_or("no world")?;
        off.renderer.card_time(true);
        if took.stats.waiting == 0 && took.stats.sprites + took.stats.pieces > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let mut m = Measured::default();
    for i in 0..frames {
        let start = std::time::Instant::now();
        if pan != 0.0 {
            v.drag(-pan, 0.0);
        }
        v.advance(1.0 / 60.0);
        let took = v.draw(&mut off.renderer, view, None).ok_or("no world")?;
        let times = off.renderer.card_time(true);
        if times.is_none() {
            off.renderer
                .device()
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| e.to_string())?;
        }
        if i >= skip {
            m.all.push(start.elapsed());
            m.cpu.push(took.cpu);
            m.lacking += usize::from(took.stats.waiting > 0);
            m.stage.push(took.stage);
            m.card.push(times.unwrap_or_default().passes);
        }
        m.last = took.stats;
    }
    Ok(m)
}

/// Measures the best picture, then the presets, then the best without one setting at a time.
fn each(
    v: &mut Viewer,
    off: &mut Offscreen,
    view: &wgpu::TextureView,
    frames: usize,
    only: &[String],
) -> Result<(), String> {
    let mut best = Graphics::default();
    best.choose("best")?;
    let mut rows = vec![("best".to_owned(), best.clone())];
    let presets = if only.is_empty() { 3 } else { 0 };
    for (name, _) in &settings::PRESETS[..presets] {
        let mut g = best.clone();
        g.choose(name)?;
        rows.push(((*name).to_owned(), g));
    }
    // How often pictures come changes nothing in them, and what is shown in their place is none.
    for s in settings::ALL
        .iter()
        .filter(|s| !matches!(s.what, What::Rate | What::Debug))
        .filter(|s| only.is_empty() || only.iter().any(|o| o == s.id))
    {
        for (i, choice) in s.choices.iter().enumerate() {
            if i != best.at(s.what) {
                let mut g = best.clone();
                for &parent in s.what.requires() {
                    g.set(parent, 1);
                }
                g.set(s.what, i);
                rows.push((format!("{}={}", s.id, choice.name), g));
            }
        }
    }
    println!("{} ({:?})", off.adapter.name, off.adapter.backend);
    // In turns, as a busy machine is slower at one time than at another, and the least that each ever took. What has to
    // make its pictures anew for a change comes last, by itself.
    let mut found: Vec<Option<Row>> = rows.iter().map(|_| None).collect();
    let anew = |g: &Graphics| {
        g.value(What::Density) != best.value(What::Density)
            || g.rig_snap() != best.rig_snap()
            || g.raster() != best.raster()
    };
    for round in 0..=ROUNDS {
        for ((_, g), found) in rows.iter().zip(&mut found) {
            if anew(g) != (round == ROUNDS) {
                continue;
            }
            v.draw_by(|to| to.clone_from(g));
            // All at the same moment, or flames and folk would differ.
            v.set_seconds(3.0);
            let m = measure(v, off, view, 2 + frames.div_ceil(ROUNDS), 2, 0.0)?;
            let now = Row::of(&m);
            *found = Some(found.take().map_or(now, |f| f.or(now)));
        }
    }
    print!("{:<18}{:>7}{:>8}{:>8}", "least ms", "cpu", "card", "saved");
    for p in Pass::ALL {
        print!("{:>10}", format!("{p:?}").to_lowercase());
    }
    println!("{:>7}{:>7}", "lamps", "dots");
    let most = found.first().copied().flatten().map_or(0.0, |r| r.whole());
    for ((name, _), r) in rows.iter().zip(found) {
        let Some(r) = r else { continue };
        let saved = 100.0 * (1.0 - r.whole() / most);
        print!("{name:<18}{:>7.2}{:>8.2}{saved:>7.0}%", r.cpu, r.card());
        for pass in r.passes {
            print!("{pass:>10.2}");
        }
        println!("{:>7}{:>7}", r.lamps, r.dots);
    }
    Ok(())
}

/// How often `bench --each` goes through all it measures.
const ROUNDS: usize = 4;

/// The least that pictures took, in milliseconds.
#[derive(Clone, Copy)]
struct Row {
    cpu: f64,
    passes: [f64; Pass::ALL.len()],
    lamps: usize,
    dots: usize,
}

impl Row {
    fn of(m: &Measured) -> Self {
        let least = |all: &mut dyn Iterator<Item = Duration>| {
            all.min().unwrap_or_default().as_secs_f64() * 1e3
        };
        Self {
            cpu: least(&mut m.cpu.iter().copied()),
            passes: std::array::from_fn(|i| least(&mut m.card.iter().map(|c| c[i]))),
            lamps: m.last.lamps,
            dots: m.last.dots,
        }
    }

    fn or(self, o: Self) -> Self {
        Self {
            cpu: self.cpu.min(o.cpu),
            passes: std::array::from_fn(|i| self.passes[i].min(o.passes[i])),
            ..o
        }
    }

    fn card(&self) -> f64 {
        self.passes.iter().sum()
    }

    fn whole(&self) -> f64 {
        self.cpu + self.card()
    }
}

fn bench(mut c: Choices) -> Result<(), String> {
    if !std::env::args().any(|a| a == "--size") {
        c.size = (1920, 1080);
    }
    if !std::env::args().any(|a| a == "--hour") {
        c.settings.hour = 22.0;
    }
    if c.start {
        return start::measure(content, &c.settings, c.size, (c.area, c.at));
    }
    let frames = c.frames.max(10);
    let near = match ZOOMS[c.settings.zoom] {
        Zoom::Near(n) => n,
        Zoom::Far(..) => return Err("measuring wants a zoom of 1 or more".into()),
    };
    let tile = c.settings.density() as u32 * near;
    let content = content()?;
    let maker = Arc::new(Crowd {
        content: content.clone(),
        tiles: (c.size.0 / tile, c.size.1 / tile),
        things: c.things,
        lamps: c.lamps,
    });
    let maker: Arc<dyn Maker> = if c.real {
        Arc::new(worlds(&c, content.clone()))
    } else {
        maker
    };
    let mut v = viewer(&c, content, maker, c.baked)?;
    if !c.real {
        v.go(0, None);
    }
    let mut off = Offscreen::new()?;
    let canvas = off.canvas(c.size.0, c.size.1);
    let view = canvas.create_view(&Default::default());
    if !c.baked {
        off.renderer.patience = Some(PATIENCE);
    }
    if c.each {
        return each(&mut v, &mut off, &view, frames, &c.only);
    }
    let Measured {
        cpu,
        stage,
        card,
        all,
        lacking,
        last: s,
    } = measure(&mut v, &mut off, &view, frames, 5, c.pan)?;
    let middle = |mut v: Vec<Duration>| {
        v.sort_unstable();
        let ms = |i: usize| v[i].as_secs_f64() * 1e3;
        (ms(v.len() / 2), ms(v.len() * 95 / 100), ms(v.len() - 1))
    };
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
        c.size.0, c.size.1, s.pixels
    );
    println!(
        "anew       {} pixels of the mask of shadows in the last frame, {} of the shadows of land",
        s.anew, s.fallen
    );
    println!(
        "instances  {} pieces in {} chunks, {} sprites, {} lamps, {} dots, {} atlas pages",
        s.pieces, s.chunks, s.sprites, s.lamps, s.dots, s.pages
    );
    println!("waiting    {lacking} frames in which a picture was still being made");
    let show = |name: &str, (mid, high, most): (f64, f64, f64)| {
        println!(
            "{name:<10} {mid:.2} ms median, {high:.2} ms at the 95th percentile, {most:.2} ms at most"
        );
    };
    show("cpu", middle(cpu));
    show("stage", middle(stage));
    for (i, pass) in Pass::ALL.iter().enumerate() {
        let name = format!("{pass:?}").to_lowercase();
        show(&name, middle(card.iter().map(|t| t[i]).collect()));
    }
    show("all", middle(all));
    Ok(())
}

/// Writes settings, to a file if one is named.
fn told(c: &Choices) -> Result<(), String> {
    let place = c.at.map(|at| (c.area, at));
    let text = export::write(c.of, &c.settings, place, &*content()?);
    match c.out.as_ref().filter(|f| *f != "-") {
        Some(file) => std::fs::write(file, text).map_err(|e| format!("{file}: {e}")),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

fn shaders(folder: &Path) -> Result<(), String> {
    let write = |(name, text): (&str, String)| std::fs::write(folder.join(name), text);
    std::fs::create_dir_all(folder)
        .and_then(|()| pa_view::shaders().into_iter().try_for_each(write))
        .map_err(|e| format!("{}: {e}", folder.display()))
}

/// Opens the window with the settings of last time, and what the choices say of them.
fn window(args: &[String]) -> Result<(), String> {
    // What is wrong is said before anything opens.
    let mut files = Vec::new();
    for pair in args.chunks(2) {
        let [name, file] = pair else {
            return Err(help());
        };
        if name != "--settings" {
            return Err(help());
        }
        files.push(file);
    }
    let content = content()?;
    let maker = Arc::new(Worlds::new(content.clone()));
    let store = desktop::store(&content);
    let (host, mut settings) = Desktop::new(maker.clone(), store.clone());
    let mut place = None;
    for file in files {
        place = taken(file, &mut settings)?.place.or(place);
    }
    let mut viewer = Viewer::new(content, maker, settings);
    viewer.begin_at(place);
    if let Some(s) = store {
        viewer.keep_in(s);
    }
    app::run(host, viewer)
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => window(args),
        Some("--settings") => window(args),
        Some("shot") => shot(&turned(read(&args[1..])?)?),
        Some("bench") => bench(turned(read(&args[1..])?)?),
        Some("places") => places(&turned(read(&args[1..])?)?),
        Some("export") => told(&turned(read(&args[1..])?)?),
        Some("notes") => noted(&args[1..]),
        Some("check") => check(),
        Some("knobs") => {
            print!("{}", knobs::list());
            Ok(())
        }
        Some("shaders") => shaders(Path::new(args.get(1).ok_or("where to? Name a folder")?)),
        Some("help" | "--help" | "-h") => {
            println!("{}", help());
            Ok(())
        }
        _ => Err(help()),
    }
}
