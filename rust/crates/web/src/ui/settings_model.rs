//! Port of `demo/src/ui/settingsModel.ts`.
//! Shared state for the Settings and Items tabs.
//! `cur` is what the user asked for; `eff` is what the current world was generated with (normalised by main).
//! They differ when a value was clamped by another setting; the UI shows both rather than fighting the user.
//!
//! The generation settings the user asked for are a loose JS object in the TS (an import can put any
//! value in it), so `cur` is a JSON value here; `normalizeSettings` makes it a GenSettings.

use crate::dom::{cancel_raf, raf};
use crate::json::{self, same, same_prim, settings_json, stringify};
use canon::serde_json::{Map, Value};
use pcore::settings::{count_changes, default_settings, item_setting_defs, normalize_settings, setting_defs, GenSettings, ItemField, SettingKey};
use pcore::types::World;
use render::graphics::{default_graphics, graphics_json, normalize_graphics, GVal, GraphicsSettings, GRAPHICS_DEFS};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub fn field_key(f: ItemField) -> &'static str {
    match f {
        ItemField::Enabled => "enabled",
        ItemField::Order => "order",
        ItemField::Home => "home",
        ItemField::Cap => "cap",
    }
}

type Send<T> = Box<dyn Fn(T)>;

pub struct SettingsModel {
    pub defaults: Value,
    pub cur: RefCell<Value>,
    pub eff: RefCell<Value>,
    raf: Cell<i32>,
    pending: Cell<bool>,
    /// a change was asked for and the world made with it has not arrived yet
    waiting: Cell<bool>,
    /// the world asked for last was never made (its generation was stopped, or gave up): the world
    /// on screen is an older one
    unmade: Cell<bool>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
    // graphics: same asked/effective split, but applying them never regenerates the world
    pub g_defaults: GraphicsSettings,
    pub g_cur: RefCell<GraphicsSettings>,
    pub g_eff: RefCell<GraphicsSettings>,
    g_raf: Cell<i32>,
    g_pending: Cell<bool>,
    send: Send<Value>,
    send_g: Send<GraphicsSettings>,
}

/// `obj[k]`
fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}

impl SettingsModel {
    pub fn new(send: impl Fn(Value) + 'static, send_g: impl Fn(GraphicsSettings) + 'static) -> Rc<Self> {
        let d = settings_json(&default_settings());
        Rc::new(Self {
            defaults: d.clone(),
            cur: RefCell::new(d.clone()),
            eff: RefCell::new(d),
            raf: Cell::new(0),
            pending: Cell::new(false),
            waiting: Cell::new(false),
            unmade: Cell::new(false),
            listeners: RefCell::new(Vec::new()),
            g_defaults: default_graphics(),
            g_cur: RefCell::new(default_graphics()),
            g_eff: RefCell::new(default_graphics()),
            g_raf: Cell::new(0),
            g_pending: Cell::new(false),
            send: Box::new(send),
            send_g: Box::new(send_g),
        })
    }

