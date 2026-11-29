//! Port of `demo/src/core/settings.ts`.
//! Generation settings. One flat record plus per-item settings, described by metadata so a UI
//! (or a config file in the Rust port) can be generated from it. Same seed + same settings = same world.
//!
//! The tables themselves (`SETTING_DEFS`, ...) are in `settings_defs.rs`. Partial settings (what
//! `normalizeSettings` accepts: any JS value, from the UI, a saved file or a test) are a
//! `serde_json::Value`; a JSON `null` stands for `undefined`, and any non-number (a string such as
//! `"NaN"` included) for a number that is not finite: `normalizeSettings` treats them alike.

use crate::record::Record;
use canon::serde_json::{Map, Number, Value};
use canon::bin::Bin;
use canon::Canon;
use jsnum::math;
use std::cell::RefCell;
use std::rc::Rc;

pub use crate::settings_defs::{item_setting_defs, OptionDef, HOME_OPTIONS, ORDER_OPTIONS};

#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum ItemOrder {
    Start,
    Early,
    Any,
    Late,
}

#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum ItemHome {
    Any,
    Overworld,
    Dungeon,
}

#[derive(Canon, Bin, Clone, Debug, Default, PartialEq)]
pub struct ItemSetting {
    /** tools/skills: part of this world at all */
    pub enabled: Option<bool>,
    /** tools/skills: when in the progression it tends to appear; 'start' = the Elder hands it over */
    pub order: Option<ItemOrder>,
    /** tools/skills: loose in the world, or a dungeon's treasure */
    pub home: Option<ItemHome>,
    /** consumables and capacity upgrades: how many can be carried */
    pub cap: Option<f64>,
}

/// The value of one flat setting (`number | boolean`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingValue {
    Num(f64),
    Bool(bool),
}

impl SettingValue {
    pub fn num(self) -> f64 {
        match self {
            Self::Num(x) => x,
            Self::Bool(_) => panic!("not a number setting"),
        }
    }
    pub fn bool(self) -> bool {
        match self {
            Self::Bool(b) => b,
            Self::Num(_) => panic!("not a boolean setting"),
        }
    }
    /// as a JSON value (a number that is not finite becomes `null`, which `normalizeSettings`
    /// treats the same way)
    pub fn to_json(self) -> Value {
        match self {
            Self::Num(x) => Number::from_f64(x).map_or(Value::Null, Value::Number),
            Self::Bool(b) => Value::Bool(b),
        }
    }
}

