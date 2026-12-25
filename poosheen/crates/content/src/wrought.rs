//! What every magic brings. A file in `wrought/` is a pattern: `wrought/things/~-menhir.ron` gives the thing
//! `moon-menhir` for the magic `moon`, and one more for every other magic. So a new magic has its places, looks and
//! particles at once, and a new pattern comes in all kinds of magic.
//!
//! In a pattern `~` is the name of the magic's file, and `$word` something the magic says of itself: one of its
//! `words`, or else what `wrought/words.ron` has for it. In a text the bare words stand, elsewhere the value as it was
//! written; `$Word` in a text begins with a capital, and `..$word` is what is inside a list. Its colors come as steps
//! of a ramp too: `$glow.steps`, `$glow.ink`.

use crate::{Kind as _, Magic};
use ron::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};

const HOME: &str = "wrought/";
const WORDS: &str = "wrought/words.ron";

pub(crate) type Files = Vec<(String, String)>;

/// The files with every pattern made out for every magic, and which pattern each of those is from.
pub(crate) fn work(
    files: &[(String, String)],
    options: &ron::Options,
) -> Result<(Files, BTreeMap<String, String>), Vec<String>> {
    let mut problems = Vec::new();
    let (patterns, mut out): (Files, Files) =
        files.iter().cloned().partition(|f| f.0.starts_with(HOME));
    let mut usual: BTreeMap<String, Box<RawValue>> = BTreeMap::new();
    if let Some((path, text)) = patterns.iter().find(|f| f.0 == WORDS) {
        match options.from_str(text) {
            Ok(words) => usual = words,
            Err(e) => problems.push(format!("{path}:{}", crate::mistake(&e))),
        }
    }
    let mut magics: Vec<(String, Magic)> = Vec::new();
    let folder = format!("{}/", Magic::FOLDER);
    for (path, text) in files.iter().filter(|f| f.0.starts_with(&folder)) {
        match options.from_str(text) {
            Ok(m) => magics.push((crate::stem(path).to_owned(), m)),
            Err(e) => problems.push(format!("{path}:{}", crate::mistake(&e))),
        }
    }
    let mut from = BTreeMap::new();
    let mut asked: BTreeSet<String> = BTreeSet::new();
    for (path, text) in patterns.iter().filter(|f| f.0 != WORDS) {
        if !crate::stem(path).contains('~') {
            problems.push(format!(
                "{path}: a pattern has ~ in its name, or all of them would be one"
            ));
            continue;
        }
        for (key, magic) in &magics {
            let word = |w: &str| {
                let own = magic.words.get(w).or_else(|| usual.get(w));
                own.map(|v| v.get_ron().trim().to_owned())
                    .or_else(|| told(magic, w))
            };
            match fill(text, key, word, &mut asked) {
                Ok(done) => {
                    let name = path[HOME.len()..].replace('~', key);
                    from.insert(name.clone(), format!("{path} for {key}"));
                    out.push((name, done));
                }
                Err(e) => {
                    problems.push(format!("{path}: {e}, which magics/{key}.ron does not say"))
                }
            }
        }
    }
    // Files that were worked before have no patterns left to ask.
    for (key, magic) in magics.iter().filter(|_| !patterns.is_empty()) {
        for w in magic.words.keys().filter(|w| !asked.contains(*w)) {
            problems.push(format!("magics/{key}.ron: no pattern asks for \"{w}\""));
        }
    }
    crate::nature::grow(&mut out, options, &mut from, &mut problems);
    if problems.is_empty() {
        Ok((out, from))
    } else {
        Err(problems)
    }
}

/// What a magic says of itself without `words`.
fn told(m: &Magic, word: &str) -> Option<String> {
    let color = |c: u32, shines: bool, of: Option<&str>| {
        let (steps, ink) = shades(c, shines);
        match of {
            None => format!("{c:#08x}"),
            Some("ink") => format!("{ink:#08x}"),
            Some(_) => format!("[{}]", steps.map(|s| format!("{s:#08x}")).join(", ")),
        }
    };
    let (word, of) = match word.split_once('.') {
        Some((w, of @ ("steps" | "ink"))) => (w, Some(of)),
        Some(_) => return None,
        None => (word, None),
    };
    let toward = |to: u32, t: f32| {
        let part = |s: u32| {
            let (a, b) = ((m.colors.glow >> s & 255) as f32, (to >> s & 255) as f32);
            ((a + (b - a) * t) as u32) << s
        };
        part(16) | part(8) | part(0)
    };
    match (word, of) {
        // The color that shines, half asleep and at its brightest.
        ("dim", of) => Some(color(toward(0x1c1030, 0.45), true, of)),
        ("pale", None) => Some(color(toward(0xffffff, 0.45), true, None)),
        ("glow", of) => Some(color(m.colors.glow, true, of)),
        ("stone", of) => Some(color(m.colors.stone, false, of)),
        ("leaf", of) => Some(color(m.colors.leaf, false, of)),
        ("name", None) => Some(format!("{:?}", m.name)),
        ("about", None) => Some(format!("{:?}", m.about)),
        _ => None,
    }
}

