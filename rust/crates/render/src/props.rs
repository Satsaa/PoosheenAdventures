//! Port of `demo/src/render/props.ts`.
//! Ground-standing props as individual sprite instances (shared by the lit and flat renderers).
//! A per-dimension grid in CSR form (typed arrays only: no per-prop objects) lists the tiles that
//! carry a standing prop (trees, rocks, pillars, crystals, building pieces, ...). Each frame the
//! renderers walk only the cells around the view.

use crate::objects::str_hash;
use crate::util::hash2;
use bake::models::{ROOF_COLORS, ROOF_FALLBACK};
use crate::compose::FrameSet;
use bake::parity::frame_cv;
use bake::sheet::Frame;
use canon::{Canon, U32a, CV};
use content::{is_building, is_standing, prop_key, T};
use jsnum::{math, JsMap};
use pcore::types::{DimKind, Dimension};

pub const CELL: f64 = 32.0;
/// a standing prop (flat decals stay baked into the terrain chunks): see content/props.ts
pub fn is_prop(d: u8) -> bool {
    is_standing(d)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropGrid {
    pub cols: usize,
    pub rows: usize,
    /** cell c lists idx[start[c] .. start[c+1]) */
    pub start: U32a,
    pub idx: U32a,
    pub count: usize,
    /** per building tile: structure index (or -1), only for tiles listed in houseOf */
    pub house_of: JsMap<usize, f64>,
}

impl Canon for PropGrid {
    fn to_cv(&self) -> CV {
        let house = CV::Map(self.house_of.iter().map(|(k, v)| (CV::Num(*k as f64), CV::Num(*v))).collect());
        CV::Obj(vec![
            ("cols".into(), CV::Num(self.cols as f64)),
            ("rows".into(), CV::Num(self.rows as f64)),
            ("start".into(), self.start.to_cv()),
            ("idx".into(), self.idx.to_cv()),
            ("count".into(), CV::Num(self.count as f64)),
            ("houseOf".into(), house),
        ])
    }
    fn from_cv(_: &canon::serde_json::Value) -> canon::Result<Self> {
        Err("PropGrid is only written".into())
    }
}

pub fn build_prop_grid(dim: &Dimension) -> PropGrid {
    let (w, h) = (dim.w as usize, dim.h as usize);
    let (deco, ground) = (&dim.deco, &dim.ground);
    let cell = CELL as usize;
    let (cols, rows) = (math::ceil(dim.w / CELL) as usize, math::ceil(dim.h / CELL) as usize);
    let mut cnt = U32a::new(cols * rows + 1);
    let mut total = 0;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !is_prop(deco[i]) || ground[i] == T::VOID {
                continue;
            }
            cnt[(y / cell) * cols + x / cell + 1] += 1;
            total += 1;
        }
    }
    for c in 1..=cols * rows {
        cnt[c] += cnt[c - 1];
    }
    let start = cnt.clone();
    let mut fill = cnt;
    let mut idx = U32a::new(total);
    // row-major within a cell keeps instances roughly sorted north -> south
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !is_prop(deco[i]) || ground[i] == T::VOID {
                continue;
            }
            let c = (y / cell) * cols + x / cell;
            idx[fill[c] as usize] = i as u32;
            fill[c] += 1;
        }
    }
    let mut house_of = JsMap::new();
    for (k, s) in dim.structures.iter().flatten().enumerate() {
        for &t in &s.tiles {
            house_of.set(t, k as f64);
        }
    }
    PropGrid { cols, rows, start, idx, count: total, house_of }
}

