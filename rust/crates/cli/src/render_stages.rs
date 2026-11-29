//! The render.* parity stages: the Rust side of `parity/ts/render.ts`, building the same inputs the
//! same way (read that file for what each stage covers).

use canon::serde_json::{Map, Number, Value};
use canon::{Canon, CV};
use jsnum::math;
use pcore::rng::{child_seed, Rng};
use render::graphics::{default_graphics, gfx, normalize_graphics, GRAPHICS_DEFS};
use render::palette::{pal, OBJ_COL};
use render::util::{hash2, hex_rgb, shade, smoothstep};

fn num(x: f64) -> CV {
    CV::Num(x)
}
fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn jnum(x: f64) -> Value {
    Value::Number(Number::from_f64(x).unwrap())
}

/// a raw (partial, possibly broken) graphics object; a JS number that is not finite is written as
/// the string canon.ts writes for it (normalizeGraphics skips both alike)
fn raw_graphics(i: usize) -> Value {
    if i == 0 {
        return Value::Null;
    }
    if i == 1 {
        return Value::Object(Map::new());
    }
    if i == 2 {
        return render::graphics::graphics_json(&default_graphics());
    }
    let mut r = Rng::new(child_seed(778, &format!("graphics{i}")));
    let mut o = Map::new();
    for d in GRAPHICS_DEFS {
        let (min, max) = (d.min.unwrap_or(0.0), d.max.unwrap_or(1.0));
        let k = d.key.to_owned();
        let v = match r.int(10) {
            0 => continue,
            1 => jnum(min + r.next() * (max - min)),
            2 => jnum((r.next() - 0.5) * 4000.0),
            3 => Value::Bool(r.chance(0.5)),
            4 => Value::String("x".into()),
            5 => Value::Null,
            6 => Value::String(if r.chance(0.5) { "NaN" } else { "-Infinity" }.into()),
            7 => jnum(crate::core_stages::range_f64(&mut r, min - 5.0, max + 5.0)),
            8 => jnum(min + r.int(math::round((max - min) * 2.0) as usize + 1) as f64 / 2.0),
            _ => Value::String(match d.options {
                Some(opts) => r.pick(opts).value.to_owned(),
                None => r.pick(&["filmic", "off", "8", "subtle"]).to_string(),
            }),
        };
        o.insert(k, v);
    }
    Value::Object(o)
}

pub fn graphics_dump() -> CV {
    let mut cases = Vec::new();
    for i in 0..200 {
        let input = raw_graphics(i);
        let out = normalize_graphics(Some(&input));
        cases.push(obj(vec![("input", input.to_cv()), ("gfx", gfx(&out).to_cv()), ("out", out.to_cv())]));
    }
    let mut r = Rng::new(4343);
    let mut hashes = Vec::new();
    for i in 0..2000 {
        let x = (r.next() - 0.5) * 2e5;
        let y = math::floor((r.next() - 0.5) * 1e4);
        let s = if i % 7 == 0 { (r.next() - 0.5) * 1e12 } else { f64::from(i) };
        hashes.push(num(hash2(x, y, s)));
    }
    let mut steps = Vec::new();
    for _ in 0..200 {
        steps.push(num(smoothstep(-0.2, 0.7, (r.next() - 0.3) * 2.0)));
        steps.push(num(smoothstep(1.0, 1.0, r.next())));
    }
    let hexes = ["#fff", "#000000", "#7fd1ff", "c9a3ff", "#12", "#zzzzzz", "#abcdef12", "", "#1a2b3c", "##123456"];
    let rgb = |c: [f64; 3]| CV::Arr(c.iter().map(|&x| num(x)).collect());
    obj(vec![
        ("defaults", default_graphics().to_cv()),
        ("cases", CV::Arr(cases)),
        ("hashes", CV::Arr(hashes)),
        ("steps", CV::Arr(steps)),
        ("pal", CV::Arr((0..24u8).map(|g| CV::Arr(vec![num(pal(g).prio), CV::Bool(pal(g).liquid)])).collect())),
        ("objCol", CV::Obj(OBJ_COL.iter().map(|(k, v)| (k.to_string(), CV::Str(v.to_string()))).collect())),
        ("hex", CV::Arr(hexes.iter().map(|h| rgb(hex_rgb(h))).collect())),
        ("shade", CV::Arr(hexes.iter().flat_map(|h| [shade(h, 0.65, 1.0), shade(h, 0.2, 0.9), shade(h, -0.45, 1.0), shade(h, -1.0, 0.0625), shade(h, 1.5, 0.12345)]).map(CV::Str).collect())),
    ])
}

pub fn sun_dump() -> CV {
    let mut out: Vec<CV> = (0..=96).map(|k| render::lights::sun_at(f64::from(k) * 0.25).to_cv()).collect();
    out.push(render::lights::sun_at(-3.3).to_cv());
    out.push(render::lights::sun_at(31.7).to_cv());
    CV::Arr(out)
}

/// the per-world render stages (see `render_dims`)
pub fn render_world(w: &pcore::types::World, sheet: &bake::AssetSheet, emit: &mut dyn FnMut(&str, CV)) {
    crate::render_dims::render_dims(w, sheet, emit);
}
