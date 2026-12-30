//! Reconstruct the bag from the same completed steps as the journal. Rolling
//! back a timed delivery therefore also rolls back its purchase and payment.
use super::{Done, Preview, Tale};
use content::{Content, Ref, Thing};
use pact::stage::{BagItem, Discovery, Inventory, QuestItem, QuestRow};
use std::collections::{BTreeMap, BTreeSet};

type Item = Ref<Thing>;

// Supplies for the view-only rehearsal. None of these complete a quest step.
const PACK: &[(&str, u32)] = &[
    ("sword", 1),
    ("round-shield", 1),
    ("ash-bow", 1),
    ("straw-hat", 1),
    ("walking-boots", 1),
    ("apple", 3),
    ("goat-cheese", 1),
    ("crumb-biscuit", 2),
    ("healing-herbs", 2),
    ("iron-ore", 3),
];
const PURSE: u32 = 100;

#[derive(Clone, Debug, Default)]
pub(super) struct Loadout {
    equipped: BTreeMap<String, Item>,
    favorites: BTreeSet<Item>,
    seen: BTreeSet<Item>,
}

impl Loadout {
    // Retrying a timed errand rewinds the contents of the bag, but the
    // player still knows what the parcel looked like.
    pub(super) fn remember(&mut self, deed: Done) {
        if let Done::Take(t, ..) | Done::Buy(t, ..) | Done::Give(_, _, Some(t)) = deed {
            self.seen.insert(t);
        }
    }
}

fn cost(what: Done) -> u32 {
    match what {
        Done::Pay(_, n) | Done::Buy(_, _, n) => n,
        _ => 0,
    }
}

fn id(c: &Content, t: Item) -> String {
    format!("things/{}", c.things.name(t))
}

fn kind(c: &Content, t: Item) -> (&'static str, String) {
    let thing = &c.things[t];
    let has = |names: &[&str]| thing.tags.iter().any(|tag| names.contains(&tag.0.as_str()));
    let name = c.things.name(t);
    let slot = match name {
        "round-shield" => "Shield",
        "walking-boots" => "Feet",
        _ => match thing.item.as_ref().and_then(|item| item.worn.as_deref()) {
            Some("hand") => "Hand",
            Some("head") => "Head",
            Some(slot) => slot,
            None if has(&["weapon"]) => "Hand",
            None if has(&["apparel"]) => "Body",
            None => "",
        },
    };
    let category = if !slot.is_empty() {
        "Gear"
    } else if has(&["food", "sweet", "fruit", "savoury", "hot-meal"])
        || matches!(name, "crumb-biscuit" | "apple")
    {
        "Food"
    } else if has(&["raw", "brew", "wood", "ore", "material"]) {
        "Materials"
    } else {
        "Other"
    };
    (category, slot.to_owned())
}

#[derive(Default)]
struct Stack {
    count: u32,
    quests: Vec<String>,
}

impl Preview {
    fn coins(&self, t: &Tale) -> u32 {
        let mut total = i64::from(PURSE);
        for (&i, entry) in &self.entries {
            let q = &t.quests[i as usize];
            for n in 0..entry.times.len() {
                if let Some(d) = entry.deed(q, n) {
                    total -= i64::from(cost(d.what));
                }
            }
            if let Some(&(_, end)) = self.story.settled.get(&i) {
                total += i64::from(q.ends[end].coins);
            }
        }
        total.clamp(0, i64::from(u32::MAX)) as u32
    }

    pub(super) fn can_pay(&self, t: &Tale, what: Done) -> Result<(), String> {
        let price = cost(what);
        if price > 0 && price > self.coins(t) {
            return Err(format!("You need {price} coins for this."));
        }
        Ok(())
    }

