//! Port of `demo/src/ui/settingRows.ts`.
//! Row builders shared by the Settings and Items tabs. A row is built once and then synced in
//! place (values, markers, notes), so focus, caret and drag state survive live regeneration.

use super::settings_model::{field_key, geq, SettingsModel};
use super::shared::Index;
use crate::dom::{doc, h, listen, radix_string, replace_children, set_hidden, set_text, toggle_class, Kid};
use crate::json::num as jnum;
use canon::serde_json::Value;
use jsnum::{math, to_fixed, to_js_string};
use pcore::req::req_items;
use pcore::settings::{setting_defs, ItemField, ItemSettingDef, SettingDef, SettingType, HOME_OPTIONS, ORDER_OPTIONS};
use pcore::types::World;
use render::graphics::{GType, GVal, GraphicsDef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, HtmlSelectElement, PointerEvent};

pub type SyncFn = Box<dyn Fn(Option<&World>, Option<&Index>)>;
pub type HighlightFn = Box<dyn Fn(&[String])>;

pub struct Row {
    pub el: HtmlElement,
    /** lowercase text the search matches against */
    pub text: String,
    pub group: String,
    pub sync: SyncFn,
    pub highlight: HighlightFn,
    /** values differing from default (for group badges) */
    pub changed: Box<dyn Fn() -> f64>,
}

/// Settings that only matter when another one is on. Kept in the UI, not the core defs.
pub fn depends(k: &str) -> Option<&'static [&'static str]> {
    Some(match k {
        "underworldSize" => &["underworld"],
        "underworldRegions" => &["underworld"],
        "skySize" => &["sky"],
        "extraStairs" => &["underworld", "sky"],
        "ledges" => &["cliffs"],
        "pricePeddlerHeart" => &["merchant"],
        _ => return None,
    })
}

/// JS `toLowerCase` (the texts here are ASCII and common letters)
fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Search text of each kind of row (also used to count matches in the other tab).
pub fn setting_text(d: &SettingDef) -> String {
    lower(&format!("{} {} {} {} {}", d.label, d.group, d.help, d.keywords, d.key))
}
fn kind_str(k: pcore::types::ItemKind) -> &'static str {
    use pcore::types::ItemKind as K;
    match k {
        K::Tool => "tool",
        K::Skill => "skill",
        K::Consumable => "consumable",
        K::Collectible => "collectible",
        K::Key => "key",
        K::Flag => "flag",
        K::Quest => "quest",
    }
}
pub fn item_text(d: &ItemSettingDef, world: Option<&World>) -> String {
    let def = world.and_then(|w| w.items.get(d.id));
    let field_words = d
        .fields
        .iter()
        .map(|f| match f {
            ItemField::Enabled => "enabled on off",
            ItemField::Order => "order when start early late",
            ItemField::Home => "home where dungeon loose overworld",
            ItemField::Cap => "capacity cap carry limit",
        })
        .collect::<Vec<_>>()
        .join(" ");
    lower(&format!("{} {} {} {} items item {}", def.map_or(d.id, |x| x.name.as_str()), d.id, def.map_or("", |x| kind_str(x.kind)), d.help, field_words))
}
pub fn graphics_text(d: &GraphicsDef) -> String {
    let opts = d.options.unwrap_or(&[]).iter().map(|o| o.label).collect::<Vec<_>>().join(" ");
    lower(&format!("{} {} {} {} {} graphics {}", d.label, d.group, d.help, d.keywords.unwrap_or(""), d.key, opts))
}
pub fn search_words(q: &str) -> Vec<String> {
    lower(q).split(|c: char| c.is_whitespace() || c == '\u{feff}').filter(|s| !s.is_empty()).map(str::to_string).collect()
}
pub fn matches(text: &str, words: &[String]) -> bool {
    !words.is_empty() && words.iter().all(|w| text.contains(w.as_str()))
}

thread_local! {
    static SEQ: Cell<f64> = const { Cell::new(0.0) };
}
fn uid(p: &str) -> String {
    let n = SEQ.with(|s| {
        let n = s.get();
        s.set(n + 1.0);
        n
    });
    format!("{p}-{}", radix_string(n, 36))
}

/// `String(step).split('.')[1]?.length`, at most `cap`
fn decimals(step: f64, cap: usize) -> usize {
    if step >= 1.0 {
        return 0;
    }
    let s = to_js_string(step);
    std::cmp::min(cap, s.split('.').nth(1).map_or(0, str::len))
}

fn fmt_num_setting(ty: SettingType, min: Option<f64>, max: Option<f64>, step: Option<f64>, v: f64) -> String {
    if ty == SettingType::Int {
        return to_js_string(v);
    }
    if min == Some(0.0) && max == Some(1.0) {
        return format!("{}%", to_js_string(math::round(v * 100.0)));
    }
    to_fixed(v, decimals(step.unwrap_or(0.1), 2))
}

/// `fmtSetting(d, v)`
pub fn fmt_setting(d: &SettingDef, v: Option<&Value>) -> String {
    match v {
        Some(Value::Bool(b)) => (if *b { "on" } else { "off" }).into(),
        Some(Value::Number(n)) => fmt_num_setting(d.ty, d.min, d.max, d.step, n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        _ => "undefined".into(),
    }
}

/// `String(v)` of a setting value
fn str_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => to_js_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "null".into(),
        None => "undefined".into(),
        Some(v) => v.to_string(),
    }
}

