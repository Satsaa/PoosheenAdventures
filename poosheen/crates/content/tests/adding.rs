//! What `ADDING.md` tells a newcomer to write works as it stands there.

use pa_content::Content;

const GUIDE: &str = include_str!("../../../ADDING.md");

/// The examples of the guide: the path of each, and what is in it.
fn examples() -> Vec<(&'static str, &'static str)> {
    let blocks = GUIDE.split("```ron\n// ").skip(1);
    blocks
        .map(|b| {
            let whole = b.split("```").next().unwrap_or(b);
            whole.split_once('\n').expect("a path, and an entry")
        })
        .collect()
}

#[test]
fn every_example_of_the_guide_can_be_read_and_comes_into_the_world() {
    let new = examples();
    assert!(!new.is_empty());
    let there = Content::embedded_files();
    for (path, _) in &new {
        assert!(
            there.iter().all(|f| f.0 != *path),
            "{path} is there already"
        );
    }
    Content::embedded_with(&new).unwrap_or_else(|e| panic!("{}", e.join("\n")));

    let new = new.iter().map(|(p, t)| ((*p).to_owned(), (*t).to_owned()));
    let mut all: Vec<_> = there.into_iter().chain(new).collect();
    all.sort_unstable();
    let doubts = Content::doubts(&all).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    assert!(doubts.is_empty(), "{}", doubts.join("\n"));
}

#[test]
fn the_guide_names_folders_that_are_there() {
    let there = Content::embedded_files();
    let rows = GUIDE.lines().filter(|l| l.starts_with("| `"));
    for row in rows {
        let first = row.split('|').nth(1).unwrap_or("");
        for folder in first.split('`').skip(1).step_by(2) {
            let inside = |f: &(String, String)| f.0.starts_with(&format!("{folder}/"));
            assert!(there.iter().any(inside), "there is no folder {folder}");
        }
    }
}
