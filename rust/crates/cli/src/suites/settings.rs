//! test-settings.ts: random settings x random seeds must still give valid worlds (or fail loudly,
//! never crash); an impossible price must be reported; settings must take effect.
//!
//! The settings are drawn from one `Rng(12345)` in seed order first, then the worlds are generated
//! in parallel.

use super::{failed_lints, fixed_num, generate, hash_ids, json_obj, setup, slice16, Log, Why};
use pcore::rng::Rng;
use pcore::settings::{default_settings, density_for, expected, item_setting_defs, normalize_settings, setting_defs, GenSettings, ItemField, ItemHome, ItemOrder, SettingKey, SettingType, SettingValue};
use serde_json::{json, Value};
use std::ops::Range;

/// the settings of fuzz seed after seed, drawn from `rng`
pub(super) fn draw(rng: &mut Rng) -> GenSettings {
    let mut s = default_settings();
    for d in setting_defs().iter() {
        if !rng.chance(0.6) {
            continue;
        }
        let v = match d.ty {
            SettingType::Bool => SettingValue::Bool(rng.chance(0.5)),
            SettingType::Int => SettingValue::Num(f64::from(rng.range(d.min.unwrap() as i32, d.max.unwrap() as i32))),
            SettingType::Float => SettingValue::Num(d.min.unwrap() + rng.next() * (d.max.unwrap() - d.min.unwrap())),
        };
        s.set(d.key, v);
    }
    for d in item_setting_defs() {
        let it = s.items.get_mut(d.id.name()).expect("an item setting");
        if d.fields.contains(&ItemField::Enabled) {
            it.enabled = Some(rng.chance(0.8));
        }
        if d.fields.contains(&ItemField::Order) {
            it.order = Some(*rng.pick(&[ItemOrder::Start, ItemOrder::Early, ItemOrder::Any, ItemOrder::Any, ItemOrder::Late]));
        }
        if d.fields.contains(&ItemField::Home) {
            it.home = Some(*rng.pick(&[ItemHome::Any, ItemHome::Overworld, ItemHome::Dungeon]));
        }
        if d.fields.contains(&ItemField::Cap) && rng.chance(0.4) {
            let (a, b) = d.cap_range.expect("a cap range");
            it.cap = Some(rng.range(a as i32, b as i32) as u32);
        }
    }
    s.max_attempts = 12;
    // the fuzz run stays at moderate sizes so it finishes quickly; test-scale covers the huge ones
    s.world_w = s.world_w.min(16);
    s.world_h = s.world_h.min(12);
    for (key, most) in [(SettingKey::UnderworldCoverage, 60.0), (SettingKey::SkyCoverage, 40.0), (SettingKey::DungeonDensity, 8.0)] {
        if expected(&s, key) > most {
            s.set(key, SettingValue::Num(density_for(&s, key, most)));
        }
    }
    s.dungeon_rooms = s.dungeon_rooms.min(20);
    // keep the economy consistent; inconsistent prices are a legitimate lint failure, tested separately
    let base = s.item("rupees").cap.unwrap();
    let big = base.max(s.item("wallet").cap.unwrap());
    s.price_bombs = s.price_bombs.min(base);
    s.price_arrows = s.price_arrows.min(base);
    s.price_peddler_heart = s.price_peddler_heart.min(base);
    s.price_heart = s.price_heart.min(big);
    s
}

/// Drawn settings for another suite's world `k`: a generator of its own per world, so the settings
/// of one world do not depend on which others are run.
pub fn draw_for(k: u32) -> Value {
    draw(&mut Rng::new(12345 ^ k.wrapping_mul(0x9e37_79b9))).to_json()
}

enum Out {
    Fuzz { attempts: f64, ms: f64, ok: bool, why: Vec<String> },
    Thrown(String),
    Line(String, bool),
}

fn fuzz(i: usize, s: &GenSettings) -> Out {
    match generate(&format!("fuzz{i}"), &s.to_json()) {
        Ok(w) => Out::Fuzz {
            attempts: f64::from(w.stats.attempts),
            ms: w.stats.ms,
            ok: w.ok,
            why: failed_lints(&w).into_iter().map(|(id, d)| format!("{id}: {}", slice16(&hash_ids(&d), 100))).collect(),
        },
        Err(e) => Out::Thrown(e),
    }
}