    pub fn set_graphics(&self, g: &GraphicsSettings) {
        *self.g_eff.borrow_mut() = g.clone();
        let norm = normalize_graphics(Some(&graphics_json(&self.g_cur.borrow())));
        if !self.g_pending.get() && !same(&graphics_json(&norm), &graphics_json(g)) {
            *self.g_cur.borrow_mut() = g.clone();
        }
        self.emit();
    }
    pub fn get_g(&self, key: &str) -> Option<GVal> {
        self.g_cur.borrow().get(key).cloned().or_else(|| self.g_defaults.get(key).cloned())
    }
    pub fn eff_g(&self, key: &str) -> Option<GVal> {
        self.g_eff.borrow().get(key).cloned().or_else(|| self.g_defaults.get(key).cloned())
    }
    pub fn def_g(&self, key: &str) -> Option<GVal> {
        self.g_defaults.get(key).cloned()
    }
    pub fn modified_g(&self, key: &str) -> bool {
        !geq(&self.get_g(key), &self.def_g(key)) || !geq(&self.eff_g(key), &self.def_g(key))
    }
    pub fn set_g(self: &Rc<Self>, key: &str, v: GVal) {
        if self.g_cur.borrow().get(key).is_some_and(|c| geq(&Some(c.clone()), &Some(v.clone()))) {
            return;
        }
        // `{ ...gCur, [key]: v }`
        let mut next = self.g_cur.borrow().clone();
        next.set(key, v);
        *self.g_cur.borrow_mut() = next;
        self.schedule_g(false);
    }
    pub fn replace_graphics(self: &Rc<Self>, next: GraphicsSettings) {
        *self.g_cur.borrow_mut() = next;
        self.schedule_g(true);
    }
    pub fn graphics_changes(&self) -> f64 {
        let mut n = 0.0;
        for d in GRAPHICS_DEFS {
            if !geq(&self.eff_g(d.key), &self.def_g(d.key)) || !geq(&self.get_g(d.key), &self.def_g(d.key)) {
                n += 1.0;
            }
        }
        n
    }
    pub fn gen_changes(&self) -> f64 {
        let eff = normalize_settings(Some(&self.eff.borrow()));
        count_changes(&eff).max(count_changes(&normalize_settings(Some(&self.cur.borrow())))) as f64
    }
    fn schedule_g(self: &Rc<Self>, now: bool) {
        self.g_pending.set(true);
        self.emit();
        let me = Rc::downgrade(self);
        let fire = move || {
            if let Some(m) = me.upgrade() {
                m.g_raf.set(0);
                m.g_pending.set(false);
                let g = m.g_cur.borrow().clone();
                (m.send_g)(g);
            }
        };
        if now {
            if self.g_raf.get() != 0 {
                cancel_raf(self.g_raf.get());
            }
            fire();
            return;
        }
        if self.g_raf.get() != 0 {
            return;
        }
        self.g_raf.set(raf(move |_| fire()));
    }

    /// called with every new world; keeps the user's asked-for values unless the settings changed elsewhere
    pub fn set_world(&self, world: &World) {
        let eff = settings_json(&world.settings);
        self.waiting.set(self.pending.get());
        self.unmade.set(false);
        *self.eff.borrow_mut() = eff.clone();
        let norm = settings_json(&normalize_settings(Some(&self.cur.borrow())));
        if !self.pending.get() && !same(&norm, &eff) {
            *self.cur.borrow_mut() = eff;
        }
        self.emit();
    }

    pub fn destroy(&self) {
        if self.raf.get() != 0 {
            cancel_raf(self.raf.get());
        }
        if self.g_raf.get() != 0 {
            cancel_raf(self.g_raf.get());
        }
        self.listeners.borrow_mut().clear();
    }

    pub fn on_change(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }
    pub fn emit(&self) {
        let ls: Vec<_> = self.listeners.borrow().clone();
        for f in ls {
            f();
        }
    }

    pub fn get(&self, key: SettingKey) -> Option<Value> {
        prop(&self.cur.borrow(), key.name()).cloned()
    }
    /// Whether the world on screen is older than the settings asked for (a new one is on its way).
    pub fn waiting(&self) -> bool {
        self.waiting.get()
    }
    /// Whether the world asked for last was never made (stopped, or the generator gave up), so the
    /// world on screen is still the one from before.
    pub fn unmade(&self) -> bool {
        self.unmade.get()
    }
    /// A generation has started: the world on screen is older than what was asked for, if they differ.
    pub fn generation_started(&self) {
        self.unmade.set(false);
        let differs = !same(&settings_json(&normalize_settings(Some(&self.cur.borrow()))), &self.eff.borrow());
        self.waiting.set(self.waiting.get() || differs);
        self.emit();
    }
    /// The generation ended without a world (stopped, or gave up): nothing is on its way any more.
    pub fn generation_ended(&self) {
        self.waiting.set(false);
        self.unmade.set(true);
        self.emit();
    }
    pub fn eff_val(&self, key: SettingKey) -> Option<Value> {
        prop(&self.eff.borrow(), key.name()).cloned()
    }
    pub fn def(&self, key: SettingKey) -> Option<Value> {
        prop(&self.defaults, key.name()).cloned()
    }
    fn item_of(v: &Value, id: &str, f: ItemField) -> Option<Value> {
        prop(v, "items").and_then(|i| prop(i, id)).and_then(|it| prop(it, field_key(f))).cloned()
    }
    pub fn get_item(&self, id: &str, f: ItemField) -> Option<Value> {
        Self::item_of(&self.cur.borrow(), id, f)
    }
    pub fn eff_item(&self, id: &str, f: ItemField) -> Option<Value> {
        Self::item_of(&self.eff.borrow(), id, f)
    }
    pub fn def_item(&self, id: &str, f: ItemField) -> Option<Value> {
        Self::item_of(&self.defaults, id, f)
    }

