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

fn seen(book: &mut Book, id: &str) -> Option<Value> {
    let text = book.show(id, 0, "", 4)?;
    Some(serde_json::from_str(&text).expect("JSON"))
}

/// Folders of what cannot be seen by itself or on anybody. A new folder is either here, with a line on what it is in
/// `book/words.rs`, or every entry of it has a picture.
const TEXT: [&str; 9] = [
    "dials",
    "lines",
    "means",
    "names",
    "quests",
    "rewards",
    "rules",
    "tiers",
    "wordbooks",
];

/// Folders of what is only told by something that a world may lack: a stone to write on, a place of that sort. Most
/// of their entries have a picture, and each that has none says how it is told.
const TOLD: [&str; 6] = [
    "events",
    "households",
    "ideas",
    "inscriptions",
    "sites",
    "twists",
];

fn page(book: &mut Book, id: &str) -> Value {
    let text = book.entry(id, 12.0).unwrap_or_else(|| panic!("no {id}"));
    serde_json::from_str(&text).expect("JSON")
}

/// All texts in a part of a page, however deep.
fn said(part: &Value) -> Vec<&str> {
    match part {
        Value::String(s) => vec![s],
        Value::Array(all) => all.iter().flat_map(said).collect(),
        Value::Object(all) => all.values().flat_map(said).collect(),
        _ => Vec::new(),
    }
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
    let ids = book.ids().filter(|i| i.starts_with("creature/"));
    let ids: Vec<String> = ids.map(str::to_owned).collect();
    let mut stand = 0;
    for (n, id) in ids.iter().enumerate() {
        let p = page(&mut book, id);
        // Some wait on no map until something calls them.
        let there = p["count"].as_u64().expect("it is counted") > 0;
        let spots = p["spots"].as_array().expect("a list");
        assert_eq!(there, !spots.is_empty(), "{id}");
        stand += usize::from(there);
        // Pictures take their time.
        if n % 10 > 0 {
            continue;
        }
        let shown = seen(&mut book, id).expect("looks");
        assert!(shown["clips"].as_array().is_some_and(|c| c.len() > 1));
        assert_eq!(shown["views"], 8, "{id}");
        let small = book.thumb(id).expect("a picture");
        assert_eq!(small.rgba.len(), small.w * small.h * 4);
        let any = small.rgba.chunks(4).any(|p| p[3] > 0);
        assert!(any, "{id} has an empty picture");
    }
    assert!(stand * 2 > ids.len(), "only {stand} are anywhere");
}

