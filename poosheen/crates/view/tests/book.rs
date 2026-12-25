//! The book has a page for everything, and what a page links to is there.

use content::Content;
use pa_view::book::Book;
use pa_view::{Maker, Worlds};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};

static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(|| {
    let files = Content::embedded_files();
    let mut book = Book::new(files, &|c| Arc::new(Worlds::new(c)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let made = Worlds::new(Arc::new(content)).make(1, &|_, _| true);
    book.open(made.expect("a world"));
    for step in 0..3 {
        book.index(step).expect("three steps");
    }
    Mutex::new(book)
});

fn book() -> std::sync::MutexGuard<'static, Book> {
    BOOK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn page(book: &mut Book, id: &str) -> Value {
    let text = book.entry(id, 12.0).unwrap_or_else(|| panic!("no {id}"));
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn every_file_has_a_page() {
    let book = book();
    let known: BTreeSet<&str> = book.ids().collect();
    for (path, _) in Content::worked(&Content::embedded_files()).expect("sound content") {
        let folder = path.split('/').next().unwrap_or_default();
        let stem = path.rsplit('/').next().unwrap_or_default();
        let id = format!("{folder}/{}", stem.trim_end_matches(".ron"));
        assert!(known.contains(id.as_str()), "{path} has no page");
    }
}

#[test]
fn links_lead_somewhere() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let known: BTreeSet<String> = ids.iter().cloned().collect();
    let good = |to: &str| to.is_empty() || to.starts_with(['#', '0']) || known.contains(to);
    // Every file, and of what was made for this world every so many.
    for (_, id) in ids.iter().enumerate().filter(|(i, id)| {
        let made = ["creature/", "person/", "mark/", "region/"];
        i % 9 == 0 || !made.iter().any(|m| id.starts_with(m))
    }) {
        let p = page(&mut book, id);
        assert!(
            p["name"].as_str().is_some_and(|n| !n.is_empty()),
            "{id} has no name"
        );
        for (label, values) in p["facts"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| (&f[0], &f[1]))
        {
            for bit in values
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|v| v.as_array())
                .flatten()
            {
                assert!(
                    good(bit[1].as_str().unwrap_or_default()),
                    "{id}: {label} leads to {bit}"
                );
            }
        }
        for g in p["groups"].as_array().into_iter().flatten() {
            for l in g["of"].as_array().into_iter().flatten() {
                assert!(good(l[0].as_str().unwrap_or_default()), "{id} leads to {l}");
            }
        }
    }
}

#[test]
fn a_creature_is_told_of_seen_and_found() {
    let mut book = book();
    let id = book
        .ids()
        .find(|i| i.starts_with("creature/"))
        .expect("a creature")
        .to_owned();
    let p = page(&mut book, &id);
    assert!(p["count"].as_u64().is_some_and(|n| n > 0));
    assert!(p["spots"].as_array().is_some_and(|s| !s.is_empty()));
    let shown: Value =
        serde_json::from_str(&book.show(&id, 0, "", 4).expect("looks")).expect("JSON");
    assert!(shown["clips"].as_array().is_some_and(|c| c.len() > 1));
    assert_eq!(shown["views"], 8);
    let small = book.thumb(&id).expect("a picture");
    assert_eq!(small.rgba.len(), small.w * small.h * 4);
    assert!(small.rgba.chunks(4).any(|p| p[3] > 0), "an empty picture");
}

#[test]
fn a_plan_shows_what_comes_of_it_and_is_named_there() {
    let mut book = book();
    let of = |folder: &str, book: &Book| -> Vec<String> {
        let own = book.ids().filter(|i| i.starts_with(folder));
        own.map(str::to_owned).collect()
    };
    let (mut grown, mut made, mut here) = (0, 0, 0);
    for id in [
        of("plans/", &book),
        of("natures/", &book),
        of("guises/", &book),
        of("crafts/", &book),
    ]
    .concat()
    {
        let p = page(&mut book, &id);
        assert!(
            !p["about"].as_str().unwrap().is_empty(),
            "{id} says nothing"
        );
        let text = format!("{}{}{}", p["name"], p["facts"], p["groups"]);
        assert!(!text.contains(['{', '~']), "{id}: {text}");
        let title = p["title"].as_str().unwrap();
        let known = ["Variation", "State", "Addition"].contains(&title) || title.ends_with("plan");
        assert!(known, "{id} is a {title}");
        assert!(p["row"].as_u64().unwrap() >= 1, "{id} shows nothing");
        if id.starts_with("plans/") || id.starts_with("natures/") {
            assert!(p["row"].as_u64().unwrap() >= 4, "{id} shows too little");
        }
        for g in p["groups"].as_array().unwrap() {
            let title = g["title"].as_str().unwrap();
            let links = g["of"].as_array().unwrap();
            if title == "In this world" && id.starts_with("natures/") {
                here += 1;
            }
            let Some(first) = links.first().and_then(|l| l[0].as_str()) else {
                continue;
            };
            let known = match title {
                "In this world" | "Not in this world" if id.starts_with("guises/") => "Also",
                "Creatures" | "Bosses" | "In this world" | "Not in this world" => "Grown from",
                "Items" => "Made after",
                _ => continue,
            };
            let back = page(&mut book, first)["facts"].clone();
            let row = back.as_array().unwrap().iter().find(|f| f[0] == known);
            let row = row.unwrap_or_else(|| panic!("{first} says nothing of {id}"));
            assert!(row.to_string().contains(&id), "{first} is not of {id}");
            *(if known == "Made after" {
                &mut made
            } else {
                &mut grown
            }) += 1;
        }
    }
    assert!(grown > 20, "only {grown} lead to something");
    assert!(made > 20, "only {made} are made from");
    assert!(
        here > 15,
        "only {here} plans of plants and rocks have grown here"
    );
}

/// All of them are in one list, each called by what grows from it, and a burnt tree is no stone.
#[test]
fn all_plans_are_listed_and_what_grows_from_them_is_of_their_sort() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut book = book();
    let mut check = |id: String, title: &str| {
        let p = page(&mut book, &id);
        assert_eq!(
            (p["kind"].as_str(), p["title"].as_str()),
            (Some("plan"), Some(title)),
            "{id}"
        );
    };
    for (_, name, _) in content.plans.iter() {
        check(format!("plans/{name}"), "Body plan");
    }
    for (_, name, n) in content.natures.iter() {
        let title = match n.sort {
            content::Realm::Plant => "Plant plan",
            content::Realm::Rock => "Rock plan",
        };
        check(format!("natures/{name}"), title);
    }
    for (_, name, t) in content.things.iter() {
        let Some(n) = t.nature else { continue };
        let sort = match content.natures[n].sort {
            content::Realm::Plant => "Plant",
            content::Realm::Rock => "Rock",
        };
        assert_eq!(pa_view::about::sort_of(t), sort, "{name}");
    }
}