impl From<f64> for SettingValue {
    fn from(x: f64) -> Self {
        Self::Num(x)
    }
}
impl From<bool> for SettingValue {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

trait FromSetting {
    fn from_setting(v: SettingValue) -> Self;
}
impl FromSetting for f64 {
    fn from_setting(v: SettingValue) -> Self {
        v.num()
    }
}
impl FromSetting for bool {
    fn from_setting(v: SettingValue) -> Self {
        v.bool()
    }
}

macro_rules! gen_settings {
    ($($field:ident: $ty:ty = $key:literal),* $(,)?) => {
        #[derive(Canon, Bin, Clone, Debug, PartialEq)]
        pub struct GenSettings {
            $(pub $field: $ty,)*
            pub items: Record<ItemSetting>,
        }

        impl GenSettings {
            /// every number 0, every flag false (filled in by `default_settings`)
            fn zero(items: Record<ItemSetting>) -> Self {
                Self { $($field: Default::default(),)* items }
            }
            /// `s[key]` for a flat setting (`SettingKey`); `None` for an unknown key.
            pub fn get(&self, key: &str) -> Option<SettingValue> {
                match key {
                    $($key => Some(SettingValue::from(self.$field)),)*
                    _ => None,
                }
            }
            /// `s[key] = v` for a flat setting; panics on an unknown key or a value of the wrong type.
            pub fn set(&mut self, key: &str, v: SettingValue) {
                match key {
                    $($key => self.$field = <$ty as FromSetting>::from_setting(v),)*
                    _ => panic!("unknown setting {key}"),
                }
            }
        }

        /// `SettingKey`s, in the order of the `GenSettings` interface.
        pub const SETTING_KEYS: &[&str] = &[$($key),*];
    };
}

gen_settings! {
    world_w: f64 = "worldW", world_h: f64 = "worldH", regions: f64 = "regions", border_wobble: f64 = "borderWobble",
    cliffs: bool = "cliffs", scenery: f64 = "scenery", land_coverage: f64 = "landCoverage", coast_from_seed: bool = "coastFromSeed",
    landlocked: f64 = "landlocked",
    ocean_size: f64 = "oceanSize", islands: f64 = "islands", island_size: f64 = "islandSize", docks: f64 = "docks",
    ferries: f64 = "ferries", ferry_fare: f64 = "ferryFare", outcrops: f64 = "outcrops",
    rivers: f64 = "rivers", river_width: f64 = "riverWidth", river_caves: f64 = "riverCaves", cave_rivers: f64 = "caveRivers",
    cave_heights: bool = "caveHeights", tunnels: f64 = "tunnels", lava: f64 = "lava",
    castle: bool = "castle", town: bool = "town", town_houses: f64 = "townHouses", dungeon_floors: f64 = "dungeonFloors",
    underworld: bool = "underworld", underworld_size: f64 = "underworldSize", underworld_regions: f64 = "underworldRegions",
    sky: bool = "sky", sky_size: f64 = "skySize",
    dungeons: f64 = "dungeons", seal_medallions: f64 = "sealMedallions", lock_density: f64 = "lockDensity",
    linearity: f64 = "linearity", secrets: f64 = "secrets", every_tool_used: bool = "everyToolUsed",
    dungeon_rooms: f64 = "dungeonRooms", small_keys: f64 = "smallKeys", dungeon_loops: f64 = "dungeonLoops",
    shortcuts: f64 = "shortcuts", ledges: bool = "ledges", extra_stairs: f64 = "extraStairs",
    favor_quest: bool = "favorQuest", trade_quest: bool = "tradeQuest", merchant: bool = "merchant",
    time_flows: bool = "timeFlows", time_doors: bool = "timeDoors", time_chests: f64 = "timeChests",
    time_creatures: f64 = "timeCreatures", time_npcs: f64 = "timeNpcs", time_shop: bool = "timeShop",
    enemies: f64 = "enemies", village: f64 = "village",
    price_bombs: f64 = "priceBombs", price_arrows: f64 = "priceArrows", price_heart: f64 = "priceHeart",
    price_peddler_heart: f64 = "pricePeddlerHeart",
    max_attempts: f64 = "maxAttempts",
}

impl GenSettings {
    /// `items[id]`, which every normalised settings object has for each `ITEM_SETTING_DEFS` id.
    pub fn item(&self, id: &str) -> &ItemSetting {
        self.items.get(id).unwrap_or_else(|| panic!("no item setting {id}"))
    }
    /// The settings as a plain JS object (the input `normalizeSettings` takes).
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        // (key order is irrelevant to normalizeSettings, which looks keys up)
        o.insert("items".into(), items_json(&self.items));
        for k in SETTING_KEYS {
            o.insert((*k).into(), self.get(k).unwrap().to_json());
        }
        Value::Object(o)
    }
}

fn item_json(it: &ItemSetting) -> Value {
    let mut o = Map::new();
    if let Some(e) = it.enabled {
        o.insert("enabled".into(), Value::Bool(e));
    }
    if let Some(x) = it.order {
        o.insert("order".into(), Value::String(order_str(x).into()));
    }
    if let Some(x) = it.home {
        o.insert("home".into(), Value::String(home_str(x).into()));
    }
    if let Some(c) = it.cap {
        o.insert("cap".into(), SettingValue::Num(c).to_json());
    }
    Value::Object(o)
}

fn items_json(items: &Record<ItemSetting>) -> Value {
    Value::Object(items.entries().into_iter().map(|(k, v)| (k.clone(), item_json(v))).collect())
}

