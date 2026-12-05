//! Port of `demo/src/main.ts`, the page wiring: seed bar, map stage, sphere scrubber, info card,
//! side panels. The controls and the time of day are in `app_controls.rs`, asking for a world and
//! putting it up in `app_generate.rs`.

use crate::dom::{self, by_id, doc};
use crate::gen_status::GenStatus;
use crate::json::{settings_json, stringify};
use crate::map_state::MapState;
use crate::map_view::{create_map_view, MapView};
use crate::ui::panels::{create_panels, Panels};
use crate::ui::shared::Sel;
use crate::ui::tab::{PanelCallbacks, Progress};
use canon::serde_json::Value;
use pcore::req::fmt_req;
use pcore::settings::{normalize_settings, GenSettings};
use pcore::types::{DimKind, MapObject, Req, World};
use pcore::view::{state_at, WorldState};
use render::graphics::{graphics_json, normalize_graphics, GraphicsSettings};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlCanvasElement, HtmlElement, HtmlInputElement};

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

pub(crate) fn el(id: &str) -> HtmlElement {
    by_id(id)
}

// settings are a per-viewer convenience: remembered in this browser only
const STORE: &str = "poosheen-worldgen-settings";
const GFX: &str = "poosheen-worldgen-graphics";

fn load_settings() -> GenSettings {
    normalize_settings(dom::store_get(STORE).as_deref().or(Some("null")).and_then(crate::json::parse).as_ref())
}
fn load_graphics() -> GraphicsSettings {
    normalize_graphics(dom::store_get(GFX).as_deref().or(Some("null")).and_then(crate::json::parse).as_ref())
}

pub struct App {
    pub(crate) me: Weak<App>,
    pub(crate) world: RefCell<Option<Rc<World>>>,
    pub(crate) state: RefCell<Option<Rc<WorldState>>>,
    pub(crate) dim_id: RefCell<String>,
    pub(crate) fog: Cell<bool>,
    pub(crate) timer: Cell<i32>,
    pub(crate) regen_timer: Cell<i32>,
    /// the seed of the latest world asked for (the world on screen may still be an older one)
    pub(crate) asked_seed: RefCell<String>,
    /// the latest generation asked for: an older one's world is not put up
    pub(crate) asked: Cell<u64>,
    /// the progress bar over the map and the status chip
    pub(crate) status: Rc<GenStatus>,
    pub(crate) settings: RefCell<GenSettings>,
    pub(crate) graphics: RefCell<GraphicsSettings>,
    pub(crate) hours: Cell<f64>,
    pub(crate) clock: Cell<i32>,
    pub(crate) canvas: HtmlCanvasElement,
    pub(crate) info: HtmlElement,
    pub(crate) sphere: HtmlInputElement,
    pub(crate) map: MapView,
    pub(crate) panels: OnceCell<Panels>,
}

/// the callbacks the panels are given
struct Cb(Weak<App>);

impl PanelCallbacks for Cb {
    fn focus_loc(&self, loc: &str) {
        if let Some(a) = self.0.upgrade().filter(|a| a.has_world()) {
            a.focus_loc(loc);
        }
    }
    fn set_sphere(&self, k: f64) {
        if let Some(a) = self.0.upgrade().filter(|a| a.has_world()) {
            a.set_sphere(k);
        }
    }
    fn run_batch(&self, n: f64, on_progress: Progress, done: Box<dyn FnOnce(Option<String>)>) {
        let Some(a) = self.0.upgrade().filter(|a| a.has_world()) else { return done(Some("There is no world yet.".into())) };
        let seed = a.world().seed.clone();
        let settings = settings_json(&a.settings.borrow());
        crate::app_generate::run_batch(seed, settings, n, on_progress, done);
    }
    fn change_graphics(&self, next: GraphicsSettings) {
        let Some(a) = self.0.upgrade() else { return };
        let g = normalize_graphics(Some(&graphics_json(&next)));
        dom::store_set(GFX, &stringify(&graphics_json(&g), 0));
        *a.graphics.borrow_mut() = g.clone();
        let ahead = crate::bake_ahead::atlas(&[crate::bake_ahead::atlas_scale(render::graphics::gfx(&g).sprite_resolution)]);
        let apply = move || {
            a.map.set_graphics(&g);
            a.panels().set_graphics(&g);
        };
        match ahead {
            // a resolution not baked yet: its terrain atlas is baked in the workers, and the page
            // holds still meanwhile, as it does while the renderer bakes it itself (see hold.rs)
            Some(p) => {
                crate::hold::begin();
                crate::bake_ahead::then(
                    &p,
                    move |_| {
                        apply();
                        crate::hold::end();
                    },
                    || {},
                );
            }
            None => apply(),
        }
    }
    fn change_settings(&self, next: Value) {
        let Some(a) = self.0.upgrade() else { return };
        let s = normalize_settings(Some(&next));
        dom::store_set(STORE, &stringify(&settings_json(&s), 0));
        *a.settings.borrow_mut() = s;
        // small worlds regenerate on every tick; when the last one was slow, wait for the slider to settle
        dom::clear_timeout(a.regen_timer.get());
        let seed = a.asked_seed.borrow().clone();
        if a.world.borrow().as_ref().is_some_and(|w| w.stats.ms < 120.0) {
            a.generate(&seed, true);
        } else {
            // what is being generated is for settings that are no longer asked for: it ends now
            a.asked.set(a.asked.get() + 1);
            crate::gen_worker::stop();
            crate::gen_worker::wait();
            a.status.begin();
            a.panels().generation_started();
            let me = a.me.clone();
            a.regen_timer.set(dom::set_timeout(220.0, move || {
                if let Some(a) = me.upgrade() {
                    a.regen_timer.set(0);
                    a.generate(&seed, true);
                }
            }));
        }
    }
}

