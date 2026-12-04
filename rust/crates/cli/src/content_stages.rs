//! The content parity stage: the Rust side of `parity/ts/content.ts`, building the same value the
//! same way (read that file for what it covers).

use canon::{Canon, CV};
use content::*;
use pcore::types::GateKind;

fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn s(x: &str) -> CV {
    CV::Str(x.to_owned())
}
fn arr<T>(xs: impl IntoIterator<Item = T>, f: impl Fn(T) -> CV) -> CV {
    CV::Arr(xs.into_iter().map(f).collect())
}
/// a TS record (string keys) as the object it is
fn record<'a, K: 'a, V: Canon + 'a>(pairs: impl IntoIterator<Item = &'a (K, V)>, key: impl Fn(&K) -> String) -> CV {
    CV::Obj(pairs.into_iter().map(|(k, v)| (key(k), v.to_cv())).collect())
}
/// `Object.keys` of a record
fn keys<'a, K: 'a, V: 'a>(pairs: impl IntoIterator<Item = &'a (K, V)>, key: impl Fn(&K) -> String) -> CV {
    CV::Arr(pairs.into_iter().map(|(k, _)| CV::Str(key(k))).collect())
}
fn id_key(id: u8) -> String {
    id.to_string()
}
fn str_key(k: &impl std::fmt::Display) -> String {
    k.to_string()
}
/// a lookup of `f` over a record's keys and the unknown ones, as [key, value or null]
fn lookup<V: Canon>(keys: &[&str], f: impl Fn(&str) -> Option<V>) -> CV {
    arr(keys.iter().copied().chain(UNKNOWN.iter().copied()), |k| CV::Arr(vec![s(k), f(k).to_cv()]))
}
fn ids(entries: &[(&str, u8)]) -> CV {
    arr(entries, |(k, v)| CV::Arr(vec![s(k), CV::Num(f64::from(*v))]))
}

/// every GateKind, in the order of the enum
const GATE_KIND_IDS: [GateKind; 21] = {
    use GateKind::*;
    [Open, Bush, Boulder, Cracked, Water, Chasm, Dark, Eye, Locked, Bossdoor, Seal, Guard, Stairs, Ledge, Portal, Shore, Waterfall, Moon, Sun, Foes, Dock]
};
const UNKNOWN: [&str; 6] = ["", "nope", "cave", "dungeon", "shrine", "Plains"];
/// functions held by registry entries (none): their names would be dumped instead of them
const FUNCTIONS: [&str; 0] = [];

