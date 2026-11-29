//! Port of `demo/src/ui/configTab.ts`.
//! Shared shell of the Settings and Graphics tabs: a fixed (non-scrolling) header with the change
//! count, reset/undo, copy/import and a search box, over a scrolling list of collapsible groups.
//! Built once, then synced in place, so focus, caret and drag state survive live updates.

use super::setting_rows::Row;
use super::shared::Sel;
use super::tab::{TabCtx, TabView};
use crate::dom::{clear_timeout, h, listen, replace_children, set_hidden, set_text, set_timeout};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent};

mod groups;
use groups::toggle_import;

/// What differs between the Settings and the Graphics tab (`ConfigTabOpts`).
pub trait ConfigSpec {
    fn id(&self) -> &'static str;
    /// shown above the groups
    fn intro(&self) -> &'static str;
    fn search_placeholder(&self) -> &'static str;
    /// build rows: (group name, searchOnly, rows), in order (searchOnly groups only appear while searching)
    fn build(&self, ctx: Option<&TabCtx>) -> Vec<(String, bool, Vec<Row>)>;
    /// needs a world before it can build (item rows use item names)
    fn needs_world(&self) -> bool;
    fn changes(&self) -> f64;
    fn reset_label(&self) -> &'static str;
    fn reset_title(&self) -> &'static str;
    /// reset; returns an undo function
    fn reset(&self) -> Box<dyn FnOnce()>;
    fn copy_label(&self) -> &'static str;
    fn copy_json(&self) -> String;
    fn import_label(&self) -> &'static str;
    fn import_placeholder(&self) -> &'static str;
    /// apply pasted JSON; Err is a readable message
    fn import_json(&self, text: &str) -> Result<String, String>;
    /// the other tab: its label, how many of its rows match these words, and how to jump there
    fn other_label(&self) -> &'static str;
    fn other_count(&self, words: &[String], ctx: Option<&TabCtx>) -> f64;
    fn other_jump(&self, query: &str);
    fn on_subscribe(&self, f: Box<dyn Fn()>);
}

struct Group {
    name: String,
    sec: Element,
    head: Element,
    body: Element,
    badge: Element,
    rows: Vec<Rc<Row>>,
    search_only: bool,
}

pub struct ConfigTab {
    o: Rc<dyn ConfigSpec>,
    el: HtmlElement,
    head: HtmlElement,
    built: Cell<bool>,
    ctx: RefCell<Option<TabCtx>>,
    rows: RefCell<Vec<Rc<Row>>>,
    groups: RefCell<Vec<Rc<Group>>>,
    collapsed: RefCell<Vec<String>>,
    query: RefCell<String>,
    undo_timer: Cell<i32>,
    undo_fn: RefCell<Option<Box<dyn FnOnce()>>>,
    count: Element,
    reset_btn: HtmlButtonElement,
    undo_box: Element,
    search: HtmlInputElement,
    clear_btn: Element,
    other_box: Element,
    other_btn: Element,
    empty_q: Element,
    empty: Element,
    groups_box: Element,
    me: RefCell<Weak<ConfigTab>>,
}