impl App {
    pub(crate) fn world(&self) -> Rc<World> {
        self.world.borrow().clone().expect("world")
    }
    /// a world is up (not so while the page's first one is still being generated)
    pub(crate) fn has_world(&self) -> bool {
        self.world.borrow().is_some()
    }
    pub(crate) fn state(&self) -> Rc<WorldState> {
        self.state.borrow().clone().expect("state")
    }
    pub(crate) fn panels(&self) -> &Panels {
        self.panels.get().expect("panels")
    }

    // ------------------------------------------------------------------ world & dimension
    /// Tabs for the stacked worlds; inside a building with several floors, one more tab per floor.
    pub(crate) fn build_dim_tabs(&self, group: Option<&str>) {
        let tabs = el("dimTabs");
        dom::set_text(&tabs, "");
        let _ = tabs.dataset().set("group", group.unwrap_or(""));
        let world = self.world();
        let tab = |id: &str, label: &str, title: &str| {
            let b: Element = doc().create_element("button").expect("button");
            let _ = b.set_attribute("type", "button");
            b.unchecked_ref::<web_sys::HtmlButtonElement>().set_type("button");
            let _ = b.set_attribute("role", "tab");
            let _ = b.unchecked_ref::<HtmlElement>().dataset().set("dim", id);
            dom::set_text(&b, label);
            if !title.is_empty() {
                b.unchecked_ref::<HtmlElement>().set_title(title);
            }
            let me = self.me.clone();
            let id = id.to_string();
            dom::listen(&b, "click", move |_| {
                if let Some(a) = me.upgrade() {
                    a.show_dim(&id, None);
                }
            });
            let _ = tabs.append_with_node_1(&b);
        };
        let mut outer: Vec<_> = world.dims.iter().filter(|x| x.kind != DimKind::Interior).collect();
        outer.sort_by_key(|d| std::cmp::Reverse(d.stack.unwrap_or(0)));
        for d in outer {
            tab(&d.id, &d.name, "");
        }
        let Some(group) = group.filter(|g| !g.is_empty()) else { return };
        // upper floors first, like the stacked worlds: 3F, 2F, 1F, B1, B2
        let num = |s: &str| js_sys::Number::from(JsValue::from_str(s)).value_of();
        let level = |f: &str| if let Some(r) = f.strip_prefix('B') { -num(r) } else { num(&f.replacen('F', "", 1)) };
        let mut floors: Vec<_> = world.dims.iter().filter(|x| x.group.as_deref() == Some(group)).collect();
        floors.sort_by(|a, b| (level(b.floor.as_deref().unwrap_or("")) - level(a.floor.as_deref().unwrap_or(""))).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        for d in floors {
            tab(&d.id, d.floor.as_deref().unwrap_or(&d.name), &d.name);
        }
    }

    /// `showDim(id, at)`: at = (x, y, s)
    pub(crate) fn show_dim(&self, id: &str, at: Option<(f64, f64, Option<f64>)>) {
        let world = self.world();
        let Some(dim) = world.dims.iter().find(|d| d.id == id) else { return };
        self.hide_info();
        *self.dim_id.borrow_mut() = id.to_string();
        let tabs = el("dimTabs");
        if tabs.dataset().get("group").unwrap_or_default() != dim.group.as_deref().unwrap_or_default() {
            self.build_dim_tabs(dim.group.as_deref());
        }
        self.map.set_dimension(id);
        if let Some((x, y, s)) = at {
            self.map.focus(x, y, s.or(if dim.kind == DimKind::Interior { None } else { Some(26.0) }));
        }
        for b in dom::query_all(&tabs, "button") {
            let on = b.unchecked_ref::<HtmlElement>().dataset().get("dim").as_deref() == Some(id);
            let _ = b.set_attribute("aria-selected", if on { "true" } else { "false" });
        }
        let back = el("btnBack");
        back.set_hidden(dim.kind != DimKind::Interior);
        dom::set_text(&back, &format!("← Leave {}", dim.name));
    }

    pub(crate) fn focus_loc(&self, loc: &str) {
        let world = self.world();
        let Some(l) = world.graph.locs.iter().find(|x| x.id == loc) else { return };
        self.show_dim(&l.dim, Some((l.x, l.y, None)));
    }

    // ------------------------------------------------------------------ playthrough scrubber
    pub(crate) fn set_sphere(&self, k: f64) {
        let world = self.world();
        let state = Rc::new(state_at(&world, k, self.hours.get()));
        *self.state.borrow_mut() = Some(state.clone());
        self.sphere.set_value(&state.sphere.to_string());
        dom::set_text(&el("sphereLabel"), &format!("Sphere {} of {}", state.sphere, (world.solution.spheres.len() as f64 - 1.0)));
        let names: Vec<String> = state
            .gained
            .iter()
            .map(|it| {
                let d = world.items.get(it);
                format!(
                    "<b style=\"color:{}\">{}</b> {}",
                    esc(d.map_or("", |d| &d.color)),
                    esc(d.map_or("", |d| &d.icon)),
                    esc(d.map_or(it.as_str(), |d| &d.name))
                )
            })
            .collect();
        el("gained").set_inner_html(&if names.is_empty() { "Nothing new to pick up".into() } else { format!("Found: {}", names.join(", ")) });
        self.push_state();
        self.update_moves();
        self.update_room_door();
        self.panels().set_state(state);
        self.summarise();
    }

    pub(crate) fn push_state(&self) {
        let s = self.state();
        self.map.set_state(MapState { reachable: if self.fog.get() { Some(s.reachable.clone()) } else { None }, fresh: s.fresh.clone(), hidden: s.hidden.clone(), done: s.done.clone(), unlit: s.unlit.clone() });
    }

    pub(crate) fn stop(&self) {
        dom::clear_interval(self.timer.get());
        self.timer.set(0);
        dom::set_text(&el("btnPlay"), "▶");
    }

    // ------------------------------------------------------------------ info card (moves: `app_moves`)
    fn update_room_door(&self) {
        use crate::ui::shared::{req_status, Status};
        let Ok(Some(button)) = self.info.query_selector(".go[data-room-edge]") else { return };
        let id = button.get_attribute("data-room-edge").unwrap_or_default();
        let world = self.world();
        let Some(edge) = world.graph.edges.iter().find(|e| e.id == id) else { return };
        let state = self.state();
        let locked = edge.lock.is_some() && !state.done.contains(&format!("g.{id}"));
        // (into a dark chamber anyone may step: without its light they turn back, see `go_through`)
        let into_dark = button.has_attribute("data-dark");
        let enabled = !locked && (into_dark || req_status(&world, &state, &edge.req) == Status::Open);
        button.unchecked_ref::<web_sys::HtmlButtonElement>().set_disabled(!enabled);
    }

    pub(crate) fn show_info(&self, o: &MapObject) {
        let world = self.world();
        let g = &world.graph;
        let mut rows: Vec<(&str, String)> = Vec::new();
        let loc_name = |id: &str| esc(g.locs.iter().find(|l| l.id == id).map_or(id, |l| &l.name));
        let edge = o.edge_id.as_ref().and_then(|id| g.edges.iter().find(|e| &e.id == id));
        let check = o.check_id.as_ref().and_then(|id| g.checks.iter().find(|c| &c.id == id));
        let source = o.source_id.as_ref().and_then(|id| g.sources.iter().find(|s| &s.id == id));
        let npc = o.npc_id.as_ref().and_then(|id| world.npcs.iter().find(|n| &n.id == id));
        let req = edge.map(|e| &e.req).or(check.map(|c| &c.req)).or(source.map(|s| &s.req)).or(o.req.as_ref());
        let sol = &world.solution;
        if let Some(edge) = edge {
            rows.push(("Joins", format!("{} {} {}", loc_name(&edge.a), if edge.one_way == Some(true) { "→" } else { "↔" }, loc_name(&edge.b))));
            if edge.lock.as_deref().is_some_and(|l| !l.is_empty()) {
                rows.push(("Needs", "one small key of this dungeon".into()));
            }
            let ls = |k: &str| sol.loc_sphere.get(k).map_or(0.0, |&s| s as f64);
            rows.push(("Reachable", format!("sphere {}", ls(&edge.a).max(ls(&edge.b)))));
        }
        if let Some(req) = req.filter(|r| **r != Req::None) {
            rows.push(("Needs", esc(&fmt_req(req, &world.items))));
        }
        if let Some(check) = check {
            let it = world.items.get(&check.item).expect("item");
            rows.push(("Gives", format!("<b style=\"color:{}\">{}</b> {}", esc(&it.color), esc(&it.icon), esc(&it.name))));
            rows.push(("Collected", format!("sphere {}", sol.check_sphere.get(&check.id).map_or("—".to_string(), |&v| v.to_string()))));
        }
        if let Some(source) = source {
            rows.push(("Refills", esc(&world.items.get(&source.gives).expect("item").name) + " (renewable)"));
        }
        let mut quote = String::new();
        if let Some(npc) = npc {
            let stage = o.stage.unwrap_or(0) as f64;
            let st = &npc.stages[stage as usize];
            rows.push(("Role", esc(&npc.role)));
            let when = if st.when == Req::None { String::new() } else { format!(", once you have {}", esc(&fmt_req(&st.when, &world.items))) };
            rows.push(("Stage", format!("{} of {}{}", (stage + 1.0), npc.stages.len(), when)));
            quote = format!("<p><q>{}</q></p>", esc(&st.line));
        }
        let dl: String = rows.iter().map(|(k, v)| format!("<dt>{k}</dt><dd>{v}</dd>")).collect();
        let moves = self.card_moves(o);
        let go = if let Some(mv) = moves.launch {
            &format!("<button type=\"button\" class=\"btn small primary go\">{}</button>", esc(mv.def().start))
        } else if o.to.is_some() && render::water::is_waterfall(o) {
            "<button type=\"button\" class=\"btn small primary go\">Descend waterfall</button>"
        } else if o.to.is_some() && o.style.as_deref() == Some("stairs-up") {
            "<button type=\"button\" class=\"btn small primary go\">Go upstairs</button>"
        } else if o.to.is_some() && o.style.as_deref() == Some("stairs-down") {
            "<button type=\"button\" class=\"btn small primary go\">Go downstairs</button>"
        } else if o.to.is_some() && o.style.as_deref() == Some("grotto") {
            "<button type=\"button\" class=\"btn small primary go\">Drop into the hole</button>"
        } else if o.to.is_some() && o.style.as_deref() == Some("pedestal") {
            "<button type=\"button\" class=\"btn small primary go\">Rise to the surface</button>"
        } else if o.to.is_some() { "<button type=\"button\" class=\"btn small primary go\">Go through</button>" } else { "" };
        self.info.set_inner_html(&format!("<button type=\"button\" class=\"btn small close\" aria-label=\"Close\">×</button><h3>{}</h3>{quote}<dl>{dl}</dl>{go}{}<span class=\"aim-hint\" role=\"status\">{}</span>", esc(&o.label), moves.hook, esc(&moves.hint)));
        self.info.set_hidden(false);
        self.wire_card_moves(o, &moves);
        let me = self.me.clone();
        if let Ok(Some(c)) = self.info.query_selector(".close") {
            dom::listen(&c, "click", move |_| {
                if let Some(a) = me.upgrade() {
                    a.hide_info();
                }
            });
        }
        if let (None, Ok(Some(b)), Some(to)) = (moves.launch, self.info.query_selector(".go"), o.to.clone()) {
            let me = self.me.clone();
            if (o.id.starts_with("door.") || o.id.starts_with("v.")) && world.dims.iter().any(|d| d.id == *self.dim_id.borrow() && d.is_room_floor()) {
                if let Some(id) = &o.edge_id {
                    let _ = b.set_attribute("data-room-edge", id);
                    if self.unlit_behind(&to).is_some() {
                        let _ = b.set_attribute("data-dark", "");
                    }
                    self.update_room_door();
                }
            }
            let fall = render::water::is_waterfall(o).then_some((o.x, o.y));
            let door = o.clone();
            dom::listen(&b, "click", move |_| {
                let Some(a) = me.upgrade() else { return };
                a.hide_info();
                if let Some(from) = fall { a.map.descend_waterfall(from, (to.x, to.y)); }
                else { a.go_through(&door, &to); }
            });
        }
        let dim_id = self.dim_id.borrow().clone();
        let zone = world.dims.iter().find(|d| d.id == dim_id).and_then(|l| {
            let z = l.zone[(o.y * l.w as f64 + o.x) as usize];
            if z < 0 {
                None
            } else {
                l.zone_loc.get(z as usize).cloned()
            }
        });
        self.panels().select(Some(Sel { loc: zone, check_id: o.check_id.clone(), edge_id: o.edge_id.clone(), npc_id: o.npc_id.clone() }), false);
    }

    pub(crate) fn hide_info(&self) {
        self.map.cancel_aim(None);
        self.info.set_hidden(true);
        self.panels().select(None, false);
    }
}

thread_local! {
    /// the page's app, for `probe()`
    static PAGE: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// `[world generated (0|1), queued sprites, queued frames, missing visible chunks, cached chunks]`; -1 without a
/// renderer. For timing scripts; not part of the page's behaviour.
pub fn probe() -> Vec<f64> {
    PAGE.with(|p| match p.borrow().upgrade() {
        None => vec![0.0, -1.0, -1.0, -1.0, -1.0],
        Some(a) => {
            let w = if a.world.borrow().is_some() && !crate::hold::busy() && !crate::gen_worker::running() { 1.0 } else { 0.0 };
            let (s, c, pending, live) = a.map.bake_pending().map_or((-1.0, -1.0, -1.0, -1.0), |(s, c, p, l)| (s as f64, c as f64, p as f64, l as f64));
            vec![w, s, c, pending, live]
        }
    })
}

/// the page: `main.ts` from its first line to the first `generate`
pub fn start_page() {
    // the first world is made in the worker while the page builds itself (the renderer and its
    // terrain atlas, the panels): the `generate` at the end asks for that same world
    crate::gen_worker::prefetch(&crate::app_controls::start_seed(), &settings_json(&load_settings()));
    let canvas: HtmlCanvasElement = by_id("map");
    let app = Rc::new_cyclic(|me: &Weak<App>| {
        let pick = me.clone();
        let map = create_map_view(
            canvas.clone(),
            Some(Rc::new(move |obj: Option<MapObject>, tile| {
                if let Some(a) = pick.upgrade().filter(|a| a.has_world()) {
                    use crate::map_state::AimPick;
                    match a.map.land_at(tile) {
                        Some(AimPick::Landed) => a.hide_info(),
                        Some(AimPick::Entered(anchor)) => {
                            a.show_info(&anchor);
                            a.enter_anchor(&anchor);
                        }
                        Some(AimPick::Miss) => {}
                        None => match (obj, tile) {
                            (Some(o), _) => a.show_info(&o),
                            (_, Some(from)) => match a.map.move_on_foot(from) {
                                Some(mv) => a.show_move_origin(from, mv),
                                None => a.hide_info(),
                            },
                            _ => a.hide_info(),
                        }
                    }
                }
            })),
        );
        App {
            me: me.clone(),
            world: RefCell::new(None),
            state: RefCell::new(None),
            dim_id: RefCell::new("over".into()),
            fog: Cell::new(true),
            timer: Cell::new(0),
            regen_timer: Cell::new(0),
            asked_seed: RefCell::new(crate::app_controls::start_seed()),
            asked: Cell::new(0),
            status: {
                let me = me.clone();
                GenStatus::new(move || {
                    if let Some(a) = me.upgrade() {
                        a.stop_generation();
                    }
                })
            },
            settings: RefCell::new(load_settings()),
            graphics: RefCell::new(load_graphics()),
            hours: Cell::new(10.0),
            clock: Cell::new(0),
            canvas,
            info: el("info"),
            sphere: by_id("sphere"),
            map,
            panels: OnceCell::new(),
        }
    });
    let panels = create_panels(&el("panels"), Rc::new(Cb(app.me.clone())));
    let _ = app.panels.set(panels);
    let me = app.me.clone();
    crate::gen_worker::on_change(move || {
        if let Some(a) = me.upgrade() {
            a.status.paint();
        }
    });
    crate::app_controls::wire(&app);
    PAGE.with(|p| *p.borrow_mut() = app.me.clone());
    // the page lives as long as the window
    std::mem::forget(app);
}
