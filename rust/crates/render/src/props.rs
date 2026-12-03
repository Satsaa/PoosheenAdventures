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
use content::{is_building, is_standing, prop_key, D, T};
use indexmap::IndexMap;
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
    /** per building tile: structure index; the dump lists them in the order they were set */
    pub house_of: IndexMap<usize, usize>,
}

impl Canon for PropGrid {
    fn to_cv(&self) -> CV {
        let house = CV::Map(self.house_of.iter().map(|(&k, &v)| (CV::Num(k as f64), CV::Num(v as f64))).collect());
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
    let (w, h) = (dim.w, dim.h);
    let (deco, ground) = (&dim.deco, &dim.ground);
    let cell = CELL as usize;
    let (cols, rows) = ((dim.w as f64 / CELL).ceil() as usize, (dim.h as f64 / CELL).ceil() as usize);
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
    let mut house_of = IndexMap::new();
    for (k, s) in dim.structures.iter().flatten().enumerate() {
        for &t in &s.tiles {
            house_of.insert(t, k);
        }
    }
    PropGrid { cols, rows, start, idx, count: total, house_of }
}

/// call cb(tileIndex) for every prop in the tile rect (inclusive bounds)
pub fn for_props(g: &PropGrid, dim: &Dimension, x0: f64, y0: f64, x1: f64, y1: f64, mut cb: impl FnMut(usize)) {
    let cx0 = (x0 / CELL).floor().max(0.0);
    let cx1 = (g.cols as f64 - 1.0).min((x1 / CELL).floor());
    let cy0 = (y0 / CELL).floor().max(0.0);
    let cy1 = (g.rows as f64 - 1.0).min((y1 / CELL).floor());
    let w = dim.w;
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
    let (d, w) = (dim.deco[i], dim.w);
    let (x, y) = (i % w, i / w);
    if is_building(d) {
        let house = |j: usize| g.house_of.get(&j).copied();
        let is_h = |xx: i64, yy: i64| {
            xx >= 0 && yy >= 0 && xx < w as i64 && yy < dim.h as i64 && is_building(dim.deco[yy as usize * w + xx as usize]) && house(yy as usize * w + xx as usize) == house(i)
        };
        let (xi, yi) = (x as i64, y as i64);
        let mask = (if is_h(xi, yi - 1) { 1 } else { 0 }) | (if is_h(xi + 1, yi) { 2 } else { 0 }) | (if is_h(xi, yi + 1) { 4 } else { 0 }) | (if is_h(xi - 1, yi) { 8 } else { 0 });
        let st = house(i).and_then(|k| dim.structures.as_ref()?.get(k));
        let style = st.map_or("timber-red", |s| s.style.as_str());
        let wall = if style.contains("stone") || style.contains("marble") { "stone" } else { "plaster" };
        let floors = st.map_or(1.0, |s| f64::from(s.floors)).clamp(1.0, 2.0);
        let f = *sheet.get(&format!("hp:{wall}:{}:{mask}", floors))?.first()?;
        let c = style_color(style);
        return Some(PropLook { frame: f, r: c[0], g: c[1], b: c[2], windows: true });
    }
    let under = dim.kind == DimKind::Underworld || dim.kind == DimKind::Interior;
    let key = if d == D::GATEHOUSE {
        let start = x == 0 || dim.deco[i - 1] != D::GATEHOUSE;
        let end = x + 1 == w || dim.deco[i + 1] != D::GATEHOUSE;
        format!("castle:gate:{}", u8::from(start) | (u8::from(end) << 1))
    } else {
        prop_key(d, dim.ground[i], under)
    };
    let list = sheet.get(&key)?;
    let n = list.len() as f64;
    let v = (n - 1.0).min((hash2(x as f64, y as f64, seed + f64::from(d) * 7.0) * n).floor());
    Some(PropLook { frame: list[v as usize], r: 1.0, g: 1.0, b: 1.0, windows: false })
}
