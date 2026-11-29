//! Tiny DOM helpers over web-sys: the `h` / `s` element builders of `ui/shared.ts` (attributes are
//! set in the order they are given, as `applyAttrs` sets them in object order), event listeners
//! as Rust closures, timers and storage.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlElement, Window};

pub fn win() -> Window {
    web_sys::window().expect("no window")
}
pub fn doc() -> Document {
    win().document().expect("no document")
}
/// `document.getElementById(id)`
pub fn by_id<T: JsCast>(id: &str) -> T {
    doc().get_element_by_id(id).unwrap_or_else(|| panic!("no #{id}")).dyn_into::<T>().unwrap_or_else(|_| panic!("#{id}: element type"))
}

/// An element being built. Every call applies at once, so attribute order is call order.
pub struct El(pub Element);

const SVGNS: &str = "http://www.w3.org/2000/svg";

/// `h(tag)`: an HTML element
pub fn h(tag: &str) -> El {
    El(doc().create_element(tag).expect("createElement"))
}
/// `s(tag)`: an SVG element
pub fn s(tag: &str) -> El {
    El(doc().create_element_ns(Some(SVGNS), tag).expect("createElementNS"))
}

/// A child for `append`: a node or text (`null` / `false` children are `None`).
pub enum Kid {
    Node(web_sys::Node),
    Text(String),
}
impl From<Element> for Kid {
    fn from(e: Element) -> Self {
        Kid::Node(e.into())
    }
}
impl From<&Element> for Kid {
    fn from(e: &Element) -> Self {
        Kid::Node(e.clone().into())
    }
}
impl From<HtmlElement> for Kid {
    fn from(e: HtmlElement) -> Self {
        Kid::Node(e.into())
    }
}
impl From<&HtmlElement> for Kid {
    fn from(e: &HtmlElement) -> Self {
        Kid::Node(e.clone().into())
    }
}
impl From<El> for Kid {
    fn from(e: El) -> Self {
        Kid::Node(e.0.into())
    }
}
impl From<String> for Kid {
    fn from(s: String) -> Self {
        Kid::Text(s)
    }
}
impl From<&String> for Kid {
    fn from(s: &String) -> Self {
        Kid::Text(s.clone())
    }
}
impl From<&str> for Kid {
    fn from(s: &str) -> Self {
        Kid::Text(s.to_string())
    }
}

/// `el.append(kid)`
pub fn append(el: &Element, k: impl Into<Kid>) {
    match k.into() {
        Kid::Node(n) => el.append_with_node_1(&n).expect("append"),
        Kid::Text(t) => el.append_with_str_1(&t).expect("append"),
    }
}

impl El {
    /// `attrs[k] = v` (strings; `class` and the rest alike)
    pub fn a(self, k: &str, v: impl AsRef<str>) -> Self {
        self.0.set_attribute(k, v.as_ref()).expect("setAttribute");
        self
    }
    /// `attrs[k] = v` where v may be `undefined` / `null` / `false` (skipped)
    pub fn ao(self, k: &str, v: Option<impl AsRef<str>>) -> Self {
        match v {
            Some(v) => self.a(k, v),
            None => self,
        }
    }
    /// `attrs[k] = true | false` (true sets an empty attribute, false nothing)
    pub fn flag(self, k: &str, on: bool) -> Self {
        if on {
            self.a(k, "")
        } else {
            self
        }
    }
    /// one property of `attrs.style` (`style.setProperty(p, v)`)
    pub fn st(self, p: &str, v: impl AsRef<str>) -> Self {
        set_style(&self.0, p, v.as_ref());
        self
    }
    /// `attrs.onxxx = f`
    pub fn on(self, ev: &str, f: impl FnMut(Event) + 'static) -> Self {
        listen(&self.0, ev, f);
        self
    }
    /// a child
    pub fn k(self, kid: impl Into<Kid>) -> Self {
        append(&self.0, kid);
        self
    }
    /// a child that may be `null`
    pub fn ko(self, kid: Option<impl Into<Kid>>) -> Self {
        if let Some(k) = kid {
            append(&self.0, k);
        }
        self
    }
    /// several children
    pub fn ks<K: Into<Kid>>(self, kids: impl IntoIterator<Item = K>) -> Self {
        for k in kids {
            append(&self.0, k);
        }
        self
    }
    pub fn el(self) -> Element {
        self.0
    }
    pub fn html(self) -> HtmlElement {
        self.0.unchecked_into()
    }
    pub fn cast<T: JsCast>(self) -> T {
        self.0.unchecked_into()
    }
}

