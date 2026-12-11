//! The TS test suites (`demo/src/test-*.ts`) on the Rust engine: the same checks, thresholds, seeds
//! and report lines. `cli test <suite> [--seeds a..b]`, `cli test all`.
//!
//! Seeds run in parallel (`pcore::par`); every per-seed result is folded in seed order, so the report
//! is the one the TS prints, line for line (wall-clock times aside).

pub mod density;
mod determinism;
mod dungeon;
mod edges;
mod edges_out;
mod features;
mod features_run;
mod landscape;
mod logic;
mod motifs;
mod moves;
mod names;
mod render;
mod render_world;
mod rivers;
mod scale;
mod settings;
mod slots;
mod stats;
mod tiles;
mod tiles_plant;
mod world;

use canon::{Canon, CV};
use indexmap::IndexMap;
use std::ops::Range;
use std::time::Instant;

/// What a suite reports: its lines, and whether it passed (the TS exit code).
#[derive(Default)]
pub struct Log {
    pub lines: Vec<String>,
    /// print each line as it comes
    pub echo: bool,
    pub failed: bool,
}

impl Log {
    pub fn new(echo: bool) -> Self {
        Log { lines: Vec::new(), echo, failed: false }
    }
    /// `console.log(...)` of one string
    pub fn line(&mut self, s: impl Into<String>) {
        let s = s.into();
        if self.echo {
            println!("{s}");
        }
        self.lines.push(s);
    }
    /// `process.exitCode = 1`
    pub fn fail(&mut self) {
        self.failed = true;
    }
    /// the line starting with `prefix`, if any
    pub fn find(&self, prefix: &str) -> Option<&str> {
        self.lines.iter().find(|l| l.starts_with(prefix)).map(String::as_str)
    }
}

/// A suite: its name, the seeds `npm test` runs it on (demo/build.mjs), and how to run it.
pub struct Suite {
    pub name: &'static str,
    pub seeds: usize,
    pub run: fn(Range<usize>, &mut Log),
}

pub const SUITES: &[Suite] = &[
    Suite { name: "logic", seeds: 300, run: logic::run },
    Suite { name: "world", seeds: 300, run: world::run },
    Suite { name: "determinism", seeds: 25, run: determinism::run },
    Suite { name: "settings", seeds: 300, run: settings::run },
    Suite { name: "scale", seeds: 3, run: scale::run },
    Suite { name: "rivers", seeds: 200, run: rivers::run },
    Suite { name: "landscape", seeds: 10, run: landscape::run },
    Suite { name: "features", seeds: 100, run: features::run },
    Suite { name: "dungeon", seeds: 200, run: dungeon::run },
    Suite { name: "tiles", seeds: 120, run: tiles::run },
    Suite { name: "render", seeds: 30, run: render::run },
    Suite { name: "edges", seeds: 24, run: edges::run },
    Suite { name: "stats", seeds: 150, run: stats::run },
    Suite { name: "moves", seeds: 100, run: moves::run },
    Suite { name: "slots", seeds: 300, run: slots::run },
    Suite { name: "motifs", seeds: 300, run: motifs::run },
    Suite { name: "names", seeds: 300, run: names::run },
];

pub fn suite(name: &str) -> Option<&'static Suite> {
    SUITES.iter().find(|s| s.name == name)
}

/// Run one suite on `seeds` (its own when None). Returns the log.
pub fn run_suite(s: &Suite, seeds: Option<Range<usize>>, echo: bool) -> Log {
    setup();
    let mut log = Log::new(echo);
    (s.run)(seeds.unwrap_or(0..s.seeds), &mut log);
    log
}

/// `cli test <suite|all> [--seeds a..b]`; the process exit code.
pub fn main(args: &[String]) -> i32 {
    let which = args.first().map(String::as_str).unwrap_or("all");
    let seeds = args.iter().position(|a| a == "--seeds").and_then(|i| args.get(i + 1)).map(|r| {
        let (a, b) = r.split_once("..").unwrap_or_else(|| panic!("--seeds a..b, not {r}"));
        a.parse::<usize>().expect("--seeds a..b") ..b.parse::<usize>().expect("--seeds a..b")
    });
    let list: Vec<&Suite> = if which == "all" {
        SUITES.iter().collect()
    } else {
        match suite(which) {
            Some(s) => vec![s],
            None => {
                eprintln!("no suite {which}: {}", SUITES.iter().map(|s| s.name).collect::<Vec<_>>().join(", "));
                return 2;
            }
        }
    };
    let mut code = 0;
    let mut times = Vec::new();
    for s in list {
        if which == "all" {
            println!("== test-{}", s.name);
        }
        let t0 = Instant::now();
        let log = run_suite(s, seeds.clone(), true);
        let secs = t0.elapsed().as_secs_f64();
        times.push(format!("{} {}{secs:.2}s", s.name, if log.failed { "FAILED " } else { "" }));
        if log.failed {
            code = 1;
        }
    }
    eprintln!("{} ({} threads)", times.join(", "), pcore::par::threads());
    code
}

