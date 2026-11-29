//! The core.* parity stages: the Rust side of `parity/ts/core.ts`, building the same inputs the same
//! way (read that file for what each stage covers).

use canon::serde_json::{Map, Number, Value};
use canon::{Canon, CV};
use indexmap::IndexSet;
use jsnum::math;
use std::collections::HashSet;
use pcore::record::Record;
use pcore::req::{all, any, at, capacity, eval_req, fmt_req, has, open_now, req_items, use_, Caps, NONE};
use jsnum::conv::to_u32;
use pcore::rng::{child_seed, hash_str, hash_str_from, value_noise, Rng};
use pcore::settings::{count_changes, default_settings, item_setting_defs, land_screens, normalize_settings, screens_per_region, setting_defs};
use pcore::solver::{required_for, solve, SolveOpts};
use pcore::types::{ItemKind, Phase, Req, World};
use pcore::view::state_at;

fn num(x: f64) -> CV {
    CV::Num(x)
}
fn arr(xs: impl IntoIterator<Item = f64>) -> CV {
    CV::Arr(xs.into_iter().map(num).collect())
}
fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

pub fn rng_dump() -> CV {
    let hash_strings: Vec<String> = ["", "a", "seed0", "é", "😀x", "key:d1", &"ab".repeat(500), "\u{0}", "\u{ffff}", "Ωmega region 12"].iter().map(|s| s.to_string()).collect();
    // seeds as the TS passes them (any JS number); the RNG takes them modulo 2^32 (`>>> 0`)
    let seeds = [
        0.0,
        1.0,
        7.0,
        12345.0,
        4294967295.0,
        2f64.powi(31),
        -5.0,
        3.7,
        2f64.powi(40) + 3.0,
        f64::from(hash_str("seed0")),
        f64::from(child_seed(hash_str("x"), "region3")),
        f64::from(child_seed(42, "é😀")),
        f64::NAN,
    ]
    .map(to_u32);
    let hashes = CV::Arr(hash_strings.iter().map(|s| arr([hash_str(s), hash_str_from(s, 12345), child_seed(99, s), child_seed(to_u32(-1.5), s)].map(f64::from))).collect());
    let list = ["a", "b", "c", "d", "e"];
    let nums: Vec<f64> = (0..10).map(f64::from).collect();
    let ws = [3.0, -1.0, 0.5, 2.0, 0.0, 7.0];
    let streams = CV::Arr(
        seeds
            .iter()
            .map(|&seed| {
                let mut r = Rng::new(seed);
                let mut draws = Vec::new();
                for i in 0..10000 {
                    draws.push(match i % 7 {
                        0 => num(r.next()),
                        1 => num(r.int(17) as f64),
                        2 => num(f64::from(r.range(-3, 9))),
                        3 => CV::Bool(r.chance(0.3)),
                        4 => CV::Str(r.pick(&list).to_string()),
                        5 => arr(r.shuffle(&nums)),
                        _ => num(*r.weighted(&ws, |x| x - 1.0)),
                    });
                }
                let children = CV::Arr(
                    (0..3)
                        .map(|i| {
                            let mut c = Rng::new(child_seed(seed, &format!("child{i}")));
                            arr((0..1000).map(|_| c.next()))
                        })
                        .collect(),
                );
                obj(vec![("draws", CV::Arr(draws)), ("children", children)])
            })
            .collect(),
    );
    let mut pr = Rng::new(4242);
    let noise = CV::Arr(
        seeds
            .iter()
            .map(|&seed| {
                let mut out = Vec::new();
                for _ in 0..500 {
                    let x = (pr.next() - 0.5) * 400.0;
                    let y = (pr.next() - 0.5) * 400.0;
                    out.push(value_noise(seed, x, y));
                }
                for i in 0..50 {
                    let i = i as f64;
                    out.push(value_noise(seed, i - 25.0, i * 0.5));
                    out.push(value_noise(seed, 1e10 + i * 0.25, -3e9 - i));
                }
                arr(out)
            })
            .collect(),
    );
    obj(vec![("hashes", hashes), ("streams", streams), ("noise", noise)])
}

/// `rng.range(a, b)` over bounds that need not be integers: `a + Math.floor(next() * (b - a + 1))`
pub(crate) fn range_f64(r: &mut Rng, a: f64, b: f64) -> f64 {
    a + math::floor(r.next() * (b - a + 1.0))
}

