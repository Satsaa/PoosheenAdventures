//! Command line for the Rust engine. `dump` is the Rust side of the parity gate (parity/run.mjs):
//!   cli dump <tier> [--only gen|bake|core|content|shape|render] [--case <id-prefix>] [--keep] [--deep]
//!   cli test <suite|all> [--seeds a..b]   the TS test suites (src/suites)
//! It writes parity/out/rs/<tier>/manifest.jsonl exactly as parity/ts/dump.ts does for the TS engine.
//! The per-case core stages (and the golden-in gen.* stages) read the world the TS engine dumped (golden in: run the TS side with
//! --keep), from parity/out/ts/<tier>/<case>/world.json; so do the per-case shape stages.

mod bake_walls;
mod content_stages;
mod core_stages;
mod gen_stages;
mod render_dims;
mod render_stages;
mod shape_stages;

use canon::{sha256_hex, CV};
use serde_json::Value;
use std::fs;
use std::io::Write;

struct Out {
    dir: String,
    keep: bool,
    manifest: fs::File,
}

impl Out {
    fn emit(&mut self, case: &str, stage: &str, v: &CV) {
        let dir = self.dir.clone();
        let keep = self.keep;
        let text = canon::write(v, &mut |sha, bytes| {
            if keep {
                fs::create_dir_all(format!("{dir}/big")).unwrap();
                fs::write(format!("{dir}/big/{sha}.bin"), bytes).unwrap();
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
        self.manifest.write_all(line.as_bytes()).unwrap();
        if self.keep {
            let f = format!("{}/{case}/{stage}.json", self.dir);
            fs::create_dir_all(&f[..f.rfind('/').unwrap()]).unwrap();
            fs::write(f, text).unwrap();
        }
    }
}

fn shallow(stage: &str) -> bool {
    matches!(stage, "attempt" | "blueprint" | "features" | "settled" | "tiles" | "solution" | "world")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("test") {
        std::process::exit(cli::suites::main(&args[1..]));
    }
    if args.first().map(String::as_str) != Some("dump") {
        eprintln!("usage: cli test <suite|all> [--seeds a..b]\n       cli dump <tier> [--only gen|bake|core|content|shape|render] [--case <prefix>] [--keep] [--deep]");
        std::process::exit(2);
    }
    let flag = |k: &str| args.iter().position(|a| a == k).map(|i| args.get(i + 1).cloned().unwrap_or_default());
    let tier = args.get(1).cloned().unwrap_or_else(|| "quick".into());
    let only = flag("--only");
    let prefix = flag("--case").unwrap_or_default();
    let keep = args.iter().any(|a| a == "--keep");
    let deep = args.iter().any(|a| a == "--deep");
    // run from the repo root, as parity/run.mjs does
    let cases: Value = serde_json::from_str(&fs::read_to_string(format!("parity/cases/{tier}.json")).expect("no cases file")).unwrap();
    let dir = format!("parity/out/rs/{tier}");
    fs::create_dir_all(&dir).unwrap();
    let manifest = fs::File::create(format!("{dir}/manifest.jsonl")).unwrap();
    let out = std::rc::Rc::new(std::cell::RefCell::new(Out { dir, keep, manifest }));
    let core_on = only.as_deref().is_none_or(|o| o == "core");
    let shape_on = only.as_deref().is_none_or(|o| o == "shape");
    let core_global = |small: bool| {
        if !small && "core/rng".starts_with(&prefix) {
            out.borrow_mut().emit("core/rng", "core.rng", &core_stages::rng_dump());
        }
        let id = if small { "core/settings/small" } else { "core/settings/shipped" };
        if id.starts_with(&prefix) {
            out.borrow_mut().emit(id, "core.settings", &core_stages::settings_dump());
        }
    };
    if core_on {
        core_global(false);
    }
    let render_on = only.as_deref().is_none_or(|o| o == "render");
    if render_on && "render/graphics".starts_with(&prefix) {
        out.borrow_mut().emit("render/graphics", "render.graphics", &render_stages::graphics_dump());
    }
    if render_on && "render/sun".starts_with(&prefix) {
        out.borrow_mut().emit("render/sun", "render.lights", &render_stages::sun_dump());
    }
    if only.as_deref().is_none_or(|o| o == "content") && "content".starts_with(&prefix) {
        out.borrow_mut().emit("content", "content", &content_stages::content_dump());
    }
    if shape_on && "shape".starts_with(&prefix) {
        out.borrow_mut().emit("shape", "shape.global", &shape_stages::shape_global());
    }

    if only.as_deref().is_none_or(|o| o == "gen") {
        let gen_cases = cases["gen"].as_array().unwrap();
        // cases with the small defaults go last, as on the TS side
        let ordered: Vec<&Value> = gen_cases.iter().filter(|c| c["small"] != true).chain(gen_cases.iter().filter(|c| c["small"] == true)).collect();
        for c in ordered {
            let id = c["id"].as_str().unwrap().to_owned();
            if !id.starts_with(&prefix) {
                continue;
            }
            let seen = std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashMap::<String, u32>::new()));
            {
                let (out, seen, id) = (out.clone(), seen.clone(), id.clone());
                pcore::trace::set_trace_sink(Some(Box::new(move |stage, v| {
                    if !deep && !shallow(stage) {
                        return;
                    }
                    let mut s = seen.borrow_mut();
                    let k = s.entry(stage.to_owned()).or_insert(0);
                    let name = if *k > 0 { format!("{stage}#{k}") } else { stage.to_owned() };
                    *k += 1;
                    out.borrow_mut().emit(&id, &name, v);
                })));
            }
            let world = gen::parity_generate(c["seed"].as_str().unwrap(), &c["settings"], c["small"] == true);
            pcore::trace::set_trace_sink(None);
            if let Some(w) = world {
                out.borrow_mut().emit(&id, "world", &w);
            }
        }
    }
    // (the render stages' sheet: the Rust bake at scale 1, which the bake stage checks against the TS one)
    let sheet = if render_on { Some(bake::bake_atlas(1.0)) } else { None };
    if core_on || shape_on || render_on {
        // per gen case, on the world the TS engine generated (golden in)
        for c in cases["gen"].as_array().unwrap() {
            let id = c["id"].as_str().unwrap();
            if !id.starts_with(&prefix) {
                continue;
            }
            let tier_dir = std::path::PathBuf::from(format!("parity/out/ts/{tier}"));
            let f = tier_dir.join(id).join("world.json");
            if !f.exists() {
                continue;
            }
            let v = pcore::golden::load(&f, &tier_dir.join("big")).unwrap();
            if v.get("error").is_some() {
                continue;
            }
            let w: pcore::types::World = canon::Canon::from_cv(&v).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let mut o = out.borrow_mut();
            if core_on {
                o.emit(id, "core.solve", &core_stages::solve_dump(&w));
                o.emit(id, "core.view", &core_stages::view_dump(&w));
                o.emit(id, "core.req", &core_stages::req_dump(&w));
                o.emit(id, "gen.lints", &gen_stages::lints_dump(&w));
            }
            if shape_on {
                shape_stages::shape_dump(&w, &mut |stage, v| o.emit(id, stage, v));
            }
            if let Some(sheet) = &sheet {
                render_stages::render_world(&w, sheet, &mut |stage, v| o.emit(id, stage, &v));
            }
        }
    }
    if core_on {
        pcore::settings::use_small_defaults();
        core_global(true);
    }
    if only.as_deref().is_none_or(|o| o == "bake") {
        for s in cases["bake"].as_array().unwrap() {
            let scale = s.as_u64().unwrap() as u32;
            let id = format!("bake/{scale}");
            if !id.starts_with(&prefix) {
                continue;
            }
            if let Some(sheet) = bake::parity_bake(scale) {
                out.borrow_mut().emit(&id, "sheet", &sheet);
            }
        }
        bake::parity::sprites_dump(&prefix, &mut |id, v| out.borrow_mut().emit(id, "bake.sprites", &v));
        for s in cases["bake"].as_array().unwrap() {
            let scale = s.as_f64().unwrap();
            let id = format!("chars/{scale}");
            if id.starts_with(&prefix) {
                out.borrow_mut().emit(&id, "bake.chars", &bake::parity::chars_dump(scale));
            }
        }
        // bake.walls: on the worlds the TS engine generated (golden in: run the TS side with --keep-worlds)
        let mut baker = bake::walls::WallBaker::default();
        let mut bases: Vec<(f64, bake::AssetSheet)> = Vec::new(); // (baked once there is a world)
        for c in cases["gen"].as_array().unwrap() {
            let id = c["id"].as_str().unwrap();
            if !id.starts_with(&prefix) {
                continue;
            }
            let tier_dir = std::path::PathBuf::from(format!("parity/out/ts/{tier}"));
            let f = tier_dir.join(id).join("world.json");
            if !f.exists() {
                continue;
            }
            let v = pcore::golden::load(&f, &tier_dir.join("big")).unwrap();
            if v.get("error").is_some() {
                continue;
            }
            let w: pcore::types::World = canon::Canon::from_cv(&v).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            if bases.is_empty() {
                bases = bake_walls::WALL_SCALES.iter().map(|&s| (s, bake::bake_atlas(s))).collect();
            }
            for (scale, base) in &bases {
                bake_walls::walls_dump(&w, base, &mut baker, &mut |dim, v| out.borrow_mut().emit(&format!("{id}/{dim}/s{scale}"), "bake.walls", &v));
            }
        }
    }
    println!("dumped {tier} -> parity/out/rs/{tier}/manifest.jsonl");
}