    pub(super) fn inventory(&self, t: &Tale, rows: &mut [QuestRow], catalogue: bool) -> Inventory {
        let c = t.content;
        let mut stacks = BTreeMap::<Item, Stack>::new();
        for &(name, count) in PACK {
            if let Some(item) = c.things.find(name) {
                stacks.entry(item).or_default().count += count;
            }
        }
        for (&i, entry) in &self.entries {
            let q = &t.quests[i as usize];
            // Track each errand's copies separately. A spare apple in the
            // starter pack isn't the apple somebody gave us to deliver.
            let mut held = BTreeMap::<Item, u32>::new();
            for n in 0..entry.times.len() {
                let Some(d) = entry.deed(q, n) else { continue };
                match d.what {
                    Done::Take(t, ..) | Done::Buy(t, ..) => *held.entry(t).or_default() += 1,
                    Done::Give(t, _, gets) => {
                        let amount = held.entry(t).or_default();
                        *amount = amount.saturating_sub(1);
                        if let Some(g) = gets {
                            *held.entry(g).or_default() += 1;
                        }
                    }
                    _ => {}
                }
            }
            let mut items = BTreeMap::new();
            let settled = self.story.settled.get(&i);
            for (item, count) in held {
                stacks.entry(item).or_default().count += count;
                items.insert(item, if count > 0 { "Carrying" } else { "Delivered" });
            }
            if let Some(&(_, end)) = settled {
                if let Some(reward) = q.ends[end].thing {
                    stacks.entry(reward).or_default().count += 1;
                    items.insert(reward, "Reward");
                }
            } else if let Some(d) = entry.current(q) {
                // Reveal only the current transaction and its requested item.
                if let Done::Take(item, ..) | Done::Buy(item, ..) = d.what {
                    items.insert(item, "Needed");
                }
                if d.frame != 0
                    && let Some(item) = q.frames[d.frame].thing("it")
                {
                    items.entry(item).or_insert("Needed");
                }
            }
            if let Some(row) = rows.get_mut(i as usize) {
                for (item, status) in items {
                    let stack = stacks.entry(item).or_default();
                    if settled.is_none() && status != "Delivered" {
                        stack.quests.push(row.title.to_string());
                    }
                    row.items.push(QuestItem {
                        id: id(c, item),
                        status,
                    });
                }
            }
        }
        let mut collection = Vec::new();
        if catalogue {
            for (item, _, thing) in c.things.iter().filter(|(_, _, t)| t.item.is_some()) {
                let found = self.loadout.seen.contains(&item)
                    || stacks.get(&item).is_some_and(|s| s.count > 0);
                collection.push(Discovery {
                    id: id(c, item),
                    category: kind(c, item).0,
                    found,
                    name: if found {
                        thing.name.clone()
                    } else {
                        String::new()
                    },
                    about: if found {
                        thing.about.clone()
                    } else {
                        String::new()
                    },
                });
            }
        }
        let items = stacks
            .into_iter()
            .map(|(item, stack)| {
                let (category, slot) = kind(c, item);
                BagItem {
                    id: id(c, item),
                    name: c.things[item].name.clone(),
                    about: c.things[item].about.clone(),
                    category: if stack.quests.is_empty() {
                        category
                    } else {
                        "Quest"
                    },
                    count: stack.count,
                    quests: stack.quests,
                    equipped: stack.count > 0 && self.loadout.equipped.get(&slot) == Some(&item),
                    favorite: stack.count > 0 && self.loadout.favorites.contains(&item),
                    slot,
                }
            })
            .collect();
        Inventory {
            items,
            coins: self.coins(t),
            collection,
        }
    }

    pub(super) fn pack_action(&mut self, t: &Tale, action: &str) -> Option<()> {
        let (verb, name) = action.split_once(":things/")?;
        let item = t.content.things.find(name)?;
        let owned = self
            .inventory(t, &mut [], false)
            .items
            .into_iter()
            .find(|it| it.count > 0 && it.id == id(t.content, item))?;
        match verb {
            "equip" if !owned.slot.is_empty() => {
                if owned.equipped {
                    self.loadout.equipped.remove(&owned.slot);
                } else {
                    self.loadout.equipped.insert(owned.slot, item);
                }
            }
            "favorite" => {
                if !self.loadout.favorites.remove(&item) {
                    self.loadout.favorites.insert(item);
                }
            }
            _ => return None,
        }
        Some(())
    }
}

#[test]
fn collection_outlives_the_delivery_and_its_retry() {
    use super::{Entry, JournalRequest};
    use crate::sketch;

    let c = Content::embedded().unwrap();
    let mut tale = Tale::tell(sketch::world(1, 5, &c), &c);
    let id = tale
        .quests
        .iter()
        .position(|q| !q.deeds.is_empty())
        .unwrap();
    let q = &mut tale.quests[id];
    let letter = c.things.find("sealed-letter").unwrap();
    let mut buy = q.deeds[0].clone();
    buy.what = Done::Buy(letter, q.giver, 4);
    buy.count = 1;
    buy.says = None;
    buy.within = None;
    let mut give = buy.clone();
    give.what = Done::Give(letter, q.giver, None);
    give.within = Some(2.);
    q.deeds = vec![buy.clone(), give, buy];

    let mut preview = Preview::default();
    let req = JournalRequest {
        time: 12.,
        ..Default::default()
    };
    preview.entries.insert(
        id as u32,
        Entry {
            accepted: req.time,
            times: vec![],
            branch: None,
            counts: BTreeMap::new(),
            pending: false,
        },
    );
    let check = |p: &Preview, count, found, coins| {
        let mut rows = vec![QuestRow::default(); tale.quests.len()];
        let bag = p.inventory(&tale, &mut rows, true);
        let key = "things/sealed-letter";
        let record = bag.collection.iter().find(|e| e.id == key).unwrap();
        assert_eq!(record.found, found);
        assert_eq!(!record.name.is_empty(), found);
        assert_eq!(bag.items.iter().find(|i| i.id == key).unwrap().count, count);
        assert_eq!(bag.coins, coins);
    };
    check(&preview, 0, false, PURSE);
    preview.perform(&tale, &req, id as u32, None);
    check(&preview, 1, true, PURSE - 4);
    preview
        .entries
        .get_mut(&(id as u32))
        .unwrap()
        .retry(&tale.quests[id]);
    check(&preview, 0, true, PURSE);
    preview.perform(&tale, &req, id as u32, None);
    preview.perform(&tale, &req, id as u32, None);
    check(&preview, 0, true, PURSE - 4);
}