impl ConfigTab {
    pub fn new(o: Rc<dyn ConfigSpec>) -> Rc<ConfigTab> {
        let p = o.id();
        let el = h("div").a("class", "pa-settings").html();
        let count = h("span").a("class", "pa-changed pa-num").a("aria-live", "polite").el();
        let reset_btn: HtmlButtonElement = h("button").a("class", "pa-btn2").a("type", "button").a("title", o.reset_title()).k(o.reset_label()).cast();
        let undo_box = h("span").a("class", "pa-undo").a("aria-live", "polite").el();
        let copy_btn = h("button").a("class", "pa-btn2").a("type", "button").a("title", "Copy the changed values as JSON").k(o.copy_label()).el();
        let import_btn: HtmlButtonElement = h("button").a("class", "pa-btn2").a("type", "button").a("aria-expanded", "false").a("title", "Paste JSON").k("Import").cast();
        let status = h("p").a("class", "pa-set-status").a("aria-live", "polite").el();
        let fallback: HtmlTextAreaElement = h("textarea").a("class", "pa-ta").a("readonly", "").a("rows", "5").a("aria-label", "JSON (select and copy)").a("id", format!("{p}-copy-fallback")).cast();
        let fallback_box = h("div").a("class", "pa-import").a("hidden", "").k(h("label").a("for", format!("{p}-copy-fallback")).a("class", "pa-label").k("Copy this JSON")).k(Element::from(fallback.clone())).el();
        let import_ta: HtmlTextAreaElement = h("textarea").a("class", "pa-ta").a("rows", "4").a("id", format!("{p}-import-ta")).a("placeholder", o.import_placeholder()).a("spellcheck", "false").cast();
        let import_err = h("p").a("class", "pa-set-note is-warn").a("hidden", "").el();
        let apply_btn = h("button").a("class", "pa-btn2 is-primary").a("type", "button").k("Apply").el();
        let cancel_btn = h("button").a("class", "pa-btn2").a("type", "button").k("Cancel").el();
        let import_box = h("div")
            .a("class", "pa-import")
            .a("hidden", "")
            .k(h("label").a("for", format!("{p}-import-ta")).a("class", "pa-label").k(o.import_label()))
            .k(Element::from(import_ta.clone()))
            .k(h("div").a("class", "pa-row-btns").k(&apply_btn).k(&cancel_btn))
            .k(&import_err)
            .el();

        let search: HtmlInputElement = h("input")
            .a("type", "search")
            .a("id", format!("{p}-search"))
            .a("class", "pa-search-in")
            .a("placeholder", o.search_placeholder())
            .a("autocomplete", "off")
            .a("spellcheck", "false")
            .a("aria-keyshortcuts", "/")
            .cast();
        let clear_btn = h("button").a("class", "pa-search-x").a("type", "button").a("aria-label", "Clear search").a("hidden", "").k("×").el();
        let search_box = h("div")
            .a("class", "pa-search")
            .k(h("label").a("for", format!("{p}-search")).a("class", "pa-sr").k(o.search_placeholder()))
            .k(h("span").a("class", "pa-search-i").a("aria-hidden", "true").k("⌕"))
            .k(Element::from(search.clone()))
            .k(&clear_btn)
            .k(h("kbd").a("class", "pa-kbd").a("aria-hidden", "true").a("title", "Press / to search").k("/"))
            .el();
        let other_btn = h("button").a("class", "pa-link pa-other").a("type", "button").el();
        let other_box = h("p").a("class", "pa-other-row").a("hidden", "").k(&other_btn).el();
        let empty_q = h("span").a("class", "pa-q").el();
        let empty_clear = h("button").a("class", "pa-btn2").a("type", "button").k("Clear search").el();
        let empty = h("div").a("class", "pa-search-empty").a("hidden", "").k(h("p").k("Nothing here matches ").k(&empty_q).k(".")).k(&empty_clear).el();
        let groups_box = h("div").a("class", "pa-groups").el();

        // fixed header: lives outside the scrolling body (mounted by the panel)
        let head = h("div")
            .a("class", "pa-set-head")
            .k(h("div").a("class", "pa-set-bar").k(&count).k(Element::from(reset_btn.clone())).k(&undo_box).k(h("span").a("class", "pa-grow")).k(&copy_btn).k(Element::from(import_btn.clone())))
            .k(search_box)
            .k(&other_box)
            .k(&status)
            .k(&fallback_box)
            .k(&import_box)
            .html();

        let t = Rc::new(ConfigTab {
            o: o.clone(),
            el,
            head,
            built: Cell::new(false),
            ctx: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            groups: RefCell::new(Vec::new()),
            collapsed: RefCell::new(Vec::new()),
            query: RefCell::new(String::new()),
            undo_timer: Cell::new(0),
            undo_fn: RefCell::new(None),
            count,
            reset_btn: reset_btn.clone(),
            undo_box,
            search: search.clone(),
            clear_btn: clear_btn.clone(),
            other_box,
            other_btn: other_btn.clone(),
            empty_q,
            empty,
            groups_box,
            me: RefCell::new(Weak::new()),
        });
        *t.me.borrow_mut() = Rc::downgrade(&t);

        // (listeners in the order the TS adds them: the h() onclicks first, as they are created)
        {
            let w = Rc::downgrade(&t);
            listen(&apply_btn, "click", move |_| {
                if let Some(t) = w.upgrade() {
                    t.do_import(&t.status(), &t.import_ta(), &t.import_box(), &t.import_btn(), &t.import_err(), &t.fallback_box());
                }
            });
        }
        let toggle_import = {
            let (ib, ibtn, ie, fb, ta) = (t.import_box(), import_btn.clone(), t.import_err(), t.fallback_box(), t.import_ta());
            Rc::new(move |open: bool| toggle_import(&ib, &ibtn, &ie, &fb, &ta, open))
        };
        {
            let ti = toggle_import.clone();
            listen(&cancel_btn, "click", move |_| ti(false));
        }
        {
            let w = Rc::downgrade(&t);
            listen(&other_btn, "click", move |_| {
                if let Some(t) = w.upgrade() {
                    let q = t.query.borrow().clone();
                    t.o.other_jump(&q);
                }
            });
        }
        {
            let w = Rc::downgrade(&t);
            listen(&empty_clear, "click", move |_| {
                if let Some(t) = w.upgrade() {
                    t.set_query("", true);
                }
            });
        }
        {
            let w = Rc::downgrade(&t);
            listen(&reset_btn, "click", move |_| {
                let Some(t) = w.upgrade() else { return };
                *t.undo_fn.borrow_mut() = Some(t.o.reset());
                let w2 = Rc::downgrade(&t);
                let undo = h("button").a("class", "pa-link").a("type", "button").on("click", move |_| {
                    if let Some(t) = w2.upgrade() {
                        t.undo();
                    }
                });
                replace_children(&t.undo_box, vec!["Reset. ".into(), undo.k("Undo").into()]);
                clear_timeout(t.undo_timer.get());
                let w3 = Rc::downgrade(&t);
                t.undo_timer.set(set_timeout(8000.0, move || {
                    if let Some(t) = w3.upgrade() {
                        replace_children(&t.undo_box, vec![]);
                        *t.undo_fn.borrow_mut() = None;
                    }
                }));
            });
        }
        {
            let (w, fb, st) = (Rc::downgrade(&t), fallback.clone(), t.status());
            let fbox = t.fallback_box();
            listen(&copy_btn, "click", move |_| {
                let Some(t) = w.upgrade() else { return };
                let json = t.o.copy_json();
                let n = crate::json::parse(&json).and_then(|v| v.as_object().map(|o| o.len())).unwrap_or(0);
                let show_fallback = {
                    let (fb, fbox, st, json) = (fb.clone(), fbox.clone(), st.clone(), json.clone());
                    move || {
                        fb.set_value(&json);
                        set_hidden(&fbox, false);
                        let _ = fb.focus();
                        fb.select();
                        set_text(&st, "Clipboard not available: select the JSON below and copy it.");
                    }
                };
                let nav = js_sys::Reflect::get(&crate::dom::win(), &JsValue::from_str("navigator")).unwrap_or(JsValue::UNDEFINED);
                let clip = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard")).unwrap_or(JsValue::UNDEFINED);
                let write = if clip.is_undefined() || clip.is_null() { JsValue::UNDEFINED } else { js_sys::Reflect::get(&clip, &JsValue::from_str("writeText")).unwrap_or(JsValue::UNDEFINED) };
                let Some(write) = write.dyn_ref::<js_sys::Function>() else {
                    show_fallback();
                    return;
                };
                let Ok(p) = write.call1(&clip, &JsValue::from_str(&json)) else {
                    show_fallback();
                    return;
                };
                let (fbox2, st2) = (fbox.clone(), st.clone());
                let ok: JsValue = wasm_bindgen::closure::Closure::once_into_js(move |_: JsValue| {
                    crate::hold::when_idle(move || {
                        set_hidden(&fbox2, true);
                        set_text(&st2, if n > 0 { "Copied the changed values as JSON." } else { "Copied {} (everything is at its default)." });
                    })
                });
                let bad: JsValue = wasm_bindgen::closure::Closure::once_into_js(move |_: JsValue| crate::hold::when_idle(show_fallback));
                if let Ok(then) = js_sys::Reflect::get(&p, &JsValue::from_str("then")) {
                    let _ = then.unchecked_ref::<js_sys::Function>().call2(&p, &ok, &bad);
                }
            });
        }
        {
            let (ti, ib) = (toggle_import.clone(), t.import_box());
            listen(&t.import_btn(), "click", move |_| ti(crate::dom::is_hidden(&ib)));
        }
        {
            let (w, s) = (Rc::downgrade(&t), search.clone());
            listen(&search, "input", move |_| {
                if let Some(t) = w.upgrade() {
                    t.set_query(&s.value(), false);
                }
            });
        }
        {
            let (w, s) = (Rc::downgrade(&t), search.clone());
            listen(&search, "keydown", move |ev| {
                let k: &KeyboardEvent = ev.unchecked_ref();
                if k.key() == "Escape" && !s.value().is_empty() {
                    ev.prevent_default();
                    ev.stop_propagation();
                    if let Some(t) = w.upgrade() {
                        t.set_query("", true);
                    }
                }
            });
        }
        {
            let w = Rc::downgrade(&t);
            listen(&clear_btn, "click", move |_| {
                if let Some(t) = w.upgrade() {
                    t.set_query("", true);
                }
            });
        }
        {
            let w = Rc::downgrade(&t);
            o.on_subscribe(Box::new(move || {
                if let Some(t) = w.upgrade() {
                    t.sync();
                }
            }));
        }
        t
    }
}

impl TabView for ConfigTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn head(&self) -> Option<HtmlElement> {
        Some(self.head.clone())
    }
    fn keep_scroll(&self) -> bool {
        true
    }
    fn render(&self, ctx: &TabCtx) {
        self.render_opt(Some(ctx));
    }
    fn match_sel(&self, _sel: &Sel, _ctx: &TabCtx) -> Vec<Element> {
        vec![]
    }
    fn destroy(&self) {
        clear_timeout(self.undo_timer.get());
    }
}
