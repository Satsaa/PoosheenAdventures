// Keeps pictures and worlds in the browser for the next visit. The program comes first, compiled; then words of the page,
// each with bytes. Where nothing may be kept, as in a frame that counts as nobody's, it says so, and all is made anew.
//
// Things come in packs of many. A pack is never changed, and named by chance, so pages that are open side by side cannot
// harm each other: one that finds a pack gone makes its things anew.
import { initSync, Keeper, too_many } from "./view.js";

// Bytes that may be kept at most, and of what the browser would allow us.
const MOST = 160e6;
const SHARE = 0.1;
// Milliseconds without news after which what there is gets written.
const REST = 1500;
// Of each pack: when it was last used and how large it is, what is in it, and all of it.
const STORES = ["uses", "heads", "packs"];

let keeper;
let db = null;
let cap = 0;
const used = new Set();

const got = (r) => new Promise((yes, no) => {
  r.onsuccess = () => yes(r.result);
  r.onerror = () => no(r.error);
});
const written = (t) => new Promise((yes, no) => {
  t.oncomplete = yes;
  t.onerror = t.onabort = () => no(t.error);
});
const drop = (t, id) => STORES.forEach((s) => t.objectStore(s).delete(id));

async function open() {
  const asked = indexedDB.open("poosheen", 1);
  asked.onupgradeneeded = () => STORES.forEach((s) => asked.result.createObjectStore(s));
  const base = await got(asked);
  const t = base.transaction(STORES, "readwrite");
  const end = written(t);
  const heads = t.objectStore("heads");
  const [ids, all] = await Promise.all([got(heads.getAllKeys()), got(heads.getAll())]);
  // By another program, or damaged.
  ids.forEach((id, i) => { if (!keeper.learn(id, all[i])) drop(t, id); });
  await end;
  const room = await navigator.storage?.estimate?.().catch(() => null);
  cap = Math.min(MOST, (room?.quota ?? Infinity) * SHARE);
  db = base;
}

// Clears what is too much, whichever page wrote it.
async function trim(t) {
  const uses = t.objectStore("uses");
  const [ids, all] = await Promise.all([got(uses.getAllKeys()), got(uses.getAll())]);
  const gone = too_many(ids, all.map((u) => u[0]), all.map((u) => u[1]), cap);
  gone.forEach((id) => drop(t, id));
  return { gone, size: all.reduce((sum, u) => sum + u[1], 0) };
}

async function write(all) {
  if (!db) return;
  for (let full; (full = keeper.fill(all));) {
    const [bytes, size] = full;
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
    const head = bytes.slice(0, size);
    try {
      const t = db.transaction(STORES, "readwrite");
      const end = written(t);
      // Failing here must not go unheard while something else is waited for.
      end.catch(() => {});
      t.objectStore("packs").put(bytes, id);
      t.objectStore("heads").put(head, id);
      t.objectStore("uses").put([Date.now(), bytes.length], id);
      const { gone } = await trim(t);
      await end;
      keeper.learn(id, head);
      gone.forEach((g) => keeper.lose(g));
      // The page adds them to those it knows.
      const names = keeper.names_in(id);
      postMessage(["names", names], [names.buffer]);
    } catch {
      await full_up();
    }
  }
}

// There is less room than was said. What is oldest makes some, and what could not be written is made again next time.
async function full_up() {
  try {
    const t = db.transaction(STORES, "readwrite");
    const end = written(t);
    end.catch(() => {});
    const { size } = await trim(t);
    cap = Math.min(cap, size) / 2;
    const { gone } = await trim(t);
    await end;
    gone.forEach((g) => keeper.lose(g));
  } catch {
    db = null;
  }
}

async function note() {
  if (!db || !used.size) return;
  const ids = [...used];
  used.clear();
  try {
    const uses = db.transaction("uses", "readwrite").objectStore("uses");
    const all = await Promise.all(ids.map((id) => got(uses.get(id))));
    all.forEach((u, i) => u && uses.put([Date.now(), u[1]], ids[i]));
  } catch {
    // Then they only seem older than they are.
  }
}

async function fetch_packs(wanted) {
  for (let id; (id = keeper.lacks(wanted)) !== undefined;) {
    let pack = null;
    try {
      pack = await got(db.transaction("packs").objectStore("packs").get(id));
    } catch {
      // As if it were gone.
    }
    if (pack) {
      keeper.open(id, pack);
      used.add(id);
    } else keeper.lose(id);
  }
}

const does = {
  async find(wanted) {
    await fetch_packs(wanted);
    const found = keeper.find(wanted);
    postMessage(["found", found], [found.buffer]);
  },
  put(made) {
    if (db) keeper.put(made);
  },
  async seek(name) {
    if (db) await fetch_packs(keeper.wish(name));
    const world = keeper.world(name) ?? null;
    postMessage(["world", name, world], world ? [world.buffer] : []);
  },
  world(name, bytes) {
    if (db) keeper.put_world(name, bytes);
  },
};

// Something went wrong for good. The page has to know, as it may be waiting.
const over = () => postMessage(["names", null]);

let rest;
// One after the other, as each may have to wait.
let line = Promise.resolve();
onmessage = ({ data }) => {
  if (!keeper) {
    line = line.then(async () => {
      initSync({ module: data });
      keeper = new Keeper();
      await open().catch(() => {});
      postMessage(["names", db ? keeper.names() : null]);
    }).catch(over);
    // Until then words wait in line.
    keeper = true;
    return;
  }
  const [what, ...with_] = data;
  line = line.then(() => does[what](...with_)).then(() => write(false)).catch(over);
  clearTimeout(rest);
  rest = setTimeout(() => { line = line.then(() => write(true)).then(note).catch(over); }, REST);
};
