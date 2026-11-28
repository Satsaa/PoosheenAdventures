//! The Rust writer against the text parity/ts/canon.ts writes for the same value.

use canon::{Canon, CV, F32a, I16a, U8a};

#[test]
fn same_text_as_ts() {
    let v = CV::Obj(vec![
        ("b".into(), CV::Arr([1.0, 0.1 + 0.2, -0.0, f64::NAN, 1e21, 2f64.powi(-25), 123456789012.0, -1.5e-7].iter().map(|x| CV::Num(*x)).collect())),
        ("a".into(), CV::Str("q\"\n\u{1}é".into())),
        ("z".into(), CV::Bool(true)),
        ("m".into(), CV::Map(vec![(CV::Str("x".into()), CV::Num(1.0)), (CV::Num(2.0), CV::Str("y".into()))])),
        ("s".into(), CV::Set(vec![CV::Num(3.0), CV::Str("w".into())])),
        ("t".into(), U8a(vec![1, 2, 255]).to_cv()),
        ("f".into(), F32a(vec![jsnum::math::fround(0.1) as f32, -2.0]).to_cv()),
        ("i16".into(), I16a(vec![-3, 300]).to_cv()),
        ("n".into(), CV::Null),
        ("o".into(), CV::Obj(vec![("y".into(), CV::Num(1.0)), ("X".into(), CV::Num(2.0)), ("_".into(), CV::Num(3.0))])),
    ]);
    let ts = r#"{"a":"q\"\n\u0001é","b":[1,0.30000000000000004,"-0","NaN",1e+21,2.9802322387695312e-8,123456789012,-1.5e-7],"f":{"$ta":"f32","n":2,"b64":"zczMPQAAAMA="},"i16":{"$ta":"i16","n":2,"b64":"/f8sAQ=="},"m":{"$map":[["x",1],[2,"y"]]},"n":null,"o":{"X":2,"_":3,"y":1},"s":{"$set":[3,"w"]},"t":{"$ta":"u8","n":3,"b64":"AQL/"},"z":true}"#;
    assert_eq!(canon::write(&v, &mut |_, _| {}), ts);
}

#[derive(Canon, Debug, PartialEq, Default)]
struct Region {
    id: String,
    elev_level: f64,
    tiles: Option<U8a>,
    #[canon(null)]
    parent: Option<String>,
    kind: Kind,
    #[canon(up = 2)]
    stack: (),
}

#[derive(Canon, Debug, PartialEq, Default)]
#[canon(rename_all = "lowercase")]
enum Kind {
    #[default]
    Overworld,
    Sky,
}

#[derive(Canon, Debug, PartialEq)]
#[canon(tag = "t")]
enum Req {
    #[canon(rename = "none")]
    None,
    #[canon(rename = "has")]
    Has { item: String, n: Option<f64> },
}

#[test]
fn derive_round_trip() {
    let r = Region { id: "r1".into(), elev_level: 2.0, tiles: None, parent: None, kind: Kind::Sky, stack: () };
    let text = canon::to_string(&r);
    assert_eq!(text, r#"{"elevLevel":2,"id":"r1","kind":"sky","parent":null,"stack":{"$up":2}}"#);
    let back: Region = canon::parse(&text).unwrap();
    assert_eq!(back, r);
    let q = Req::Has { item: "sword".into(), n: None };
    assert_eq!(canon::to_string(&q), r#"{"item":"sword","t":"has"}"#);
    assert_eq!(canon::parse::<Req>(r#"{"t":"has","item":"bow","n":2}"#).unwrap(), Req::Has { item: "bow".into(), n: Some(2.0) });
    assert_eq!(canon::parse::<Req>(r#"{"t":"none"}"#).unwrap(), Req::None);
}