#[test]
fn a_long_body_is_first_seen_at_an_angle() {
    let mut book = book();
    let mut first = |id: &str| {
        let text = book.show(id, 0, "", 8).expect("looks");
        serde_json::from_str::<Value>(&text).expect("JSON")["view"].clone()
    };
    // A minotaur has a snout and carries its head before it.
    for long in [
        "plans/naga",
        "plans/centaur",
        "plans/quadruped",
        "plans/minotaur",
    ] {
        assert_eq!(first(long), 3, "{long}");
    }
    assert_eq!(first("plans/person"), 4);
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
        for part in ["name", "facts", "groups"] {
            for text in said(&p[part]) {
                assert!(!text.contains(['{', '~']), "{id}: {text}");
            }
        }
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
            let known = match title {
                "In this world" | "Not in this world" if id.starts_with("guises/") => "Also",
                "Creatures" | "Bosses" | "In this world" | "Not in this world" => "Grown from",
                "Items" => "Made after",
                _ => continue,
            };
            // Some from all over the list. Behind the first items are those that only go with it.
            let step = if title == "Items" {
                links.len()
            } else {
                links.len().div_ceil(6)
            };
            for l in links.iter().step_by(step.max(1)) {
                let one = l[0].as_str().unwrap();
                let back = page(&mut book, one)["facts"].clone();
                let row = back.as_array().unwrap().iter().find(|f| f[0] == known);
                let row = row.unwrap_or_else(|| panic!("{one} says nothing of {id}"));
                assert!(row.to_string().contains(&id), "{one} is not of {id}");
            }
            let count = if known == "Made after" {
                &mut made
            } else {
                &mut grown
            };
            *count += usize::from(!links.is_empty());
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

/// Whatever can be seen is, on what has it.
#[test]
fn every_entry_that_can_be_seen_has_a_picture() {
    let mut book = book();
    let made = ["creature", "person", "mark", "region"];
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let known: BTreeSet<String> = ids.iter().cloned().collect();
    let mut folders = BTreeSet::new();
    let (mut bare, mut told) = (Vec::new(), Vec::new());
    for id in &ids {
        let folder = id.split('/').next().unwrap_or_default();
        if made.contains(&folder) {
            continue;
        }
        folders.insert(folder);
        let show = seen(&mut book, id);
        if TEXT.contains(&folder) {
            assert!(show.is_none(), "{id} is text, and shows something");
            continue;
        }
        let Some(show) = show else {
            // What has a place in worlds and none in this one is not to be found in it.
            let absent = page(&mut book, id)["count"] == 0;
            if TOLD.contains(&folder) || absent {
                told.push(id.clone());
            } else {
                bare.push(id.clone());
            }
            continue;
        };
        let (names, links) = (&show["variants"], &show["links"]);
        let (names, links) = (names.as_array().unwrap(), links.as_array().unwrap());
        assert_eq!(names.len(), links.len(), "{id}");
        for l in links.iter().filter_map(Value::as_str) {
            assert!(l.is_empty() || known.contains(l), "{id} shows {l}");
        }
    }
    assert!(bare.is_empty(), "nothing to see of {bare:?}");
    for folder in TEXT.iter().chain(&TOLD) {
        assert!(folders.contains(folder), "there is no folder {folder}");
    }
    // Should this fail, more is missing from the world than one would think.
    let all = ids.iter().filter(|i| told.contains(i)).count();
    assert!(all * 20 < ids.len(), "only told of: {told:?}");
}

/// What grows in patches is shown by what would grow there, where this world has none of it.
#[test]
fn what_grows_nowhere_is_shown_by_what_would_grow() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut book = book();
    for (_, name, growth) in content.growths.iter() {
        let id = format!("growths/{name}");
        let could = growth.could(&content).into_iter();
        let could: BTreeSet<String> = could
            .map(|t| format!("things/{}", content.things.name(t)))
            .collect();
        assert!(!could.is_empty(), "nothing could ever grow of {id}");
        let show = seen(&mut book, &id).unwrap_or_else(|| panic!("{id} shows nothing"));
        if !show["note"].as_str().unwrap().contains("goes into it") {
            continue;
        }
        for l in show["links"].as_array().unwrap() {
            assert!(could.contains(l.as_str().unwrap()), "{id} shows {l}");
        }
    }
}

/// Who has it does what the page is about, and is not just standing there.
#[test]
fn what_creatures_do_is_seen_done() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    for id in ids.iter().filter(|i| i.starts_with("attacks/")) {
        let show = seen(&mut book, id).unwrap_or_else(|| panic!("{id} shows nothing"));
        // What is let fly has no clips of its own.
        let clips = show["clips"].as_array().unwrap();
        let still = clips.len() > 1 && show["clip"] == "idle";
        assert!(!still, "{id}: {show}");
        assert!(show["row"] == true, "{id} is no creature: {show}");
    }
    for (id, not) in [
        ("ways/ambusher", "idle"),
        ("habits/graze", "idle"),
        ("gaits/amble", "idle"),
    ] {
        let show = seen(&mut book, id).unwrap_or_else(|| panic!("{id} shows nothing"));
        assert_ne!(show["clip"], not, "{id}: {show}");
        let names = show["variants"].as_array().unwrap();
        let unlike: BTreeSet<&str> = names.iter().filter_map(Value::as_str).collect();
        assert!(unlike.len() >= 2, "{id} is seen on {names:?} only");
    }
}

/// The page of a way of life names the creatures of this world that live so, and theirs name it.
#[test]
fn who_has_it_is_named_and_names_it() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut checked = 0;
    for id in ids
        .iter()
        .filter(|i| i.starts_with("ways/") || i.starts_with("features/"))
    {
        let p = page(&mut book, id);
        let groups = p["groups"].as_array().unwrap();
        let Some(here) = groups.iter().find(|g| g["title"] == "In this world") else {
            continue;
        };
        for l in here["of"].as_array().unwrap() {
            let who = l[0].as_str().unwrap();
            let back = page(&mut book, who)["facts"].to_string();
            assert!(
                back.contains(&format!("\"{id}\"")),
                "{who} says nothing of {id}"
            );
            checked += 1;
        }
    }
    assert!(checked > 30, "only {checked} have anything");
}

