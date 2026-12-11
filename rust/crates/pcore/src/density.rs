//! Densities: a world setting is an amount per something the map offers (its area, its land, its
//! caves) or a share, never a count. So a map of any size holds per screen what the standard one
//! does, and nobody has to retune the settings after changing the size. What each density is an
//! amount per is data on its definition (`settings_defs.rs`); this is the arithmetic every user of
//! one goes through, and the migration of records that still hold the counts.

use crate::settings::{def_of, finite_num, prop, settings_of, GenSettings, SettingKey, SettingValue};
use canon::serde_json::Value;

/// What a density is an amount per: something the map offers, measured from the settings alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// the map's area, in standard maps (see [`map_area`])
    Map,
    /// the overworld's land, in screens (see [`land_screens`])
    Land,
    /// the underworld's caves, in screens (see [`layer_screens`])
    Caves,
}

impl Basis {
    pub fn amount(self, s: &GenSettings) -> f64 {
        match self {
            Basis::Map => {
                let (w, h) = s.tile_dimensions();
                map_area(w, h)
            }
            Basis::Land => f64::from(land_screens(s)),
            Basis::Caves => f64::from(layer_screens(s, SettingKey::UnderworldCoverage)),
        }
    }
    /// the basis in the words of a note under a setting
    pub fn words(self) -> &'static str {
        match self {
            Basis::Map => "this map",
            Basis::Land => "this map's land",
            Basis::Caves => "this underworld",
        }
    }
}

/// A density setting's meaning: at value 1 the world holds `standard` of the thing for every `per`
/// of its basis. The setting is a multiplier of that, so the amount follows the map's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Density {
    pub basis: Basis,
    pub standard: f64,
    pub per: f64,
    /// what the thing is called in a note under the setting ("regions", "screens of cave")
    pub things: &'static str,
}

impl Density {
    /// how many of the thing one unit of the setting gives in the world of `s`
    pub(crate) fn unit(self, s: &GenSettings) -> f64 {
        self.standard * self.basis.amount(s) / self.per
    }
}

/// How many standard maps a map of `w × h` tiles holds: the standard map is the shipped default
/// size, the one every density is 1 on.
pub fn map_area(w: usize, h: usize) -> f64 {
    let defs = crate::settings_defs::setting_defs_shipped();
    let default = |k: SettingKey| match defs.iter().find(|d| d.key == k).map(|d| d.default) {
        Some(SettingValue::Num(v)) => v,
        _ => panic!("no default for {k:?}"),
    };
    (w * h) as f64 / (default(SettingKey::TileWidth) * default(SettingKey::TileHeight))
}

/// [`map_area`], never less than one: the landscape's features are set for the standard map, and a
/// larger map is more of the same landscape, not the same landscape stretched.
pub fn map_scale(w: usize, h: usize) -> f64 {
    map_area(w, h).max(1.0)
}

/// How many of a density setting's thing the world of `s` is to hold: the setting, times what one
/// unit of it gives on this map (its [`Density`]). Not a whole number; see [`count`] and [`nearest`].
pub fn expected(s: &GenSettings, key: SettingKey) -> f64 {
    let density = def_of(key).density.unwrap_or_else(|| panic!("{key} is not a density"));
    s.get(key).num() * density.unit(s)
}

/// (an amount that is a whole number but for the arithmetic is that number)
fn whole(x: f64) -> Option<f64> {
    let near = x.round();
    ((x - near).abs() < 1e-6).then_some(near)
}

/// [`expected`] as a whole number: the nearest.
pub fn nearest(s: &GenSettings, key: SettingKey) -> u32 {
    expected(s, key).max(0.0).round() as u32
}