pub fn set_style(el: &Element, p: &str, v: &str) {
    el.unchecked_ref::<HtmlElement>().style().set_property(p, v).expect("setProperty");
}

/// `f` as an event listener that waits while a world is generated (see `hold.rs`). The page's
/// `submit` and `wheel` handlers always cancel the default action, so a held one cancels it at once.
fn held_listener(f: impl FnMut(Event) + 'static) -> Closure<dyn FnMut(Event)> {
    let f = std::rc::Rc::new(std::cell::RefCell::new(f));
    Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        if crate::hold::busy() && matches!(e.type_().as_str(), "submit" | "wheel") {
            e.prevent_default();
        }
        let f = f.clone();
        crate::hold::when_idle(move || (f.borrow_mut())(e));
    })
}

/// `f` as a callback without arguments (an observer, a promise reaction) that waits while a world
/// is generated (see `hold.rs`)
pub fn held(f: impl FnMut() + 'static) -> Closure<dyn FnMut()> {
    let f = std::rc::Rc::new(std::cell::RefCell::new(f));
    Closure::<dyn FnMut()>::new(move || {
        let f = f.clone();
        crate::hold::when_idle(move || (f.borrow_mut())());
    })
}

/// `el.addEventListener(ev, f)` for the life of the page
pub fn listen(t: &web_sys::EventTarget, ev: &str, f: impl FnMut(Event) + 'static) {
    let c = held_listener(f);
    t.add_event_listener_with_callback(ev, c.as_ref().unchecked_ref()).expect("addEventListener");
    c.forget();
}
/// `el.addEventListener(ev, f, { passive })`
pub fn listen_opts(t: &web_sys::EventTarget, ev: &str, passive: bool, f: impl FnMut(Event) + 'static) {
    let c = held_listener(f);
    let o = web_sys::AddEventListenerOptions::new();
    o.set_passive(passive);
    t.add_event_listener_with_callback_and_add_event_listener_options(ev, c.as_ref().unchecked_ref(), &o).expect("addEventListener");
    c.forget();
}

