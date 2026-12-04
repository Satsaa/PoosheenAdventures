//! The depth view over the map (the Depth button): [`render::depth`] drawn over the terrain, with a
//! scale of its levels and the height under the pointer. Built once per dimension, when first shown.
//!
//! On a dimension with native terrain (`Dimension::terrain_tiles`) the depth is that terrain's own
//! heights, and the Regions and Rivers buttons inspect it as the terrain playground does: each tile
//! baked in that view (region colours with their boundaries, or water over land shaded by height),
//! with a legend of what the map holds and what is under the pointer. Dimensions without native
//! terrain have neither: the buttons are disabled there.

use crate::map_state::St;
use crate::map_view::Inner;
use pcore::types::{Dimension, RegionInfo};
use pterrain::art::{is_water, material_color, material_name, Layer, View, BLEND_OFF};
use render::depth::{depth_of, depth_rgba, ramp, Depth, LIFT_PX};
use std::rc::Rc;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, Element, HtmlCanvasElement, ImageData};

/// `shape::KIND` of a [`Depth`] tile
const GROUND: u8 = 0;
const LIQUID: u8 = 2;
/// the inspection buttons, in the tool group after Depth
const BUTTONS: [(View, &str, &str, &str); 2] = [
    (View::Regions, "btnRegions", "Regions", "Native terrain by region: each region in its biome's colour, its boundary drawn, water by kind"),
    (View::Rivers, "btnRivers", "Rivers", "Native terrain's water by kind (rivers, falls, rapids, ponds, ocean) over land shaded by height"),
];
const NO_NATIVE: &str = "Only for maps with native terrain";

/// sample counts per tile: eight on rooms and caves, four on the big maps
fn depth_ppt(d: &Dimension) -> usize {
    if d.w * d.h <= 40_000 {
        8
    } else {
        4
    }
}

/// The native terrain's heights as a [`Depth`]: each sample is the ground's level there (a wall
/// rising from the level below to its own), water tiles are liquid.
pub(crate) fn native_depth(layer: &Layer, ppt: usize) -> Depth {
    let (tw, th) = (layer.w(), layer.h());
    let (w, h) = (tw * ppt, th * ppt);
    let kind: Vec<u8> = (0..tw * th).map(|i| if is_water(layer.material(i)) { LIQUID } else { GROUND }).collect();
    let mut lift = vec![0f32; w * h];
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for ty in 0..th {
        for tx in 0..tw {
            for v in 0..ppt {
                for u in 0..ppt {
                    let l = layer.height_at(ty * tw + tx, (u as f64 + 0.5) / ppt as f64, (v as f64 + 0.5) / ppt as f64) * LIFT_PX;
                    lift[(ty * ppt + v) * w + tx * ppt + u] = l as f32;
                    lo = lo.min(l);
                    hi = hi.max(l);
                }
            }
        }
    }
    if !lo.is_finite() {
        (lo, hi) = (0.0, LIFT_PX);
    }
    if hi - lo < LIFT_PX {
        hi = lo + LIFT_PX;
    }
    Depth { w, h, ppt, lift, kind, lo, hi }
}

/// The whole map in `view`, `size` px a tile, RGBA row by row; each distinct tile is baked once.
pub(crate) fn inspect_rgba(layer: &Layer, view: View, size: usize) -> Vec<u8> {
    let (tw, th) = (layer.w(), layer.h());
    let stride = tw * size * 4;
    let mut out = vec![0u8; stride * th * size];
    let mut baked: Vec<Option<Vec<u8>>> = vec![None; layer.recipes()];
    for ty in 0..th {
        for tx in 0..tw {
            let id = layer.tile_id(ty * tw + tx);
            let px = baked[id].get_or_insert_with(|| layer.bake_view(id, size, BLEND_OFF, view));
            for row in 0..size {
                let at = (ty * size + row) * stride + tx * size * 4;
                out[at..at + size * 4].copy_from_slice(&px[row * size * 4..(row + 1) * size * 4]);
            }
        }
    }
    out
}

