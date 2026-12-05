//! Port of `demo/src/ui/panels.ts`.
//! Side panels: tab bar + views over one generated World, the current solver sphere and the settings.
//! Plain DOM, no framework. Styles live in panels.css (scoped under .pa-panels).

use super::checks::create_checks_tab;
use super::config_tab::ConfigTab;
use super::graph::create_graph_tab;
use super::items_tab::create_items_tab;
use super::playthrough::create_playthrough_tab;
use super::quests::create_quests_tab;
use super::settings_model::SettingsModel;
use super::settings_tab::{create_graphics_tab, create_settings_tab, JumpTo};
use super::shared::{build_index, phase_of, scroll_within, Index, Sel, Selection};
use super::tab::{PanelCallbacks, TabCtx, TabView};
use super::tree::create_tree_tab;
use crate::dom::{append, h, listen, listen_opts, query_all, set_hidden, store_get, store_set};
use pcore::types::World;
use pcore::view::WorldState;
use render::graphics::GraphicsSettings;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, KeyboardEvent, ResizeObserver};

type TabId = &'static str;
const TAB_DEFS: [(TabId, &str); 8] = [
    ("graph", "Graph"),
    ("tree", "Hierarchy"),
    ("play", "Playthrough"),
    ("quests", "Quests"),
    ("checks", "Checks"),
    ("settings", "Settings"),
    ("graphics", "Graphics"),
    ("items", "Items"),
];
const STORE_KEY: &str = "pa-panels-tab";
thread_local! {
    static INSTANCE: Cell<u32> = const { Cell::new(0) };
}

/// `el[k]` of a number property (scrollTop / scrollLeft are fractional in the browser)
fn get_num(el: &Element, k: &str) -> f64 {
    js_sys::Reflect::get(el, &k.into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0)
}
fn set_num(el: &Element, k: &str, v: f64) {
    let _ = js_sys::Reflect::set(el, &k.into(), &v.into());
}

struct View {
    id: TabId,
    view: Rc<dyn TabView>,
    btn: HtmlElement,
    pane: HtmlElement,
    body: HtmlElement,
    dirty: Cell<bool>,
}

struct Inner {
    me: Weak<Inner>,
    cb: Rc<dyn PanelCallbacks>,
    world: RefCell<Option<Rc<World>>>,
    state: RefCell<Option<Rc<WorldState>>>,
    ix: RefCell<Option<Rc<Index>>>,
    sel: RefCell<Selection>,
    state_world: RefCell<Option<Rc<World>>>,
    active: Cell<TabId>,
    model: Rc<SettingsModel>,
    settings_tab: Rc<ConfigTab>,
    graphics_tab: Rc<ConfigTab>,
    views: Vec<View>,
    wrap: HtmlElement,
    bar: HtmlElement,
    empty: HtmlElement,
    more_l: HtmlElement,
    more_r: HtmlElement,
    ro: Option<ResizeObserver>,
}

pub struct Panels(Rc<Inner>);

