//! Command line for the Rust engine. `dump` is the Rust side of the parity gate (parity/run.mjs):
//!   cli dump <tier> [--only gen|bake|core|content|shape|render] [--case <id-prefix>] [--keep] [--deep] [--times]
//!   cli test <suite|all> [--seeds a..b]   the TS test suites (src/suites)
//!   cli hashes <cases.json>   the native side of parity/determinism.mjs (the determinism crate)
//! It writes parity/out/rs/<tier>/manifest.jsonl exactly as parity/ts/dump.ts does for the TS engine.
//! The per-case core stages (and the golden-in gen.* stages) read the world the TS engine dumped (golden in: run the TS side with
//! --keep), from parity/out/ts/<tier>/<case>/world.json; so do the per-case shape stages.
//!
//! The dump runs in parallel: each piece of it (a case, a world's stages, a bake) on a fresh thread
//! set up as the single-threaded program would be at that point (the settings defaults, the trace
//! sink), its manifest lines put back in the single-threaded order.

mod bake_walls;
mod content_stages;
mod core_stages;
mod gen_stages;
mod render_dims;
mod render_stages;
mod shape_stages;

use canon::{sha256_hex, CV};
use pcore::types::World;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;

/// What one piece of the dump writes: its manifest lines (and, with --keep, its files).
struct Out {
    dir: String,
    keep: bool,
    lines: Vec<String>,
}

/// a file written whole or not at all (pieces running at once may write the same `big/` file)
fn write_atomic(path: &str, bytes: &[u8]) {
    let tmp = format!("{path}.{:?}.tmp", std::thread::current().id());
    fs::write(&tmp, bytes).unwrap();
    fs::rename(&tmp, path).unwrap();
}

impl Out {
    fn new(dir: &str, keep: bool) -> Out {
        Out { dir: dir.to_owned(), keep, lines: Vec::new() }
    }

    fn emit(&mut self, case: &str, stage: &str, v: &CV) {
        let dir = self.dir.clone();
        let keep = self.keep;
        let text = canon::write(v, &mut |sha, bytes| {
            if keep {
                fs::create_dir_all(format!("{dir}/big")).unwrap();
                write_atomic(&format!("{dir}/big/{sha}.bin"), bytes);
            }
        });
        let sha = sha256_hex(text.as_bytes());
        // bytes: the length JS reports (UTF-16 code units), as the TS manifest has it
        let n = text.encode_utf16().count();
        let mut line = String::from("{\"case\":");
        canon::json_str(case, &mut line);
        line.push_str(",\"stage\":");
        canon::json_str(stage, &mut line);
        line.push_str(&format!(",\"sha\":\"{sha}\",\"bytes\":{n}}}\n"));
        self.lines.push(line);
        if self.keep {
            let f = format!("{}/{case}/{stage}.json", self.dir);
            fs::create_dir_all(&f[..f.rfind('/').unwrap()]).unwrap();
            write_atomic(&f, text.as_bytes());
        }
    }
}

fn shallow(stage: &str) -> bool {
    matches!(stage, "attempt" | "blueprint" | "features" | "settled" | "tiles" | "solution" | "world")
}

/// A piece of the dump. `small`: the settings defaults are the small ones by then (they stay so
/// once set). `solo`: a big piece, run on its own with all the threads.
struct Piece<'a> {
    small: bool,
    solo: bool,
    run: Box<dyn Fn(&mut Out) + Sync + 'a>,
}

/// the pieces, in the order their lines go in the manifest
struct Pieces<'a>(Vec<Piece<'a>>);

impl<'a> Pieces<'a> {
    fn add(&mut self, small: bool, solo: bool, run: Box<dyn Fn(&mut Out) + Sync + 'a>) {
        self.0.push(Piece { small, solo, run });
    }
}

/// The world the TS engine generated for gen case `id`, if it dumped one (golden in).
fn ts_world(tier: &str, id: &str) -> Option<World> {
    let tier_dir = std::path::PathBuf::from(format!("parity/out/ts/{tier}"));
    let f = tier_dir.join(id).join("world.json");
    if !f.exists() {
        return None;
    }
    let v = pcore::golden::load(&f, &tier_dir.join("big")).unwrap();
    if v.get("error").is_some() {
        return None;
    }
    Some(canon::Canon::from_cv(&v).unwrap_or_else(|e| panic!("{}: {e}", f.display())))
}

