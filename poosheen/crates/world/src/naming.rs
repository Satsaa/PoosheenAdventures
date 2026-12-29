//! What everything is called, once all of it stands: countries of the sky, towns, what lies below, and scenes. One
//! [`Namer`] knows all of them, so that no two have the same name.

use crate::deep::Deep;
use crate::field::Field;
use crate::plan::Plan;
use crate::scenes::Staged;
use crate::seam::Towns;
use content::naming::{Namer, Unnamed};
use content::{Content, Ref, Tag};
use core_::{Point, World};

/// The words a country names things by, and those that hold there: its tags, the ground, its magic.
fn country<'c>(f: &Field, content: &'c Content, at: Point) -> (&'c [String], Vec<String>) {
    let biome = f.area.has(at).then(|| f.area.index(at));
    let own = biome.and_then(|i| f.area.owner.get(i));
    let own = own.and_then(|o| o.iter().find(|o| **o != u16::MAX));
    let biome = own.map(|o| &content.biomes[Ref::new(f.area.regions[usize::from(*o)].biome)]);
    let mut words = f.words(content, at);
    if let Some(m) = f.magic_at(at) {
        words.push(content::magic::land_word(content, m));
    }
    (biome.map_or(&[], |b| &b.words[..]), words)
}

fn text(of: &[Tag]) -> impl Iterator<Item = &str> {
    of.iter().map(|t| t.0.as_str())
}

/// "Great cave" as part of a name.
fn title(s: &str) -> String {
    let word = |w: &str| {
        let mut c = w.chars();
        c.next()
            .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
    };
    s.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

pub fn name(
    plan: &mut Plan,
    world: &mut World,
    towns: &mut Towns,
    deep: &mut Deep,
    staged: &mut [Staged],
) {
    let content = plan.content;
    let rng = plan.rng.fork("names");
    let mut namer = Namer::new(content);
    for (k, f) in plan.fields.iter_mut().enumerate() {
        for i in 0..f.area.regions.len() {
            let r = &f.area.regions[i];
            // Islands are made each by itself and do not know of each other.
            if namer.know(&r.name) {
                continue;
            }
            let b = &content.biomes[Ref::new(r.biome)];
            let sort = r.name.rsplit(' ').next().unwrap_or(&b.name).to_owned();
            let of = Unnamed {
                sort: &sort,
                kinds: vec!["region"],
                own: vec![("land", &b.words)],
                ..Unnamed::default()
            };
            let mut r = rng.fork("region").nth(k as u64).nth(i as u64);
            let name = namer.name(&of, &mut r);
            world.areas[k].regions[i].name.clone_from(&name);
            f.area.regions[i].name = name;
        }
    }
    for (i, t) in towns.towns.iter_mut().enumerate() {
        let (land, mut words) = country(&plan.fields[0], content, t.middle);
        words.extend(t.tags.iter().cloned());
        let of = Unnamed {
            sort: "Town",
            kinds: vec!["town"],
            words: words.iter().map(String::as_str).collect(),
            // What its kind of town is usually called; its character and its magic have a say in it too.
            forms: vec![(t.name.clone(), 6.0)],
            own: vec![("land", land)],
        };
        t.name = namer.name(&of, &mut rng.fork("town").nth(i as u64));
    }
    for (i, b) in deep.built.iter_mut().enumerate() {
        let d = &plan.delves[b.delve];
        let (place, theme) = (&content.places[d.place], &content.themes[b.theme]);
        let (land, mut words) = d.sites.first().map_or((&[][..], Vec::new()), |s| {
            country(&plan.fields[s.field], content, s.front)
        });
        words.extend(text(&theme.tags).map(str::to_owned));
        words.extend(d.end.then(|| "end".to_owned()));
        let sort = title(&place.name);
        let of = Unnamed {
            sort: &sort,
            kinds: text(&place.tags).collect(),
            words: words.iter().map(String::as_str).collect(),
            forms: vec![("{like} {sort}".into(), 1.0)],
            own: vec![("land", land), ("like", &theme.words)],
        };
        b.name = namer.name(&of, &mut rng.fork("place").nth(i as u64));
        for k in 0..b.areas {
            let area = &mut world.areas[(b.area + k) as usize];
            area.name = if b.areas > 1 {
                format!("{}, floor {}", b.name, area.floor)
            } else {
                b.name.clone()
            };
        }
    }
    for (i, s) in staged.iter_mut().enumerate() {
        let scene = &content.scenes[s.scene];
        let (land, words) = country(&plan.fields[s.field], content, s.at);
        let sort = title(&scene.name);
        let of = Unnamed {
            sort: &sort,
            kinds: if scene.names.is_empty() {
                vec!["scene"]
            } else {
                Vec::new()
            },
            words: words.iter().map(String::as_str).collect(),
            forms: scene.names.clone(),
            own: vec![("land", land)],
        };
        s.name = namer.name(&of, &mut rng.fork("scene").nth(i as u64));
    }
}
