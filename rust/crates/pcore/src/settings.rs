//! Port of `demo/src/core/settings.ts`.
//! Generation settings. One flat record plus per-item settings, described by metadata so a UI
//! (or a config file in the Rust port) can be generated from it. Same seed + same settings = same world.
//!
//! The tables themselves (`SETTING_DEFS`, ...) are in `settings_defs.rs`. Partial settings (what
//! `normalizeSettings` accepts: any JS value, from the UI, a saved file or a test) are a
//! `serde_json::Value`; a JSON `null` stands for `undefined`, and any non-number (a string such as
//! `"NaN"` included) for a number that is not finite: `normalizeSettings` treats them alike.

use crate::items::ItemId;
use crate::record::Record;
use canon::serde_json::{Map, Number, Value};
use canon::bin::Bin;
use canon::Canon;
use std::cell::RefCell;
use std::rc::Rc;

pub use crate::items::item_setting_defs;
pub use crate::settings_defs::{OptionDef, HOME_OPTIONS, ORDER_OPTIONS};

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
    pub cap: Option<u32>,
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
impl From<u32> for SettingValue {
    fn from(x: u32) -> Self {
        Self::Num(f64::from(x))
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
impl FromSetting for u32 {
    /// an `Int` setting: `normalize_settings` has rounded and clamped it into its (non-negative) range
    fn from_setting(v: SettingValue) -> Self {
        let x = v.num();
        assert!(x.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&x), "{x} is not a whole setting");
        x as u32
    }
}
impl FromSetting for bool {
    fn from_setting(v: SettingValue) -> Self {
        v.bool()
    }
}

macro_rules! gen_settings {
    ($($key:ident $field:ident: $ty:ty = $name:literal),* $(,)?) => {
        /// A flat setting: a field of [`GenSettings`] other than `items`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum SettingKey {
            $($key,)*
        }

        impl SettingKey {
            /// every key, in the order of the `GenSettings` interface
            pub const ALL: &[SettingKey] = &[$(SettingKey::$key),*];
            /// the key's name in the TS (and in saved settings)
            pub fn name(self) -> &'static str {
                match self {
                    $(SettingKey::$key => $name,)*
                }
            }
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(SettingKey::$key),)*
                    _ => None,
                }
            }
        }

        impl std::fmt::Display for SettingKey {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }

        #[derive(Bin, Clone, Debug, PartialEq)]
        pub struct GenSettings {
            $(pub $field: $ty,)*
            pub items: Record<ItemSetting>,
            // Archived worlds must round-trip with the settings schema they used.
            legacy_terrain_settings: bool,
        }

        impl Canon for GenSettings {
            fn to_cv(&self) -> canon::CV {
                let mut fields = Vec::new();
                $(if !self.legacy_terrain_settings || !SettingKey::$key.is_terrain_extension() {
                    fields.push(($name.to_owned(), self.$field.to_cv()));
                })*
                fields.push(("items".to_owned(), self.items.to_cv()));
                canon::CV::Obj(fields)
            }

            fn from_cv(value: &Value) -> canon::Result<Self> {
                let obj = canon::as_obj(value, "GenSettings")?;
                let legacy = !obj.contains_key("tileWidth");
                let defaults = if legacy { Some(normalize_settings(Some(value))) } else { None };
                Ok(Self {
                    $($field: if let (None, Some(v)) = (obj.get($name), SettingKey::$key.archived_value()) {
                        <$ty as FromSetting>::from_setting(v)
                    } else if let Some(old) = &defaults {
                        if SettingKey::$key.is_terrain_extension() { old.$field }
                        else { canon::req(obj, $name, "GenSettings")? }
                    } else { canon::req(obj, $name, "GenSettings")? },)*
                    items: canon::req(obj, "items", "GenSettings")?,
                    legacy_terrain_settings: legacy,
                })
            }
        }

        impl GenSettings {
            /// every number 0, every flag false (filled in by `default_settings`)
            fn zero(items: Record<ItemSetting>) -> Self {
                Self { $($field: Default::default(),)* items, legacy_terrain_settings: false }
            }
            /// `s[key]` for a flat setting.
            pub fn get(&self, key: SettingKey) -> SettingValue {
                match key {
                    $(SettingKey::$key => SettingValue::from(self.$field),)*
                }
            }
            /// `s[key] = v` for a flat setting; panics on a value of the wrong type.
            pub fn set(&mut self, key: SettingKey, v: SettingValue) {
                match key {
                    $(SettingKey::$key => self.$field = <$ty as FromSetting>::from_setting(v),)*
                }
            }
        }
    };
}