/// [`expected`] as a whole number, for things a world has few of: the part of it that is whole,
/// and one more with the chance the rest gives, drawn from `seed`. So half a town a map is a town
/// on every second map, and the average over worlds is the density asked for.
pub fn count(s: &GenSettings, key: SettingKey, seed: u32) -> u32 {
    let x = expected(s, key).max(0.0);
    if let Some(n) = whole(x) {
        return n as u32;
    }
    let more = crate::rng::Rng::new(crate::rng::child_seed(seed, key.name())).next() < x.fract();
    x.floor() as u32 + u32::from(more)
}

/// The setting that gives `amount` of its thing in the world of `s` (the inverse of [`expected`]),
/// within the setting's limits.
pub fn density_for(s: &GenSettings, key: SettingKey, amount: f64) -> f64 {
    let d = def_of(key);
    let unit = d.density.unwrap_or_else(|| panic!("{key} is not a density")).unit(s);
    let v = if unit > 0.0 { amount / unit } else { 0.0 };
    d.min.unwrap().max(d.limit.or(d.max).unwrap().min(v))
}

/// What a setting comes to in the world of `s`, for a note under it.
pub struct Outcome {
    pub text: String,
    /// the world holds less than the setting asks for: `text` names the settings that limit it
    pub limited: bool,
}

fn label(key: SettingKey) -> &'static str {
    def_of(key).label
}

/// (a number of things as a note writes it: whole, or to one decimal with "about")
fn about(x: f64) -> String {
    match whole(x) {
        Some(n) => format!("{n}"),
        None => format!("about {x:.1}"),
    }
}

/// What a density or share comes to on the map of `s`: how many of its thing, and where the world
/// can hold fewer than asked, the settings that limit it. `None` for a setting that is neither.
pub fn outcome(s: &GenSettings, key: SettingKey) -> Option<Outcome> {
    if key == SettingKey::SealShare {
        let dungeons = expected(s, SettingKey::DungeonDensity);
        let text = format!("{} of the {} medallions on this map.", about(s.seal_share * dungeons), about(dungeons));
        return Some(Outcome { text, limited: false });
    }
    let d = def_of(key).density?;
    let asked = expected(s, key);
    let (held, limit) = match key {
        SettingKey::RegionDensity => {
            let n = region_target(s) as f64;
            let room = format!("a region needs {:.1} screens of land, set by {}, {} and {}", screens_per_region(s), label(SettingKey::BorderWobble), label(SettingKey::RiverWidth), label(SettingKey::LandCoverage));
            (n, room)
        }
        SettingKey::UnderworldCoverage | SettingKey::SkyCoverage => (f64::from(layer_screens(s, key)), "a layer has one screen at least".to_owned()),
        SettingKey::CaveSystemDensity => {
            let caves = f64::from(layer_screens(s, SettingKey::UnderworldCoverage));
            (asked.round().clamp(1.0, (caves / 3.0).floor().max(1.0)), format!("a cave system keeps three screens, and {} sets how many there are", label(SettingKey::UnderworldCoverage)))
        }
        _ => (asked, String::new()),
    };
    let on = d.basis.words();
    if whole(held).is_some() && held < asked.round() {
        return Some(Outcome { text: format!("{} {} on {on} (the setting asks for {}): {limit}.", about(held), d.things, about(asked)), limited: true });
    }
    let text = match whole(held) {
        Some(_) => format!("{} {} on {on}.", about(held), d.things),
        None => format!("{} {} on {on}: {} or {}, by the seed.", about(held), d.things, held.floor(), held.ceil()),
    };
    Some(Outcome { text: text[..1].to_uppercase() + &text[1..], limited: false })
}

/// How many times the standard map's own layer the layer of `s` is (see [`layer_screens`]), never
/// less than one: what a layer holds is set for the standard map's, and a larger one holds more.
pub fn layer_scale(s: &GenSettings, coverage: SettingKey) -> f64 {
    let standard = settings_of(&crate::settings_defs::setting_defs_shipped());
    (f64::from(layer_screens(s, coverage)) / f64::from(layer_screens(&standard, coverage))).max(1.0)
}