fn order_str(o: ItemOrder) -> &'static str {
    match o {
        ItemOrder::Start => "start",
        ItemOrder::Early => "early",
        ItemOrder::Any => "any",
        ItemOrder::Late => "late",
    }
}
fn home_str(h: ItemHome) -> &'static str {
    match h {
        ItemHome::Any => "any",
        ItemHome::Overworld => "overworld",
        ItemHome::Dungeon => "dungeon",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingType {
    Int,
    Float,
    Bool,
}

#[derive(Clone, Debug)]
pub struct SettingDef {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub ty: SettingType,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub default: SettingValue,
    pub help: &'static str,
    /** extra words the search should match */
    pub keywords: &'static str,
}

/// `'enabled' | 'order' | 'home' | 'cap'`: which fields of ItemSetting apply
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemField {
    Enabled,
    Order,
    Home,
    Cap,
}

#[derive(Clone, Debug)]
pub struct ItemSettingDef {
    pub id: &'static str,
    /** which fields of ItemSetting apply */
    pub fields: Vec<ItemField>,
    pub default: ItemSetting,
    pub cap_range: Option<(f64, f64)>,
    pub help: &'static str,
}

thread_local! {
    /// `SETTING_DEFS`: global and mutable, as in the TS (`useSmallDefaults` changes the defaults).
    static SETTING_DEFS: RefCell<Rc<Vec<SettingDef>>> = RefCell::new(Rc::new(crate::settings_defs::setting_defs_shipped()));
}

/// `SETTING_DEFS`, with the defaults as they are now.
pub fn setting_defs() -> Rc<Vec<SettingDef>> {
    SETTING_DEFS.with(|d| d.borrow().clone())
}

/// How many screens of the rectangle are land. Small maps are all land.
pub fn land_screens(s: &GenSettings) -> f64 {
    let total = s.world_w * s.world_h;
    math::min(total, math::max(math::round(total * s.land_coverage), 8.0))
}

/// Screens a region needs so its places fit: more with wobbly borders and wide rivers.
pub fn screens_per_region(s: &GenSettings) -> f64 {
    3.0 + s.border_wobble / 2.0 + (if s.rivers > 0.0 { (s.river_width - 1.0) * 1.5 } else { 0.0 })
}

/**
 * The small world the test suites were written for (the shipped defaults are a large world,
 * which would make hundreds of test worlds take minutes). Tests call this once at the top.
 * (Per thread here: the TS global is a thread-local.)
 */
pub fn use_small_defaults() {
    let small: [(&str, f64); 12] = [
        ("worldW", 8.0), ("worldH", 6.0), ("regions", 7.0), ("underworldSize", 12.0), ("underworldRegions", 3.0), ("skySize", 7.0),
        ("dungeons", 3.0), ("sealMedallions", 3.0), ("dungeonRooms", 8.0), ("smallKeys", 2.0), ("dungeonLoops", 0.3), ("maxAttempts", 12.0),
    ];
    SETTING_DEFS.with(|cell| {
        let mut defs: Vec<SettingDef> = (**cell.borrow()).clone();
        for d in &mut defs {
            if let Some((_, v)) = small.iter().find(|(k, _)| *k == d.key) {
                d.default = SettingValue::Num(*v);
            }
        }
        *cell.borrow_mut() = Rc::new(defs);
    });
}

pub fn default_settings() -> GenSettings {
    let mut items = Record::new();
    for d in item_setting_defs() {
        items.set(d.id, d.default.clone());
    }
    let mut s = GenSettings::zero(items);
    for d in setting_defs().iter() {
        s.set(d.key, d.default);
    }
    s
}

/// JS truthiness of a JSON value (`undefined`/`null`, `false`, `0`, `""` are falsy).
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `obj[k]` on any JS value (only objects have the keys looked up here).
fn prop<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(Value::as_object).and_then(|o| o.get(k))
}

