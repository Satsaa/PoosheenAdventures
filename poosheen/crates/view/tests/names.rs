//! The rule that makes adding a file enough: the code asks for no entry by its name. That is looked for here, as the
//! number of all code is a part of this program, so that it runs again whenever any code has changed.

use content::Content;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The names that a text looks up, without its comments and its tests.
fn asked(text: &str) -> Vec<String> {
    let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
    // Calls are written over several lines where they are long.
    let lines = code.lines().map(str::trim);
    let one: String = lines.filter(|l| !l.starts_with("//")).collect();
    let calls = one.split(".find(\"").skip(1);
    calls
        .filter_map(|c| Some(c.split_once('"')?.0.to_owned()))
        .collect()
}

#[test]
fn what_is_looked_up_is_found() {
    let text = "let a = set\n    // .find(\"no\")\n    .find(\"water\")\n    .or(b.find(\n    \"lava\",\n));\n\
        #[cfg(test)]\nmod tests { c.find(\"tree\") }";
    assert_eq!(asked(text), ["water", "lava"]);
}

#[test]
fn no_code_asks_for_an_entry_by_name() {
    let files = Content::worked(&Content::embedded_files()).expect("content");
    let names: BTreeSet<&str> = files
        .iter()
        .filter_map(|(path, _)| Path::new(path).file_stem()?.to_str())
        .collect();
    assert!(names.len() > 500, "only {} entries", names.len());
    let mut sources = Vec::new();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for one in std::fs::read_dir(crates).expect("the crates").flatten() {
        walk(&one.path().join("src"), &mut sources);
    }
    sources.retain(|p| !p.to_string_lossy().ends_with("tests.rs"));
    assert!(sources.len() > 100, "only {} files", sources.len());
    let mut wrong = Vec::new();
    for path in sources {
        let text = std::fs::read_to_string(&path).expect("text");
        let bad = asked(&text).into_iter().filter(|n| names.contains(&**n));
        wrong.extend(bad.map(|n| format!("{} asks for {n}", path.display())));
    }
    let code = env!("POOSHEEN_CODE");
    assert!(wrong.is_empty(), "code {code}:\n{}", wrong.join("\n"));
}