/// Seven steps from purple shadow to light, with the color itself in the middle.
fn shades(base: u32, shines: bool) -> ([u32; 7], u32) {
    let rgb = |c: u32| [16, 8, 0].map(|s| (c >> s & 255) as f32);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> u32 {
        let v: [u32; 3] = std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * t).round() as u32);
        v[0] << 16 | v[1] << 8 | v[2]
    };
    let own = rgb(base);
    // Shade leans to purple, but never lies above the color itself.
    let dark = mix(rgb(0x1c1030), own, if shines { 0.2 } else { 0.1 });
    let light = if shines { rgb(0xffffff) } else { rgb(0xf4ecd0) };
    let up = if shines {
        [0.3, 0.6, 0.88]
    } else {
        [0.17, 0.36, 0.58]
    };
    let down = if shines {
        [0.3, 0.55, 0.78]
    } else {
        [0.32, 0.56, 0.79]
    };
    let steps = [
        mix(rgb(dark), own, down[0]),
        mix(rgb(dark), own, down[1]),
        mix(rgb(dark), own, down[2]),
        base,
        mix(own, light, up[0]),
        mix(own, light, up[1]),
        mix(own, light, up[2]),
    ];
    (steps, mix(rgb(0x120a20), own, 0.14))
}

/// A pattern with everything put in. What a missing word is wanted for is the error.
pub(crate) fn fill(
    text: &str,
    key: &str,
    word: impl Fn(&str) -> Option<String>,
    asked: &mut BTreeSet<String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() * 2);
    let mut rest = text;
    let mut quoted = false;
    while let Some(c) = rest.chars().next() {
        if !quoted && rest.starts_with("//") {
            // Remarks are for those who read the pattern. Their line stays, so that errors point at the right one.
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            continue;
        }
        let inside = !quoted && rest.starts_with("..$");
        let after = if inside {
            &rest[3..]
        } else {
            &rest[c.len_utf8()..]
        };
        match c {
            '\\' if quoted => {
                let two = rest.char_indices().nth(2).map_or(rest.len(), |i| i.0);
                out.push_str(&rest[..two]);
                rest = &rest[two..];
                continue;
            }
            '"' => quoted = !quoted,
            '~' => {
                out.push_str(key);
                rest = &rest[1..];
                continue;
            }
            _ if c == '$' || inside => {
                let part = |c: char| c.is_ascii_alphanumeric() || c == '-';
                let mut long = after.find(|c| !part(c)).unwrap_or(after.len());
                for of in [".steps", ".ink"] {
                    if after[long..].starts_with(of) {
                        long += of.len();
                        break;
                    }
                }
                let name = &after[..long];
                let own = name.to_lowercase();
                let value = word(&own).ok_or_else(|| format!("it asks for \"{own}\""))?;
                asked.insert(own);
                let value = if quoted {
                    let bare = value.trim_matches('"');
                    if name.starts_with(char::is_uppercase) {
                        let mut c = bare.chars();
                        let first = c.next().map(|f| f.to_uppercase().to_string());
                        first.unwrap_or_default() + c.as_str()
                    } else {
                        bare.to_owned()
                    }
                } else if inside {
                    let list = value.strip_prefix('[').and_then(|v| v.strip_suffix(']'));
                    let list = list.ok_or_else(|| {
                        format!("it puts \"{name}\" into a list, so it has to be one")
                    })?;
                    list.trim().trim_end_matches(',').to_owned()
                } else {
                    value
                };
                // A value may be several lines long; errors after it should still point at the line of the pattern.
                out.push_str(&value.lines().map(str::trim).collect::<Vec<_>>().join(" "));
                rest = &after[long..];
                continue;
            }
            _ => {}
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Ok(out)
}