/// Label text with every search word wrapped in <mark>.
pub fn marked(text: &str, words: &[String]) -> Vec<Kid> {
    let ws: Vec<&String> = words.iter().filter(|w| !w.is_empty()).collect();
    if ws.is_empty() {
        return vec![text.into()];
    }
    // (indices in UTF-16 units, as the TS slices; the labels are plain text)
    let t16: Vec<u16> = text.encode_utf16().collect();
    let l16: Vec<u16> = lower(text).encode_utf16().collect();
    let find = |w: &[u16], from: usize| -> Option<usize> { (from..=l16.len().saturating_sub(w.len())).find(|&i| i + w.len() <= l16.len() && &l16[i..i + w.len()] == w) };
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for w in ws {
        let w16: Vec<u16> = w.encode_utf16().collect();
        let mut i = find(&w16, 0);
        while let Some(at) = i {
            hits.push((at, at + w16.len()));
            i = find(&w16, at + w16.len());
        }
    }
    if hits.is_empty() {
        return vec![text.into()];
    }
    hits.sort_by_key(|h| h.0);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for r in hits {
        match merged.last_mut() {
            Some(last) if r.0 <= last.1 => last.1 = last.1.max(r.1),
            _ => merged.push(r),
        }
    }
    let sl = |a: usize, b: usize| String::from_utf16_lossy(&t16[a.min(t16.len())..b.min(t16.len())]);
    let mut out: Vec<Kid> = Vec::new();
    let mut p = 0;
    for (a, b) in merged {
        if a > p {
            out.push(sl(p, a).into());
        }
        out.push(h("mark").k(sl(a, b)).into());
        p = b;
    }
    if p < t16.len() {
        out.push(sl(p, t16.len()).into());
    }
    out
}

fn reset_btn(label: &str, onclick: impl Fn() + 'static) -> HtmlElement {
    h("button")
        .a("class", "pa-reset")
        .a("type", "button")
        .a("title", format!("Reset {label} to its default"))
        .a("aria-label", format!("Reset {label}"))
        .on("click", move |_| onclick())
        .k("Reset")
        .html()
}

fn switch_input(id: &str, onchange: impl Fn(bool) + 'static) -> HtmlInputElement {
    let inp: HtmlInputElement = h("input").a("class", "pa-switch").a("type", "checkbox").a("role", "switch").a("id", id).cast();
    let i2 = inp.clone();
    listen(&inp, "input", move |_| onchange(i2.checked()));
    inp
}

fn not_focused(el: &Element) -> bool {
    doc().active_element().as_ref() != Some(el)
}

struct Touch {
    x: f64,
    y: f64,
    start: String,
    decided: bool,
    held: bool,
}

/// Slider input that is safe to scroll past on touch screens: touching the track makes the browser
/// jump the value at once, so for touch we hold the value until the finger clearly moves sideways
/// (or lifts without scrolling). If the browser takes the gesture for a scroll, the value is put back.
fn on_slide(range: &HtmlInputElement, apply: impl Fn() + 'static) {
    let t: Rc<RefCell<Option<Touch>>> = Rc::new(RefCell::new(None));
    let apply = Rc::new(apply);
    {
        let (t, r) = (t.clone(), range.clone());
        listen(range, "pointerdown", move |e| {
            let e: PointerEvent = e.unchecked_into();
            // pointerdown fires before the browser moves the value, so this is the value to restore
            *t.borrow_mut() = (e.pointer_type() == "touch").then(|| Touch { x: e.client_x() as f64, y: e.client_y() as f64, start: r.value(), decided: false, held: false });
        });
    }
    {
        let (t, apply) = (t.clone(), apply.clone());
        listen(range, "pointermove", move |e| {
            let e: PointerEvent = e.unchecked_into();
            let mut run = false;
            if let Some(tt) = t.borrow_mut().as_mut() {
                if tt.decided {
                    return;
                }
                let dx = math::abs(e.client_x() as f64 - tt.x);
                let dy = math::abs(e.client_y() as f64 - tt.y);
                if dx > 6.0 && dx > dy {
                    tt.decided = true;
                    if tt.held {
                        tt.held = false;
                        run = true;
                    }
                }
            }
            if run {
                apply();
            }
        });
    }
    {
        let (t, r) = (t.clone(), range.clone());
        listen(range, "pointercancel", move |_| {
            if let Some(tt) = t.borrow().as_ref() {
                if !tt.decided {
                    r.set_value(&tt.start);
                }
            }
            *t.borrow_mut() = None;
        });
    }
    {
        let (t, apply) = (t.clone(), apply.clone());
        listen(range, "pointerup", move |_| {
            let held = t.borrow().as_ref().is_some_and(|tt| tt.held);
            if held {
                apply();
            }
            *t.borrow_mut() = None;
        });
    }
    listen(range, "input", move |_| {
        if let Some(tt) = t.borrow_mut().as_mut() {
            if !tt.decided {
                tt.held = true;
                return;
            }
        }
        apply();
    });
}

/// `Number(s)` with `s.trim() === ''` treated as no number
fn parse_num(s: &str) -> Option<f64> {
    let n = js_sys::Number::from(wasm_bindgen::JsValue::from_str(s)).value_of();
    if !n.is_finite() || s.trim().is_empty() {
        return None;
    }
    Some(n)
}