/// Not one of something its page happens to name.
#[test]
fn a_sort_of_weapon_shows_weapons_of_that_sort() {
    let mut book = book();
    let sorts: Vec<String> = book
        .ids()
        .filter(|i| i.starts_with("arms/"))
        .map(str::to_owned)
        .collect();
    assert!(!sorts.is_empty());
    for id in sorts {
        let looks = book.show(&id, 0, "", 0);
        let looks = looks.unwrap_or_else(|| panic!("{id} shows nothing"));
        if id == "arms/axe" {
            assert!(looks.contains("Woodcutter's axe"), "{looks}");
        }
    }
}

#[test]
fn a_plan_names_its_variations_states_and_additions() {
    let mut book = book();
    let p = page(&mut book, "natures/tree");
    let rows = p["facts"].as_array().unwrap();
    for (label, one) in [
        ("Variations", "guises/bent"),
        ("States", "guises/burnt"),
        ("Additions", "guises/door"),
    ] {
        let row = rows.iter().find(|f| f[0] == label);
        let row = row
            .unwrap_or_else(|| panic!("no {label} in {rows:?}"))
            .to_string();
        assert!(row.contains(one), "{row}");
        let back = page(&mut book, one)["facts"].to_string();
        assert!(back.contains("natures/tree"), "{back}");
    }
}