fn jnum(x: f64) -> Value {
    Value::Number(Number::from_f64(x).unwrap())
}

/// a raw (partial, possibly broken) settings object; a JS number that is not finite is written
/// as the string canon.ts writes for it (normalizeSettings skips both alike)
fn raw_settings(i: usize) -> Value {
    if i == 0 {
        return Value::Null;
    }
    if i == 1 {
        return Value::Object(Map::new());
    }
    if i == 2 {
        return default_settings().to_json();
    }
    let mut r = Rng::new(child_seed(777, &format!("settings{i}")));
    let mut o = Map::new();
    for d in setting_defs().iter() {
        let (min, max) = (d.min.unwrap_or(0.0), d.max.unwrap_or(1.0));
        let k = d.key.name().to_owned();
        match r.int(9) {
            0 => {}
            1 => {
                o.insert(k, jnum(min + r.next() * (max - min)));
            }
            2 => {
                o.insert(k, jnum((r.next() - 0.5) * 4000.0));
            }
            3 => {
                o.insert(k, Value::Bool(r.chance(0.5)));
            }
            4 => {
                o.insert(k, Value::String("x".into()));
            }
            5 => {
                o.insert(k, Value::Null);
            }
            6 => {
                o.insert(k, Value::String(if r.chance(0.5) { "NaN" } else { "-Infinity" }.into()));
            }
            7 => {
                o.insert(k, jnum(range_f64(&mut r, min - 5.0, max + 5.0)));
            }
            _ => {
                o.insert(k, jnum(min + r.int(math::round((max - min) * 2.0) as usize + 1) as f64 / 2.0));
            }
        }
    }
    match r.int(4) {
        0 => {}
        1 => {
            o.insert("items".into(), Value::Null);
        }
        2 => {
            o.insert("items".into(), jnum(5.0));
        }
        _ => {
            let mut items = Map::new();
            for d in item_setting_defs() {
                let id = d.id.to_owned();
                match r.int(6) {
                    0 => {}
                    1 => {
                        items.insert(id, jnum(0.0));
                    }
                    2 => {
                        items.insert(id, jnum(7.0));
                    }
                    3 => {
                        items.insert(id, Value::Object(Map::new()));
                    }
                    _ => {
                        let mut it = Map::new();
                        let enabled = if r.chance(0.2) { Value::String("yes".into()) } else { Value::Bool(r.chance(0.5)) };
                        it.insert("enabled".into(), enabled);
                        it.insert("order".into(), Value::String(r.pick(&["start", "early", "any", "late", "bogus"]).to_string()));
                        it.insert("home".into(), Value::String(r.pick(&["any", "overworld", "dungeon", "x"]).to_string()));
                        let cap = if r.chance(0.2) { Value::String("5".into()) } else { jnum((r.next() - 0.3) * 20000.0) };
                        it.insert("cap".into(), cap);
                        items.insert(id, Value::Object(it));
                    }
                }
            }
            o.insert("items".into(), Value::Object(items));
        }
    }
    Value::Object(o)
}

pub fn settings_dump() -> CV {
    let mut cases = Vec::new();
    for i in 0..200 {
        let input = raw_settings(i);
        let out = normalize_settings(Some(&input));
        cases.push(obj(vec![
            ("input", input.to_cv()),
            ("changes", count_changes(&out).to_cv()),
            ("land", land_screens(&out).to_cv()),
            ("spr", num(screens_per_region(&out))),
            ("out", out.to_cv()),
        ]));
    }
    obj(vec![("defaults", default_settings().to_cv()), ("cases", CV::Arr(cases))])
}

fn strs<'a>(xs: impl IntoIterator<Item = &'a String>) -> CV {
    CV::Arr(xs.into_iter().map(|s| CV::Str(s.clone())).collect())
}

