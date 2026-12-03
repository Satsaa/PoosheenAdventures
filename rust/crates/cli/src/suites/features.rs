//! test-features.ts: time of day, enemies, tile-built houses and irregular land: present, and worlds
//! stay valid, under 15 settings each with its own expectation.

use super::features_run::{measure, KEYS, N};
use super::{generate, pad_end, per_seed, Log};
use serde_json::{json, Value};
use std::ops::Range;

/// the averages, by key
struct S([f64; N]);

impl S {
    fn v(&self, k: &str) -> f64 {
        self.0[KEYS.iter().position(|x| *x == k).unwrap_or_else(|| panic!("no measure {k}"))]
    }
}

type Expect = fn(&S) -> Option<&'static str>;

/// the first message whose condition holds (the TS's chain of `? :`)
fn first(xs: &[(bool, &'static str)]) -> Option<&'static str> {
    xs.iter().find(|(c, _)| *c).map(|(_, m)| *m)
}

fn default_expect(s: &S) -> Option<&'static str> {
    let v = |k| s.v(k);
    first(&[
        (v("floors") < 0.5, "no upper or lower floors"),
        (v("floorStairs") < 1.0, "no stairs between floors"),
        (v("tunnels") < 0.5, "no tunnels"),
        (v("tunnelMouths") < v("tunnels") * 2.0 - 0.001, "a tunnel with one mouth"),
        (v("caveSteps") < 0.5, "caves are flat"),
        (v("underLevels") < 1.2, "underworld is flat"),
        (v("caveWater") < 5.0, "no cave water"),
        (v("lava") < 3.0, "no lava"),
        (v("castle") < 0.6, "no castle"),
        (v("town") < 0.6, "no town"),
        (v("townHouses") < 3.0, "town without houses"),
        (v("castleWall") < 50.0, "castle without walls"),
        (v("enemies") < 5.0, "no enemies"),
        (v("houses") < 3.0, "no houses"),
        (v("oddHouses") <= 0.0, "no L/T houses"),
        (v("timeReqs") <= 0.0, "no time content"),
        (v("seaShare") + v("peakShare") < 0.03, "land fills the rectangle"),
        (v("dialRequired") > 0.0, "dial required although time flows"),
    ])
}

fn cases() -> Vec<(&'static str, Value, Expect)> {
    vec![
        ("default", json!({}), default_expect),
        ("time stands still", json!({ "timeFlows": false, "timeChests": 1, "timeNpcs": 1, "timeCreatures": 3 }), |s| first(&[(s.v("moonDoors") <= 0.0, "no moon doors"), (s.v("dialRequired") <= 0.05, "dial never required")])),
        ("no dial, frozen time", json!({ "timeFlows": false, "items": { "sundial": { "enabled": false } } }), |s| first(&[(s.v("timeReqs") > 0.0, "time content without any way to reach night")])),
        ("no time doors", json!({ "timeDoors": false }), |s| first(&[(s.v("moonDoors") > 0.0, "doors although switched off")])),
        ("no weapons", json!({ "items": { "sword": { "enabled": false }, "bow": { "enabled": false }, "bombBag": { "enabled": false } } }), |s| first(&[(s.v("foesDoors") > 0.0, "sealed rooms without weapons")])),
        ("rectangle, no enemies", json!({ "landCoverage": 1, "oceanSize": 0, "enemies": 0, "village": 0 }), |s| first(&[(s.v("enemies") > 0.0, "enemies"), (s.v("seaShare") + s.v("peakShare") > 0.0, "not a rectangle")])),
        ("full island", json!({ "coastFromSeed": false, "landlocked": 0 }), |s| {
            first(&[
                (s.v("seaSides") < 3.99, "not sea on every side"),
                (s.v("edgeLand") > 0.02, "land touches the map edge"),
                (s.v("docks") <= 0.0, "no docks"),
                (s.v("boat") <= 0.5, "no boat"),
                (s.v("seaShare") < 0.5, "hardly any sea"),
                (s.v("islands") < 1.0, "no islands"),
                // a cave system that starts on an island may surface on the mainland: rare, and allowed
                (s.v("isleNeedsSea") < s.v("islands") * 0.9, "islands can be walked to"),
                (s.v("isleChecks") < s.v("islands"), "empty islands"),
            ])
        }),
        ("no open sea", json!({ "coastFromSeed": false, "landlocked": 0, "oceanSize": 0, "islands": 4 }), |s| first(&[(s.v("seaShare") > 0.35, "sea although the margin is off")])),
        ("archipelago", json!({ "coastFromSeed": false, "landlocked": 0, "oceanSize": 8, "islands": 8, "islandSize": 5, "outcrops": 12 }), |s| first(&[(s.v("islands") < 4.0, "few islands"), (s.v("outcrops") < 3.0, "few outcrops")])),
        ("fully landlocked", json!({ "coastFromSeed": false, "landlocked": 1 }), |s| {
            first(&[(s.v("seaSides") > 0.0, "has a sea side"), (s.v("seaShare") > 0.0, "has ocean"), (s.v("boat") > 0.0, "a boat with nothing to sail"), (s.v("docks") > 0.0, "docks without sea")])
        }),
        ("ferries, no boat", json!({ "coastFromSeed": false, "landlocked": 0.2, "ferries": 1, "docks": 1, "items": { "boat": { "enabled": false } } }), |s| {
            first(&[(s.v("boat") > 0.0, "boat present"), (s.v("ferrymen") <= 0.0, "no ferrymen"), (s.v("seaZones") <= 0.0, "no sea zone"), (s.v("islands") <= 0.0, "no islands by ferry")])
        }),
        ("boat, no ferries", json!({ "coastFromSeed": false, "landlocked": 0.2, "ferries": 0, "docks": 1, "outcrops": 10 }), |s| first(&[(s.v("ferrymen") > 0.0, "ferrymen present"), (s.v("outcrops") <= 0.0, "no outcrops")])),
        ("plain caves, no built places", json!({ "dungeonFloors": 1, "tunnels": 0, "caveHeights": false, "caveRivers": 0, "castle": false, "town": false, "lava": 0 }), |s| {
            first(&[
                (s.v("lava") > 0.0, "lava although switched off"),
                (s.v("floors") > 0.0, "floors"),
                // (only those the landscape needs: regions that barely touch, or not at all, are joined under the border)
                (s.v("optionalTunnels") > 0.0, "tunnels"),
                (s.v("caveSteps") > 0.0, "steps in caves"),
                (s.v("underLevels") > 1.001, "underworld heights"),
                (s.v("caveRivers") > 0.0, "cave rivers"),
                (s.v("castle") + s.v("town") > 0.0, "built places"),
            ])
        }),
        ("deep dungeons, all tunnels", json!({ "dungeonFloors": 5, "dungeonRooms": 16, "tunnels": 1, "caveRivers": 4, "townHouses": 20 }), |s| first(&[(s.v("floors") < 3.0, "few floors"), (s.v("tunnels") < 4.0, "few tunnels")])),
        ("crowded", json!({ "enemies": 4, "village": 12, "rivers": 4, "timeChests": 1, "timeNpcs": 1, "timeCreatures": 3, "timeShop": true }), |_| None),
    ]
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let cases = cases();
    let per = seeds.len();
    let n = per as f64;
    let lo = seeds.start;
    // every (case, seed) at once; the TS throws out of a failed generation, so does this
    let all = per_seed(0..cases.len() * per, |k| {
        let i = lo + k % per;
        let w = generate(&format!("feat{i}"), &cases[k / per].1).unwrap_or_else(|e| panic!("feat{i}: {e}"));
        (w.ok, measure(&w))
    });
    for (c, (name, _, expect)) in cases.iter().enumerate() {
        let mut bad = 0;
        let mut sum = [0.0; N];
        for (ok, m) in &all[c * per..(c + 1) * per] {
            if !ok {
                bad += 1;
            }
            for k in 0..35 {
                sum[k] += m[k] / n;
            }
        }
        let why = expect(&S(sum));
        let vals: Vec<String> = KEYS.iter().zip(sum).map(|(k, v)| format!("{k} {v:.2}")).collect();
        log.line(format!("{} bad {bad}/{per}  {}{}", pad_end(name, 22), vals.join("  "), why.map_or(String::new(), |w| format!("  FAILED: {w}"))));
        if bad as f64 > n * 0.02 || why.is_some() {
            log.fail();
        }
    }
}