/// `setTimeout(f, ms)`
/// (a timeout that fires while the page holds still waits, and is dropped when cleared meanwhile)
pub fn set_timeout(ms: f64, f: impl FnOnce() + 'static) -> i32 {
    let id = std::rc::Rc::new(std::cell::Cell::new(0));
    let id2 = id.clone();
    let c = Closure::once_into_js(move || {
        crate::hold::when_idle(move || {
            if LIVE_TIMEOUTS.with(|l| l.borrow_mut().remove(&id2.get())) {
                f();
            }
        })
    });
    let n = win().set_timeout_with_callback_and_timeout_and_arguments_0(c.unchecked_ref(), ms as i32).expect("setTimeout");
    id.set(n);
    LIVE_TIMEOUTS.with(|l| l.borrow_mut().insert(n));
    n
}
pub fn clear_timeout(id: i32) {
    LIVE_TIMEOUTS.with(|l| l.borrow_mut().remove(&id));
    win().clear_timeout_with_handle(id);
}
thread_local! {
    static LIVE_TIMEOUTS: std::cell::RefCell<std::collections::HashSet<i32>> = std::cell::RefCell::new(std::collections::HashSet::new());
}
/// `setInterval(f, ms)`
/// While the page holds still (see `hold.rs`) its ticks wait as one, as the browser's do behind a
/// long task, and a tick that waits is dropped when the interval is cleared meanwhile.
pub fn set_interval(ms: f64, f: impl FnMut() + 'static) -> i32 {
    let f = std::rc::Rc::new(std::cell::RefCell::new(f));
    let id = std::rc::Rc::new(std::cell::Cell::new(0));
    let waiting = std::rc::Rc::new(std::cell::Cell::new(false));
    let id2 = id.clone();
    let c = Closure::<dyn FnMut()>::new(move || {
        if waiting.get() {
            return;
        }
        waiting.set(true);
        let (f, id, waiting) = (f.clone(), id2.get(), waiting.clone());
        crate::hold::when_idle(move || {
            waiting.set(false);
            if LIVE_INTERVALS.with(|l| l.borrow().contains(&id)) {
                (f.borrow_mut())();
            }
        });
    });
    let n = win().set_interval_with_callback_and_timeout_and_arguments_0(c.as_ref().unchecked_ref(), ms as i32).expect("setInterval");
    c.forget();
    id.set(n);
    LIVE_INTERVALS.with(|l| l.borrow_mut().insert(n));
    n
}
pub fn clear_interval(id: i32) {
    LIVE_INTERVALS.with(|l| l.borrow_mut().remove(&id));
    win().clear_interval_with_handle(id);
}
thread_local! {
    static LIVE_INTERVALS: std::cell::RefCell<std::collections::HashSet<i32>> = std::cell::RefCell::new(std::collections::HashSet::new());
}
/// `requestAnimationFrame(f)`
/// (a frame that comes while the page holds still waits, and is dropped when cancelled meanwhile)
pub fn raf(f: impl FnOnce(f64) + 'static) -> i32 {
    let id = std::rc::Rc::new(std::cell::Cell::new(0));
    let id2 = id.clone();
    let c = Closure::once_into_js(move |t: f64| {
        crate::hold::when_idle(move || {
            if LIVE_RAFS.with(|l| l.borrow_mut().remove(&id2.get())) {
                f(t);
            }
        })
    });
    let n = win().request_animation_frame(c.unchecked_ref()).expect("requestAnimationFrame");
    id.set(n);
    LIVE_RAFS.with(|l| l.borrow_mut().insert(n));
    n
}
pub fn cancel_raf(id: i32) {
    LIVE_RAFS.with(|l| l.borrow_mut().remove(&id));
    let _ = win().cancel_animation_frame(id);
}
thread_local! {
    static LIVE_RAFS: std::cell::RefCell<std::collections::HashSet<i32>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// `localStorage.getItem(k)` (None when storage is unavailable or the key is missing)
pub fn store_get(k: &str) -> Option<String> {
    win().local_storage().ok().flatten()?.get_item(k).ok().flatten()
}
/// `try { localStorage.setItem(k, v) } catch {}`
pub fn store_set(k: &str, v: &str) {
    if let Some(s) = win().local_storage().ok().flatten() {
        let _ = s.set_item(k, v);
    }
}

/// `matchMedia(q).matches`
pub fn media(q: &str) -> bool {
    win().match_media(q).ok().flatten().is_some_and(|m| m.matches())
}

/// `Number(x).toString(radix)` (as the browser formats it)
pub fn radix_string(x: f64, radix: u8) -> String {
    js_sys::Number::from(x).to_string_with_radix(radix).map(String::from).unwrap_or_default()
}

/// `el.hidden = v` on any element
pub fn set_hidden(el: &Element, v: bool) {
    el.unchecked_ref::<HtmlElement>().set_hidden(v);
}
pub fn is_hidden(el: &Element) -> bool {
    el.unchecked_ref::<HtmlElement>().hidden()
}
/// `el.textContent = t`
pub fn set_text(el: &Element, t: &str) {
    el.set_text_content(Some(t));
}
/// `el.replaceChildren(...kids)`
pub fn replace_children(el: &Element, kids: Vec<Kid>) {
    let arr = js_sys::Array::new();
    for k in kids {
        match k {
            Kid::Node(n) => arr.push(&n),
            Kid::Text(t) => arr.push(&JsValue::from_str(&t)),
        };
    }
    el.replace_children_with_node(&arr);
}
/// `el.classList.toggle(c, on)`
pub fn toggle_class(el: &Element, c: &str, on: bool) {
    let _ = el.class_list().toggle_with_force(c, on);
}
/// `el.querySelectorAll(q)` as a list
pub fn query_all(el: &Element, q: &str) -> Vec<Element> {
    let l = el.query_selector_all(q).expect("querySelectorAll");
    (0..l.length()).filter_map(|i| l.item(i)).filter_map(|n| n.dyn_into::<Element>().ok()).collect()
}
/// `ev.target` as an element
pub fn target_el(ev: &Event) -> Option<Element> {
    ev.target().and_then(|t| t.dyn_into::<Element>().ok())
}
/// `JSON.stringify(x)` of a string (with the quotes)
pub fn json_str(s: &str) -> String {
    js_sys::JSON::stringify(&JsValue::from_str(s)).map(String::from).unwrap_or_default()
}