gen_settings! {
    WorldW world_w: u32 = "worldW", WorldH world_h: u32 = "worldH", Regions regions: u32 = "regions",
    TileWidth tile_width: u32 = "tileWidth", TileHeight tile_height: u32 = "tileHeight",
    Levels levels: u32 = "levels", Relief relief: f64 = "relief", North north: f64 = "north",
    Shelves shelves: f64 = "shelves", Ridges ridges: u32 = "ridges", RidgeWidth ridge_width: f64 = "ridgeWidth",
    Variation variation: f64 = "variation", Detail detail: f64 = "detail",
    CliffJogs cliff_jogs: bool = "cliffJogs", LocalTerraces local_terraces: bool = "localTerraces",
    CliffClusters cliff_clusters: bool = "cliffClusters", RiverWeight river_weight: f64 = "riverWeight",
    SeaWeight sea_weight: f64 = "seaWeight",
    BeachFrequency beach_frequency: f64 = "beachFrequency", MarshFrequency marsh_frequency: f64 = "marshFrequency",
    BorderWobble border_wobble: f64 = "borderWobble", Cliffs cliffs: bool = "cliffs", Scenery scenery: f64 = "scenery",
    LandCoverage land_coverage: f64 = "landCoverage", CoastFromSeed coast_from_seed: bool = "coastFromSeed",
    Landlocked landlocked: f64 = "landlocked",
    OceanSize ocean_size: u32 = "oceanSize", Islands islands: u32 = "islands", IslandSize island_size: u32 = "islandSize",
    Docks docks: f64 = "docks", Ferries ferries: f64 = "ferries", FerryFare ferry_fare: u32 = "ferryFare",
    Outcrops outcrops: u32 = "outcrops",
    Rivers rivers: u32 = "rivers", RiverWidth river_width: u32 = "riverWidth", RiverCaves river_caves: f64 = "riverCaves",
    CaveRivers cave_rivers: u32 = "caveRivers", CaveHeights cave_heights: bool = "caveHeights", Tunnels tunnels: f64 = "tunnels",
    Lava lava: f64 = "lava",
    Castle castle: bool = "castle", Town town: bool = "town", TownHouses town_houses: u32 = "townHouses",
    DungeonFloors dungeon_floors: u32 = "dungeonFloors",
    Underworld underworld: bool = "underworld", UnderworldSize underworld_size: u32 = "underworldSize",
    UnderworldRegions underworld_regions: u32 = "underworldRegions",
    Sky sky: bool = "sky", SkySize sky_size: u32 = "skySize",
    Dungeons dungeons: u32 = "dungeons", SealMedallions seal_medallions: u32 = "sealMedallions",
    LockDensity lock_density: f64 = "lockDensity", Linearity linearity: f64 = "linearity", Secrets secrets: f64 = "secrets",
    Grottos grottos: f64 = "grottos",
    EveryToolUsed every_tool_used: bool = "everyToolUsed",
    DungeonRooms dungeon_rooms: u32 = "dungeonRooms", SmallKeys small_keys: u32 = "smallKeys",
    DungeonLoops dungeon_loops: f64 = "dungeonLoops", DungeonKeep dungeon_keep: f64 = "dungeonKeep",
    DungeonRupeeRooms dungeon_rupee_rooms: f64 = "dungeonRupeeRooms", DarkPassages dark_passages: f64 = "darkPassages",
    Shortcuts shortcuts: f64 = "shortcuts", Ledges ledges: bool = "ledges", ExtraStairs extra_stairs: f64 = "extraStairs",
    FavorQuest favor_quest: bool = "favorQuest", TradeQuest trade_quest: bool = "tradeQuest", CatnipQuest catnip_quest: bool = "catnipQuest", LullabyQuest lullaby_quest: bool = "lullabyQuest", Merchant merchant: bool = "merchant",
    TimeFlows time_flows: bool = "timeFlows", TimeDoors time_doors: bool = "timeDoors", TimeChests time_chests: f64 = "timeChests",
    TimeCreatures time_creatures: f64 = "timeCreatures", TimeNpcs time_npcs: f64 = "timeNpcs", TimeShop time_shop: bool = "timeShop",
    Enemies enemies: f64 = "enemies", Village village: u32 = "village",
    PriceBombs price_bombs: u32 = "priceBombs", PriceArrows price_arrows: u32 = "priceArrows", PriceHeart price_heart: u32 = "priceHeart",
    PricePeddlerHeart price_peddler_heart: u32 = "pricePeddlerHeart",
    MaxAttempts max_attempts: u32 = "maxAttempts",
}

