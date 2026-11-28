//! The graphics rows of `demo/src/ui/settingRows.ts` (see `setting_rows`), generic over GRAPHICS_DEFS.

use super::settings_model::{geq, SettingsModel};
use crate::dom::{h, listen, replace_children, set_hidden, set_text, toggle_class};
use jsnum::{math, to_fixed, to_js_string};
use render::graphics::{GType, GVal, GraphicsDef};
use std::rc::Rc;
use web_sys::{Element, HtmlInputElement, HtmlSelectElement};
use super::setting_rows::*;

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