/// The land regions a world is cut into: the region density on the map's area. On a map larger
/// than the standard one no more than its land has room for (see [`screens_per_region`]), though
/// never fewer than the same density gives on the standard map.
pub fn region_target(s: &GenSettings) -> usize {
    let asked = expected(s, SettingKey::RegionDensity);
    let (w, h) = s.tile_dimensions();
    let standard = asked / map_scale(w, h);
    let room = f64::from(land_screens(s)) / screens_per_region(s);
    let n = |x: f64| whole(x).unwrap_or(x).round() as usize;
    n(asked.min(room)).max(n(standard.min(asked))).max(1)
}

/// How many screens of the rectangle are land. Small maps are all land.
pub fn land_screens(s: &GenSettings) -> u32 {
    let total = s.world_w * s.world_h;
    // (a share of a whole number of screens, rounded: a whole number again)
    total.min((f64::from(total) * s.land_coverage + 0.5).floor().max(8.0) as u32)
}

/// How many screens the underworld's caves (`UnderworldCoverage`) or the sky's clouds
/// (`SkyCoverage`) cover: that share of the overworld's land, one screen at least.
pub fn layer_screens(s: &GenSettings, coverage: SettingKey) -> u32 {
    nearest(s, coverage).clamp(1, land_screens(s))
}

/// Screens a region needs so its places fit: more with wobbly borders and wide rivers.
pub fn screens_per_region(s: &GenSettings) -> f64 {
    3.0 + s.border_wobble / 2.0 + (if s.river_weight > 0.0 { f64::from(s.river_width - 1) * 1.5 } else { 0.0 })
}