/// `typeof v === 'number' && Number.isFinite(v)`
fn finite_num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// Fill in missing fields and clamp everything into range, so any partial or stale object is safe to use.
pub fn normalize_settings(partial: Option<&Value>) -> GenSettings {
    let mut s = default_settings();
    let src = partial.filter(|p| !p.is_null());
    for d in setting_defs().iter() {
        let v = prop(src, d.key);
        if d.ty == SettingType::Bool {
            if let Some(Value::Bool(b)) = v {
                s.set(d.key, SettingValue::Bool(*b));
            }
            continue;
        }
        let Some(v) = finite_num(v) else { continue };
        let c = math::max(d.min.unwrap(), math::min(d.max.unwrap(), v));
        s.set(d.key, SettingValue::Num(if d.ty == SettingType::Int { math::round(c) } else { c }));
    }
    for d in item_setting_defs() {
        let it = prop(prop(src, "items"), d.id);
        if !truthy(it) {
            continue;
        }
        let t = s.items.get_mut(d.id).unwrap();
        if d.fields.contains(&ItemField::Enabled) {
            if let Some(Value::Bool(b)) = prop(it, "enabled") {
                t.enabled = Some(*b);
            }
        }
        if d.fields.contains(&ItemField::Order) {
            if let Some(o) = prop(it, "order").and_then(Value::as_str).and_then(|x| ORDER_OPTIONS.iter().find(|o| order_str(o.value) == x)) {
                t.order = Some(o.value);
            }
        }
        if d.fields.contains(&ItemField::Home) {
            if let Some(o) = prop(it, "home").and_then(Value::as_str).and_then(|x| HOME_OPTIONS.iter().find(|o| home_str(o.value) == x)) {
                t.home = Some(o.value);
            }
        }
        if d.fields.contains(&ItemField::Cap) {
            if let Some(cap) = finite_num(prop(it, "cap")) {
                let (lo, hi) = d.cap_range.unwrap();
                t.cap = Some(math::round(math::max(lo, math::min(hi, cap))));
            }
        }
    }
    // structural limits that depend on each other
    // a region needs room for its places. Measured: three screens each is enough with straight
    // borders, and wobblier borders eat into small regions, so they need more
    // (and wide rivers take a strip off every region they touch)
    s.regions = math::max(1.0, math::min(s.regions, math::floor(land_screens(&s) / screens_per_region(&s))));
    // the Big Wallet is an upgrade: it can never hold less than the base wallet
    let wallet = math::max(s.item("wallet").cap.unwrap_or(0.0), s.item("rupees").cap.unwrap_or(0.0));
    s.items.get_mut("wallet").unwrap().cap = Some(wallet);
    s.seal_medallions = math::min(s.seal_medallions, s.dungeons);
    s.underworld_size = math::min(s.underworld_size, land_screens(&s));
    s.sky_size = math::min(s.sky_size, land_screens(&s));
    s
}

/// `s.items[id]?.[f]` as a JSON value (`null` for `undefined`).
fn item_field(it: Option<&ItemSetting>, f: ItemField) -> Value {
    let Some(it) = it else { return Value::Null };
    let v = item_json(it);
    let k = match f {
        ItemField::Enabled => "enabled",
        ItemField::Order => "order",
        ItemField::Home => "home",
        ItemField::Cap => "cap",
    };
    v.get(k).cloned().unwrap_or(Value::Null)
}

/// `===` of two setting values (NaN is never equal).
fn same(a: SettingValue, b: SettingValue) -> bool {
    match (a, b) {
        (SettingValue::Num(x), SettingValue::Num(y)) => x == y,
        (SettingValue::Bool(x), SettingValue::Bool(y)) => x == y,
        _ => false,
    }
}

/// Number of values that differ from the defaults (for a "modified" badge).
pub fn count_changes(s: &GenSettings) -> f64 {
    let d = default_settings();
    let mut n = 0.0;
    // a value only counts as changed if putting the default back would actually alter it
    // (a default that other settings clamp, like 7 regions on a small map, is not a change)
    for def in setting_defs().iter() {
        let sv = s.get(def.key).unwrap();
        let dv = d.get(def.key).unwrap();
        if same(sv, dv) {
            continue;
        }
        let mut probe = s.to_json();
        probe[def.key] = dv.to_json();
        if !same(normalize_settings(Some(&probe)).get(def.key).unwrap(), sv) {
            n += 1.0;
        }
    }
    for def in item_setting_defs() {
        for &f in &def.fields {
            let sf = item_field(s.items.get(def.id), f);
            let df = item_field(d.items.get(def.id), f);
            if sf == df {
                continue;
            }
            let mut probe = s.to_json();
            let mut it = s.items.get(def.id).map_or_else(|| Value::Object(Map::new()), item_json);
            let k = match f {
                ItemField::Enabled => "enabled",
                ItemField::Order => "order",
                ItemField::Home => "home",
                ItemField::Cap => "cap",
            };
            it[k] = df;
            probe["items"][def.id] = it;
            let p = normalize_settings(Some(&probe));
            if item_field(p.items.get(def.id), f) != sf {
                n += 1.0;
            }
        }
    }
    n
}