pub fn content_dump() -> CV {
    let bytes = || 0..=255u8;
    let mut prop_keys = Vec::new();
    for d in 0..=16 {
        for g in 0..=18 {
            for under in [false, true] {
                prop_keys.push(s(&prop_key(d, g, under)));
            }
        }
    }
    let base_ids: Vec<String> = BASE_ITEMS.iter().map(|i| i.id.clone()).collect();
    let items: Vec<&str> =
        base_ids.iter().map(String::as_str).chain(["bigkey:d1", "bigkey:", "flag:favor", "flag:favor2", "flag:favo", "key:d1", "boat", ""]).collect();
    let biome_keys: Vec<&str> = BIOME_DEFS.iter().map(|(k, _)| k.name()).collect();
    let interior_keys: Vec<&str> = INTERIORS.iter().map(|(k, _)| k.name()).collect();
    let entrance_keys: Vec<&str> = ENTRANCES.iter().map(|(k, _)| k.name()).collect();
    let gate_kind_key = |k: &GateKind| match k.to_cv() {
        CV::Str(x) => x,
        _ => unreachable!(),
    };
    let tiles_rec: Vec<(u8, TileDef)> = TILES.iter().map(|t| (t.id, *t)).collect();
    let props_rec: Vec<(u8, PropDef)> = PROPS.iter().map(|p| (p.id, **p)).collect();
    obj(vec![
        ("ids", obj(vec![("T", ids(T::ENTRIES)), ("D", ids(D::ENTRIES))])),
        (
            "tiles",
            obj(vec![
                ("TILES", record(&tiles_rec, |k| id_key(*k))),
                ("keys", keys(&tiles_rec, |k| id_key(*k))),
                ("GROUND_IDS", GROUND_IDS.to_cv()),
                ("tile", arr(bytes(), |g| tile(g).to_cv())),
                ("isVoid", arr(bytes(), |g| CV::Bool(is_void(g)))),
                ("isLand", arr(bytes(), |g| CV::Bool(is_land(g)))),
            ]),
        ),
        (
            "props",
            obj(vec![
                ("PROPS", record(&props_rec, |k| id_key(*k))),
                ("keys", keys(&props_rec, |k| id_key(*k))),
                ("PROP_IDS", PROP_IDS.to_cv()),
                ("CRYSTAL_LIGHT", CRYSTAL_LIGHT.to_cv()),
                ("prop", arr(bytes(), |d| prop(d).copied().to_cv())),
                ("isStanding", arr(bytes(), |d| CV::Bool(is_standing(d)))),
                ("isBuilding", arr(bytes(), |d| CV::Bool(is_building(d)))),
                ("propKey", CV::Arr(prop_keys)),
            ]),
        ),
        (
            "biomes",
            obj(vec![
                ("BIOME_DEFS", record(BIOME_DEFS, str_key)),
                ("keys", keys(BIOME_DEFS, str_key)),
                ("STYLES", record(STYLES, str_key)),
                ("styleKeys", keys(STYLES, str_key)),
                ("BIOMES", BIOMES.to_cv()),
                ("UNDER_BIOMES", record(UNDER_BIOMES.iter(), str_key)),
                ("underKeys", keys(UNDER_BIOMES.iter(), str_key)),
                ("ISLAND_BIOMES", ISLAND_BIOMES.to_cv()),
                ("biome", lookup(&biome_keys, |k| BiomeId::from_name(k).and_then(biome).copied())),
                ("under", lookup(&biome_keys, |k| BiomeId::from_name(k).and_then(under_biome).copied())),
            ]),
        ),
        (
            "items",
            obj(vec![
                ("BASE_ITEMS", BASE_ITEMS.to_cv()),
                ("PROGRESSION_TOOLS", PROGRESSION_TOOLS.to_cv()),
                ("WEAPONS", WEAPONS.to_cv()),
                ("GATES", record(GATES.iter(), str_key)),
                ("gateKeys", keys(GATES.iter(), str_key)),
                ("gate", arr(&items, |i| CV::Arr(vec![s(i), gate(i).cloned().to_cv()]))),
                ("gateFor", arr(&items, |i| CV::Arr(vec![s(i), gate_for(i).to_cv()]))),
            ]),
        ),
        ("creatures", obj(vec![("ENEMIES", ENEMIES.to_cv())])),
        (
            "names",
            obj(vec![
                ("NPC_NAMES", NPC_NAMES.to_cv()),
                ("QUEST_ITEMS", QUEST_ITEMS.to_cv()),
                ("FILLER_NAMES", record(FILLER_NAMES, |k| k.to_string())),
                ("fillerKeys", keys(FILLER_NAMES, |k| k.to_string())),
                ("filler", arr(0..=5, |k| filler_names(k).copied().to_cv())),
                ("LAKE_NAMES", LAKE_NAMES.to_cv()),
                ("RIVER_NAMES", RIVER_NAMES.to_cv()),
                ("CAVE_RIVER_NAMES", CAVE_RIVER_NAMES.to_cv()),
                ("CAVE_FORMS", CAVE_FORMS.to_cv()),
                ("DARK_CAVE_FORMS", DARK_CAVE_FORMS.to_cv()),
                ("RIVER_CAVE_FORMS", RIVER_CAVE_FORMS.to_cv()),
                ("KEEP_FORMS", KEEP_FORMS.to_cv()),
                ("TOOL_STEMS", arr(TOOL_STEMS, |(id, stems)| CV::Arr(vec![s(id.name()), stems.to_cv()]))),
                ("FERRY_NAMES", FERRY_NAMES.to_cv()),
                ("TOWN_LINES", TOWN_LINES.to_cv()),
            ]),
        ),
        (
            "places",
            obj(vec![
                ("INTERIORS", record(INTERIORS, str_key)),
                ("interiorKeys", keys(INTERIORS, str_key)),
                ("interior", lookup(&interior_keys, |k| PlaceStyle::from_name(k).and_then(interior).copied())),
                ("ENTRANCES", record(ENTRANCES, str_key)),
                ("entranceKeys", keys(ENTRANCES, str_key)),
                ("entrance", lookup(&entrance_keys, |k| PlaceStyle::from_name(k).and_then(entrance).copied())),
                ("GATE_KINDS", record(GATE_KINDS, gate_kind_key)),
                ("gateKindKeys", keys(GATE_KINDS, gate_kind_key)),
                ("gateKind", arr(GATE_KIND_IDS, |k| CV::Arr(vec![CV::Str(gate_kind_key(&k)), gate_kind(k).copied().to_cv()]))),
            ]),
        ),
        ("functions", FUNCTIONS.to_vec().to_cv()),
    ])
}
