//! Port of `demo/src/ui/settingRows.ts`.
//! Row builders shared by the Settings and Items tabs. A row is built once and then synced in
//! place (values, markers, notes), so focus, caret and drag state survive live regeneration.

use super::settings_model::SettingsModel;
use super::shared::Index;
use crate::dom::{doc, h, listen, radix_string, replace_children, set_hidden, set_text, toggle_class, Kid};
use crate::json::num as jnum;
use canon::serde_json::Value;
use pcore::settings::{setting_defs, ItemField, ItemSettingDef, SettingDef, SettingKey, SettingType};
use pcore::types::World;
use render::graphics::GraphicsDef;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, PointerEvent};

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
pub fn depends(k: SettingKey) -> Option<&'static [SettingKey]> {
    use SettingKey::*;
    Some(match k {
        UnderworldSize | UnderworldRegions => &[Underworld],
        SkySize => &[Sky],
        ExtraStairs => &[Underworld, Sky],
        Ledges => &[Cliffs],
        PricePeddlerHeart => &[Merchant],
        _ => return None,
    })
}

/// JS `toLowerCase` (the texts here are ASCII and common letters)
pub(super) fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Search text of each kind of row (also used to count matches in the other tab).
pub fn setting_text(d: &SettingDef) -> String {
    lower(&format!("{} {} {} {} {}", d.label, d.group, d.help, d.keywords, d.key))
}
pub(super) fn kind_str(k: pcore::types::ItemKind) -> &'static str {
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
    let def = world.and_then(|w| w.items.get(d.id.name()));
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
    lower(&format!("{} {} {} {} items item {}", def.map_or(d.id.name(), |x| x.name.as_str()), d.id.name(), def.map_or("", |x| kind_str(x.kind)), d.help, field_words))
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
pub(super) fn uid(p: &str) -> String {
    let n = SEQ.with(|s| {
        let n = s.get();
        s.set(n + 1.0);
        n
    });
    format!("{p}-{}", radix_string(n, 36))
}

/// `String(step).split('.')[1]?.length`, at most `cap`
pub(super) fn decimals(step: f64, cap: usize) -> usize {
    if step >= 1.0 {
        return 0;
    }
    let s = step.to_string();
    std::cmp::min(cap, s.split('.').nth(1).map_or(0, str::len))
}

pub(super) fn fmt_num_setting(ty: SettingType, min: Option<f64>, max: Option<f64>, step: Option<f64>, v: f64) -> String {
    if ty == SettingType::Int {
        return v.to_string();
    }
    if min == Some(0.0) && max == Some(1.0) {
        return format!("{}%", (v * 100.0 + 0.5).floor());
    }
    format!("{v:.*}", decimals(step.unwrap_or(0.1), 2))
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
pub(super) fn str_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN).to_string(),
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

pub(super) fn reset_btn(label: &str, onclick: impl Fn() + 'static) -> HtmlElement {
    h("button")
        .a("class", "pa-reset")
        .a("type", "button")
        .a("title", format!("Reset {label} to its default"))
        .a("aria-label", format!("Reset {label}"))
        .on("click", move |_| onclick())
        .k("Reset")
        .html()
}

pub(super) fn switch_input(id: &str, onchange: impl Fn(bool) + 'static) -> HtmlInputElement {
    let inp: HtmlInputElement = h("input").a("class", "pa-switch").a("type", "checkbox").a("role", "switch").a("id", id).cast();
    let i2 = inp.clone();
    listen(&inp, "input", move |_| onchange(i2.checked()));
    inp
}

pub(super) fn not_focused(el: &Element) -> bool {
    doc().active_element().as_ref() != Some(el)
}

pub(super) struct Touch {
    x: f64,
    y: f64,
    start: String,
    decided: bool,
    held: bool,
}

/// Slider input that is safe to scroll past on touch screens: touching the track makes the browser
/// jump the value at once, so for touch we hold the value until the finger clearly moves sideways
/// (or lifts without scrolling). If the browser takes the gesture for a scroll, the value is put back.
pub(super) fn on_slide(range: &HtmlInputElement, apply: impl Fn() + 'static) {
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
                let dx = (e.client_x() as f64 - tt.x).abs();
                let dy = (e.client_y() as f64 - tt.y).abs();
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
pub(super) fn parse_num(s: &str) -> Option<f64> {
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
    let el = h("div").a("class", format!("pa-set is-{ty}")).a("data-key", d.key.name()).html();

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
            .ao("min", d.min.map(|x| x.to_string()))
            .ao("max", d.max.map(|x| x.to_string()))
            .a("step", step.to_string())
            .a("aria-describedby", format!("{id}-help {id}-note"))
            .cast();
        let dd = d.clone();
        let parse = Rc::new(move |s: &str| -> Option<f64> {
            let n = parse_num(s)?;
            let c = dd.min.unwrap().max(dd.max.unwrap().min(n));
            Some(if dd.ty == SettingType::Int { (c + 0.5).floor() } else { c })
        });
        let num: Option<HtmlInputElement> = (d.ty == SettingType::Int).then(|| {
            h("input")
                .a("type", "number")
                .a("id", format!("{id}-n"))
                .a("class", "pa-num-in")
                .ao("min", d.min.map(|x| x.to_string()))
                .ao("max", d.max.map(|x| x.to_string()))
                .a("step", d.step.unwrap_or(1.0).to_string())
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
                    n.set_value(&v.to_string());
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
                    r.set_value(&v.to_string());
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
    let dep_label = deps.map(|ds| ds.iter().map(|&k| label_of(k)).collect::<Vec<_>>().join(" or "));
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
            let inert = deps.is_some_and(|ds| !ds.iter().any(|k| m1.eff_val(*k) == Some(Value::Bool(true))));
            toggle_class(&el2, "is-inert", inert);
            if !crate::json::same_prim(eff.as_ref(), asked.as_ref()) && m1.waiting() {
                // (the world asked for is on its way: the progress line says how far it is)
                set_text(&note, "");
                note.set_class_name("pa-set-note");
            } else if !crate::json::same_prim(eff.as_ref(), asked.as_ref()) && m1.unmade() {
                set_text(&note, &format!("This world was made with {}. You asked for {}, but that world was not generated.", fmt_setting(&d1, eff.as_ref()), fmt_setting(&d1, asked.as_ref())));
                note.set_class_name("pa-set-note is-warn");
            } else if !crate::json::same_prim(eff.as_ref(), asked.as_ref()) {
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

pub(super) fn label_of(k: SettingKey) -> String {
    setting_defs().iter().find(|d| d.key == k).map_or_else(|| k.to_string(), |d| d.label.to_string())
}

/// `prefix-` + the id with everything but letters and digits removed
pub(super) fn clean_id(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

pub use super::graphics_rows::{fmt_graphic, graphics_master, graphics_row};
pub use super::item_rows::{item_row, FocusLoc};