pub fn create_panels(root: &Element, cb: Rc<dyn PanelCallbacks>) -> Panels {
    let pid = INSTANCE.with(|c| {
        let n = c.get();
        c.set(n + 1);
        format!("pa{n}")
    });
    let mut active: TabId = "graph";
    if let Some(saved) = store_get(STORE_KEY) {
        if let Some(t) = TAB_DEFS.iter().find(|t| t.0 == saved) {
            active = t.0;
        }
    }
    let inner = Rc::new_cyclic(|me: &Weak<Inner>| {
        let (c1, c2) = (cb.clone(), cb.clone());
        let model = SettingsModel::new(move |next| c1.change_settings(next), move |next| c2.change_graphics(next));
        let jump = |to: TabId| -> JumpTo {
            let me = me.clone();
            Rc::new(move |q: &str| {
                if let Some(p) = me.upgrade() {
                    p.activate(to, true);
                    (if to == "graphics" { &p.graphics_tab } else { &p.settings_tab }).focus_search(Some(q));
                }
            })
        };
        let settings_tab = create_settings_tab(&model, jump("graphics"));
        let graphics_tab = create_graphics_tab(&model, jump("settings"));

        let wrap = h("div").a("class", "pa-panels").html();
        let bar = h("div").a("class", "pa-tabs").a("role", "tablist").a("aria-label", "World panels").html();
        let mut views = Vec::new();
        for (id, label) in TAB_DEFS {
            let view: Rc<dyn TabView> = match id {
                "graph" => create_graph_tab(),
                "tree" => create_tree_tab(),
                "play" => create_playthrough_tab(),
                "quests" => create_quests_tab(),
                "checks" => create_checks_tab(),
                "settings" => settings_tab.clone(),
                "graphics" => graphics_tab.clone(),
                _ => create_items_tab(&model),
            };
            let me2 = me.clone();
            let btn = h("button")
                .a("class", "pa-tab")
                .a("type", "button")
                .a("role", "tab")
                .a("id", format!("{pid}-t-{id}"))
                .a("aria-controls", format!("{pid}-p-{id}"))
                .on("click", move |_| {
                    if let Some(p) = me2.upgrade() {
                        p.activate(id, true);
                    }
                })
                .k(label)
                .html();
            let body = h("div").a("class", "pa-body").a("tabindex", "-1").k(view.el()).html();
            // a tab's header (if any) sits outside the scrolling body: it is not part of the list, so a
            // drag that starts on it scrolls the page like any other plain content, never the list
            let head_box = view.head().map(|hd| h("div").a("class", "pa-pane-head").k(hd));
            let pane = h("div")
                .a("class", "pa-pane")
                .a("role", "tabpanel")
                .a("id", format!("{pid}-p-{id}"))
                .a("aria-labelledby", format!("{pid}-t-{id}"))
                .ko(head_box)
                .k(body.clone())
                .html();
            append(&bar, btn.clone());
            views.push(View { id, view, btn, pane, body, dirty: Cell::new(true) });
        }
        let badge = |id: TabId, label: &'static str, count: Box<dyn Fn() -> f64>| {
            let btn = views.iter().find(|v| v.id == id).expect("tab").btn.clone();
            let dot = h("span").a("class", "pa-tab-dot").flag("hidden", true).el();
            append(&btn, dot.clone());
            model.on_change(move || {
                let n = count();
                set_hidden(&dot, n == 0.0);
                btn.set_attribute("aria-label", &if n != 0.0 { format!("{label} ({} changed)", n) } else { label.to_string() }).unwrap();
            });
        };
        let (m1, m2) = (Rc::downgrade(&model), Rc::downgrade(&model));
        badge("settings", "Settings", Box::new(move || m1.upgrade().map_or(0.0, |m| m.gen_changes())));
        badge("graphics", "Graphics", Box::new(move || m2.upgrade().map_or(0.0, |m| m.graphics_changes())));

        let me3 = me.clone();
        listen(&bar, "keydown", move |ev| {
            let Some(p) = me3.upgrade() else { return };
            let key = ev.dyn_ref::<KeyboardEvent>().map(|k| k.key()).unwrap_or_default();
            let n = TAB_DEFS.len();
            let mut i = TAB_DEFS.iter().position(|t| t.0 == p.active.get()).unwrap_or(0);
            match key.as_str() {
                "ArrowRight" => i = (i + 1) % n,
                "ArrowLeft" => i = (i + n - 1) % n,
                "Home" => i = 0,
                "End" => i = n - 1,
                _ => return,
            }
            ev.prevent_default();
            p.activate(TAB_DEFS[i].0, true);
            let _ = p.view(TAB_DEFS[i].0).btn.focus();
        });
        // "/" anywhere in the panel (outside text fields) jumps to the settings search
        let me4 = me.clone();
        listen(&wrap, "keydown", move |ev| {
            let Some(p) = me4.upgrade() else { return };
            let Some(k) = ev.dyn_ref::<KeyboardEvent>() else { return };
            if k.key() != "/" || k.ctrl_key() || k.meta_key() || k.alt_key() {
                return;
            }
            if let Some(t) = ev.target().and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
                let tag = t.tag_name();
                if t.is_content_editable() || matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
                    let ty = t.dyn_ref::<HtmlInputElement>().map(|i| i.type_()).unwrap_or_default();
                    if tag != "INPUT" || !matches!(ty.as_str(), "range" | "checkbox" | "radio" | "button") {
                        return;
                    }
                }
            }
            ev.prevent_default();
            let to: TabId = if p.active.get() == "graphics" { "graphics" } else { "settings" };
            p.activate(to, true);
            (if to == "graphics" { &p.graphics_tab } else { &p.settings_tab }).focus_search(None);
        });

        let empty = h("div").a("class", "pa-empty").k("Generating world…").html();
        // more-tabs hint for narrow panels: a fade + chevron at the edge that still has tabs behind it
        let more = |cls: &str, sign: f64, glyph: &str| {
            let b2 = bar.clone();
            h("button")
                .a("class", format!("pa-tabs-more {cls}"))
                .a("type", "button")
                .a("tabindex", "-1")
                .a("aria-hidden", "true")
                .a("title", "More tabs")
                .on("click", move |_| {
                    let o = web_sys::ScrollToOptions::new();
                    o.set_left(sign * b2.client_width() as f64 * 0.6);
                    o.set_behavior(web_sys::ScrollBehavior::Smooth);
                    b2.scroll_by_with_scroll_to_options(&o);
                })
                .k(glyph)
                .html()
        };
        let more_r = more("is-right", 1.0, "›");
        let more_l = more("is-left", -1.0, "‹");
        let bar_wrap = h("div").a("class", "pa-tabs-wrap").k(bar.clone()).k(more_l.clone()).k(more_r.clone());
        let me5 = me.clone();
        listen_opts(&bar, "scroll", true, move |_| {
            if let Some(p) = me5.upgrade() {
                p.hint();
            }
        });
        let me6 = me.clone();
        let hint_cb = crate::dom::held(move || {
            if let Some(p) = me6.upgrade() {
                p.hint();
            }
        });
        let ro = ResizeObserver::new(hint_cb.as_ref().unchecked_ref()).ok();
        hint_cb.forget();
        if let Some(ro) = &ro {
            ro.observe(&bar);
        }
        append(&wrap, bar_wrap);
        for v in &views {
            append(&wrap, v.pane.clone());
        }
        append(&wrap, empty.clone());
        append(root, wrap.clone());

        Inner {
            me: me.clone(),
            cb,
            world: RefCell::new(None),
            state: RefCell::new(None),
            ix: RefCell::new(None),
            sel: RefCell::new(None),
            state_world: RefCell::new(None),
            active: Cell::new(active),
            model,
            settings_tab,
            graphics_tab,
            views,
            wrap,
            bar,
            empty,
            more_l,
            more_r,
            ro,
        }
    });
    inner.activate(active, false);
    Panels(inner)
}

