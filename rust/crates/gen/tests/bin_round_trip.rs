//! A generated world survives `canon::bin` (how the page's generator worker hands it over) exactly:
//! the same canonical text, and the same bytes again (so maps keep their insertion order).

use pcore::types::World;

#[test]
fn generated_worlds_round_trip_through_bin() {
    for (seed, settings) in [("bin-a", None), ("bin-b", Some(canon::serde_json::json!({ "sky": true, "underworld": true, "timeFlows": true })))] {
        let w = gen::index::generate_world(seed, settings.as_ref()).unwrap();
        let bytes = canon::bin::to_bytes(&w);
        let back: World = canon::bin::from_bytes(&bytes).unwrap();
        assert!(back == w, "{seed}: not equal");
        assert!(canon::bin::to_bytes(&back) == bytes, "{seed}: bytes differ");
        assert!(canon::to_string(&back) == canon::to_string(&w), "{seed}: canonical text differs");
    }
}