/// The legend of `view`: the materials the map holds, land then water (Regions), or its water
/// kinds after the land's base shade (Rivers).
pub(crate) fn legend(layer: &Layer, view: View) -> Vec<Key> {
    let mut seen = [false; 256];
    for i in 0..layer.w() * layer.h() {
        seen[layer.material(i) as usize] = true;
    }
    let land = (0..=255u8).filter(|&m| seen[m as usize] && !is_water(m));
    let water = (1..=255u8).filter(|&m| seen[m as usize] && is_water(m));
    match view {
        View::Rivers => std::iter::once(("Land (by height)", [102, 111, 92])).chain(water.map(|m| (material_name(m), material_color(m)))).collect(),
        _ => land.chain(water).map(|m| (material_name(m), material_color(m))).collect(),
    }
}

/// What is at map point (x, y) in `view`: the geography's region and the biome, or the water
/// (Regions); the material and its height in levels (Rivers).
///
/// Regions names the region as the terrain was made, from the layer: the game merges small regions
/// into one playable zone and renames some (a city), so its owners would hide the boundaries this
/// view shows. Only a layer without the geography's names falls back to the dimension's `region`
/// (each tile's game region, -1 none) and `regions`.
pub(crate) fn hover_text(region: &[i16], regions: &[RegionInfo], layer: &Layer, view: View, x: f64, y: f64) -> Option<String> {
    if x < 0.0 || y < 0.0 || x >= layer.w() as f64 || y >= layer.h() as f64 {
        return None;
    }
    let (tx, ty) = (x.floor(), y.floor());
    let i = ty as usize * layer.w() + tx as usize;
    let m = layer.material(i);
    if view == View::Rivers {
        return Some(format!("{} · level {:.2}", material_name(m), layer.height_at(i, x - tx, y - ty)));
    }
    let what = material_name(m);
    let name = match layer.region(i) {
        Some((_, Some(name))) => Some(name.to_string()),
        Some((id, None)) if region.is_empty() => Some(format!("region #{id}")),
        _ => region.get(i).and_then(|&r| usize::try_from(r).ok()).and_then(|r| regions.get(r)).map(|r| r.name.clone()).filter(|n| !n.is_empty()),
    };
    Some(match name {
        // a water body is named by its kind; say what this tile of it is when that differs
        Some(name) if name == what => name,
        Some(name) => format!("{name} · {what}"),
        None if is_water(m) => what.to_string(),
        None => format!("{what} · no region"),
    })
}

fn decode_layer(d: &Dimension) -> Result<Layer, String> {
    let bytes = d.terrain_tiles.as_ref().ok_or_else(|| NO_NATIVE.to_string())?;
    let layer = Layer::decode(bytes)?;
    if (layer.w(), layer.h()) != (d.w, d.h) {
        return Err(format!("terrain layer is {}x{}, the map {}x{}", layer.w(), layer.h(), d.w, d.h));
    }
    Ok(layer)
}

