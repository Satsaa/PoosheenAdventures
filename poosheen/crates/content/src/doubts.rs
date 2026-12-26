//! What can be read and is still probably not as it was meant: an entry nothing asks for, a word nothing says. The
//! world goes on without a sound where such a thing was to be, so whoever adds something gets told here. It is no
//! error, as an entry may well come before what will ask for it.

use crate::pages::Node;
use crate::{Content, stem};
use std::collections::{BTreeMap, BTreeSet};

/// Entries of these are only ever there because another names them, or a tag of theirs. All others come by themselves.
const ASKED_FOR: [&str; 12] = [
    "abilities",
    "materials",
    "models",
    "moods",
    "moves",
    "plots",
    "ramps",
    "roads",
    "signs",
    "spans",
    "things",
    "uses",
];
/// What the program asks for by itself: tags, and the usual mood.
const BY_THE_PROGRAM: [&str; 13] = [
    "day",
    "fallen",
    "grate",
    "great-lamp",
    "hatch",
    "hidden",
    "hidden-hatch",
    "hidden-ladder",
    "ladder-up",
    "one-way",
    "partition",
    "wall-lamp",
    "way-out",
];
/// Parts of a thing that bring it into the world without anybody asking.
const COMES_BY: [&str; 5] = ["emblem", "gate", "holds", "like", "mechanism"];

/// Fields that ask for words others say of themselves.
const ASKS: [&str; 5] = ["only", "needs", "never", "suits", "likes"];
/// Words the program says of creatures and rooms.
const SAID: [&str; 9] = [
    "foe", "critter", "curious", "lurking", "timid", "watchful", "swims", "wades", "shortcut",
];
/// What an item is may be any word its name has, so these ask for words that nobody needs to say yet.
const OF_NAMES: [&str; 3] = ["crafts", "pieces", "stuffs"];

/// Every text of a file with the field it is in.
fn texts<'a>(node: &'a Node, field: &'a str, tell: &mut impl FnMut(&'a str, &'a str)) {
    match node {
        Node::Word(_) => {}
        Node::Text(t, _) => tell(field, t),
        Node::List(all) | Node::Row(all) => all.iter().for_each(|n| texts(n, field, tell)),
        Node::Fields(all) => all.iter().for_each(|(f, n)| texts(n, f, tell)),
        Node::Pairs(all) => all.iter().for_each(|(k, v)| {
            texts(k, field, tell);
            texts(v, field, tell);
        }),
        Node::Named(_, n) => texts(n, field, tell),
    }
}

fn folder(path: &str) -> &str {
    path.split('/').next().unwrap_or(path)
}

impl Content {
    /// What of some files, all of which can be read, is probably not as it was meant, each with its file.
    ///
    /// # Errors
    /// What is wrong with the patterns among them.
    pub fn doubts(files: &[(String, String)]) -> Result<Vec<String>, Vec<String>> {
        let worked = Self::worked(files)?;
        let tree = |(path, text): &(String, String)| Some((path.clone(), Node::read(text, &[])?));
        let trees: Vec<(String, Node)> = worked.iter().filter_map(tree).collect();
        let lands = files.iter().filter(|f| folder(&f.0) == "magics");
        let lands: Vec<String> = lands.map(|f| format!("{}-land", stem(&f.0))).collect();
        // Who asks for a word as a name or a tag: one file, and whether there are more.
        let mut asked: BTreeMap<&str, (&str, bool)> = BTreeMap::new();
        let mut said: BTreeSet<&str> = SAID.into();
        for (path, node) in &trees {
            let path = path.as_str();
            said.insert(stem(path));
            texts(node, "", &mut |field, t| {
                if !["tags", "like"].contains(&field) {
                    let by = asked.entry(t).or_insert((path, false));
                    by.1 |= by.0 != path;
                }
                if !ASKS.contains(&field) {
                    said.insert(t);
                }
            });
        }
        said.extend(lands.iter().map(String::as_str));

        let own: BTreeMap<&str, &str> = files.iter().map(|(p, t)| (&p[..], &t[..])).collect();
        let mut out = Vec::new();
        // What is made from patterns and plans is as good as those.
        for (path, node) in &trees {
            let path = path.as_str();
            let Some(text) = own.get(path) else {
                continue;
            };
            let mut doubt = |why: String| {
                out.push(format!("{path}{}: {why}", crate::line(text, &why)));
            };
            if !OF_NAMES.contains(&folder(path)) {
                texts(node, "", &mut |field, t| {
                    if ASKS.contains(&field) && !said.contains(t) {
                        let near = crate::meant(t, said.iter().copied());
                        doubt(format!("nothing says \"{t}\" of itself{near}"));
                    }
                });
            }
            let by_others = |word: &str| {
                let by = asked.get(word);
                BY_THE_PROGRAM.contains(&word) || by.is_some_and(|(f, more)| *more || *f != path)
            };
            let mut tags = Vec::new();
            if let Some(n) = node.field("tags") {
                texts(n, "tags", &mut |_, t| tags.push(t));
            }
            // A plan sees to it that what teaches something is found.
            let teaches = node.field("item").and_then(|i| i.field("grants"));
            let comes = teaches.is_some() || COMES_BY.iter().any(|p| node.field(p).is_some());
            if ASKED_FOR.contains(&folder(path))
                && !comes
                && !by_others(stem(path))
                && !tags.iter().any(|t| by_others(t))
            {
                doubt(
                    "nothing asks for it, neither by its name nor by a tag, so it is never there. A thing \
                     may say itself `like` which other it stands"
                        .to_owned(),
                );
            }
            let looks = ["models", "item", "span", "nature"];
            if folder(path) == "things" && looks.iter().all(|l| node.field(l).is_none()) {
                doubt("nothing is to be seen of it without `models`, an `item` or a `span`".into());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// What is doubtful once a file is there as well.
    fn with(path: &str, text: &str) -> Vec<String> {
        let mut files = Content::embedded_files();
        files.push((path.to_owned(), text.to_owned()));
        files.sort_unstable();
        Content::doubts(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")))
    }

    #[test]
    fn nothing_that_is_there_is_in_doubt() {
        let doubts = Content::doubts(&Content::embedded_files()).ok().unwrap();
        assert!(doubts.is_empty(), "{}", doubts.join("\n"));
    }

    #[test]
    fn what_would_never_be_seen_is_told() {
        for (path, text, why) in [
            (
                "things/gong.ron",
                "(name: \"Gong\", tags: [\"wepon\"], item: ())",
                "nothing asks for it",
            ),
            (
                "things/gong.ron",
                "(name: \"Gong\", like: [(\"stove\", 1)])",
                "nothing is to be seen",
            ),
            (
                "abilities/yodel.ron",
                "(name: \"Yodeling\")",
                "nothing asks for it",
            ),
            (
                "habits/hum.ron",
                "(\n    fit: (only: [\"airborn\"]),\n)",
                ":2: nothing says \"airborn\" of itself, did you mean \"airborne\"?",
            ),
        ] {
            let doubts = with(path, text);
            assert_eq!(doubts.len(), 1, "{doubts:?}");
            assert!(
                doubts[0].starts_with(path) && doubts[0].contains(why),
                "{doubts:?}"
            );
        }
        let fine = "(name: \"Gong\", like: [(\"stove\", 1)], models: [(\"statue\", 1)])";
        assert!(with("things/gong.ron", fine).is_empty());
    }

    #[test]
    fn the_folder_holds_what_is_built_in_and_nothing_else() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let files = Content::files(&root).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert!(files == Content::embedded_files());
    }
}