/// call cb(tileIndex) for every prop in the tile rect (inclusive bounds)
pub fn for_props(g: &PropGrid, dim: &Dimension, x0: f64, y0: f64, x1: f64, y1: f64, mut cb: impl FnMut(usize)) {
    let cx0 = math::max(0.0, math::floor(x0 / CELL));
    let cx1 = math::min(g.cols as f64 - 1.0, math::floor(x1 / CELL));
    let cy0 = math::max(0.0, math::floor(y0 / CELL));
    let cy1 = math::min(g.rows as f64 - 1.0, math::floor(y1 / CELL));
    let w = dim.w as usize;
    let mut cy = cy0;
    while cy <= cy1 {
        let mut cx = cx0;
        while cx <= cx1 {
            let c = (cy * g.cols as f64 + cx) as usize;
            for k in g.start[c]..g.start[c + 1] {
                let i = g.idx[k as usize] as usize;
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                    cb(i);
                }
            }
            cx += 1.0;
        }
        cy += 1.0;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropLook {
    pub frame: Frame,
    /** tint (building roofs) */
    pub r: f64,
    pub g: f64,
    pub b: f64,
    /** emissive scale class: 1 = lit windows (scaled by night) */
    pub windows: bool,
}

impl Canon for PropLook {
    fn to_cv(&self) -> CV {
        CV::Obj(vec![("frame".into(), frame_cv(&self.frame)), ("r".into(), CV::Num(self.r)), ("g".into(), CV::Num(self.g)), ("b".into(), CV::Num(self.b)), ("windows".into(), CV::Bool(self.windows))])
    }
    fn from_cv(_: &canon::serde_json::Value) -> canon::Result<Self> {
        Err("PropLook is only written".into())
    }
}

fn style_color(style: &str) -> [f64; 3] {
    if let Some(c) = ROOF_COLORS.iter().find(|(k, _)| *k == style).map(|(_, c)| *c) {
        return c;
    }
    let h = str_hash(style);
    ROOF_FALLBACK[(f64::from(h).abs() % ROOF_FALLBACK.len() as f64) as usize]
}

/// sprite for the prop on tile i (null if the sheet has none)
pub fn prop_look(dim: &Dimension, g: &PropGrid, i: usize, sheet: &dyn FrameSet, seed: f64) -> Option<PropLook> {
    let (d, w) = (dim.deco[i], dim.w as usize);
    let (x, y) = (i % w, i / w);
    if is_building(d) {
        let house = |j: usize| g.house_of.get(&j).copied().unwrap_or(-1.0);
        let is_h = |xx: i64, yy: i64| {
            xx >= 0 && yy >= 0 && xx < w as i64 && yy < dim.h as i64 && is_building(dim.deco[yy as usize * w + xx as usize]) && house(yy as usize * w + xx as usize) == house(i)
        };
        let (xi, yi) = (x as i64, y as i64);
        let mask = (if is_h(xi, yi - 1) { 1 } else { 0 }) | (if is_h(xi + 1, yi) { 2 } else { 0 }) | (if is_h(xi, yi + 1) { 4 } else { 0 }) | (if is_h(xi - 1, yi) { 8 } else { 0 });
        let hi = house(i);
        let st = if hi >= 0.0 { dim.structures.as_ref().and_then(|s| s.get(hi as usize)) } else { None };
        let style = st.map_or("timber-red", |s| s.style.as_str());
        let wall = if style.contains("stone") || style.contains("marble") { "stone" } else { "plaster" };
        let floors = math::max(1.0, math::min(2.0, st.map_or(1.0, |s| f64::from(s.floors))));
        let f = *sheet.get(&format!("hp:{wall}:{}:{mask}", jsnum::to_js_string(floors)))?.first()?;
        let c = style_color(style);
        return Some(PropLook { frame: f, r: c[0], g: c[1], b: c[2], windows: true });
    }
    let under = dim.kind == DimKind::Underworld || dim.kind == DimKind::Interior;
    let key = prop_key(d, dim.ground[i], under);
    let list = sheet.get(&key)?;
    let n = list.len() as f64;
    let v = math::min(n - 1.0, math::floor(hash2(x as f64, y as f64, seed + f64::from(d) * 7.0) * n));
    Some(PropLook { frame: list[v as usize], r: 1.0, g: 1.0, b: 1.0, windows: false })
}