    // "modified" means the user asked for something else. A default that other settings limit is not a change.
    pub fn modified(&self, key: SettingKey) -> bool {
        !same_prim(self.get(key).as_ref(), self.def(key).as_ref())
    }
    pub fn modified_item(&self, id: &str, f: ItemField) -> bool {
        !same_prim(self.get_item(id, f).as_ref(), self.def_item(id, f).as_ref())
    }

    pub fn set(self: &Rc<Self>, key: SettingKey, v: Value) {
        if same_prim(self.get(key).as_ref(), Some(&v)) {
            return;
        }
        if let Some(o) = self.cur.borrow_mut().as_object_mut() {
            o.insert(key.name().into(), v);
        }
        self.schedule(false);
    }
    pub fn set_item(self: &Rc<Self>, id: &str, f: ItemField, v: Option<Value>) {
        {
            let mut cur = self.cur.borrow_mut();
            let Some(o) = cur.as_object_mut() else { return };
            let items = o.entry("items").or_insert_with(|| Value::Object(Map::new()));
            let Some(items) = items.as_object_mut() else { return };
            // `cur.items[id] ??= {}` (a falsy value is replaced too)
            let it = items.entry(id).or_insert(Value::Null);
            if it.is_null() || it == &Value::Bool(false) {
                *it = Value::Object(Map::new());
            }
            let Some(it) = it.as_object_mut() else { return };
            if same_prim(it.get(field_key(f)), v.as_ref()) {
                return;
            }
            match v {
                Some(v) => {
                    it.insert(field_key(f).into(), v);
                }
                // (`it[f] = undefined` keeps the key; JSON.stringify leaves it out)
                None => {
                    it.shift_remove(field_key(f));
                }
            }
        }
        self.schedule(false);
    }
    /// replace everything (reset all, undo, import) and send right away
    pub fn replace(self: &Rc<Self>, next: Value) {
        *self.cur.borrow_mut() = json::parse(&stringify(&next, 0)).unwrap_or(Value::Null);
        self.schedule(true);
    }

    /// JSON with only the values that differ from the defaults
    pub fn diff_json(&self) -> String {
        let mut out = Map::new();
        let eff = self.eff.borrow();
        for d in setting_defs().iter() {
            let v = prop(&eff, d.key.name());
            if !same_prim(v, prop(&self.defaults, d.key.name())) {
                out.insert(d.key.name().into(), v.cloned().unwrap_or(Value::Null));
            }
        }
        let mut items = Map::new();
        for d in item_setting_defs() {
            for &f in &d.fields {
                let v = Self::item_of(&eff, d.id.name(), f);
                if !same_prim(v.as_ref(), Self::item_of(&self.defaults, d.id.name(), f).as_ref()) {
                    let e = items.entry(d.id.name()).or_insert_with(|| Value::Object(Map::new()));
                    if let (Some(e), Some(v)) = (e.as_object_mut(), v) {
                        e.insert(field_key(f).into(), v);
                    }
                }
            }
        }
        if !items.is_empty() {
            out.insert("items".into(), Value::Object(items));
        }
        let g = self.g_diff();
        if !g.is_empty() {
            out.insert("graphics".into(), Value::Object(g));
        }
        stringify(&Value::Object(out), 2)
    }
    fn g_diff(&self) -> Map<String, Value> {
        let mut g = Map::new();
        for d in GRAPHICS_DEFS {
            if !geq(&self.eff_g(d.key), &self.def_g(d.key)) {
                g.insert(d.key.into(), self.eff_g(d.key).map_or(Value::Null, |v| v.to_json()));
            }
        }
        g
    }

