//! The item rows of `demo/src/ui/settingRows.ts` (see `setting_rows`).

use super::settings_model::{field_key, SettingsModel};
use super::shared::Index;
use crate::dom::{h, listen, replace_children, set_hidden, set_text, toggle_class, Kid};
use crate::json::num as jnum;
use canon::serde_json::Value;
use pcore::items::ItemId;
use pcore::req::req_items;
use pcore::settings::{ItemField, ItemSettingDef, HOME_OPTIONS, ORDER_OPTIONS};
use pcore::types::World;
use std::cell::RefCell;
use std::rc::Rc;
use web_sys::{Element, HtmlInputElement};
use super::setting_rows::*;

// ---------------------------------------------------------------- item settings
pub type FocusLoc = Rc<dyn Fn(&str)>;

pub fn item_row(model: &Rc<SettingsModel>, d: &ItemSettingDef, prefix: &str, world: &World, focus_loc: FocusLoc) -> Row {
    let d = Rc::new(d.clone());
    let def = world.items.get(d.id.name());
    let name = def.map_or(d.id.name().to_string(), |x| x.name.clone());
    let id = uid(&format!("{prefix}-{}", clean_id(d.id.name())));
    let glyph = || h("span").a("class", "pa-item-g").a("aria-hidden", "true").st("--chip-c", def.map_or("currentColor", |x| x.color.as_str())).k(def.map_or("?", |x| x.icon.as_str())).el();
    let lbl = h("span").a("class", "pa-set-lbl").k(&name).el();
    let help = h("p").a("class", "pa-set-help").a("id", format!("{id}-help")).k(d.help).el();
    let note = h("p").a("class", "pa-set-note").el();
    let reset = {
        let (m, d) = (model.clone(), d.clone());
        reset_btn(&name, move || {
            for &f in &d.fields {
                m.set_item(d.id.name(), f, m.def_item(d.id.name(), f));
            }
        })
    };
    let el = h("div").a("class", "pa-set pa-item").a("data-item", d.id.name()).html();
    let mut syncers: Vec<Box<dyn Fn()>> = Vec::new();
    let is_tool = d.fields.contains(&ItemField::Enabled);
    let mut outcome: Option<Element> = None;
    let mut prices: Option<Element> = None;

    if is_tool {
        let (m, iid) = (model.clone(), d.id.name());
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
        let (lo, hi) = d.cap_range.map_or((1.0, 999.0), |(lo, hi)| (f64::from(lo), f64::from(hi)));
        let range: HtmlInputElement = h("input").a("type", "range").a("id", &id).a("min", lo.to_string()).a("max", hi.to_string()).a("step", "1").a("aria-describedby", format!("{id}-help")).cast();
        let num_in: HtmlInputElement =
            h("input").a("type", "number").a("id", format!("{id}-n")).a("class", "pa-num-in").a("min", lo.to_string()).a("max", hi.to_string()).a("step", "1").a("inputmode", "numeric").cast();
        let unit = h("span").a("class", "pa-set-val pa-num").el();
        let parse = move |s: &str| parse_num(s).map(|n| (lo.max(hi.min(n)) + 0.5).floor());
        let iid = d.id.name();
        {
            let (m, r, n, u) = (model.clone(), range.clone(), num_in.clone(), unit.clone());
            on_slide(&range, move || {
                let Some(v) = parse(&r.value()) else { return };
                m.set_item(iid, ItemField::Cap, Some(jnum(v)));
                n.set_value(&v.to_string());
                set_text(&u, &format!("carry up to {}", v));
            });
        }
        {
            let (m, r, n, u) = (model.clone(), range.clone(), num_in.clone(), unit.clone());
            listen(&num_in, "input", move |_| {
                let Some(v) = parse(&n.value()) else { return };
                m.set_item(iid, ItemField::Cap, Some(jnum(v)));
                r.set_value(&v.to_string());
                set_text(&u, &format!("carry up to {}", v));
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
        if d.id == ItemId::Rupees || d.id == ItemId::Wallet {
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
            let mod_ = d1.fields.iter().any(|&f| m1.modified_item(d1.id.name(), f));
            toggle_class(&el2, "is-mod", mod_);
            set_hidden(&reset, !mod_);
            let off = is_tool && m1.eff_item(d1.id.name(), ItemField::Enabled) == Some(Value::Bool(false));
            toggle_class(&el2, "is-off", off);
            // consumables whose container tool is switched off
            let container = w.and_then(|w| w.items.get(d1.id.name())).and_then(|x| x.container.clone()).filter(|c| !c.is_empty());
            let cont_off = container.as_ref().is_some_and(|c| m1.eff_item(c, ItemField::Enabled) == Some(Value::Bool(false)));
            toggle_class(&el2, "is-inert", cont_off);
            let cap_asked = m1.get_item(d1.id.name(), ItemField::Cap);
            let cap_eff = m1.eff_item(d1.id.name(), ItemField::Cap);
            if cap_asked.is_some() && !crate::json::same_prim(cap_asked.as_ref(), cap_eff.as_ref()) && m1.waiting() {
                set_text(&note, &format!("Generating a world with {}…", str_of(cap_asked.as_ref())));
            } else if cap_asked.is_some() && !crate::json::same_prim(cap_asked.as_ref(), cap_eff.as_ref()) && m1.unmade() {
                set_text(&note, &format!("This world was made with {}. You asked for {}, but that world was not generated.", str_of(cap_eff.as_ref()), str_of(cap_asked.as_ref())));
            } else if cap_asked.is_some() && !crate::json::same_prim(cap_asked.as_ref(), cap_eff.as_ref()) {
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
                let o = tool_outcome(w, ix, d1.id.name(), off, &focus_loc);
                if o.0 != *outcome_key.borrow() {
                    *outcome_key.borrow_mut() = o.0;
                    replace_children(outcome, o.1);
                }
            }
            if let (Some(prices), Some(w)) = (&prices, w) {
                let p = price_line(w, d1.id.name());
                if p.0 != *prices_key.borrow() {
                    *prices_key.borrow_mut() = p.0;
                    replace_children(prices, p.1);
                }
            }
        }),
        highlight: Box::new(move |words| replace_children(&lbl2, marked(&name2, words))),
        changed: Box::new(move || d2.fields.iter().filter(|&&f| m2.modified_item(d2.id.name(), f)).count() as f64),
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
        let mut s = Vec::new();
        req_items(r, &mut s);
        let hit = s.iter().any(|x: &String| asks.contains(x));
        hit
    };
    let n_edges = w.graph.edges.iter().filter(|e| mentions(&e.req)).count() as f64;
    let n_other = (w.graph.checks.iter().filter(|c| mentions(&c.req)).count() + w.graph.sources.iter().filter(|s| mentions(&s.req)).count()) as f64;
    let found: Vec<_> = checks.iter().map(|c| (c, w.solution.check_sphere.get(&c.id).map(|&k| k as f64), ix.loc.get(&c.loc).map_or(c.loc.clone(), |l| l.name.clone()))).collect();
    let n = |x: f64| x.to_string();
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
    let base = s.items.get(ItemId::Rupees.name()).and_then(|x| x.cap).map_or(99.0, f64::from);
    let big = s.items.get(ItemId::Wallet.name()).and_then(|x| x.cap).map_or(300.0, f64::from);
    let list: Vec<(&str, f64, f64, &str)> = if id == ItemId::Rupees {
        let mut l = vec![("Bombs", f64::from(s.price_bombs), base, "base wallet"), ("Arrows", f64::from(s.price_arrows), base, "base wallet")];
        if s.merchant && w.npcs.iter().any(|n| n.id == "merchant") {
            l.push(("Peddler heart", f64::from(s.price_peddler_heart), base, "base wallet"));
        }
        l
    } else {
        vec![("Shop heart", f64::from(s.price_heart), big, "Big Wallet")]
    };
    let key = format!("{list:?}");
    let n = |x: f64| x.to_string();
    let bx = h("span").a("class", "pa-out-v").el();
    let tool_off = |t: &str| s.items.get(t).and_then(|x| x.enabled) == Some(false);
    let moot = |nm: &str| (nm == "Bombs" && tool_off(ItemId::BombBag.name())) || (nm == "Arrows" && tool_off(ItemId::Bow.name()));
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