/// an impossible price must be reported by the validator, not hidden
fn broke() -> Out {
    let mut items = default_settings().to_json()["items"].clone();
    items["wallet"] = json!({ "cap": 100 });
    let w = generate("broke", &json!({ "priceHeart": 300, "maxAttempts": 2, "items": items })).expect("broke generates");
    let reported = !w.ok && w.lints.iter().any(|l| l.id == "complete" && !l.ok);
    Out::Line(format!("impossible price reported by the validator: {reported}"), reported)
}

/// settings must actually take effect
fn tiny() -> Out {
    let mut items = default_settings().to_json()["items"].clone();
    items["bow"] = json!({ "enabled": false });
    items["hookshot"] = json!({ "enabled": false });
    items["sword"] = json!({ "enabled": true, "order": "start", "home": "any" });
    items["lantern"] = json!({ "enabled": true, "order": "start", "home": "any" });
    let s = json!({ "worldW": 5, "worldH": 4, "regions": 3, "rivers": 0, "underworld": false, "sky": false, "dungeons": 1, "favorQuest": false, "tradeQuest": false, "catnipQuest": false, "lullabyQuest": false, "merchant": false, "town": false, "items": items });
    let t = generate("tiny", &s).expect("tiny generates");
    let got0: Vec<&str> = t.solution.spheres[0].collected.iter().map(|c| c.item.as_str()).collect();
    let d0 = &t.dims[0];
    let effect = t.ok
        && d0.w == 60
        && d0.h == 40
        && d0.regions.iter().filter(|r| !["ocean", "range", "thicket", "wastes", "river"].contains(&r.biome.as_str())).count() == 3
        && !t.dims.iter().any(|d| d.id == "under" || d.id == "sky")
        && t.graph.checks.iter().filter(|c| c.item == "medallion").count() == 1
        && !t.graph.checks.iter().any(|c| c.item == "bow" || c.item == "hookshot")
        && got0.contains(&"sword")
        && got0.contains(&"lantern")
        && t.npcs.len() == 1;
    let detail = if effect {
        String::new()
    } else {
        let lints: Vec<Value> = t.lints.iter().filter(|l| !l.ok).map(|l| json!({ "id": l.id, "label": l.label, "ok": l.ok, "detail": l.detail })).collect();
        json!({ "ok": t.ok, "w": d0.w, "r": d0.regions.len(), "got0": got0, "npcs": t.npcs.len(), "lints": lints }).to_string()
    };
    Out::Line(format!("settings take effect: {effect} {detail}"), effect)
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len();
    let mut rng = Rng::new(12345);
    let drawn: Vec<GenSettings> = seeds.clone().map(|_| draw(&mut rng)).collect();
    let lo = seeds.start;
    let outs = pcore::par::map_init(n + 2, setup, |_, k| {
        if k < n {
            fuzz(lo + k, &drawn[k])
        } else if k == n {
            broke()
        } else {
            tiny()
        }
    });
    let (mut bad, mut thrown, mut attempts, mut ms) = (0, 0, 0.0, 0.0);
    let mut why = Why::default();
    let mut tail = Vec::new();
    for (k, o) in outs.into_iter().enumerate() {
        let i = lo + k;
        match o {
            Out::Fuzz { attempts: a, ms: m, ok, why: w } => {
                attempts += a;
                ms += m;
                if !ok {
                    bad += 1;
                    for x in w {
                        why.add(x);
                    }
                    if bad <= 3 {
                        log.line(format!("BAD fuzz{i} {}", slice16(&canon::to_string(&normalize_settings(Some(&drawn[k].to_json()))), 900)));
                    }
                }
            }
            Out::Thrown(e) => {
                thrown += 1;
                if thrown <= 4 {
                    log.line(format!("THROW fuzz{i} Error: {e} {}", slice16(&canon::to_string(&normalize_settings(Some(&drawn[k].to_json()))), 700)));
                }
            }
            Out::Line(l, ok) => tail.push((l, ok)),
        }
    }
    log.line(why.top(10));
    let mut pass = true;
    for (l, ok) in tail {
        log.line(l);
        pass &= ok;
    }
    if !pass {
        log.fail();
        return;
    }
    let nf = n as f64;
    let summary = json_obj(&[("N", nf.to_string()), ("bad", bad.to_string()), ("thrown", thrown.to_string()), ("avgAttempts", fixed_num(attempts / nf, 2)), ("msPer", fixed_num(ms / nf, 1))]);
    log.line(format!("SETTINGS {summary}"));
    // extreme combinations may be too cramped for the tile pass; that must stay rare and must be REPORTED (a failed check), never a crash
    if thrown > 0 || bad as f64 > nf * 0.02 {
        log.fail();
    }
}