// ---------------------------------------------------------------- generation settings
pub fn setting_row(model: &Rc<SettingsModel>, d: &SettingDef, prefix: &str) -> Row {
    let d = Rc::new(d.clone());
    let id = uid(&format!("{prefix}-{}", d.key));
    let lbl = h("span").a("class", "pa-set-lbl").k(d.label).el();
    let label = h("label").a("for", &id).a("class", "pa-set-label").k(&lbl).el();
    let val = h("span").a("class", "pa-set-val pa-num").ao("aria-hidden", (d.ty == SettingType::Bool).then_some("true")).el();
    let reset = {
        let (m, k) = (model.clone(), d.key);
        reset_btn(d.label, move || {
            if let Some(v) = m.def(k) {
                m.set(k, v)
            }
        })
    };
    let help = h("p").a("class", "pa-set-help").a("id", format!("{id}-help")).k(d.help).el();
    let note = h("p").a("class", "pa-set-note").a("id", format!("{id}-note")).a("aria-live", "polite").el();
    let ty = match d.ty {
        SettingType::Int => "int",
        SettingType::Float => "float",
        SettingType::Bool => "bool",
    };
    let el = h("div").a("class", format!("pa-set is-{ty}")).a("data-key", d.key).html();

    let sync: Box<dyn Fn()> = if d.ty == SettingType::Bool {
        let (m, k) = (model.clone(), d.key);
        let sw = switch_input(&id, move |v| m.set(k, Value::Bool(v)));
        sw.set_attribute("aria-describedby", &format!("{id}-help {id}-note")).unwrap();
        crate::dom::append(&el, h("div").a("class", "pa-set-top").k(&label).k(&reset).k(Element::from(sw.clone())));
        crate::dom::append(&el, &help);
        crate::dom::append(&el, &note);
        let m = model.clone();
        Box::new(move || sw.set_checked(m.get(k) == Some(Value::Bool(true))))
    } else {
        let step = d.step.unwrap_or(if d.ty == SettingType::Int { 1.0 } else { 0.01 });
        let range: HtmlInputElement = h("input")
            .a("type", "range")
            .a("id", &id)
            .ao("min", d.min.map(to_js_string))
            .ao("max", d.max.map(to_js_string))
            .a("step", to_js_string(step))
            .a("aria-describedby", format!("{id}-help {id}-note"))
            .cast();
        let dd = d.clone();
        let parse = Rc::new(move |s: &str| -> Option<f64> {
            let n = parse_num(s)?;
            let c = math::max(dd.min.unwrap(), math::min(dd.max.unwrap(), n));
            Some(if dd.ty == SettingType::Int { math::round(c) } else { c })
        });
        let num: Option<HtmlInputElement> = (d.ty == SettingType::Int).then(|| {
            h("input")
                .a("type", "number")
                .a("id", format!("{id}-n"))
                .a("class", "pa-num-in")
                .ao("min", d.min.map(to_js_string))
                .ao("max", d.max.map(to_js_string))
                .a("step", to_js_string(d.step.unwrap_or(1.0)))
                .a("inputmode", "numeric")
                .cast()
        });
        {
            let (m, r, p, v2, n2, dd) = (model.clone(), range.clone(), parse.clone(), val.clone(), num.clone(), d.clone());
            on_slide(&range, move || {
                let Some(v) = p(&r.value()) else { return };
                m.set(dd.key, jnum(v));
                set_text(&v2, &fmt_num_setting(dd.ty, dd.min, dd.max, dd.step, v));
                if let Some(n) = &n2 {
                    n.set_value(&to_js_string(v));
                }
            });
        }
        let ctl = h("div").a("class", "pa-set-ctl").k(Element::from(range.clone())).el();
        if let Some(n) = &num {
            {
                let (m, r, p, n2, k) = (model.clone(), range.clone(), parse.clone(), n.clone(), d.key);
                listen(n, "input", move |_| {
                    let Some(v) = p(&n2.value()) else { return };
                    m.set(k, jnum(v));
                    r.set_value(&to_js_string(v));
                });
            }
            {
                let (m, n2, k) = (model.clone(), n.clone(), d.key);
                listen(n, "blur", move |_| n2.set_value(&str_of(m.get(k).as_ref())));
            }
            crate::dom::append(&ctl, h("label").a("for", format!("{id}-n")).a("class", "pa-sr").k(format!("{} value", d.label)));
            crate::dom::append(&ctl, Element::from(n.clone()));
        } else {
            crate::dom::append(&ctl, &val);
        }
        crate::dom::append(&el, h("div").a("class", "pa-set-top").k(&label).k(&reset));
        crate::dom::append(&el, &ctl);
        crate::dom::append(&el, &help);
        crate::dom::append(&el, &note);
        let (m, dd) = (model.clone(), d.clone());
        Box::new(move || {
            let v = m.get(dd.key);
            if not_focused(&range) {
                range.set_value(&str_of(v.as_ref()));
            }
            if let Some(n) = &num {
                if not_focused(n) {
                    n.set_value(&str_of(v.as_ref()));
                }
            }
            set_text(&val, &fmt_setting(&dd, v.as_ref()));
        })
    };

    let deps = depends(d.key);
    let dep_label = deps.map(|ds| ds.iter().map(|k| label_of(k)).collect::<Vec<_>>().join(" or "));
    let (m1, m2, d1, d2) = (model.clone(), model.clone(), d.clone(), d.clone());
    let (el2, lbl2) = (el.clone(), lbl.clone());
    Row {
        el,
        group: d.group.into(),
        text: setting_text(&d),
        sync: Box::new(move |_, _| {
            sync();
            let mod_ = m1.modified(d1.key);
            toggle_class(&el2, "is-mod", mod_);
            set_hidden(&reset, !mod_);
            let eff = m1.eff_val(d1.key);
            let asked = m1.get(d1.key);
            let inert = deps.is_some_and(|ds| !ds.iter().any(|k| m1.eff_val(k) == Some(Value::Bool(true))));
            toggle_class(&el2, "is-inert", inert);
            if !crate::json::same_prim(eff.as_ref(), asked.as_ref()) {
                set_text(&note, &format!("Using {} in this world (you asked for {}): limited by other settings.", fmt_setting(&d1, eff.as_ref()), fmt_setting(&d1, asked.as_ref())));
                note.set_class_name("pa-set-note is-warn");
            } else if inert {
                set_text(&note, &format!("No effect right now: needs {} on.", dep_label.clone().unwrap_or_default()));
                note.set_class_name("pa-set-note");
            } else {
                set_text(&note, "");
                note.set_class_name("pa-set-note");
            }
            set_hidden(&note, note.text_content().unwrap_or_default().is_empty());
        }),
        highlight: Box::new(move |words| replace_children(&lbl2, marked(d2.label, words))),
        changed: Box::new(move || if m2.modified(d.key) { 1.0 } else { 0.0 }),
    }
}