/// a legend entry: the name and its colour
type Key = (&'static str, [u8; 3]);

/// One dimension's native terrain, decoded once, and its inspection images, baked when first shown.
pub(crate) struct Native {
    /// (the world, the dimension's index)
    key: (usize, usize),
    /// the terrain, or why there is none (None: not decoded yet, as nothing has shown it)
    layer: Option<Result<Rc<Layer>, String>>,
    images: Vec<(View, HtmlCanvasElement, Vec<Key>)>,
    /// tiles of the current view baked at the texture resolution, for close zoom
    detail: Detail,
}

/// Inspection tiles at the selected texture resolution, by recipe, least recently drawn dropped
/// first beyond [`DETAIL_BYTES`]. Only tiles in view are baked, a few each frame.
#[derive(Default)]
struct Detail {
    /// (the view, px a tile) the tiles are baked for
    key: Option<(View, usize)>,
    tiles: std::collections::HashMap<usize, (HtmlCanvasElement, u64)>,
    frame: u64,
}

/// the detail tiles' memory bound, in RGBA bytes
const DETAIL_BYTES: usize = 64 << 20;
/// time each frame may spend baking detail tiles, in ms
const DETAIL_MS: f64 = 4.0;
/// beyond this many tiles in view, the overview image is all that is drawn
const DETAIL_CELLS: usize = 6000;

impl Detail {
    /// Draws the cells in `area` whose tiles are baked, baking missing ones for a few ms first.
    fn draw(&mut self, ctx: &CanvasRenderingContext2d, layer: &Layer, view: View, px: usize, area: (usize, usize, usize, usize)) {
        if self.key != Some((view, px)) {
            *self = Detail { key: Some((view, px)), ..Detail::default() };
        }
        self.frame += 1;
        let (x0, y0, x1, y1) = area;
        let t0 = pcore::env::perf_now();
        for y in y0..y1 {
            for x in x0..x1 {
                let id = layer.tile_id(y * layer.w() + x);
                if !self.tiles.contains_key(&id) {
                    if pcore::env::perf_now() - t0 > DETAIL_MS {
                        continue;
                    }
                    let Some(c) = canvas_of(&layer.bake_view(id, px, BLEND_OFF, view), px, px) else { continue };
                    self.tiles.insert(id, (c, self.frame));
                }
                let Some((c, stamp)) = self.tiles.get_mut(&id) else { continue };
                *stamp = self.frame;
                let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(c, x as f64, y as f64, 1.0, 1.0);
            }
        }
        let stamps: Vec<(usize, u64)> = self.tiles.iter().map(|(&id, (_, s))| (id, *s)).collect();
        for id in evict(&stamps, px * px * 4, self.frame) {
            self.tiles.remove(&id);
        }
    }
}

/// The whole-map inspection image's px a tile: sixteen on the usual maps, eight on the biggest.
fn overview_px(layer: &Layer) -> usize {
    if layer.w() * layer.h() <= 30_000 {
        16
    } else {
        8
    }
}

/// The px a tile to bake visible inspection tiles at: the texture resolution (16, 32, 64 or 128),
/// once the view is zoomed in so far that the overview image's texels are magnified and at least
/// half the resolution reaches the screen. None: the overview image is enough.
pub(crate) fn detail_px(resolution: f64, overview: usize, device_px_per_tile: f64) -> Option<usize> {
    let res = [16, 32, 64, 128].into_iter().rev().find(|&r| resolution >= r as f64).unwrap_or(16);
    (res > overview && device_px_per_tile > (overview as f64).max(res as f64 / 2.0)).then_some(res)
}

/// The tiles in view, clamped to the map: (x0, y0, x1, y1), end exclusive.
pub(crate) fn visible_tiles(view: (f64, f64, f64, f64), w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (l, t, r, b) = view;
    let clamp = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
    (clamp(l.floor(), w), clamp(t.floor(), h), clamp(r.ceil(), w), clamp(b.ceil(), h))
}

/// The recipes to drop so that `count` tiles of `bytes` each fit in [`DETAIL_BYTES`]: those drawn
/// longest ago, never one drawn in frame `now`.
pub(crate) fn evict(stamps: &[(usize, u64)], bytes: usize, now: u64) -> Vec<usize> {
    let keep = DETAIL_BYTES / bytes.max(1);
    if stamps.len() <= keep {
        return Vec::new();
    }
    let mut old: Vec<_> = stamps.iter().filter(|s| s.1 != now).copied().collect();
    old.sort_by_key(|s| s.1);
    old.into_iter().take(stamps.len() - keep).map(|s| s.0).collect()
}

pub(crate) fn canvas_of(rgba: &[u8], w: usize, h: usize) -> Option<HtmlCanvasElement> {
    let canvas: HtmlCanvasElement = crate::dom::doc().create_element("canvas").ok()?.unchecked_into();
    canvas.set_width(w as u32);
    canvas.set_height(h as u32);
    let c2: CanvasRenderingContext2d = canvas.get_context("2d").ok().flatten()?.unchecked_into();
    let img = ImageData::new_with_u8_clamped_array_and_sh(Clamped(rgba), w as u32, h as u32).ok()?;
    c2.put_image_data(&img, 0.0, 0.0).ok()?;
    Some(canvas)
}

fn buttons() -> impl Iterator<Item = (View, Element)> {
    let doc = crate::dom::doc();
    BUTTONS.into_iter().filter_map(move |(v, id, ..)| Some((v, doc.get_element_by_id(id)?)))
}

/// Adds the Regions and Rivers buttons after Depth (the page is shared with the JS app, which has
/// no native terrain). Disabled until a dimension with native terrain is shown.
pub(crate) fn add_inspect_buttons() {
    let doc = crate::dom::doc();
    let Some(mut after) = doc.get_element_by_id("btnDepth") else { return };
    for (_, id, label, title) in BUTTONS {
        if doc.get_element_by_id(id).is_some() {
            continue;
        }
        let Ok(b) = doc.create_element("button") else { return };
        for (k, v) in [
            ("type", "button"),
            ("class", "btn small toggle"),
            ("id", id),
            ("aria-pressed", "false"),
            ("disabled", ""),
            ("title", NO_NATIVE),
            ("data-title", title),
        ] {
            let _ = b.set_attribute(k, v);
        }
        b.set_text_content(Some(label));
        let _ = after.after_with_node_1(&b);
        after = b;
    }
}

/// Shows which inspection view is on; one being on turns the Depth button off.
pub(crate) fn press_inspect(view: Option<View>) {
    if view.is_some() {
        if let Some(b) = crate::dom::doc().get_element_by_id("btnDepth") {
            let _ = b.set_attribute("aria-pressed", "false");
        }
    }
    for (v, b) in buttons() {
        let _ = b.set_attribute("aria-pressed", if Some(v) == view { "true" } else { "false" });
    }
}

/// Enables the buttons when the dimension has native terrain, else says why not.
fn enable_inspect(why_not: Option<&str>) {
    for (_, b) in buttons() {
        match why_not {
            None => {
                let _ = b.remove_attribute("disabled");
                let _ = b.set_attribute("title", &b.get_attribute("data-title").unwrap_or_default());
            }
            Some(why) => {
                let _ = b.set_attribute("disabled", "");
                let _ = b.set_attribute("title", why);
            }
        }
    }
}

impl St {
    /// The current dimension's native terrain. The inspection buttons follow the dimension every
    /// frame, but the layer is decoded (once per dimension) only when `decode`: when Depth or an
    /// inspection view shows it, not on every world and dimension the page passes through.
    fn native_layer(&mut self, decode: bool) -> Option<Rc<Layer>> {
        let (world, di) = (self.world.clone()?, self.dim?);
        let key = (Rc::as_ptr(&world) as usize, di);
        if self.native.as_ref().map(|n| n.key) != Some(key) {
            enable_inspect(if world.dims[di].terrain_tiles.is_some() { None } else { Some(NO_NATIVE) });
            self.native = Some(Native { key, layer: None, images: Vec::new(), detail: Detail::default() });
        }
        let native = self.native.as_mut()?;
        if decode && native.layer.is_none() {
            let layer = decode_layer(&world.dims[di]).map(Rc::new);
            if let Err(e) = &layer {
                if world.dims[di].terrain_tiles.is_some() {
                    enable_inspect(Some(e));
                    web_sys::console::warn_1(&e.into());
                }
            }
            native.layer = Some(layer);
        }
        native.layer.as_ref()?.as_ref().ok().cloned()
    }
}

/// the depth image of one dimension of one world
pub(crate) struct DepthView {
    /// (the world, the dimension's index)
    key: (usize, usize),
    canvas: HtmlCanvasElement,
    data: Depth,
}

fn build(d: &Dimension, native: Option<&Layer>, key: (usize, usize)) -> Option<DepthView> {
    let ppt = depth_ppt(d);
    // native terrain is drawn flat, so its own heights are the ones to show
    let data = match native {
        Some(layer) => native_depth(layer, ppt),
        None => depth_of(d, ppt),
    };
    let canvas = canvas_of(&depth_rgba(&data), data.w, data.h)?;
    Some(DepthView { key, canvas, data })
}

impl Inner {
    pub(crate) fn draw_depth(&self, st: &mut St) {
        let native = st.native_layer(st.depth_on || st.inspect.is_some());
        self.draw_inspect(st, native.as_deref());
        if !st.depth_on {
            return;
        }
        let (Some(world), Some(di)) = (st.world.clone(), st.dim) else { return };
        let key = (Rc::as_ptr(&world) as usize, di);
        if st.depth.as_ref().map(|v| v.key) != Some(key) {
            st.depth = build(&world.dims[di], native.as_deref(), key);
        }
        let Some(v) = st.depth.as_ref() else { return };
        let d = &world.dims[di];
        let (dpr, cam, w, hh, s) = (st.dpr, st.cam, st.w, st.hh, st.cam.s);
        let ctx = &self.ctx;
        ctx.save();
        let _ = ctx.set_transform(dpr * s, 0.0, 0.0, dpr * s, dpr * (w / 2.0 - cam.x * s), dpr * (hh / 2.0 - cam.y * s));
        ctx.set_image_smoothing_enabled(false);
        let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&v.canvas, 0.0, 0.0, d.w as f64, d.h as f64);
        ctx.restore();
        // the scale: the map's range of heights, in levels, and the height under the pointer
        let (lo, hi) = (v.data.lo / LIFT_PX, v.data.hi / LIFT_PX);
        let here = st.mouse.and_then(|(mx, my)| {
            let (x, y) = st.to_world(mx, my);
            v.data.at(x, y)
        });
        let (bx, by, bw, bh) = (12.0, hh - 46.0, 200.0, 10.0);
        ctx.save();
        let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        ctx.set_fill_style_str("rgba(10,10,18,0.78)");
        ctx.fill_rect(bx - 8.0, by - 22.0, bw + 16.0, bh + 42.0);
        let steps = 50;
        for k in 0..steps {
            let c = ramp(f64::from(k) / f64::from(steps - 1));
            ctx.set_fill_style_str(&format!("rgb({},{},{})", c[0] as u8, c[1] as u8, c[2] as u8));
            ctx.fill_rect(bx + bw * f64::from(k) / f64::from(steps), by, bw / f64::from(steps) + 0.5, bh);
        }
        // a tick on every whole level
        ctx.set_fill_style_str("rgba(0,0,0,0.8)");
        let mut l = lo.ceil();
        while l <= hi {
            ctx.fill_rect(bx + bw * (l - lo) / (hi - lo) - 0.5, by, 1.0, bh);
            l += 1.0;
        }
        ctx.set_font("500 11px system-ui, sans-serif");
        ctx.set_fill_style_str("#e6e3f0");
        ctx.set_text_baseline("alphabetic");
        ctx.set_text_align("left");
        let _ = ctx.fill_text(&format!("level {lo:.1}"), bx, by + bh + 14.0);
        ctx.set_text_align("right");
        let _ = ctx.fill_text(&format!("{hi:.1}"), bx + bw, by + bh + 14.0);
        ctx.set_text_align("left");
        let label = match here {
            Some(px) => {
                let t = ((px / LIFT_PX - lo) / (hi - lo)).clamp(0.0, 1.0);
                ctx.fill_rect(bx + bw * t - 1.0, by - 3.0, 2.0, bh + 6.0);
                format!("Depth · here: level {:.2} ({px:.1} px)", px / LIFT_PX)
            }
            None => "Depth · a line on every whole level".to_string(),
        };
        let _ = ctx.fill_text(&label, bx, by - 8.0);
        ctx.restore();
    }
}