    /// JSON with only the non-default graphics values, as a plain object
    pub fn graphics_json(&self) -> String {
        stringify(&Value::Object(self.g_diff()), 2)
    }
    /// accepts a plain graphics object or the combined format with a top-level "graphics" key
    pub fn parse_graphics(&self, text: &str) -> Result<GraphicsSettings, String> {
        let raw = json::parse(text).ok_or("That is not valid JSON.")?;
        let Some(mut r) = raw.as_object().filter(|_| truthy(&raw)).cloned() else {
            return Err("Expected an object like {\"exposure\": 0.8}.".into());
        };
        if let Some(Value::Object(g)) = r.get("graphics").filter(|g| truthy(g)) {
            r = g.clone();
        }
        let keys: Vec<&String> = r.keys().collect();
        if !keys.is_empty() && !keys.iter().any(|k| GRAPHICS_DEFS.iter().any(|d| d.key == k.as_str())) {
            let first: Vec<&str> = keys.iter().take(3).map(|k| k.as_str()).collect();
            return Err(format!("No graphics settings in it ({}).", first.join(", ")));
        }
        let mut all = match graphics_json(&self.g_defaults) {
            Value::Object(o) => o,
            _ => Map::new(),
        };
        for (k, v) in r {
            all.insert(k, v);
        }
        Ok(normalize_graphics(Some(&Value::Object(all))))
    }

    /// parse pasted JSON on top of the defaults; throws with a readable message
    pub fn parse(&self, text: &str) -> Result<(Value, Option<GraphicsSettings>), String> {
        let raw = json::parse(text).ok_or("That is not valid JSON.")?;
        let Some(r) = raw.as_object().filter(|_| truthy(&raw)) else {
            return Err("Expected an object like {\"regions\": 5}.".into());
        };
        let defs = setting_defs();
        let known = |k: &str| defs.iter().any(|d| d.key.name() == k) || k == "items" || k == "graphics";
        let unknown: Vec<&String> = r.keys().filter(|k| !known(k)).collect();
        if unknown.len() == r.len() && !unknown.is_empty() {
            let first: Vec<&str> = unknown.iter().take(3).map(|k| k.as_str()).collect();
            return Err(format!("No known settings in it ({}).", first.join(", ")));
        }
        let mut next = settings_json(&default_settings());
        let o = next.as_object_mut().unwrap();
        for d in defs.iter() {
            if let Some(v) = r.get(d.key.name()) {
                o.insert(d.key.name().into(), v.clone());
            }
        }
        for (old,tiles) in [("worldW","tileWidth"),("worldH","tileHeight")] {
            if r.contains_key(old) && !r.contains_key(tiles) { o.remove(tiles); }
        }
        if let Some(Value::Object(items)) = r.get("items") {
            let ni = o.get_mut("items").and_then(Value::as_object_mut).unwrap();
            for (id, v) in items {
                if let Value::Object(v) = v {
                    let mut it = ni.get(id).and_then(Value::as_object).cloned().unwrap_or_default();
                    for (k, x) in v {
                        it.insert(k.clone(), x.clone());
                    }
                    ni.insert(id.clone(), Value::Object(it));
                }
            }
        }
        let graphics = match r.get("graphics") {
            Some(g @ Value::Object(_)) => Some(normalize_graphics(Some(g))),
            _ => None,
        };
        Ok((next, graphics))
    }

    fn schedule(self: &Rc<Self>, now: bool) {
        self.pending.set(true);
        self.waiting.set(true);
        self.unmade.set(false);
        self.emit();
        let me = Rc::downgrade(self);
        let fire = move || {
            if let Some(m) = me.upgrade() {
                m.raf.set(0);
                m.pending.set(false);
                let c = m.cur.borrow().clone();
                (m.send)(c);
            }
        };
        if now {
            if self.raf.get() != 0 {
                cancel_raf(self.raf.get());
            }
            // (the world made with them arrives later, like after any other change)
            fire();
            return;
        }
        if self.raf.get() != 0 {
            return;
        }
        self.raf.set(raf(move |_| fire()));
    }

    /// `normalizeSettings(cur)`
    pub fn cur_settings(&self) -> GenSettings {
        normalize_settings(Some(&self.cur.borrow()))
    }
}

/// JS truthiness of a JSON value
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `a === b` of two graphics values (undefined included)
pub fn geq(a: &Option<GVal>, b: &Option<GVal>) -> bool {
    match (a, b) {
        (Some(GVal::Num(x)), Some(GVal::Num(y))) => x == y,
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}