impl SettingKey {
    fn is_terrain_extension(self) -> bool {
        use SettingKey::*;
        matches!(self, TileWidth | TileHeight | Levels | Relief | North | Shelves | Ridges |
            RidgeWidth | Variation | Detail | CliffJogs | LocalTerraces | CliffClusters |
            RiverWeight | SeaWeight)
    }
    /// A setting added after worlds were archived without it: the value that rebuilds those worlds.
    fn archived_value(self) -> Option<SettingValue> {
        match self {
            SettingKey::Grottos | SettingKey::DarkPassages => Some(SettingValue::Num(0.0)),
            _ => None,
        }
    }
}

impl GenSettings {
    /// The last screen can be partial. A native caller may also supply the
    /// historical screen dimensions directly on an existing settings record.
    pub fn tile_dimensions(&self) -> (usize,usize) {
        let tiles = |length:u32, screens:u32, pitch:u32|
            if length.div_ceil(pitch)==screens {length} else {screens*pitch} as usize;
        (tiles(self.tile_width,self.world_w,12),tiles(self.tile_height,self.world_h,10))
    }
    /// `items[id]`, which every normalised settings object has for each `ITEM_SETTING_DEFS` id.
    pub fn item(&self, id: impl AsRef<str>) -> &ItemSetting {
        let id = id.as_ref();
        self.items.get(id).unwrap_or_else(|| panic!("no item setting {id}"))
    }
    /// The settings as a plain JS object (the input `normalizeSettings` takes).
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        // (key order is irrelevant to normalizeSettings, which looks keys up)
        o.insert("items".into(), items_json(&self.items));
        for &k in SettingKey::ALL {
            o.insert(k.name().into(), self.get(k).to_json());
        }
        let (w,h) = self.tile_dimensions();
        o.insert("tileWidth".into(), w.into());
        o.insert("tileHeight".into(), h.into());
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
        o.insert("cap".into(), SettingValue::from(c).to_json());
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
    pub key: SettingKey,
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
    pub id: crate::items::ItemId,
    /** which fields of ItemSetting apply */
    pub fields: Vec<ItemField>,
    pub default: ItemSetting,
    pub cap_range: Option<(u32, u32)>,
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

/// How many standard maps a map of `w × h` tiles holds, never less than one: the standard map is
/// the shipped default size, the size the landscape's features and the region count are set for.
/// A larger map is more of the same landscape, not the same landscape stretched.
pub fn map_scale(w: usize, h: usize) -> f64 {
    let defs = crate::settings_defs::setting_defs_shipped();
    let default = |k: SettingKey| match defs.iter().find(|d| d.key == k).map(|d| d.default) {
        Some(SettingValue::Num(v)) => v,
        _ => panic!("no default for {k:?}"),
    };
    let standard = default(SettingKey::TileWidth) * default(SettingKey::TileHeight);
    ((w * h) as f64 / standard).max(1.0)
}

/// The land regions a world is cut into: the Regions setting per standard map (see [`map_scale`]),
/// on a larger map no more than its land has room for (see [`screens_per_region`]), and never
/// fewer than the setting asks for.
pub fn region_target(s: &GenSettings) -> usize {
    let (w, h) = s.tile_dimensions();
    let scaled = f64::from(s.regions) * map_scale(w, h);
    let room = f64::from(land_screens(s)) / screens_per_region(s);
    (scaled.min(room).round() as usize).max(s.regions as usize)
}

/// How many screens of the rectangle are land. Small maps are all land.
pub fn land_screens(s: &GenSettings) -> u32 {
    let total = s.world_w * s.world_h;
    // (a share of a whole number of screens, rounded: a whole number again)
    total.min((f64::from(total) * s.land_coverage + 0.5).floor().max(8.0) as u32)
}

/// Screens a region needs so its places fit: more with wobbly borders and wide rivers.
pub fn screens_per_region(s: &GenSettings) -> f64 {
    3.0 + s.border_wobble / 2.0 + (if s.rivers > 0 { f64::from(s.river_width - 1) * 1.5 } else { 0.0 })
}

/**
 * The small world the test suites were written for (the shipped defaults are a large world,
 * which would make hundreds of test worlds take minutes). Tests call this once at the top.
 * (Per thread here: the TS global is a thread-local.)
 */
pub fn use_small_defaults() {
    use SettingKey::*;
    let small: [(SettingKey, f64); 14] = [
        (WorldW, 8.0), (WorldH, 6.0), (TileWidth,96.0), (TileHeight,60.0), (Regions, 7.0), (UnderworldSize, 12.0), (UnderworldRegions, 3.0), (SkySize, 7.0),
        (Dungeons, 3.0), (SealMedallions, 3.0), (DungeonRooms, 8.0), (SmallKeys, 2.0), (DungeonLoops, 0.3), (MaxAttempts, 12.0),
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
        items.set(d.id.name(), d.default.clone());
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
        let v = prop(src, d.key.name());
        if d.ty == SettingType::Bool {
            if let Some(Value::Bool(b)) = v {
                s.set(d.key, SettingValue::Bool(*b));
            }
            continue;
        }
        let Some(v) = finite_num(v) else { continue };
        let c = d.min.unwrap().max(d.max.unwrap().min(v));
        s.set(d.key, SettingValue::Num(if d.ty == SettingType::Int { (c + 0.5).floor() } else { c }));
    }
    for d in item_setting_defs() {
        let it = prop(prop(src, "items"), d.id.name());
        if !truthy(it) {
            continue;
        }
        let t = s.items.get_mut(d.id.name()).unwrap();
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
                t.cap = Some((f64::from(lo).max(f64::from(hi).min(cap)) + 0.5).floor() as u32);
            }
        }
    }
    // Legacy configurations described whole screens. Current controls use
    // tile dimensions, so every preset can retain its original right/bottom edge.
    if finite_num(prop(src,"tileWidth")).is_none() && finite_num(prop(src,"worldW")).is_some() {
        s.tile_width=s.world_w*12;
    }
    if finite_num(prop(src,"tileHeight")).is_none() && finite_num(prop(src,"worldH")).is_some() {
        s.tile_height=s.world_h*10;
    }
    s.world_w=s.tile_width.div_ceil(12);
    s.world_h=s.tile_height.div_ceil(10);
    // the Big Wallet is an upgrade: it can never hold less than the base wallet
    let wallet = s.item(ItemId::Wallet).cap.unwrap_or(0).max(s.item(ItemId::Rupees).cap.unwrap_or(0));
    s.items.get_mut(ItemId::Wallet.name()).unwrap().cap = Some(wallet);
    s.seal_medallions = s.seal_medallions.min(s.dungeons);
    s.underworld_size = s.underworld_size.min(land_screens(&s));
    s.sky_size = s.sky_size.min(land_screens(&s));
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
pub fn count_changes(s: &GenSettings) -> usize {
    let d = default_settings();
    let mut n = 0;
    // a value only counts as changed if putting the default back would actually alter it
    // (a default that other settings clamp, like 7 regions on a small map, is not a change)
    for def in setting_defs().iter() {
        let sv = s.get(def.key);
        let dv = d.get(def.key);
        if same(sv, dv) {
            continue;
        }
        let mut probe = s.to_json();
        probe[def.key.name()] = dv.to_json();
        if !same(normalize_settings(Some(&probe)).get(def.key), sv) {
            n += 1;
        }
    }
    for def in item_setting_defs() {
        for &f in &def.fields {
            let sf = item_field(s.items.get(def.id.name()), f);
            let df = item_field(d.items.get(def.id.name()), f);
            if sf == df {
                continue;
            }
            let mut probe = s.to_json();
            let mut it = s.items.get(def.id.name()).map_or_else(|| Value::Object(Map::new()), item_json);
            let k = match f {
                ItemField::Enabled => "enabled",
                ItemField::Order => "order",
                ItemField::Home => "home",
                ItemField::Cap => "cap",
            };
            it[k] = df;
            probe["items"][def.id.name()] = it;
            let p = normalize_settings(Some(&probe));
            if item_field(p.items.get(def.id.name()), f) != sf {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod terrain_settings_tests {
    use super::*;
    use canon::serde_json::json;

    #[test]
    fn exact_tile_dimensions_and_fractional_weights_survive_export() {
        let s = normalize_settings(Some(&json!({
            "tileWidth": 175, "tileHeight": 131, "riverWeight": 1.65,
            "shelves": 0.75, "beachFrequency": 3.25, "marshFrequency": 0.
        })));
        assert_eq!(s.tile_dimensions(), (175, 131));
        assert_eq!((s.world_w, s.world_h), (15, 14));
        assert_eq!((s.river_weight, s.shelves, s.beach_frequency, s.marsh_frequency),
            (1.65, 0.75, 3.25, 0.));
        assert_eq!(normalize_settings(Some(&s.to_json())), s);
        let defaults = normalize_settings(None);
        assert_eq!(defaults.tile_dimensions(), (176, 132));
        assert_eq!((defaults.levels, defaults.regions), (6, 18));
    }

    #[test]
    fn archived_world_settings_keep_their_screen_dimensions_and_saved_shape() {
        let mut saved = default_settings().to_json();
        let fields = saved.as_object_mut().unwrap();
        fields.retain(|name, _| !SettingKey::from_name(name).is_some_and(SettingKey::is_terrain_extension));
        fields.insert("worldW".into(), 12.into());
        fields.insert("worldH".into(), 7.into());
        let migrated = GenSettings::from_cv(&saved).unwrap();
        assert_eq!(migrated.tile_dimensions(), (144, 70));
        let encoded: Value = canon::serde_json::from_str(&canon::to_string(&migrated)).unwrap();
        assert!(encoded.get("tileWidth").is_none());
        assert_eq!(encoded["worldW"], 12);
        assert_eq!(encoded["worldH"], 7);
        let imported = normalize_settings(Some(&saved));
        assert_eq!(imported.tile_dimensions(), migrated.tile_dimensions());
    }

    #[test]
    fn worlds_archived_before_grottos_are_rebuilt_without_them() {
        for legacy in [false, true] {
            let mut saved = default_settings().to_json();
            let fields = saved.as_object_mut().unwrap();
            fields.remove("grottos");
            if legacy {
                fields.retain(|name, _| !SettingKey::from_name(name).is_some_and(SettingKey::is_terrain_extension));
            }
            assert_eq!(GenSettings::from_cv(&saved).unwrap().grottos, 0.0, "legacy {legacy}");
        }
        assert_eq!(default_settings().grottos, 0.5);
    }
}