impl Inner {
    fn view(&self, id: &str) -> &View {
        self.views.iter().find(|v| v.id == id).expect("tab")
    }

    fn hint(&self) {
        let bar: &Element = &self.bar;
        let (sl, cw, sw) = (get_num(bar, "scrollLeft"), bar.client_width() as f64, bar.scroll_width() as f64);
        set_hidden(&self.more_r, sl + cw >= sw - 2.0);
        set_hidden(&self.more_l, sl <= 2.0);
    }

    fn ctx_for(&self, id: TabId) -> Option<TabCtx> {
        let world = self.world.borrow().clone()?;
        let state = self.state.borrow().clone()?;
        let ix = self.ix.borrow().clone()?;
        let (m1, m2) = (self.me.clone(), self.me.clone());
        Some(TabCtx {
            world,
            state,
            ix,
            cb: self.cb.clone(),
            rerender: Rc::new(move || {
                if let Some(p) = m1.upgrade() {
                    p.view(id).dirty.set(true);
                    if id == p.active.get() {
                        p.refresh(false);
                    }
                }
            }),
            go_tab: Rc::new(move |t: &str| {
                if let Some(p) = m2.upgrade() {
                    if let Some(t) = TAB_DEFS.iter().find(|d| d.0 == t) {
                        p.activate(t.0, true);
                        let _ = p.view(t.0).btn.focus();
                    }
                }
            }),
        })
    }

