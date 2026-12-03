//! Ports of `demo/src/ui/settingsTab.ts` and `graphicsTab.ts`.
//! Settings tab: searchable generation settings (+ item settings in search results).
//! Graphics tab: how the map is drawn. Built generically from GRAPHICS_DEFS; never regenerates the world.

use super::config_tab::{ConfigSpec, ConfigTab};
use super::setting_rows::{graphics_row, graphics_text, item_row, item_text, matches, setting_row, setting_text, FocusLoc, Row};
use super::settings_model::SettingsModel;
use super::tab::TabCtx;
use crate::json::settings_json;
use pcore::settings::{default_settings, item_setting_defs, setting_defs, SettingKey};
use render::graphics::{default_graphics, GRAPHICS_DEFS};
use std::rc::Rc;

pub type JumpTo = Rc<dyn Fn(&str)>;

struct SettingsSpec {
    model: Rc<SettingsModel>,
    jump: JumpTo,
}

// Screen counts remain readable in settings from older versions. The editor
// uses exact tile dimensions, including the partial screens at map edges.
fn editable(key: SettingKey) -> bool {
    !matches!(key, SettingKey::WorldW | SettingKey::WorldH)
}

impl ConfigSpec for SettingsSpec {
    fn id(&self) -> &'static str {
        "pa-set"
    }
    fn intro(&self) -> &'static str {
        "Generation settings change the world: every change regenerates this seed. How it is drawn lives in the Graphics tab."
    }
    fn search_placeholder(&self) -> &'static str {
        "Search settings and items"
    }
    fn needs_world(&self) -> bool {
        true
    }
    fn build(&self, ctx: Option<&TabCtx>) -> Vec<(String, bool, Vec<Row>)> {
        let defs = setting_defs();
        let mut names: Vec<&str> = Vec::new();
        for d in defs.iter() {
            if !names.contains(&d.group) {
                names.push(d.group);
            }
        }
        let mut out = Vec::new();
        for name in names {
            let rows = defs.iter().filter(|x| x.group == name && editable(x.key)).map(|d| setting_row(&self.model, d, "s")).collect();
            out.push((name.to_string(), false, rows));
        }
        let ctx = ctx.expect("settings tab builds with a world");
        let cb = ctx.cb.clone();
        let focus: FocusLoc = Rc::new(move |l: &str| cb.focus_loc(l));
        let rows = item_setting_defs().iter().map(|d| item_row(&self.model, d, "si", &ctx.world, focus.clone())).collect();
        out.push(("Items".into(), true, rows));
        out
    }
    fn changes(&self) -> f64 {
        self.model.gen_changes()
    }
    fn reset_label(&self) -> &'static str {
        "Reset all"
    }
    fn reset_title(&self) -> &'static str {
        "Reset every generation and item setting (graphics are kept)"
    }
    fn reset(&self) -> Box<dyn FnOnce()> {
        let prev = crate::json::parse(&crate::json::stringify(&self.model.cur.borrow(), 0)).unwrap();
        self.model.replace(settings_json(&default_settings()));
        let m = self.model.clone();
        Box::new(move || m.replace(prev))
    }
    fn copy_label(&self) -> &'static str {
        "Copy settings"
    }
    fn copy_json(&self) -> String {
        self.model.diff_json()
    }
    fn import_label(&self) -> &'static str {
        "Paste settings JSON"
    }
    fn import_placeholder(&self) -> &'static str {
        r#"{"regions": 5, "items": {"sword": {"order": "start"}}}"#
    }
    fn import_json(&self, text: &str) -> Result<String, String> {
        let (gen, graphics) = self.model.parse(text)?;
        self.model.replace(gen);
        let had = graphics.is_some();
        if let Some(g) = graphics {
            self.model.replace_graphics(g);
        }
        Ok(if had { "Imported settings and graphics. Values out of range were clamped." } else { "Imported. Values out of range were clamped." }.into())
    }
    fn other_label(&self) -> &'static str {
        "Graphics"
    }
    fn other_count(&self, words: &[String], _ctx: Option<&TabCtx>) -> f64 {
        GRAPHICS_DEFS.iter().filter(|d| matches(&graphics_text(d), words)).count() as f64
    }
    fn other_jump(&self, query: &str) {
        (self.jump)(query)
    }
    fn on_subscribe(&self, f: Box<dyn Fn()>) {
        self.model.on_change(f);
    }
}

pub fn create_settings_tab(model: &Rc<SettingsModel>, jump_to: JumpTo) -> Rc<ConfigTab> {
    ConfigTab::new(Rc::new(SettingsSpec { model: model.clone(), jump: jump_to }))
}

struct GraphicsSpec {
    model: Rc<SettingsModel>,
    jump: JumpTo,
}

impl ConfigSpec for GraphicsSpec {
    fn id(&self) -> &'static str {
        "pa-gfx"
    }
    fn intro(&self) -> &'static str {
        "Graphics only change how the map is drawn. They apply instantly; the world stays the same."
    }
    fn search_placeholder(&self) -> &'static str {
        "Search graphics"
    }
    fn needs_world(&self) -> bool {
        false
    }
    fn build(&self, _ctx: Option<&TabCtx>) -> Vec<(String, bool, Vec<Row>)> {
        let mut names: Vec<&str> = Vec::new();
        for d in GRAPHICS_DEFS {
            if !names.contains(&d.group) {
                names.push(d.group);
            }
        }
        names.into_iter().map(|name| (name.to_string(), false, GRAPHICS_DEFS.iter().filter(|x| x.group == name).map(|d| graphics_row(&self.model, d, GRAPHICS_DEFS, "sg")).collect())).collect()
    }
    fn changes(&self) -> f64 {
        self.model.graphics_changes()
    }
    fn reset_label(&self) -> &'static str {
        "Reset graphics"
    }
    fn reset_title(&self) -> &'static str {
        "Reset every graphics setting (the world is not touched)"
    }
    fn reset(&self) -> Box<dyn FnOnce()> {
        let prev = self.model.g_cur.borrow().clone();
        self.model.replace_graphics(default_graphics());
        let m = self.model.clone();
        Box::new(move || m.replace_graphics(prev))
    }
    fn copy_label(&self) -> &'static str {
        "Copy graphics"
    }
    fn copy_json(&self) -> String {
        self.model.graphics_json()
    }
    fn import_label(&self) -> &'static str {
        "Paste graphics JSON"
    }
    fn import_placeholder(&self) -> &'static str {
        r#"{"exposure": 0.8, "bloom": 0.5}"#
    }
    fn import_json(&self, text: &str) -> Result<String, String> {
        let g = self.model.parse_graphics(text)?;
        self.model.replace_graphics(g);
        Ok("Imported graphics. Values out of range were clamped.".into())
    }
    fn other_label(&self) -> &'static str {
        "Settings"
    }
    fn other_count(&self, words: &[String], ctx: Option<&TabCtx>) -> f64 {
        let w = ctx.map(|c| &*c.world);
        (setting_defs().iter().filter(|d| editable(d.key) && matches(&setting_text(d), words)).count() + item_setting_defs().iter().filter(|d| matches(&item_text(d, w), words)).count()) as f64
    }
    fn other_jump(&self, query: &str) {
        (self.jump)(query)
    }
    fn on_subscribe(&self, f: Box<dyn Fn()>) {
        self.model.on_change(f);
    }
}

pub fn create_graphics_tab(model: &Rc<SettingsModel>, jump_to: JumpTo) -> Rc<ConfigTab> {
    ConfigTab::new(Rc::new(GraphicsSpec { model: model.clone(), jump: jump_to }))
}