fn label_of(k: &str) -> String {
    setting_defs().iter().find(|d| d.key == k).map_or_else(|| k.to_string(), |d| d.label.to_string())
}

// ---------------------------------------------------------------- item settings
pub type FocusLoc = Rc<dyn Fn(&str)>;

/// `prefix-` + the id with everything but letters and digits removed
fn clean_id(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

pub fn item_row(model: &Rc<SettingsModel>, d: &ItemSettingDef, prefix: &str, world: &World, focus_loc: FocusLoc) -> Row {
    let d = Rc::new(d.clone());
    let def = world.items.get(d.id);
    let name = def.map_or(d.id.to_string(), |x| x.name.clone());
    let id = uid(&format!("{prefix}-{}", clean_id(d.id)));
    let glyph = || h("span").a("class", "pa-item-g").a("aria-hidden", "true").st("--chip-c", def.map_or("currentColor", |x| x.color.as_str())).k(def.map_or("?", |x| x.icon.as_str())).el();
    let lbl = h("span").a("class", "pa-set-lbl").k(&name).el();
    let help = h("p").a("class", "pa-set-help").a("id", format!("{id}-help")).k(d.help).el();
    let note = h("p").a("class", "pa-set-note").el();
    let reset = {
        let (m, d) = (model.clone(), d.clone());
        reset_btn(&name, move || {
            for &f in &d.fields {
                m.set_item(d.id, f, m.def_item(d.id, f));
            }
        })
    };
    let el = h("div").a("class", "pa-set pa-item").a("data-item", d.id).html();
    let mut syncers: Vec<Box<dyn Fn()>> = Vec::new();
    let is_tool = d.fields.contains(&ItemField::Enabled);
    let mut outcome: Option<Element> = None;
    let mut prices: Option<Element> = None;

    if is_tool {
        let (m, iid) = (model.clone(), d.id);
        let sw = switch_input(&id, move |v| m.set_item(iid, ItemField::Enabled, Some(Value::Bool(v))));
        sw.set_attribute("aria-describedby", &format!("{id}-help")).unwrap();
        crate::dom::append(&el, h("div").a("class", "pa-set-top").k(glyph()).k(h("label").a("for", &id).a("class", "pa-set-label").k(&lbl)).k(&reset).k(Element::from(sw.clone())));
        crate::dom::append(&el, &help);
        let m = model.clone();
        syncers.push(Box::new(move || sw.set_checked(m.get_item(iid, ItemField::Enabled) != Some(Value::Bool(false)))));
        let mut seg = |field: ItemField, title: &str, options: Vec<(&'static str, &'static str, &'static str)>| -> Element {
            let gname = format!("{id}-{}", field_key(field));
            let bx = h("div").a("class", "pa-seg").a("role", "radiogroup").a("aria-label", format!("{title}: {name}")).el();
            let mut inputs: Vec<HtmlInputElement> = Vec::new();
            for (value, label, help) in options {
                let oid = format!("{gname}-{value}");
                let r: HtmlInputElement = h("input").a("type", "radio").a("name", &gname).a("id", &oid).a("value", value).a("class", "pa-seg-in").a("aria-description", help).cast();
                let (m, r2) = (model.clone(), r.clone());
                listen(&r, "input", move |_| {
                    if r2.checked() {
                        m.set_item(iid, field, Some(Value::String(value.into())));
                    }
                });
                inputs.push(r.clone());
                crate::dom::append(&bx, Element::from(r));
                crate::dom::append(&bx, h("label").a("for", &oid).a("class", "pa-seg-l").a("title", help).k(label));
            }
            let m = model.clone();
            syncers.push(Box::new(move || {
                let v = m.get_item(iid, field);
                for r in &inputs {
                    r.set_checked(v.as_ref().and_then(Value::as_str) == Some(r.value().as_str()));
                }
            }));
            h("div").a("class", "pa-seg-row").k(h("span").a("class", "pa-tf-k").k(title)).k(bx).el()
        };
        if d.fields.contains(&ItemField::Order) {
            let o = seg(ItemField::Order, "When", ORDER_OPTIONS.iter().map(|o| (crate::json::order_str(o.value), o.label, o.help)).collect());
            crate::dom::append(&el, o);
        }
        if d.fields.contains(&ItemField::Home) {
            let o = seg(ItemField::Home, "Where", HOME_OPTIONS.iter().map(|o| (crate::json::home_str(o.value), o.label, o.help)).collect());
            crate::dom::append(&el, o);
        }
        let o = h("div").a("class", "pa-outcome").el();
        crate::dom::append(&el, &o);
        outcome = Some(o);
    }
    if d.fields.contains(&ItemField::Cap) {
        let (lo, hi) = d.cap_range.unwrap_or((1.0, 999.0));
        let range: HtmlInputElement = h("input").a("type", "range").a("id", &id).a("min", to_js_string(lo)).a("max", to_js_string(hi)).a("step", "1").a("aria-describedby", format!("{id}-help")).cast();
        let num_in: HtmlInputElement =
            h("input").a("type", "number").a("id", format!("{id}-n")).a("class", "pa-num-in").a("min", to_js_string(lo)).a("max", to_js_string(hi)).a("step", "1").a("inputmode", "numeric").cast();
        let unit = h("span").a("class", "pa-set-val pa-num").el();
        let parse = move |s: &str| parse_num(s).map(|n| math::round(math::max(lo, math::min(hi, n))));
        let iid = d.id;
        {
            let (m, r, n, u) = (model.clone(), range.clone(), num_in.clone(), unit.clone());
            on_slide(&range, move || {
                let Some(v) = parse(&r.value()) else { return };
                m.set_item(iid, ItemField::Cap, Some(jnum(v)));
                n.set_value(&to_js_string(v));
                set_text(&u, &format!("carry up to {}", to_js_string(v)));
            });
        }
        {
            let (m, r, n, u) = (model.clone(), range.clone(), num_in.clone(), unit.clone());
            listen(&num_in, "input", move |_| {
                let Some(v) = parse(&n.value()) else { return };
                m.set_item(iid, ItemField::Cap, Some(jnum(v)));
                r.set_value(&to_js_string(v));
                set_text(&u, &format!("carry up to {}", to_js_string(v)));
            });
        }
        {
            let (m, n) = (model.clone(), num_in.clone());
            listen(&num_in, "blur", move |_| n.set_value(&str_of(m.get_item(iid, ItemField::Cap).as_ref())));
        }
        crate::dom::append(&el, h("div").a("class", "pa-set-top").k(glyph()).k(h("label").a("for", &id).a("class", "pa-set-label").k(&lbl).k(h("span").a("class", "pa-sr").k(" capacity"))).k(&unit).k(&reset));
        crate::dom::append(
            &el,
            h("div").a("class", "pa-set-ctl").k(Element::from(range.clone())).k(h("label").a("for", format!("{id}-n")).a("class", "pa-sr").k(format!("{name} capacity value"))).k(Element::from(num_in.clone())),
        );
        crate::dom::append(&el, &help);
        let m = model.clone();
        syncers.push(Box::new(move || {
            let v = m.get_item(iid, ItemField::Cap);
            if not_focused(&range) {
                range.set_value(&str_of(v.as_ref()));
            }
            if not_focused(&num_in) {
                num_in.set_value(&str_of(v.as_ref()));
            }
            set_text(&unit, &format!("carry up to {}", str_of(v.as_ref())));
        }));
        if d.id == "rupees" || d.id == "wallet" {
            let p = h("div").a("class", "pa-prices").el();
            crate::dom::append(&el, &p);
            prices = Some(p);
        }
    }
    crate::dom::append(&el, &note);

    let (m1, m2, d1, d2) = (model.clone(), model.clone(), d.clone(), d.clone());
    let (el2, lbl2, name2) = (el.clone(), lbl.clone(), name.clone());
    let outcome_key = RefCell::new(String::new());
    let prices_key = RefCell::new(String::new());
    Row {
        el,
        group: "Items".into(),
        text: item_text(&d, Some(world)),
        sync: Box::new(move |w, ix| {
            for s in &syncers {
                s();
            }
            let mod_ = d1.fields.iter().any(|&f| m1.modified_item(d1.id, f));
            toggle_class(&el2, "is-mod", mod_);
            set_hidden(&reset, !mod_);
            let off = is_tool && m1.eff_item(d1.id, ItemField::Enabled) == Some(Value::Bool(false));
            toggle_class(&el2, "is-off", off);
            // consumables whose container tool is switched off
            let container = w.and_then(|w| w.items.get(d1.id)).and_then(|x| x.container.clone()).filter(|c| !c.is_empty());
            let cont_off = container.as_ref().is_some_and(|c| m1.eff_item(c, ItemField::Enabled) == Some(Value::Bool(false)));
            toggle_class(&el2, "is-inert", cont_off);
            let cap_asked = m1.get_item(d1.id, ItemField::Cap);
            let cap_eff = m1.eff_item(d1.id, ItemField::Cap);
            if cap_asked.is_some() && !crate::json::same_prim(cap_asked.as_ref(), cap_eff.as_ref()) {
                set_text(&note, &format!("Using {} in this world: limited by other settings.", str_of(cap_eff.as_ref())));
            } else if cont_off {
                let c = container.clone().unwrap();
                let cn = w.and_then(|w| w.items.get(&c)).map_or(c, |x| x.name.clone());
                set_text(&note, &format!("No effect right now: needs {cn} enabled."));
            } else {
                set_text(&note, "");
            }
            set_hidden(&note, note.text_content().unwrap_or_default().is_empty());
            if let (Some(outcome), Some(w), Some(ix)) = (&outcome, w, ix) {
                let o = tool_outcome(w, ix, d1.id, off, &focus_loc);
                if o.0 != *outcome_key.borrow() {
                    *outcome_key.borrow_mut() = o.0;
                    replace_children(outcome, o.1);
                }
            }
            if let (Some(prices), Some(w)) = (&prices, w) {
                let p = price_line(w, d1.id);
                if p.0 != *prices_key.borrow() {
                    *prices_key.borrow_mut() = p.0;
                    replace_children(prices, p.1);
                }
            }
        }),
        highlight: Box::new(move |words| replace_children(&lbl2, marked(&name2, words))),
        changed: Box::new(move || d2.fields.iter().filter(|&&f| m2.modified_item(d2.id, f)).count() as f64),
    }
}

/// What happened to a tool in this world: where and when it was found, what it opens.
fn tool_outcome(w: &World, ix: &Index, id: &str, off: bool, focus_loc: &FocusLoc) -> (String, Vec<Kid>) {
    let checks: Vec<_> = w.graph.checks.iter().filter(|c| c.item == id).collect();
    if off || checks.is_empty() {
        let t = if off { "Not in this world." } else { "Not placed in this world." };
        return (t.into(), vec![h("span").a("class", "pa-muted").k(t).into()]);
    }
    let g = content::gate(id);
    let mut asks = vec![id.to_string()];
    if let Some(s) = g.and_then(|g| g.spends.clone()).filter(|s| !s.is_empty()) {
        asks.push(s);
    }
    let mentions = |r: &pcore::types::Req| {
        let mut s = jsnum::JsSet::new();
        req_items(r, &mut s);
        let hit = s.iter().any(|x: &String| asks.contains(x));
        hit
    };
    let n_edges = w.graph.edges.iter().filter(|e| mentions(&e.req)).count() as f64;
    let n_other = (w.graph.checks.iter().filter(|c| mentions(&c.req)).count() + w.graph.sources.iter().filter(|s| mentions(&s.req)).count()) as f64;
    let found: Vec<_> = checks.iter().map(|c| (c, w.solution.check_sphere.get(&c.id).copied(), ix.loc.get(&c.loc).map_or(c.loc.clone(), |l| l.name.clone()))).collect();
    let n = |x: f64| to_js_string(x);
    let pl = |x: f64| if x == 1.0 { "" } else { "s" };
    let opens = match g {
        Some(g) if n_edges + n_other != 0.0 => format!(
            "{} · {} gate{}{} {} for it",
            g.label,
            n(n_edges),
            pl(n_edges),
            if n_other != 0.0 { format!(" + {} other check{}", n(n_other), pl(n_other)) } else { String::new() },
            if n_edges + n_other == 1.0 { "asks" } else { "ask" }
        ),
        Some(g) => format!("{} · no gate asks for it this seed", g.label),
        None => format!(
            "{} gate{}{}",
            n(n_edges),
            if n_edges == 1.0 { " asks" } else { "s ask" },
            if n_other != 0.0 { format!(", plus {} other check{}", n(n_other), pl(n_other)) } else { String::new() }
        ),
    };
    let key = format!("{:?}|{opens}", found.iter().map(|f| (f.0.id.clone(), f.1)).collect::<Vec<_>>());
    let vbox = h("span").a("class", "pa-out-v").el();
    for (i, (c, k, where_)) in found.iter().enumerate() {
        let loc = c.loc.clone();
        let fl = focus_loc.clone();
        crate::dom::append(
            &vbox,
            h("span")
                .ko((i > 0).then_some(", "))
                .k(h("span").a("class", "pa-num pa-muted").k(match k {
                    Some(k) => format!("sphere {} · ", n(*k)),
                    None => "unreachable · ".into(),
                }))
                .k(h("button").a("class", "pa-link").a("type", "button").a("title", format!("Show {where_} on the map")).on("click", move |_| fl(&loc)).k(&c.label)),
        );
    }
    let nodes = vec![
        h("div").a("class", "pa-out").k(h("span").a("class", "pa-tf-k").k("Found")).k(vbox).into(),
        h("div").a("class", "pa-out").k(h("span").a("class", "pa-tf-k").k("Opens")).k(h("span").a("class", "pa-out-v").k(opens)).into(),
    ];
    (key, nodes)
}

/// Shop prices next to the wallet rows; a price above the capacity that pays for it is flagged.
fn price_line(w: &World, id: &str) -> (String, Vec<Kid>) {
    let s = &w.settings;
    let base = s.items.get("rupees").and_then(|x| x.cap).unwrap_or(99.0);
    let big = s.items.get("wallet").and_then(|x| x.cap).unwrap_or(300.0);
    let g = |k: &str| s.get(k).unwrap();
    let list: Vec<(&str, f64, f64, &str)> = if id == "rupees" {
        let mut l = vec![("Bombs", g("priceBombs").num(), base, "base wallet"), ("Arrows", g("priceArrows").num(), base, "base wallet")];
        if g("merchant").bool() && w.npcs.iter().any(|n| n.id == "merchant") {
            l.push(("Peddler heart", g("pricePeddlerHeart").num(), base, "base wallet"));
        }
        l
    } else {
        vec![("Shop heart", g("priceHeart").num(), big, "Big Wallet")]
    };
    let key = format!("{list:?}");
    let n = |x: f64| to_js_string(x);
    let bx = h("span").a("class", "pa-out-v").el();
    let tool_off = |t: &str| s.items.get(t).and_then(|x| x.enabled) == Some(false);
    let moot = |nm: &str| (nm == "Bombs" && tool_off("bombBag")) || (nm == "Arrows" && tool_off("bow"));
    for (i, (nm, p, cap, wallet)) in list.iter().enumerate() {
        if i > 0 {
            crate::dom::append(&bx, " · ");
        } else {
            crate::dom::append(&bx, "");
        }
        if moot(nm) {
            crate::dom::append(&bx, h("span").a("class", "pa-muted").a("title", "Not sold: the tool that carries it is off").k(format!("{nm} {} (unused)", n(*p))));
            continue;
        }
        let bad = p > cap;
        let el = h("span")
            .a("class", if bad { "pa-bad" } else { "" })
            .a(
                "title",
                if bad { format!("Costs {}, more than the {wallet} holds ({}): it can never be bought", n(*p), n(*cap)) } else { format!("Paid from the {wallet} ({})", n(*cap)) },
            )
            .k(format!("{nm} {}", n(*p)))
            .k(if bad { format!(" > {}", n(*cap)) } else { String::new() });
        crate::dom::append(&bx, el);
    }
    (key, vec![h("div").a("class", "pa-out").k(h("span").a("class", "pa-tf-k").k("Prices")).k(bx).into()])
}

// ---------------------------------------------------------------- graphics settings (generic over GRAPHICS_DEFS)
pub fn fmt_graphic(d: &GraphicsDef, v: Option<&GVal>) -> String {
    let Some(v) = v else { return String::new() };
    if d.ty == GType::Enum {
        let s = match v {
            GVal::Str(s) => s.clone(),
            GVal::Num(x) => to_js_string(*x),
            GVal::Bool(b) => b.to_string(),
        };
        return d.options.and_then(|o| o.iter().find(|o| o.value == s)).map_or(s, |o| o.label.to_string());
    }
    let x = match v {
        GVal::Num(x) => *x,
        GVal::Bool(b) => return (if *b { "on" } else { "off" }).into(),
        GVal::Str(s) => return s.clone(),
    };
    if d.ty == GType::Int {
        return to_js_string(x);
    }
    if d.min == Some(0.0) && d.max == Some(1.0) {
        return format!("{}%", to_js_string(math::round(x * 100.0)));
    }
    to_fixed(x, decimals(d.step.unwrap_or(0.1), 3))
}

/// A graphics row has no effect when its "master" in the same group is off: the master is another
/// def whose key (minus a plural s) prefixes this key, e.g. shadows -> shadowStrength, bloom -> bloomThreshold.
pub fn graphics_master(defs: &'static [GraphicsDef], d: &GraphicsDef) -> Option<&'static GraphicsDef> {
    defs.iter().find(|m| {
        if std::ptr::eq(*m, d) || m.key == d.key || m.group != d.group {
            return false;
        }
        let stem = m.key.strip_suffix('s').unwrap_or(m.key);
        stem.len() >= 3 && d.key.starts_with(stem) && d.key != m.key
    })
}
fn is_off(m: &GraphicsDef, v: &Option<GVal>) -> bool {
    match m.ty {
        GType::Bool => *v == Some(GVal::Bool(false)),
        GType::Enum => matches!(v, Some(GVal::Str(s)) if s == "off" || s == "none"),
        _ => matches!(v, Some(GVal::Num(x)) if m.min == Some(0.0) && *x == 0.0),
    }
}

pub fn graphics_row(model: &Rc<SettingsModel>, d: &'static GraphicsDef, defs: &'static [GraphicsDef], prefix: &str) -> Row {
    let id = uid(&format!("{prefix}-{}", clean_id(d.key)));
    let lbl = h("span").a("class", "pa-set-lbl").k(d.label).el();
    let label = h("label").a("for", &id).a("class", "pa-set-label").k(&lbl).el();
    let val = h("span").a("class", "pa-set-val pa-num").el();
    let reset = {
        let m = model.clone();
        reset_btn(d.label, move || m.set_g(d.key, gdefault(d)))
    };
    let help = h("p").a("class", "pa-set-help").a("id", format!("{id}-help")).k(d.help).el();
    let note = h("p").a("class", "pa-set-note").el();
    let ty = match d.ty {
        GType::Int => "int",
        GType::Float => "float",
        GType::Bool => "bool",
        GType::Enum => "enum",
    };
    let el = h("div").a("class", format!("pa-set is-{ty} is-gfx")).a("data-gkey", d.key).html();
    let master = graphics_master(defs, d);
    let top = |extra: Option<Element>| h("div").a("class", "pa-set-top").k(&label).k(&reset).ko(extra).el();

    let sync: Box<dyn Fn()> = if d.ty == GType::Bool {
        let m = model.clone();
        let sw = switch_input(&id, move |v| m.set_g(d.key, GVal::Bool(v)));
        sw.set_attribute("aria-describedby", &format!("{id}-help")).unwrap();
        crate::dom::append(&el, top(Some(sw.clone().into())));
        crate::dom::append(&el, &help);
        crate::dom::append(&el, &note);
        let m = model.clone();
        Box::new(move || sw.set_checked(m.get_g(d.key) == Some(GVal::Bool(true))))
    } else if d.ty == GType::Enum {
        let opts = d.options.unwrap_or(&[]);
        if opts.len() <= 4 {
            let bx = h("div").a("class", "pa-seg").a("role", "radiogroup").a("aria-labelledby", format!("{id}-l")).el();
            let mut inputs: Vec<HtmlInputElement> = Vec::new();
            for (i, o) in opts.iter().enumerate() {
                let oid = format!("{id}-{i}");
                let rid = if i == 0 { id.clone() } else { oid };
                let r: HtmlInputElement = h("input").a("type", "radio").a("name", &id).a("id", &rid).a("value", o.value).a("class", "pa-seg-in").ao("aria-description", o.help).cast();
                let (m, r2) = (model.clone(), r.clone());
                listen(&r, "input", move |_| {
                    if r2.checked() {
                        m.set_g(d.key, GVal::Str(o.value.into()));
                    }
                });
                inputs.push(r.clone());
                crate::dom::append(&bx, Element::from(r));
                crate::dom::append(&bx, h("label").a("for", &rid).a("class", "pa-seg-l").a("title", o.help.unwrap_or(o.label)).k(o.label));
            }
            label.set_id(&format!("{id}-l"));
            label.remove_attribute("for").unwrap();
            crate::dom::append(&el, top(None));
            crate::dom::append(&el, h("div").a("class", "pa-set-ctl").k(bx));
            crate::dom::append(&el, &help);
            crate::dom::append(&el, &note);
            let m = model.clone();
            Box::new(move || {
                let v = m.get_g(d.key);
                for r in &inputs {
                    r.set_checked(matches!(&v, Some(GVal::Str(s)) if *s == r.value()));
                }
            })
        } else {
            let sel = h("select").a("id", &id).a("class", "pa-select").a("aria-describedby", format!("{id}-help"));
            let sel: HtmlSelectElement = sel.ks(opts.iter().map(|o| h("option").a("value", o.value).ao("title", o.help).k(o.label))).cast();
            let (m, s2) = (model.clone(), sel.clone());
            listen(&sel, "input", move |_| m.set_g(d.key, GVal::Str(s2.value())));
            crate::dom::append(&el, top(None));
            crate::dom::append(&el, h("div").a("class", "pa-set-ctl").k(Element::from(sel.clone())));
            crate::dom::append(&el, &help);
            crate::dom::append(&el, &note);
            let m = model.clone();
            Box::new(move || {
                if not_focused(&sel) {
                    sel.set_value(&gstr(&m.get_g(d.key)));
                }
            })
        }
    } else {
        let (min, max) = (d.min.unwrap_or(0.0), d.max.unwrap_or(1.0));
        let step = d.step.unwrap_or(if d.ty == GType::Int { 1.0 } else { 0.01 });
        let range: HtmlInputElement = h("input").a("type", "range").a("id", &id).a("min", to_js_string(min)).a("max", to_js_string(max)).a("step", to_js_string(step)).a("aria-describedby", format!("{id}-help")).cast();
        {
            let (m, r, v2) = (model.clone(), range.clone(), val.clone());
            on_slide(&range, move || {
                let n = js_sys::Number::from(wasm_bindgen::JsValue::from_str(&r.value())).value_of();
                if !n.is_finite() {
                    return;
                }
                let v = if d.ty == GType::Int { math::round(n) } else { n };
                m.set_g(d.key, GVal::Num(v));
                set_text(&v2, &fmt_graphic(d, Some(&GVal::Num(v))));
            });
        }
        crate::dom::append(&el, top(None));
        crate::dom::append(&el, h("div").a("class", "pa-set-ctl").k(Element::from(range.clone())).k(&val));
        crate::dom::append(&el, &help);
        crate::dom::append(&el, &note);
        let m = model.clone();
        Box::new(move || {
            let v = m.get_g(d.key);
            if let (true, Some(GVal::Num(x))) = (not_focused(&range), &v) {
                range.set_value(&to_js_string(*x));
            }
            set_text(&val, &fmt_graphic(d, v.as_ref()));
        })
    };

    let (m1, m2) = (model.clone(), model.clone());
    let (el2, lbl2) = (el.clone(), lbl.clone());
    Row {
        el,
        group: d.group.into(),
        text: graphics_text(d),
        sync: Box::new(move |_, _| {
            sync();
            let mod_ = m1.modified_g(d.key);
            toggle_class(&el2, "is-mod", mod_);
            set_hidden(&reset, !mod_);
            let inert = master.is_some_and(|ms| is_off(ms, &m1.eff_g(ms.key)));
            toggle_class(&el2, "is-inert", inert);
            let (asked, eff) = (m1.get_g(d.key), m1.eff_g(d.key));
            let differ = !geq(&asked, &eff);
            let t = if differ {
                format!("Using {}: limited by the renderer.", fmt_graphic(d, eff.as_ref()))
            } else if inert {
                format!("No effect right now: {} is off.", master.unwrap().label)
            } else {
                String::new()
            };
            set_text(&note, &t);
            note.set_class_name(if differ { "pa-set-note is-warn" } else { "pa-set-note" });
            set_hidden(&note, t.is_empty());
        }),
        highlight: Box::new(move |words| replace_children(&lbl2, marked(d.label, words))),
        changed: Box::new(move || if !geq(&m2.eff_g(d.key), &m2.def_g(d.key)) { 1.0 } else { 0.0 }),
    }
}

fn gdefault(d: &GraphicsDef) -> GVal {
    match d.default {
        render::graphics::GDefault::Num(x) => GVal::Num(x),
        render::graphics::GDefault::Bool(b) => GVal::Bool(b),
        render::graphics::GDefault::Str(s) => GVal::Str(s.into()),
    }
}
/// `String(v)` of a graphics value
fn gstr(v: &Option<GVal>) -> String {
    match v {
        Some(GVal::Num(x)) => to_js_string(*x),
        Some(GVal::Bool(b)) => b.to_string(),
        Some(GVal::Str(s)) => s.clone(),
        None => "undefined".into(),
    }
}