    fn highlight(&self, id: TabId, scroll: bool) {
        let v = self.view(id);
        let ctx = self.ctx_for(id);
        for e in query_all(&v.body, ".is-sel") {
            let _ = e.class_list().remove_1("is-sel");
        }
        let sel = self.sel.borrow().clone();
        let (Some(ctx), Some(sel)) = (ctx, sel) else { return };
        let hits = v.view.match_sel(&sel, &ctx);
        for e in &hits {
            let _ = e.class_list().add_1("is-sel");
        }
        if scroll {
            if let Some(first) = hits.first() {
                scroll_within(&v.body, first, false);
            }
        }
    }

    /// render the active tab if needed and re-apply the selection
    fn refresh(&self, scroll_sel: bool) {
        let active = self.active.get();
        let v = self.view(active);
        let Some(ctx) = self.ctx_for(active) else { return };
        if v.dirty.get() {
            let top = get_num(&v.body, "scrollTop");
            v.view.render(&ctx);
            if get_num(&v.body, "scrollTop") != top {
                set_num(&v.body, "scrollTop", top);
            }
            v.dirty.set(false);
        }
        self.highlight(active, scroll_sel);
    }

    /// settings-like tabs only sync in place; keep them current even when hidden
    fn sync_persistent(&self) {
        for v in &self.views {
            if !v.view.keep_scroll() {
                continue;
            }
            if let Some(ctx) = self.ctx_for(v.id) {
                v.view.render(&ctx);
                v.dirty.set(false);
            }
        }
    }

    fn activate(&self, id: TabId, user: bool) {
        let prev = self.active.get();
        self.active.set(id);
        let has_world = self.world.borrow().is_some();
        for v in &self.views {
            let on = v.id == id;
            v.btn.set_attribute("aria-selected", if on { "true" } else { "false" }).unwrap();
            v.btn.set_tab_index(if on { 0 } else { -1 });
            set_hidden(&v.pane, !on || !has_world);
        }
        if user {
            store_set(STORE_KEY, id);
        }
        let v = self.view(id);
        let sel = self.sel.borrow().clone();
        if let (Some(sel), Some(c0)) = (&sel, self.ctx_for(id)) {
            if v.view.reveal(sel, &c0) == Some(true) {
                v.dirty.set(true);
            }
        }
        let was_dirty = v.dirty.get();
        self.refresh(true);
        if was_dirty && prev != id && self.sel.borrow().is_none() {
            if let Some(target) = self.ctx_for(id).and_then(|ctx| v.view.on_state(&ctx)) {
                scroll_within(&v.body, &target, true);
            }
        }
        // keep the active tab button visible in a horizontally scrolling bar
        let b = &v.btn;
        let bar: &Element = &self.bar;
        let (ol, ow, sl, cw) = (b.offset_left() as f64, b.offset_width() as f64, get_num(bar, "scrollLeft"), bar.client_width() as f64);
        if ol < sl + 8.0 || ol + ow > sl + cw - 8.0 {
            set_num(bar, "scrollLeft", (ol - (cw - ow) / 2.0).max(0.0));
        }
        self.hint();
    }
}