// ---------------------------------------------------------------- shared by the suites

/// The real clock for `Date.now()` (generation times are reported in ms).
pub fn install_clock() {
    let t0 = Instant::now();
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    pcore::env::install(pcore::env::Env { date_now: Box::new(move || base + t0.elapsed().as_millis() as f64), ..Default::default() });
}

/// Every suite starts with `useSmallDefaults()`, and the generator reads `Date.now()`: each worker
/// thread does the same before its seeds.
pub fn setup() {
    pcore::settings::use_small_defaults();
    install_clock();
}

/// `f(i)` for every seed, in parallel, on threads set up as the suite's own; results in seed order.
pub fn per_seed<T: Send>(seeds: Range<usize>, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let lo = seeds.start;
    pcore::par::map_init(seeds.len(), setup, |_, k| f(lo + k))
}

/// `x` rounded to `d` decimals, without trailing zeros
pub fn fixed_num(x: f64, d: usize) -> String {
    format!("{x:.d$}").parse::<f64>().expect("a formatted number reads back").to_string()
}

/// a string as JSON
pub fn json_str(s: &str) -> String {
    let mut o = String::new();
    canon::json_str(s, &mut o);
    o
}

/// `JSON.stringify` of a flat object of already written values
pub fn json_obj(fields: &[(&str, String)]) -> String {
    let parts: Vec<String> = fields.iter().map(|(k, v)| format!("{}:{v}", json_str(k))).collect();
    format!("{{{}}}", parts.join(","))
}

/// the name a string enum is written with
pub fn name_of<T: Canon>(v: &T) -> String {
    match v.to_cv() {
        CV::Str(s) => s,
        _ => panic!("not a string enum"),
    }
}

/// `s.padEnd(n)`
pub fn pad_end(s: &str, n: usize) -> String {
    let len = s.encode_utf16().count();
    format!("{s}{}", " ".repeat(n.saturating_sub(len)))
}

/// `s.padStart(n)`
pub fn pad_start(s: &str, n: usize) -> String {
    let len = s.encode_utf16().count();
    format!("{}{s}", " ".repeat(n.saturating_sub(len)))
}

/// `s.slice(0, n)` (UTF-16 code units)
pub fn slice16(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

/// `s.replace(/[a-z]+\d+[\w.]*/g, '#')`: ids with a number in them (`seed12`, `r3.cave2`) become `#`
pub fn hash_ids(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_lowercase() {
            let mut j = i;
            while j < c.len() && c[j].is_ascii_lowercase() {
                j += 1;
            }
            if j < c.len() && c[j].is_ascii_digit() {
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
                while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_' || c[j] == '.') {
                    j += 1;
                }
                out.push('#');
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// A tally of failure reasons in the order first seen (the TS `why` map).
#[derive(Default)]
pub struct Why(pub IndexMap<String, f64>);

impl Why {
    pub fn add(&mut self, k: String) {
        *self.0.entry(k).or_default() += 1.0;
    }
    /// The `n` most common reasons, as `<count>x <reason>` lines (ties in the order first seen).
    pub fn top(&self, n: usize) -> String {
        let mut v: Vec<(&String, f64)> = self.0.iter().map(|(k, v)| (k, *v)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.iter().take(n).map(|(k, c)| format!("{c}x {k}")).collect::<Vec<_>>().join("\n")
    }
}

/// `.filter((x) => !x.ok)` of a world's lints, as (id, detail)
pub fn failed_lints(w: &pcore::types::World) -> Vec<(String, String)> {
    w.lints.iter().filter(|l| !l.ok).map(|l| (l.id.clone(), l.detail.clone())).collect()
}

/// `generateWorld(seed, settings)`: the world, or the message it throws
pub fn generate(seed: &str, settings: &canon::serde_json::Value) -> Result<pcore::types::World, String> {
    gen::index::generate_world(seed, Some(settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_ids_as_the_regexp() {
        assert_eq!(hash_ids("seed12 and r3.cave2_x, Ab1 x9y"), "# and #, A# #");
        assert_eq!(hash_ids("no ids here; 12 abc"), "no ids here; 12 abc");
    }

    #[test]
    fn pads_and_fixed() {
        assert_eq!(pad_end("ab", 4), "ab  ");
        assert_eq!(pad_start("7", 3), "  7");
        assert_eq!(fixed_num(2.0 / 3.0, 2), "0.67");
        assert_eq!(fixed_num(3.0, 1), "3");
    }
}