/// One gen case: the generator's stages through the trace sink, then the world.
fn gen_case(c: &Value, deep: bool, o: &mut Out) {
    let id = c["id"].as_str().unwrap().to_owned();
    let seen = Rc::new(RefCell::new(HashMap::<String, u32>::new()));
    let lines = Rc::new(RefCell::new(Out::new(&o.dir, o.keep)));
    {
        let (lines, seen, id) = (lines.clone(), seen.clone(), id.clone());
        pcore::trace::set_trace_sink(Some(Box::new(move |stage, v| {
            if !deep && !shallow(stage) {
                return;
            }
            let mut s = seen.borrow_mut();
            let k = s.entry(stage.to_owned()).or_insert(0);
            let name = if *k > 0 { format!("{stage}#{k}") } else { stage.to_owned() };
            *k += 1;
            lines.borrow_mut().emit(&id, &name, v);
        })));
    }
    let world = gen::parity_generate(c["seed"].as_str().unwrap(), &c["settings"], c["small"] == true);
    pcore::trace::set_trace_sink(None);
    o.lines.append(&mut lines.borrow_mut().lines);
    if let Some(w) = world {
        o.emit(&id, "world", &w);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("test") {
        std::process::exit(cli::suites::main(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("hashes") {
        let Some(f) = args.get(1) else {
            eprintln!("usage: cli hashes <cases.json>");
            std::process::exit(2);
        };
        match determinism::hashes(&fs::read_to_string(f).expect("read the cases file")) {
            Ok(h) => print!("{h}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.first().map(String::as_str) == Some("deadends") {
        deadends(&args[1..]);
        return;
    }
    if args.first().map(String::as_str) == Some("depth") {
        depth(&args[1..]);
        return;
    }
    if args.first().map(String::as_str) != Some("dump") {
        eprintln!("usage: cli test <suite|all> [--seeds a..b]\n       cli hashes <cases.json>   (parity/determinism.mjs)\n       cli depth <seed> [<dim> <out.ppm> [x0 y0 x1 y1]]   (the depth view; no dim: list the dimensions)\n       cli dump <tier> [--only gen|bake|core|content|shape|render] [--case <prefix>] [--keep] [--deep] [--times]");
        std::process::exit(2);
    }
    let flag = |k: &str| args.iter().position(|a| a == k).map(|i| args.get(i + 1).cloned().unwrap_or_default());
    let tier = args.get(1).cloned().unwrap_or_else(|| "quick".into());
    let only = flag("--only");
    let prefix = flag("--case").unwrap_or_default();
    let keep = args.iter().any(|a| a == "--keep");
    let deep = args.iter().any(|a| a == "--deep");
    // how long each piece took, on stderr
    let times = args.iter().any(|a| a == "--times");
    // run from the repo root, as parity/run.mjs does
    let cases: Value = serde_json::from_str(&fs::read_to_string(format!("parity/cases/{tier}.json")).expect("no cases file")).unwrap();
    let dir = format!("parity/out/rs/{tier}");
    fs::create_dir_all(&dir).unwrap();
    let on = |part: &str| only.as_deref().is_none_or(|o| o == part);
    let (core_on, shape_on, render_on, gen_on, bake_on) = (on("core"), on("shape"), on("render"), on("gen"), on("bake"));
    let gen_cases = cases["gen"].as_array().unwrap();
    let wanted = |c: &&Value| c["id"].as_str().unwrap().starts_with(&prefix);
    let bake_scales = cases["bake"].as_array().unwrap();
    // the settings defaults turn small with the first gen case that asks for them, and for good
    // with the second core.settings stage
    let small_after_gen = gen_on && gen_cases.iter().filter(wanted).any(|c| c["small"] == true);
    let small_at_bake = small_after_gen || core_on;

    // the atlases the per-world stages compose on, baked once (as the single-threaded dump does)
    let worlds: Vec<&str> = gen_cases.iter().filter(wanted).map(|c| c["id"].as_str().unwrap()).filter(|id| std::path::Path::new(&format!("parity/out/ts/{tier}/{id}/world.json")).exists()).collect();
    // (the render stages' sheet: the Rust bake at scale 1, which the bake stage checks against the TS one)
    let sheet = render_on.then(|| pcore::par::solo(|| bake::bake_atlas(1.0)));
    let bases: Vec<(f64, bake::AssetSheet)> = if bake_on && !worlds.is_empty() { bake_walls::WALL_SCALES.iter().map(|&s| (s, pcore::par::solo(move || bake::bake_atlas(s)))).collect() } else { Vec::new() };

    let mut pieces = Pieces(Vec::new());
    let core_global = |small: bool, o: &mut Out| {
        if !small && "core/rng".starts_with(&prefix) {
            o.emit("core/rng", "core.rng", &core_stages::rng_dump());
        }
        let id = if small { "core/settings/small" } else { "core/settings/shipped" };
        if id.starts_with(&prefix) {
            o.emit(id, "core.settings", &core_stages::settings_dump());
        }
    };
    if core_on {
        pieces.add(false, false, Box::new(move |o| core_global(false, o)));
    }
    pieces.add(
        false,
        false,
        Box::new(|o| {
            if render_on && "render/graphics".starts_with(&prefix) {
                o.emit("render/graphics", "render.graphics", &render_stages::graphics_dump());
            }
            if render_on && "render/sun".starts_with(&prefix) {
                o.emit("render/sun", "render.lights", &render_stages::sun_dump());
            }
            if on("content") && "content".starts_with(&prefix) {
                o.emit("content", "content", &content_stages::content_dump());
            }
            if shape_on && "shape".starts_with(&prefix) {
                o.emit("shape", "shape.global", &shape_stages::shape_global());
            }
        }),
    );
    if gen_on {
        // cases with the small defaults go last, as on the TS side
        for c in gen_cases.iter().filter(|c| c["small"] != true).chain(gen_cases.iter().filter(|c| c["small"] == true)).filter(wanted) {
            pieces.add(false, false, Box::new(move |o| gen_case(c, deep, o)));
        }
    }
    if core_on || shape_on || render_on {
        // per gen case, on the world the TS engine generated (golden in)
        for &id in &worlds {
            let (tier, sheet) = (&tier, &sheet);
            pieces.add(
                small_after_gen,
                false,
                Box::new(move |o| {
                    let Some(w) = ts_world(tier, id) else { return };
                    if core_on {
                        o.emit(id, "core.solve", &core_stages::solve_dump(&w));
                        o.emit(id, "core.view", &core_stages::view_dump(&w));
                        o.emit(id, "core.req", &core_stages::req_dump(&w));
                        o.emit(id, "gen.lints", &gen_stages::lints_dump(&w));
                    }
                    if shape_on {
                        shape_stages::shape_dump(&w, &mut |stage, v| o.emit(id, stage, v));
                    }
                    if let Some(sheet) = sheet {
                        render_stages::render_world(&w, sheet, &mut |stage, v| o.emit(id, stage, &v));
                    }
                }),
            );
        }
    }
    if core_on {
        pieces.add(true, false, Box::new(move |o| core_global(true, o)));
    }
    if bake_on {
        for s in bake_scales {
            let scale = s.as_u64().unwrap() as u32;
            let id = format!("bake/{scale}");
            if id.starts_with(&prefix) {
                pieces.add(
                    small_at_bake,
                    true,
                    Box::new(move |o| {
                        if let Some(sheet) = bake::parity_bake(scale) {
                            o.emit(&id, "sheet", &sheet);
                        }
                    }),
                );
            }
        }
        pieces.add(small_at_bake, true, Box::new(|o| bake::parity::sprites_dump(&prefix, &mut |id, v| o.emit(id, "bake.sprites", &v))));
        for s in bake_scales {
            let scale = s.as_f64().unwrap();
            let id = format!("chars/{scale}");
            if id.starts_with(&prefix) {
                pieces.add(small_at_bake, true, Box::new(move |o| o.emit(&id, "bake.chars", &bake::parity::chars_dump(scale))));
            }
        }
        // bake.walls: on the worlds the TS engine generated (golden in: run the TS side with --keep-worlds)
        for &id in &worlds {
            let (tier, bases) = (&tier, &bases);
            pieces.add(
                small_at_bake,
                false,
                Box::new(move |o| {
                    let Some(w) = ts_world(tier, id) else { return };
                    for (scale, base) in bases {
                        bake_walls::walls_dump(&w, base, &mut |dim, v| o.emit(&format!("{id}/{dim}/s{scale}"), "bake.walls", &v));
                    }
                }),
            );
        }
    }

    // the small pieces all at once, then the big ones one by one, each with all the threads
    let run = |p: &Piece| {
        if p.small {
            pcore::settings::use_small_defaults();
        }
        let mut o = Out::new(&dir, keep);
        let t0 = std::time::Instant::now();
        (p.run)(&mut o);
        if times {
            eprintln!("{:8.2}s {}{}", t0.elapsed().as_secs_f64(), if p.solo { "(all threads) " } else { "" }, o.lines.first().map_or("", |l| &l[..l.len().min(60)]));
        }
        o.lines
    };
    let pieces = pieces.0;
    let small: Vec<usize> = (0..pieces.len()).filter(|&i| !pieces[i].solo).collect();
    let mut lines: Vec<Vec<String>> = vec![Vec::new(); pieces.len()];
    for (i, l) in small.iter().zip(pcore::par::jobs(small.len(), |k| run(&pieces[small[k]]))) {
        lines[*i] = l;
    }
    for (i, p) in pieces.iter().enumerate().filter(|(_, p)| p.solo) {
        lines[i] = pcore::par::solo(|| run(p));
    }
    fs::write(format!("{dir}/manifest.jsonl"), lines.concat().concat()).unwrap();
    println!("dumped {tier} -> parity/out/rs/{tier}/manifest.jsonl");
}

/// `cli depth <seed> [<dim> <out.ppm> [x0 y0 x1 y1]]`: the depth view of a dimension (or a part of it, in
/// tiles) as a PPM image, 8 samples a tile; with no dimension, the world's dimensions and their sizes
fn depth(args: &[String]) {
    let Some(seed) = args.first() else {
        eprintln!("usage: cli depth <seed> [<dim> <out.ppm> [x0 y0 x1 y1]]");
        std::process::exit(2);
    };
    let w = gen::index::generate_world(seed, None).unwrap_or_else(|e| panic!("{seed}: {e}"));
    let (Some(id), Some(out)) = (args.get(1), args.get(2)) else {
        for d in &w.dims {
            println!("{} {:?} {}x{}", d.id, d.kind, d.w, d.h);
        }
        return;
    };
    let d = w.dims.iter().find(|d| &d.id == id).unwrap_or_else(|| panic!("no dimension {id}"));
    let dp = render::depth::depth_of(d, 8);
    let rgba = render::depth::depth_rgba(&dp);
    let n = |k: usize, or: usize| args.get(3 + k).map_or(or, |v| v.parse::<usize>().expect("a tile number"));
    let (x0, y0, x1, y1) = (n(0, 0), n(1, 0), n(2, d.w).min(d.w), n(3, d.h).min(d.h));
    let (sw, sh) = ((x1 - x0) * 8, (y1 - y0) * 8);
    let mut img = format!("P6 {sw} {sh} 255\n").into_bytes();
    for y in y0 * 8..y1 * 8 {
        for x in x0 * 8..x1 * 8 {
            let o = (y * dp.w + x) * 4;
            img.extend_from_slice(&rgba[o..o + 3]);
        }
    }
    fs::write(out, img).expect("write the image");
    println!("{id}: lift {:.1}..{:.1} px ({:.2}..{:.2} levels)", dp.lo, dp.hi, dp.lo / shape::shape::LIFT_PX, dp.hi / shape::shape::LIFT_PX);
}

/// `cli deadends <seed> [<settings json> | small]`: how many attempts a world took, where each
/// zone's camera stands, and every dead end its painted maps keep ([`gen::dead_ends::census`])
fn deadends(args: &[String]) {
    let seed = args.first().expect("a seed");
    let small = args.get(1).is_some_and(|s| s == "small");
    if small {
        pcore::settings::use_small_defaults();
    }
    let settings: Value = args.get(1).filter(|s| !s.is_empty() && !small).map_or_else(|| Value::Object(Default::default()), |s| serde_json::from_str(s).expect("settings json"));
    let w = gen::index::generate_world(seed, Some(&settings)).unwrap_or_else(|e| panic!("{seed}: {e}"));
    println!("attempts {}", w.stats.attempts);
    for l in &w.graph.locs {
        println!("{} loc {} {}", l.id, l.x, l.y);
    }
    for d in &w.dims {
        let found = gen::dead_ends::census(d, &|_| false);
        for e in &found {
            let z = d.zone[e.tip];
            let loc = if z >= 0 { d.zone_loc[z as usize].clone() } else { String::new() };
            let at = w.graph.locs.iter().find(|l| l.id == loc).map_or((0.0, 0.0), |l| (l.x, l.y));
            println!("{} {:?} tip {} {} mouth {} {} len {} tiles {} {:?} raised {} loc {} anchor {} {} cliff {}", d.id, d.kind, e.tip % d.w, e.tip / d.w, e.mouth % d.w, e.mouth / d.w, e.len, e.tiles.len(), e.shape, e.raised, loc, at.0, at.1, e.cliff);
        }
    }
}
