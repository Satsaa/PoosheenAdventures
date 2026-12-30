//! The page's side of its workers: hands on what pictures are wished for, to whoever keeps them or else to whoever makes
//! them, and takes back what they have.

use crate::wire::{self, Tag, hands};
use js_sys::{Array, Reflect, Uint8Array};
use pa_view::{Art, Fetch, Orders, StripId, Viewer, kept};
use std::cell::{Cell, Ref, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use store::Name;
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};
use web_time::Instant;

/// Pictures handed out at once to be made and to be found, and how many such handfuls a worker has before it: one to do
/// and one for the time until its answer is heard.
const HANDFUL: usize = 4;
const ARMFUL: usize = 24;
const AHEAD: usize = 2;
/// Milliseconds of a frame that may go into unpacking, and while the picture is covered anyway.
const PATIENCE: f64 = 3.0;
const COVERED: f64 = 12.0;
/// Where frames are slow anyway a fifth of each may go there, but no more than this.
const LONGEST: f64 = 50.0;

/// Begins a worker by the name of its file, where the page may have any.
pub fn hire(how: Option<&js_sys::Function>, file: &str) -> Option<Worker> {
    let got = how?.call1(&JsValue::NULL, &file.into()).ok()?;
    got.dyn_into().ok()
}

type Heard = Closure<dyn FnMut(MessageEvent)>;
type Broke = Closure<dyn FnMut()>;

struct Hand {
    worker: Worker,
    /// Has begun to work.
    ready: bool,
    /// Whose pictures it was given and which, in the order of its answers.
    holds: VecDeque<(u64, Vec<StripId>)>,
}

impl Hand {
    const fn new(worker: Worker) -> Self {
        Self {
            worker,
            ready: false,
            holds: VecDeque::new(),
        }
    }
}

/// Whose pictures are made now.
struct Client {
    realm: u64,
    orders: Arc<Orders>,
    art: Arc<dyn Art>,
    names: HashMap<StripId, Name>,
}

impl Client {
    /// Wishes that fit, each as whoever serves them is told.
    fn take(&mut self, most: usize, fits: impl Fn(&Name) -> bool) -> Vec<Tag> {
        let (art, names) = (&self.art, &mut self.names);
        let mut name = |id| {
            *names.entry(id).or_insert_with(|| {
                let recipe = art.recipe(id).unwrap_or_default();
                kept::picture(art.px(), &recipe)
            })
        };
        let ids = self.orders.take_of(most, |id| fits(&name(id)));
        let tag = |id: &StripId| Tag {
            realm: self.realm,
            id: id.0,
            name: name(*id),
        };
        ids.iter().map(tag).collect()
    }
}

/// What the keeper says of a world: its name, and the world if it has it.
pub type World = (Name, Option<Uint8Array>);

#[derive(Default)]
struct Crew {
    makers: Vec<Option<Hand>>,
    keeper: Option<Hand>,
    /// What the keeper has.
    known: HashSet<Name>,
    client: Option<Client>,
    /// Answers, and whether they were made just now.
    heard: VecDeque<(Uint8Array, bool)>,
    world: Option<World>,
}

fn post(to: &Worker, what: &str, with: &[&JsValue], gives: &[&Uint8Array]) -> bool {
    let all = std::iter::once(JsValue::from(what)).chain(with.iter().map(|w| (*w).clone()));
    let gives: Array = gives.iter().map(|g| g.buffer()).collect();
    to.post_message_with_transfer(&all.collect::<Array>(), &gives)
        .is_ok()
}

fn sent(bytes: &[u8]) -> Uint8Array {
    Uint8Array::from(bytes)
}

impl Crew {
    /// Hands out what there is to do, as long as there are hands.
    fn deal(&mut self) {
        let Some(c) = &mut self.client else { return };
        if let Some(k) = &mut self.keeper {
            while !self.known.is_empty() && k.holds.len() < AHEAD {
                let all = c.take(ARMFUL, |n| self.known.contains(n));
                if all.is_empty() {
                    break;
                }
                let bytes = sent(&wire::put_made(all.iter().map(|t| (*t, None))));
                post(&k.worker, "find", &[&bytes], &[&bytes]);
                let ids = all.iter().map(|t| StripId(t.id));
                k.holds.push_back((c.realm, ids.collect()));
            }
        }
        loop {
            let free = self.makers.iter_mut().flatten();
            let free = free.filter(|h| h.ready && h.holds.len() < AHEAD);
            let Some(hand) = free.min_by_key(|h| h.holds.len()) else {
                break;
            };
            let all = c.take(HANDFUL, |n| !self.known.contains(n));
            if all.is_empty() {
                break;
            }
            let ids = all.iter().map(|t| StripId(t.id)).collect();
            let with = |t: Tag| (t, c.art.recipe(StripId(t.id)).unwrap_or_default());
            let job: wire::Job = (c.art.px(), all.into_iter().map(with).collect());
            let bytes = sent(&wire::write(&job));
            // Should this fail the browser is out of memory, and its picture will be missing at most.
            if hand.worker.post_message(&bytes).is_ok() {
                hand.holds.push_back((c.realm, ids));
            }
        }
    }

