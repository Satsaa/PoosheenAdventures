//! Port of `demo/src/ui/itemsTab.ts`.
//! Items tab: per-item settings (tools: on/off, when, where; consumables: capacity), with what each
//! tool actually did in the current world next to its controls. Built once, synced in place.

use super::setting_rows::{item_row, FocusLoc, Row};
use super::settings_model::SettingsModel;
use super::shared::{Index, Sel};
use super::tab::{TabCtx, TabView};
use crate::dom::{append, h, set_text};
use canon::serde_json::Value;
use jsnum::to_js_string;
use pcore::settings::{item_setting_defs, ItemField, ItemSettingDef};
use pcore::types::World;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use web_sys::{Element, HtmlElement};

pub struct ItemsTab {
    model: Rc<SettingsModel>,
    el: HtmlElement,
    summary: Element,
    rows: RefCell<Vec<Row>>,
    built: Cell<bool>,
    ctx: Rc<RefCell<Option<TabCtx>>>,
}

pub fn create_items_tab(model: &Rc<SettingsModel>) -> Rc<ItemsTab> {
    let t = Rc::new(ItemsTab {
        model: model.clone(),
        el: h("div").a("class", "pa-items").html(),
        summary: h("p").a("class", "pa-items-sum pa-num").a("aria-live", "polite").el(),
        rows: RefCell::new(Vec::new()),
        built: Cell::new(false),
        ctx: Rc::new(RefCell::new(None)),
    });
    let w = Rc::downgrade(&t);
    model.on_change(move || {
        if let Some(t) = w.upgrade() {
            t.sync();
        }
    });
    t
}

impl ItemsTab {
    fn build(&self, c: &TabCtx) {
        let defs = item_setting_defs();
        let tools: Vec<&ItemSettingDef> = defs.iter().filter(|d| d.fields.contains(&ItemField::Enabled)).collect();
        let caps: Vec<&ItemSettingDef> = defs.iter().filter(|d| !d.fields.contains(&ItemField::Enabled)).collect();
        let ctx = self.ctx.clone();
        let focus: FocusLoc = Rc::new(move |l: &str| {
            let cb = ctx.borrow().as_ref().map(|c| c.cb.clone());
            if let Some(cb) = cb {
                cb.focus_loc(l);
            }
        });
        let mk = |defs: &[&ItemSettingDef]| {
            let bx = h("div").a("class", "pa-item-list").el();
            for d in defs {
                let r = item_row(&self.model, d, "it", &c.world, focus.clone());
                append(&bx, &r.el);
                self.rows.borrow_mut().push(r);
            }
            bx
        };
        let a = mk(&tools);
        let b = mk(&caps);
        append(&self.el, &self.summary);
        append(&self.el, h("h3").a("class", "pa-label pa-sec-t").k("Tools and skills"));
        append(
            &self.el,
            h("p").a("class", "pa-note").k("Each tool opens one kind of gate. “When” biases where it lands in the progression, “Where” whether it can be a dungeon treasure. The lines under each show what happened in this world."),
        );
        append(&self.el, a);
        append(&self.el, h("h3").a("class", "pa-label pa-sec-t").k("Ammo and wallets"));
        append(&self.el, b);
        self.built.set(true);
    }

    fn sync(&self) {
        let Some(ctx) = self.ctx.borrow().clone() else { return };
        if !self.built.get() {
            return;
        }
        for r in self.rows.borrow().iter() {
            (r.sync)(Some(&ctx.world), Some(&ctx.ix));
        }
        set_text(&self.summary, &summarize(&ctx.world, &ctx.ix, &self.model));
    }
}

impl TabView for ItemsTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn keep_scroll(&self) -> bool {
        true
    }
    fn render(&self, c: &TabCtx) {
        *self.ctx.borrow_mut() = Some(c.clone());
        if !self.built.get() {
            self.build(c);
        }
        self.sync();
    }
    fn match_sel(&self, _sel: &Sel, _ctx: &TabCtx) -> Vec<Element> {
        vec![]
    }
}

fn summarize(w: &World, ix: &Index, model: &SettingsModel) -> String {
    let defs = item_setting_defs();
    let tool_ids: Vec<&str> = defs.iter().filter(|d| d.fields.contains(&ItemField::Enabled)).map(|d| d.id).collect();
    let on = tool_ids.iter().filter(|id| model.eff_item(id, ItemField::Enabled) != Some(Value::Bool(false))).count() as f64;
    let elder = w.npcs.iter().find(|n| n.id == "elder");
    let gifts = elder
        .and_then(|e| e.stages.first())
        .map_or(&[][..], |s| &s.offers[..])
        .iter()
        .filter_map(|c| ix.check.get(c).map(|c| c.item.clone()))
        .filter(|it| !it.is_empty() && tool_ids.contains(&it.as_str()))
        .count() as f64;
    let mut dungeons: Vec<String> = Vec::new();
    for c in &w.graph.checks {
        if !tool_ids.contains(&c.item.as_str()) {
            continue;
        }
        let mut n = ix.loc_node.get(&c.loc).cloned();
        while let Some(node) = n {
            if node.meta.place_kind.as_deref() == Some("dungeon") {
                if !dungeons.contains(&node.id) {
                    dungeons.push(node.id.clone());
                }
                break;
            }
            n = ix.parent.get(&node.id).cloned();
        }
    }
    let nd = dungeons.len() as f64;
    format!(
        "{} of {} tools enabled · {} handed over at the start · {} dungeon{} hold{} a tool",
        to_js_string(on),
        to_js_string(tool_ids.len() as f64),
        to_js_string(gifts),
        to_js_string(nd),
        if nd == 1.0 { "" } else { "s" },
        if nd == 1.0 { "s" } else { "" }
    )
}