impl Inner {
    /// The Regions or Rivers view of native terrain, with its legend and what is under the pointer.
    fn draw_inspect(&self, st: &mut St, layer: Option<&Layer>) {
        let (Some(view), Some(layer), Some(world), Some(di)) = (st.inspect, layer, st.world.clone(), st.dim) else { return };
        let Some(native) = st.native.as_mut() else { return };
        if !native.images.iter().any(|(v, ..)| *v == view) {
            let size = overview_px(layer);
            let Some(canvas) = canvas_of(&inspect_rgba(layer, view, size), layer.w() * size, layer.h() * size) else { return };
            native.images.push((view, canvas, legend(layer, view)));
        }
        let Some((_, canvas, keys)) = native.images.iter().find(|(v, ..)| *v == view).map(|(v, c, k)| (*v, c.clone(), k.clone())) else { return };
        let d = &world.dims[di];
        let (dpr, cam, w, hh, s) = (st.dpr, st.cam, st.w, st.hh, st.cam.s);
        let ctx = &self.ctx;
        ctx.save();
        let _ = ctx.set_transform(dpr * s, 0.0, 0.0, dpr * s, dpr * (w / 2.0 - cam.x * s), dpr * (hh / 2.0 - cam.y * s));
        ctx.set_image_smoothing_enabled(false);
        let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&canvas, 0.0, 0.0, d.w as f64, d.h as f64);
        // zoomed in: the tiles in view at the texture resolution, over the overview until baked
        if let Some(px) = detail_px(st.g.sprite_resolution, overview_px(layer), s * dpr) {
            let (l, t) = st.to_world(0.0, 0.0);
            let (r, b) = st.to_world(w, hh);
            let (x0, y0, x1, y1) = visible_tiles((l, t, r, b), layer.w(), layer.h());
            if (x1 - x0) * (y1 - y0) <= DETAIL_CELLS {
                if let Some(native) = st.native.as_mut() {
                    native.detail.draw(ctx, layer, view, px, (x0, y0, x1, y1));
                }
            }
        }
        ctx.restore();
        // the legend, where the depth scale goes (the two are never shown together)
        let here = st.mouse.and_then(|(mx, my)| {
            let (x, y) = st.to_world(mx, my);
            hover_text(&d.region, &d.regions, layer, view, x, y)
        });
        let title = format!("{} · {}", if view == View::Rivers { "Rivers" } else { "Regions" }, here.as_deref().unwrap_or("point at the map"));
        ctx.save();
        let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        ctx.set_font("500 11px system-ui, sans-serif");
        ctx.set_text_baseline("middle");
        ctx.set_text_align("left");
        let width = (w - 24.0).clamp(160.0, 460.0);
        let mut rows = vec![Vec::new()];
        let mut x = 0.0;
        for &(name, rgb) in &keys {
            let tw = 16.0 + ctx.measure_text(name).map(|m| m.width()).unwrap_or(60.0) + 12.0;
            if x > 0.0 && x + tw > width {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().expect("a row").push((x, name, rgb));
            x += tw;
        }
        let (bx, row_h) = (12.0, 16.0);
        let bottom = hh - 14.0;
        let top = bottom - 20.0 - rows.len() as f64 * row_h;
        ctx.set_fill_style_str("rgba(10,10,18,0.78)");
        ctx.fill_rect(bx - 8.0, top - 6.0, width + 16.0, bottom - top + 10.0);
        ctx.set_fill_style_str("#e6e3f0");
        let _ = ctx.fill_text(&title, bx, top + 6.0);
        for (r, row) in rows.iter().enumerate() {
            let y = top + 24.0 + r as f64 * row_h;
            for &(x, name, [cr, cg, cb]) in row {
                ctx.set_fill_style_str(&format!("rgb({cr},{cg},{cb})"));
                ctx.fill_rect(bx + x, y - 5.0, 11.0, 11.0);
                ctx.set_fill_style_str("#e6e3f0");
                let _ = ctx.fill_text(name, bx + x + 16.0, y);
            }
        }
        ctx.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pterrain::art::LAND_START;

    /// a tiny native map: an island of plains with a forest rise in the sea
    fn layer() -> Layer {
        let (w, h) = (6, 5);
        let s = pterrain::Scene { w, h, contours: Vec::new(), local_terraces: false };
        let tiles = pterrain::geometry::compile(&s);
        let water: Vec<u8> = (0..w * h).map(|i| if i % w == 0 { 1 } else { 0 }).collect();
        let biome: Vec<u8> = (0..w * h).map(|i| if i % w > 3 { 1 } else { 0 }).collect();
        // geography regions: 0 the plains, 1 the forest, 2 the sea
        let regions: Vec<usize> = (0..w * h).map(|i| if i % w == 0 { 2 } else { usize::from(i % w > 3) }).collect();
        Layer::new(w, h, tiles, &water, &vec![-1; w * h], &vec![0; w * h], &biome, &regions)
    }

    #[test]
    fn detail_follows_the_texture_resolution_when_zoomed_in() {
        // the overview image suffices until its texels are magnified
        assert_eq!(detail_px(64.0, 16, 12.0), None);
        assert_eq!(detail_px(64.0, 16, 30.0), None);
        assert_eq!(detail_px(64.0, 16, 40.0), Some(64));
        assert_eq!(detail_px(128.0, 8, 65.0), Some(128));
        assert_eq!(detail_px(32.0, 16, 17.0), Some(32));
        // at 16 px the overview image is the texture resolution already; at 8 (big maps) it is not
        assert_eq!(detail_px(16.0, 16, 200.0), None);
        assert_eq!(detail_px(16.0, 8, 9.0), Some(16));
        assert_eq!(visible_tiles((-2.5, 3.2, 10.1, 99.0), 6, 40), (0, 3, 6, 40));
    }

    #[test]
    fn detail_cache_drops_the_least_recently_drawn() {
        let tile = 128 * 128 * 4;
        let keep = DETAIL_BYTES / tile;
        let stamps: Vec<(usize, u64)> = (0..keep + 3).map(|id| (id, id as u64 % 7)).collect();
        let gone = evict(&stamps, tile, 6);
        assert_eq!(gone.len(), 3);
        assert!(gone.iter().all(|&id| (id as u64).is_multiple_of(7)));
        assert!(evict(&stamps[..keep], tile, 6).is_empty());
        // tiles drawn this frame stay, even past the bound
        assert!(evict(&(0..keep + 3).map(|id| (id, 9)).collect::<Vec<_>>(), tile, 9).is_empty());
    }

    #[test]
    fn native_depth_samples_every_tile() {
        let l = layer();
        let d = native_depth(&l, 4);
        assert_eq!((d.w, d.h, d.ppt), (24, 20, 4));
        assert_eq!(d.kind.iter().filter(|&&k| k == LIQUID).count(), 5);
        assert!(d.hi - d.lo >= LIFT_PX);
        assert!(depth_rgba(&d).chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn legends_list_what_the_map_holds() {
        let l = layer();
        let names: Vec<_> = legend(&l, View::Regions).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Plains", "Forest", "Ocean"]);
        let names: Vec<_> = legend(&l, View::Rivers).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Land (by height)", "Ocean"]);
        assert_eq!(legend(&l, View::Regions)[0].1, material_color(LAND_START));
    }

    #[test]
    fn inspection_images_tile_the_map() {
        let l = layer();
        for view in [View::Regions, View::Rivers] {
            let img = inspect_rgba(&l, view, 8);
            assert_eq!(img.len(), 6 * 8 * 5 * 8 * 4);
            // the tile at (2, 3) is its baked texture
            let tile = l.bake_view(l.tile_id(3 * 6 + 2), 8, BLEND_OFF, view);
            for row in 0..8 {
                let at = (3 * 8 + row) * 6 * 8 * 4 + 2 * 8 * 4;
                assert_eq!(&img[at..at + 32], &tile[row * 32..(row + 1) * 32]);
            }
        }
    }

    fn town(name: &str) -> RegionInfo {
        RegionInfo { id: "r0".into(), name: name.into(), biome: "plains".into(), elev: 0.0, x: 0.0, y: 0.0, color: String::new() }
    }

    /// Two named physical regions with one playable owner (a town that took its own name): the
    /// hover names each as the geography made it, after the layer went through the worker.
    #[test]
    fn hover_names_the_geography_not_the_playable_owner() {
        let mut l = layer();
        l.name_regions(vec!["Mossy Vale".into(), "Old Pines".into(), "Ocean".into()]);
        let recipes = l.recipes();
        l.prepare_overview();
        let l = Layer::decode(&l.encode()).unwrap();
        assert_eq!(l.recipes(), recipes);
        let (region, regions) = (vec![0i16; 30], vec![town("Kettle Town")]);
        let at = |x, y| hover_text(&region, &regions, &l, View::Regions, x, y);
        assert_eq!(at(2.5, 1.5).as_deref(), Some("Mossy Vale · Plains"));
        assert_eq!(at(4.5, 1.5).as_deref(), Some("Old Pines · Forest"));
        assert_eq!(at(0.5, 1.5).as_deref(), Some("Ocean"));
        assert_eq!(hover_text(&region, &regions, &l, View::Rivers, 2.5, 1.5).as_deref(), Some("Plains · level 0.00"));
        assert_eq!(hover_text(&region, &regions, &l, View::Rivers, 6.5, 1.5), None);
    }

    /// A layer without the geography's names falls back to the dimension's regions.
    #[test]
    fn hover_falls_back_to_the_game_regions_on_older_layers() {
        let mut l = layer();
        l.clear_regions();
        let l = Layer::decode(&l.encode()).unwrap();
        let (region, regions) = (vec![0i16; 30], vec![town("Kettle Town")]);
        assert_eq!(hover_text(&region, &regions, &l, View::Regions, 2.5, 1.5).as_deref(), Some("Kettle Town · Plains"));
        assert_eq!(hover_text(&region, &regions, &l, View::Regions, 0.5, 1.5).as_deref(), Some("Kettle Town · Ocean"));
        assert_eq!(hover_text(&[-1; 30], &regions, &l, View::Regions, 4.5, 1.5).as_deref(), Some("Forest · no region"));
        assert_eq!(hover_text(&[-1; 30], &regions, &l, View::Regions, 0.5, 1.5).as_deref(), Some("Ocean"));
        // ids without names, and no game regions: the geography's number
        assert_eq!(hover_text(&[], &[], &layer(), View::Regions, 4.5, 1.5).as_deref(), Some("region #1 · Forest"));
    }
}