/// What a folder is for is said on the page of each of its entries.
#[test]
fn every_folder_says_what_it_is() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut met = BTreeSet::new();
    for id in &ids {
        let folder = id.split('/').next().unwrap_or_default();
        // These are told by the sort of thing or plan they are.
        let plain = ["things", "plans", "natures", "guises", "crafts"];
        let made = ["creature", "person", "mark", "region"];
        if plain.contains(&folder) || made.contains(&folder) || !met.insert(folder) {
            continue;
        }
        let means = page(&mut book, id)["means"].clone();
        assert!(means.as_str().is_some_and(|m| !m.is_empty()), "{folder}");
    }
}

fn shown(book: &mut Book, id: &str, variant: usize) -> Value {
    let text = book.show(id, variant, "", 4);
    let text = text.unwrap_or_else(|| panic!("{id} shows nothing"));
    serde_json::from_str(&text).expect("JSON")
}

/// Whichever look is chosen is the one that is shown, and where it leads is what one sees.
#[test]
fn every_look_leads_to_where_it_is() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let (mut places, mut folders) = (0, BTreeSet::new());
    for id in &ids {
        let Some(first) = seen(&mut book, id) else {
            continue;
        };
        let many = first["variants"].as_array().unwrap().len();
        let own = page(&mut book, id)["spots"].clone();
        let own = own.as_array().unwrap();
        if first["there"] != true {
            continue;
        }
        // All places it is told to be at can be looked at, one after the other. A place itself has its door besides.
        if first["row"] == true && !own.is_empty() {
            assert_eq!(many, own.len(), "{id}");
        }
        for n in [0, many / 2, many - 1] {
            let look = shown(&mut book, id, n);
            assert_eq!(look["variant"], n, "{id}");
            let spots = look["spots"].as_array().unwrap();
            assert_eq!(spots.len(), 1, "{id}: {spots:?}");
            if first["row"] == true && !own.is_empty() {
                assert_eq!(spots[0], own[n], "{id}");
            }
        }
        places += 1;
        folders.insert(id.split('/').next().unwrap_or_default());
    }
    assert!(places > 200, "only {places} are places");
    for folder in ["rooms", "fronts", "scenes", "mark"] {
        assert!(folders.contains(folder), "{folder} not in {folders:?}");
    }
}

/// The way inside and the way in are two places.
#[test]
fn a_place_is_seen_from_inside_and_outside() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut checked = 0;
    for id in ids.iter().filter(|i| i.starts_with("mark/")) {
        let inside = shown(&mut book, id, 0);
        if inside["variants"].as_array().unwrap().len() < 2 {
            continue;
        }
        let outside = shown(&mut book, id, 1);
        assert_eq!(inside["apart"], true, "{id}");
        assert_ne!(inside["spots"], outside["spots"], "{id}");
        checked += 1;
    }
    assert!(checked > 5, "only {checked} have an inside");
}

/// The third of a kind leads to the third, not to the first of them.
#[test]
fn each_of_a_kind_of_creatures_is_somewhere_else() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut checked = 0;
    for id in ids.iter().filter(|i| i.starts_with("creature/")) {
        let first = shown(&mut book, id, 0);
        let names = first["variants"].as_array().unwrap();
        // Forms have names, and are all of the first.
        if names.get(1).is_none_or(|n| n != "") {
            continue;
        }
        let own = page(&mut book, id)["spots"].clone();
        let own = own.as_array().unwrap();
        let of = |v: &Value| v["spots"].as_array().unwrap().clone();
        assert!(of(&first).iter().all(|s| own.contains(s)), "{id}");
        if first["apart"] == true {
            let kin = names.iter().take_while(|n| **n == "").count();
            let mut met = of(&first);
            for n in 1..kin.min(6) {
                let next = of(&shown(&mut book, id, n));
                let shared = next.iter().any(|s| met.contains(s));
                assert!(!shared, "two of {id} are at one place");
                met.extend(next);
            }
            checked += 1;
        }
    }
    assert!(checked > 5, "only {checked} kinds have several");
}