pub fn solve_dump(w: &World) -> CV {
    let sol = solve(&w.graph, &w.items, &SolveOpts::default());
    let mut tools: Vec<String> = w.items.keys().into_iter().cloned().collect();
    jsnum::sort_default_str(&mut tools);
    tools.retain(|id| w.items.get(id).unwrap().kind == ItemKind::Tool);
    let target = sol.spheres.last().and_then(|s| s.new_locs.first()).cloned().unwrap_or_else(|| w.graph.start.clone());
    let required = required_for(&w.graph, &w.items, &target, &tools);
    let locs = &w.graph.locs;
    let blocked: HashSet<String> = locs.iter().enumerate().filter(|(i, _)| i % 97 == 50).map(|(_, l)| l.id.clone()).collect();
    let skip: HashSet<String> = w.graph.checks.iter().enumerate().filter(|(i, _)| i % 5 == 1).map(|(_, c)| c.id.clone()).collect();
    let without = HashSet::from(["bow".to_owned()]);
    let opts = SolveOpts {
        start: None,
        inv: Some(vec![("sword".into(), 1.0), ("key:d1".into(), 2.0)]),
        blocked: Some(&blocked),
        skip_checks: Some(&skip),
        without: Some(&without),
    };
    let opt = solve(&w.graph, &w.items, &opts);
    let from = solve(&w.graph, &w.items, &SolveOpts { start: locs.get(locs.len() / 2).map(|l| l.id.clone()), ..Default::default() });
    obj(vec![("sol", sol.to_cv()), ("target", CV::Str(target)), ("required", strs(&required)), ("opt", opt.to_cv()), ("from", from.to_cv())])
}

pub fn view_dump(w: &World) -> CV {
    let mut ws = w.clone();
    ws.solution = solve(&w.graph, &w.items, &SolveOpts::default());
    let n = ws.solution.spheres.len() as f64;
    let ks = [-1.0, 0.0, 1.0, math::floor(n / 2.0), n - 1.0, n + 3.0, 2.5];
    let hs = [10.0, 3.0, 18.0, 6.0, 17.99, 24.0, 0.0];
    CV::Arr(ks.iter().zip(hs).flat_map(|(&k, h)| [state_at(&ws, k, 10.0).to_cv(), state_at(&ws, k, h).to_cv()]).collect())
}

pub fn req_dump(w: &World) -> CV {
    let sol = solve(&w.graph, &w.items, &SolveOpts::default());
    let sp = sol.spheres.get(math::floor(sol.spheres.len() as f64 / 2.0) as usize);
    let inv: Record<f64> = sp.map(|s| s.inv.clone()).unwrap_or_default();
    let caps = Caps {
        inv: inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(),
        renewable: sp.map(|s| s.renewable.iter().cloned().collect()).unwrap_or_default(),
        any_time: Some(false),
    };
    let mut reqs: Vec<Req> = Vec::new();
    reqs.extend(w.graph.edges.iter().map(|e| e.req.clone()));
    reqs.extend(w.graph.checks.iter().map(|c| c.req.clone()));
    reqs.extend(w.graph.sources.iter().map(|s| s.req.clone()));
    reqs.extend(w.npcs.iter().flat_map(|n| n.stages.iter().map(|s| s.when.clone())));
    reqs.truncate(3000);
    let len = reqs.len();
    let evals = CV::Arr(
        reqs.iter()
            .enumerate()
            .map(|(i, r)| {
                let mut items = IndexSet::new();
                req_items(r, &mut items);
                CV::Arr(vec![
                    CV::Str(fmt_req(r, &w.items)),
                    strs(items.iter()),
                    CV::Bool(eval_req(r, &caps, &w.items)),
                    CV::Bool(open_now(r, &caps, &w.items, Phase::Day)),
                    CV::Bool(open_now(r, &caps, &w.items, Phase::Night)),
                    CV::Str(fmt_req(&all(vec![r.clone(), reqs[(i + 1) % len].clone(), NONE]), &w.items)),
                    CV::Str(fmt_req(&any(vec![r.clone(), reqs[(i + 3) % len].clone()]), &w.items)),
                ])
            })
            .collect(),
    );
    let made = vec![
        has("bombs", Some(3)),
        has("x", Some(1)),
        has("y", None),
        use_("arrows", Some(2)),
        use_("a", None),
        at(Phase::Night),
        at(Phase::Day),
        all(vec![]),
        any(vec![]),
        any(vec![NONE, has("a", None)]),
        all(vec![has("a", None)]),
        any(vec![has("a", None), any(vec![has("b", None), has("c", None)])]),
    ];
    let made2 = CV::Arr(made.iter().map(|r| CV::Str(fmt_req(r, &w.items))).collect());
    let mut ids: Vec<String> = w.items.keys().into_iter().cloned().collect();
    jsnum::sort_default_str(&mut ids);
    let caps2 = arr(ids.iter().map(|id| f64::from(capacity(&w.items, &caps.inv, id))));
    obj(vec![("evals", evals), ("made", made.to_cv()), ("made2", made2), ("caps", caps2)])
}