impl Panels {
    pub fn set_world(&self, w: Rc<World>) {
        let p = &self.0;
        let new_seed = p.world.borrow().as_ref().is_none_or(|old| old.seed != w.seed);
        *p.ix.borrow_mut() = Some(Rc::new(build_index(&w)));
        *p.world.borrow_mut() = Some(w.clone());
        if new_seed {
            *p.sel.borrow_mut() = None;
        }
        set_hidden(&p.empty, true);
        for v in &p.views {
            if v.view.keep_scroll() {
                continue;
            }
            v.dirty.set(true);
            if new_seed {
                set_num(&v.body, "scrollTop", 0.0);
            }
        }
        p.model.set_world(&w);
        if p.state.borrow().is_some() {
            p.sync_persistent();
            if p.view(p.active.get()).pane.hidden() {
                p.activate(p.active.get(), false);
            } else {
                p.refresh(false);
            }
        }
    }

    pub fn set_state(&self, st: Rc<WorldState>) {
        let p = &self.0;
        let prev = p.state.borrow_mut().replace(st.clone());
        let Some(world) = p.world.borrow().clone() else { return };
        // time scrubbing: same world and sphere, only hours/phase moved. Never rebuild for that.
        let same_world = p.state_world.borrow().as_ref().is_some_and(|w| Rc::ptr_eq(w, &world));
        if let Some(prev) = prev.filter(|prev| same_world && prev.sphere == st.sphere && !p.view(p.active.get()).pane.hidden()) {
            let phase_changed = phase_of(Some(&prev)) != phase_of(Some(&st));
            for v in &p.views {
                if v.view.keep_scroll() {
                    continue;
                }
                if v.id == p.active.get() {
                    if let Some(c) = p.ctx_for(v.id) {
                        if !v.dirty.get() {
                            v.view.on_time(&c);
                        }
                    }
                } else if phase_changed {
                    v.dirty.set(true); // re-render lazily when shown
                }
            }
            return;
        }
        *p.state_world.borrow_mut() = Some(world);
        set_hidden(&p.empty, true);
        for v in &p.views {
            if !v.view.keep_scroll() {
                v.dirty.set(true);
            }
        }
        p.sync_persistent();
        let first = p.view(p.active.get()).pane.hidden();
        if first {
            p.activate(p.active.get(), false);
        } else {
            p.refresh(false);
        }
        let v = p.view(p.active.get());
        if v.view.keep_scroll() {
            return;
        }
        if let Some(target) = p.ctx_for(p.active.get()).and_then(|ctx| v.view.on_state(&ctx)) {
            scroll_within(&v.body, &target, true);
        }
    }

    /// highlight whatever relates to this map object / zone; also switch to the most relevant tab only if `reveal`
    pub fn select(&self, s: Option<Sel>, reveal: bool) {
        let p = &self.0;
        let sel = s.filter(|s| s.loc().is_some() || s.check().is_some() || s.edge().is_some() || s.npc().is_some());
        *p.sel.borrow_mut() = sel.clone();
        if let Some(sel) = &sel {
            if reveal {
                let best: TabId = if sel.npc().is_some() {
                    "quests"
                } else if sel.check().is_some() {
                    "play"
                } else {
                    "graph"
                };
                if best != p.active.get() {
                    p.activate(best, false);
                }
            }
        }
        let v = p.view(p.active.get());
        if let (Some(sel), Some(ctx)) = (&sel, p.ctx_for(p.active.get())) {
            if v.view.reveal(sel, &ctx) == Some(true) {
                v.dirty.set(true);
            }
        }
        p.refresh(true);
    }

    /// the effective graphics settings (called once at start and after every change)
    /// a world is being generated (see `SettingsModel::generation_started`)
    pub fn generation_started(&self) {
        self.0.model.generation_started();
    }
    /// the generation ended without a world: stopped, or the generator gave up
    pub fn generation_ended(&self) {
        self.0.model.generation_ended();
    }

    pub fn set_graphics(&self, g: &GraphicsSettings) {
        self.0.model.set_graphics(g);
    }

    pub fn destroy(&self) {
        let p = &self.0;
        for v in &p.views {
            v.view.destroy();
        }
        p.model.destroy();
        if let Some(ro) = &p.ro {
            ro.disconnect();
        }
        p.wrap.remove();
        *p.world.borrow_mut() = None;
        *p.state.borrow_mut() = None;
        *p.ix.borrow_mut() = None;
    }
}