/// Of what is nowhere itself, one can go to whoever is shown for it, and see where that is.
#[test]
fn who_is_shown_can_be_gone_to() {
    let mut book = book();
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut checked = 0;
    for id in ids.iter().filter(|i| i.starts_with("ways/")) {
        let look = shown(&mut book, id, 0);
        let links: Vec<&str> = said(&look["links"]);
        for one in links.iter().filter(|l| !l.is_empty()) {
            let spots = page(&mut book, one)["spots"].clone();
            assert_ne!(spots, serde_json::json!([]), "{id}: {one} is nowhere");
        }
        let who = links[0].to_owned();
        if who.is_empty() {
            continue;
        }
        let spots = page(&mut book, &who)["spots"].clone();
        assert!(!spots.as_array().unwrap().is_empty(), "{who} is nowhere");
        assert_eq!(look["spots"], spots, "{id} leads elsewhere than {who}");
        let n = |k: usize| look["spots"][0][k].as_i64().unwrap();
        let there = book.place(n(0) as u32, n(1) as i32, n(2) as i32);
        let there = there.expect("a picture");
        assert!(
            there.rgba.chunks(4).any(|p| p[3] > 0),
            "{id}: an empty picture"
        );
        checked += 1;
    }
    assert!(checked > 5, "only {checked} are lived here");
}

/// Whatever is shown on others is shown first on somebody or something of this world, if any has it, and leads there.
#[test]
fn who_lives_here_is_shown_before_who_could() {
    let mut book = book();
    let made = ["creature/", "person/", "mark/", "region/"];
    // Their looks are always others than themselves.
    let sorts = ["plans", "breeds", "natures", "guises", "crafts", "arms"];
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let (mut wrong, mut met) = (Vec::new(), BTreeSet::new());
    let mut people = 0;
    for id in ids
        .iter()
        .filter(|i| !made.iter().any(|m| i.starts_with(m)))
    {
        let Some(show) = seen(&mut book, id) else {
            continue;
        };
        let folder = id.split('/').next().unwrap_or_default();
        let links = said(&show["links"]);
        let itself = show["row"] != true && !sorts.contains(&folder);
        let p = page(&mut book, id);
        if itself || !p["spots"].as_array().unwrap().is_empty() {
            continue;
        }
        let mut stands = |who: &str| {
            let spots = page(&mut book, who)["spots"].clone();
            spots.as_array().is_some_and(|s| !s.is_empty())
        };
        let mut has = Vec::new();
        for g in p["groups"].as_array().unwrap() {
            let here = g["title"] == "In this world" || folder == "crafts";
            let all = g["of"].as_array().unwrap().iter();
            has.extend(all.filter_map(|l| l[0].as_str()).filter(|to| {
                to.starts_with("creature/")
                    || here && (to.starts_with("things/") || to.starts_with("person/"))
            }));
        }
        let first = links[0];
        let leads = !first.is_empty() && stands(first);
        if leads {
            assert_ne!(show["spots"], serde_json::json!([]), "{id} leads nowhere");
            people += usize::from(folder == "breeds" && first.starts_with("person/"));
            met.insert(folder);
        } else if has.iter().any(|who| stands(who)) {
            wrong.push(id);
        }
    }
    assert!(wrong.is_empty(), "somebody here has {wrong:?}");
    for folder in [
        "plans", "breeds", "natures", "guises", "details", "features", "ways",
    ] {
        assert!(met.contains(folder), "no {folder} lead to anybody");
    }
    assert!(people > 0, "nobody is of a breed");
}

#[test]
fn changing_animation_rebuilds_an_open_page() {
    let mut book = book();
    let mut graphics = pa_view::settings::Graphics::default();
    graphics.say("animation=usual").unwrap();
    book.animation(&graphics);
    let walk = |book: &mut Book| {
        book.show("things/monke", 0, "walk", 4).unwrap();
        book.frame(0.16, f64::MAX).unwrap()
    };
    let before = walk(&mut book);
    graphics.say("rig-rotation=custom").unwrap();
    assert!(!book.animation(&graphics));
    assert!(book.frame(0.16, f64::MAX).unwrap() == before);

    graphics.say("rig-rotation-folk=45").unwrap();
    assert!(book.animation(&graphics));
    assert!(book.frame(0.16, f64::MAX).is_none());
    let snapped = walk(&mut book);
    assert!(snapped != before);

    graphics.say("animation=off").unwrap();
    assert!(book.animation(&graphics));
    let still = walk(&mut book);
    assert!(book.frame(0.0, f64::MAX).unwrap() == still);
    graphics.say("raster-trim=off").unwrap();
    assert!(!book.animation(&graphics));
    graphics.say("raster-ink=off").unwrap();
    assert!(book.animation(&graphics));
    assert!(walk(&mut book) != still);
    book.animation(&pa_view::settings::Graphics::default());
}