    /// One that is no more leaves its work to the others.
    fn bury(&self, hand: Hand) {
        hand.worker.terminate();
        let Some(c) = &self.client else { return };
        let own = hand.holds.into_iter().filter(|h| h.0 == c.realm);
        own.flat_map(|h| h.1).for_each(|id| c.orders.again(id));
    }

    fn lose_keeper(&mut self) {
        self.known.clear();
        if let Some(k) = self.keeper.take() {
            self.bury(k);
        }
    }

    /// Answers arrive in order, even after the studio that asked for them is gone.
    fn hear(&mut self, realm: u64, bytes: Uint8Array, fresh: bool) {
        if self.client.as_ref().is_some_and(|c| c.realm == realm) {
            self.heard.push_back((bytes, fresh));
        }
    }

    /// Takes in one answer.
    fn unpack(&mut self, bytes: Uint8Array, fresh: bool) {
        let all = bytes.to_vec();
        for (tag, own) in wire::get_made(&all) {
            let client = self.client.as_ref().filter(|c| c.realm == tag.realm);
            let picture = own.and_then(kept::get_strip);
            if picture.is_none() {
                self.known.remove(&tag.name);
            }
            match (client, picture) {
                (Some(c), Some(p)) => c.orders.done(StripId(tag.id), p),
                (Some(c), None) if !fresh => c.orders.again(StripId(tag.id)),
                // Whoever makes it once like that would do so again.
                (Some(c), None) => c.orders.done(StripId(tag.id), Fetch::Never),
                _ => {}
            }
        }
        if fresh && let Some(k) = &self.keeper {
            post(&k.worker, "put", &[&bytes], &[&bytes]);
        }
    }
}

pub struct Workers {
    crew: Rc<RefCell<Crew>>,
    /// When the last frame began.
    began: Cell<Option<Instant>>,
    /// Must live as long as they do.
    _ears: Vec<(Heard, Broke)>,
}

fn count() -> usize {
    let Some(w) = web_sys::window() else { return 1 };
    let n = w.navigator();
    let memory = Reflect::get(&n, &"deviceMemory".into());
    let phone = n.max_touch_points() > 0 && crate::page::is_small(&w);
    hands(
        n.hardware_concurrency(),
        memory.ok().and_then(|m| m.as_f64()),
        phone,
    )
}