/// Older records held counts, switches and weights where the settings are now densities and
/// shares (`settings_defs::LEGACY`). Such a record gets the density that gives its count on its own
/// map, so it still builds the world it was saved for. A record that names the density itself keeps it.
pub(crate) fn migrate_counts(s: &mut GenSettings, src: Option<&Value>) {
    use crate::settings_defs::{Meaning, LEGACY};
    // (in the table's order: a later entry may be an amount per what an earlier one sets)
    for l in LEGACY {
        if !l.applies(prop(src, l.key.name()).is_some_and(|v| !v.is_null())) {
            continue;
        }
        let old = match prop(src, l.old) {
            Some(Value::Bool(b)) => f64::from(u8::from(*b)),
            v => match finite_num(v) {
                Some(x) => (l.range.0.max(l.range.1.min(x)) + 0.5).floor(),
                None => continue,
            },
        };
        let d = def_of(l.key);
        let fit = |v: f64| d.min.unwrap().max(d.limit.or(d.max).unwrap().min(v));
        let v = match l.meaning {
            Meaning::Count => density_for(s, l.key, old),
            Meaning::PerStandardMap => {
                let (w, h) = s.tile_dimensions();
                density_for(s, l.key, old * map_scale(w, h))
            }
            Meaning::ShareOf(of) => {
                let all = expected(s, of);
                fit(if all > 0.0 { old / all } else { 1.0 })
            }
            Meaning::Times { standard } => fit(s.get(l.key).num() * old / standard),
        };
        s.set(l.key, SettingValue::Num(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{default_settings, normalize_settings, use_shipped_defaults, use_small_defaults};
    use canon::serde_json::json;
    use SettingKey::*;

    /// (the sizes of the density table: compact, standard, double, and the one the rule was asked for)
    const SIZES: [(u32, u32); 4] = [(104, 80), (176, 132), (352, 264), (579, 382)];

    fn sized(w: u32, h: u32, more: Value) -> GenSettings {
        let mut v = more;
        v["tileWidth"] = w.into();
        v["tileHeight"] = h.into();
        normalize_settings(Some(&v))
    }

    #[test]
    fn the_defaults_give_the_standard_world_its_counts() {
        use_shipped_defaults();
        let s = default_settings();
        assert_eq!(region_target(&s), 18);
        for seed in 0..50 {
            assert_eq!((count(&s, DungeonDensity, seed), count(&s, TownDensity, seed), count(&s, CastleDensity, seed), count(&s, CaveRiverDensity, seed)), (10, 1, 1, 1));
        }
        assert_eq!((nearest(&s, IslandDensity), nearest(&s, RidgeDensity), nearest(&s, CaveSystemDensity)), (2, 0, 10));
        assert_eq!((layer_screens(&s, UnderworldCoverage), layer_screens(&s, SkyCoverage)), (53, 88));
        assert_eq!(s.seal_share, 1.0);
    }

    #[test]
    fn only_the_size_changes_and_every_amount_follows_the_area() {
        use_shipped_defaults();
        let standard = default_settings();
        for (w, h) in SIZES {
            let s = sized(w, h, json!({}));
            let area = f64::from(w * h) / (176.0 * 132.0);
            for key in [DungeonDensity, TownDensity, CastleDensity, IslandDensity] {
                let (here, there) = (expected(&s, key), expected(&standard, key));
                assert!((here - there * area).abs() < 1e-9, "{key} at {w}x{h}: {here}");
            }
            // (the layers are a share of the land, which is whole screens)
            for key in [UnderworldCoverage, SkyCoverage] {
                let share = f64::from(layer_screens(&s, key)) / f64::from(land_screens(&s));
                assert!((share - s.get(key).num()).abs() < 0.02, "{key} at {w}x{h}: {share}");
            }
            let regions = region_target(&s) as f64;
            assert!(regions <= (18.0 * area).round().max(1.0) && regions >= (0.6 * 18.0 * area).floor(), "{regions} regions at {w}x{h}");
        }
    }

    #[test]
    fn a_fraction_of_a_thing_is_its_chance_by_the_seed() {
        use_shipped_defaults();
        let s = sized(104, 80, json!({}));
        let asked = expected(&s, TownDensity);
        assert!(asked > 0.2 && asked < 0.5, "{asked}");
        let towns: Vec<u32> = (0..4000).map(|seed| count(&s, TownDensity, seed)).collect();
        assert!(towns.iter().all(|&n| n <= 1));
        let mean = f64::from(towns.iter().sum::<u32>()) / towns.len() as f64;
        assert!((mean - asked).abs() < 0.03, "{mean} towns a map for {asked}");
        // the same seed, the same world
        assert_eq!(count(&s, TownDensity, 7), count(&s, TownDensity, 7));
        // and a setting of none is none, on every seed and every size
        let none = sized(579, 382, json!({ "townDensity": 0, "castleDensity": 0, "dungeonDensity": 0 }));
        assert!((0..100).all(|seed| count(&none, TownDensity, seed) + count(&none, CastleDensity, seed) + count(&none, DungeonDensity, seed) == 0));
    }

    #[test]
    fn a_record_of_counts_keeps_its_counts_on_its_own_map() {
        use_shipped_defaults();
        for (w, h) in [(96, 60), (176, 132), (384, 240)] {
            let old = json!({
                "dungeons": 7, "sealMedallions": 5, "islands": 3, "ridges": 2, "town": true, "castle": false,
                "underworldSize": 20, "underworldRegions": 4, "skySize": 9, "caveRivers": 2,
            });
            let s = sized(w, h, old);
            for seed in 0..20 {
                assert_eq!((count(&s, DungeonDensity, seed), count(&s, TownDensity, seed), count(&s, CastleDensity, seed), count(&s, CaveRiverDensity, seed)), (7, 1, 0, 2), "{w}x{h}");
            }
            assert_eq!((nearest(&s, IslandDensity), nearest(&s, RidgeDensity), nearest(&s, CaveSystemDensity)), (3, 2, 4), "{w}x{h}");
            assert_eq!((layer_screens(&s, UnderworldCoverage), layer_screens(&s, SkyCoverage)), (20, 9), "{w}x{h}");
            assert_eq!((s.seal_share * 7.0).round(), 5.0, "{w}x{h}");
            // what it exports names the densities, and imports as itself
            let exported = s.to_json();
            assert!(exported.get("dungeons").is_none() && exported.get("dungeonDensity").is_some());
            assert_eq!(normalize_settings(Some(&exported)), s);
        }
        // the old region count was per standard map already, and the old river switch a weight
        assert_eq!(region_target(&sized(96, 60, json!({ "regions": 7 }))), 7);
        assert_eq!(region_target(&sized(176, 132, json!({ "regions": 12 }))), 12);
        assert_eq!(sized(176, 132, json!({ "rivers": 0 })).river_weight, 0.0);
        assert_eq!(sized(176, 132, json!({ "rivers": 2 })).river_weight, default_settings().river_weight);
        // a record that names the density is not read as a count
        assert_eq!(sized(176, 132, json!({ "dungeons": 3, "dungeonDensity": 0.5 })).dungeon_density, 0.5);
    }

    #[test]
    fn an_archived_world_of_counts_is_read_as_the_world_it_was() {
        use_shipped_defaults();
        let mut saved = default_settings().to_json();
        let fields = saved.as_object_mut().unwrap();
        for (new, old, v) in [("dungeonDensity", "dungeons", json!(4)), ("townDensity", "town", json!(false)), ("sealShare", "sealMedallions", json!(2)), ("underworldCoverage", "underworldSize", json!(30))] {
            fields.remove(new);
            fields.insert(old.into(), v);
        }
        let s = <GenSettings as canon::Canon>::from_cv(&saved).unwrap();
        assert_eq!((count(&s, DungeonDensity, 1), count(&s, TownDensity, 1), count(&s, CastleDensity, 1)), (4, 0, 1));
        assert_eq!(((s.seal_share * 4.0).round(), layer_screens(&s, UnderworldCoverage)), (2.0, 30));
    }

    #[test]
    fn the_small_world_of_the_suites_keeps_its_counts() {
        use_small_defaults();
        let s = default_settings();
        assert_eq!((region_target(&s), count(&s, DungeonDensity, 3), count(&s, TownDensity, 3), count(&s, CastleDensity, 3), count(&s, CaveRiverDensity, 3)), (7, 3, 1, 1, 1));
        assert_eq!((layer_screens(&s, UnderworldCoverage), layer_screens(&s, SkyCoverage), nearest(&s, CaveSystemDensity), nearest(&s, IslandDensity)), (12, 7, 3, 2));
        use_shipped_defaults();
    }

    #[test]
    fn a_note_says_what_a_density_comes_to_and_names_what_limits_it() {
        use_shipped_defaults();
        let s = default_settings();
        let said = |s: &GenSettings, key| outcome(s, key).map(|o| (o.text, o.limited));
        assert_eq!(said(&s, DungeonDensity), Some(("10 dungeons on this map.".into(), false)));
        assert_eq!(said(&s, SealShare), Some(("10 of the 10 medallions on this map.".into(), false)));
        assert_eq!(said(&s, MaxAttempts), None);
        let (text, limited) = said(&sized(104, 80, json!({})), TownDensity).unwrap();
        assert!(!limited && text.contains("0 or 1, by the seed"), "{text}");
        let (text, limited) = said(&sized(579, 382, json!({ "regionDensity": 4 })), RegionDensity).unwrap();
        assert!(limited, "{text}");
        for key in [BorderWobble, RiverWidth, LandCoverage] {
            assert!(text.contains(def_of(key).label), "{text}");
        }
        // every density has a note, on every size
        for d in crate::settings::setting_defs().iter().filter(|d| d.density.is_some()) {
            for (w, h) in SIZES {
                assert!(outcome(&sized(w, h, json!({})), d.key).is_some_and(|o| !o.text.is_empty()), "{}", d.key);
            }
        }
    }
}