impl Workers {
    pub fn hire(how: Option<&js_sys::Function>, program: &JsValue, px: i32) -> Self {
        let crew: Rc<RefCell<Crew>> = Rc::default();
        let mut ears = Vec::new();
        // First, as a world it has saves the most.
        if let Some(worker) = hire(how, "keep.js") {
            let to = crew.clone();
            let hears = Heard::new(move |e: MessageEvent| {
                let said: Array = e.data().unchecked_into();
                let what = said.get(0).as_string().unwrap_or_default();
                let bytes = said.get(1).dyn_into::<Uint8Array>().ok();
                let mut c = to.borrow_mut();
                match (&what[..], bytes) {
                    ("names", Some(b)) => c.known.extend(wire::get_names(&b.to_vec())),
                    // It may not keep anything here.
                    ("names", None) => c.lose_keeper(),
                    ("found", Some(b)) => {
                        if let Some((realm, _)) =
                            c.keeper.as_mut().and_then(|k| k.holds.pop_front())
                        {
                            c.hear(realm, b, false);
                        }
                    }
                    ("world", Some(b)) => {
                        let name = wire::get_names(&b.to_vec()).next().unwrap_or_default();
                        c.world = Some((name, said.get(2).dyn_into().ok()));
                    }
                    _ => {}
                }
                c.deal();
            });
            let to = crew.clone();
            let breaks = Broke::new(move || to.borrow_mut().lose_keeper());
            worker.set_onmessage(Some(hears.as_ref().unchecked_ref()));
            worker.set_onerror(Some(breaks.as_ref().unchecked_ref()));
            if worker.post_message(program).is_ok() {
                crew.borrow_mut().keeper = Some(Hand::new(worker));
            }
            ears.push((hears, breaks));
        }
        for i in 0..count() {
            let Some(worker) = hire(how, "bake.js") else {
                break;
            };
            let to = crew.clone();
            let hears = Heard::new(move |e: MessageEvent| {
                let c = &mut *to.borrow_mut();
                // Its first answer only says that it is there.
                if let Some(Some(h)) = c.makers.get_mut(i)
                    && std::mem::replace(&mut h.ready, true)
                    && let Some((realm, _)) = h.holds.pop_front()
                {
                    c.hear(realm, e.data().unchecked_into(), true);
                }
                // At once, not in the next frame: where frames are slow it would have nothing to do for most of the time.
                c.deal();
            });
            let to = crew.clone();
            let breaks = Broke::new(move || {
                let mut c = to.borrow_mut();
                if let Some(h) = c.makers.get_mut(i).and_then(Option::take) {
                    c.bury(h);
                }
            });
            worker.set_onmessage(Some(hears.as_ref().unchecked_ref()));
            worker.set_onerror(Some(breaks.as_ref().unchecked_ref()));
            let ready: wire::Job = (px, Vec::new());
            let told = worker
                .post_message(program)
                .and_then(|()| worker.post_message(&sent(&wire::write(&ready))));
            let hand = told.is_ok().then(|| Hand::new(worker));
            crew.borrow_mut().makers.push(hand);
            ears.push((hears, breaks));
        }
        Self {
            crew,
            began: Cell::new(None),
            _ears: ears,
        }
    }

    fn crew(&self) -> Ref<'_, Crew> {
        self.crew.borrow()
    }

    /// Passes on what is wished and what was made. Should that be impossible, the page makes its own pictures.
    pub fn turn(&self, v: &mut Viewer) {
        let Some((realm, art, orders)) = v
            .studio()
            .and_then(|s| Some((s.realm, s.art.clone(), s.orders.clone()?)))
        else {
            return;
        };
        let mut c = self.crew.borrow_mut();
        if c.makers.iter().flatten().next().is_none() {
            c.client = None;
            c.heard.clear();
            c.lose_keeper();
            drop(c);
            v.leave_pictures(false);
            return;
        }
        if c.client.as_ref().is_none_or(|c| c.realm != realm) {
            c.heard.clear();
            c.client = Some(Client {
                realm,
                orders,
                art,
                names: HashMap::new(),
            });
        }
        let started = Instant::now();
        let gap = self.began.replace(Some(started));
        let gap = gap.map_or(0.0, |b| (started - b).as_secs_f64() * 1e3);
        let least = if v.covered { COVERED } else { PATIENCE };
        let patience = least.max((gap / 5.0).min(LONGEST));
        while started.elapsed().as_secs_f64() * 1e3 < patience
            && let Some((bytes, fresh)) = c.heard.pop_front()
        {
            c.unpack(bytes, fresh);
        }
        c.deal();
    }

    /// Asks for a world of an earlier day. Whether there is anybody to ask.
    pub fn seek(&self, name: Name) -> bool {
        let name = sent(&wire::put_names(std::iter::once(name)));
        self.crew.borrow_mut().world = None;
        let c = self.crew();
        let keeper = c.keeper.as_ref();
        keeper.is_some_and(|k| post(&k.worker, "seek", &[&name], &[]))
    }

    /// What came of it, once there is an answer. Whoever is no more has nothing.
    pub fn sought(&self, name: Name) -> Option<Option<Uint8Array>> {
        let mut c = self.crew.borrow_mut();
        if c.keeper.is_none() {
            return Some(None);
        }
        c.world.take_if(|w| w.0 == name).map(|w| w.1)
    }

    pub fn keeper(&self) -> Option<Worker> {
        self.crew().keeper.as_ref().map(|k| k.worker.clone())
    }
}

/// Gives a world to be kept. The page cannot read these bytes any more.
pub fn keep_world(keeper: &Worker, name: Name, bytes: &Uint8Array) {
    let name = sent(&wire::put_names(std::iter::once(name)));
    post(keeper, "world", &[&name, bytes], &[bytes]);
}
