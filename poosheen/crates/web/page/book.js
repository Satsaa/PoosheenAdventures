// The encyclopedia: everything in the world that is shown. What it says and draws comes from the program (`Book`), in a
// worker of its own where there may be one; nothing here knows any entry, and only the icons know kinds.

import { style } from "./late.js";
import { whole } from "./pixels.js";
import { quote } from "./ink.js";

const ROW = 56;
// So many looks are side by side below the stage. The arrows go through all.
const ASIDE = 8;
// Seen from the side a thing is best told from.
const BEST = 8;
const WIDE = matchMedia("(min-width: 800px)");
const SVG = "http://www.w3.org/2000/svg";

const ICONS = {
  all: "M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z",
  creature: "M6 19v-7a6 6 0 0 1 12 0v7l-3-2-3 2-3-2zM10 11h.01M14 11h.01",
  boss: "M4 8l4 3 4-6 4 6 4-3-2 10H6zM6 21h12",
  person: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20c1-4 4-5.5 7.5-5.5s6.5 1.5 7.5 5.5",
  item: "M5 9h14l-1 11H6zM8.5 9a3.5 3.5 0 0 1 7 0",
  plant: "M12 21v-9M12 12c0-4-3-6-7-6 0 4 3 6 7 6zM12 15c0-4 3-6 7-6 0 4-3 6-7 6z",
  thing: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8",
  "puzzle-part": "M5 20h14M8 20v-4h8v4M12 16l4-10M16 6h.01",
  barrier: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3",
  "way-across": "M3 9c6 5 12 5 18 0M3 9v8M21 9v8M8 12v5M12 13v4M16 12v5M3 17h18",
  mark: "M12 21c-4-5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6-6 11zM12 10h.01",
  rock: "M3 19l3-9 6-5 6 4 3 10zM6 10l6 3 6-4M12 13l-1 6",
  plan: "M4 4h16v16H4zM4 9h16M9 9v11M13 13h4M13 16h4",
  region: "M9 4L3 6.5V20l6-2.5 6 2.5 6-2.5V4l-6 2.5zM9 4v13.5M15 6.5V20",
  biomes: "M3 19l6-10 4 6 2-3 6 7zM17 7h.01",
  materials: "M4 6h16v12H4zM4 12h16M10 6v6M15 12v6",
  shells: "M4 11l8-7 8 7M6 10v10h12V10M10 20v-6h4v6",
  abilities: "M13 3L5 14h6l-1 7 8-11h-6z",
  events: "M20 14A8 8 0 1 1 10 4a7 7 0 0 0 10 10z",
  quests: "M7 4h11v16H7a2 2 0 0 1 0-4h11M10 8h5M10 12h5",
  twists: "M5 9h4a2.5 2.5 0 1 1 5 0h5v4a2.5 2.5 0 1 0 0 5v2H5z",
  particles: "M7 4v6M4 7h6M16 9v8M12 13h8M7 16v4M5 18h4",
  "": "M6 4h8l4 4v12H6zM14 4v4h4",
  back: "M14 5l-7 7 7 7",
  next: "M10 5l7 7-7 7",
  close: "M6 6l12 12M18 6L6 18",
  left: "M19 14c0-4-3-6-8-6H5M9 4L5 8l4 4",
  right: "M5 14c0-4 3-6 8-6h6M15 4l4 4-4 4",
  go: "M12 18a6 6 0 1 0 0-12 6 6 0 0 0 0 12zM12 2v5M12 17v5M2 12h5M17 12h5",
};
const icon = (name) => {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", ICONS[name] ?? ICONS[""]);
  svg.append(path);
  return svg;
};
const make_ = (tag, set = {}, ...children) => {
  const e = Object.assign(document.createElement(tag), set);
  e.append(...children);
  return e;
};
const button = (name, label, onclick) => {
  const b = make_("button", { className: "icon", title: label, onclick }, icon(name));
  b.setAttribute("aria-label", label);
  return b;
};

// Asks the program.
async function asker({ hire, program, broke }) {
  const worker = hire?.("book-worker.js");
  if (!worker) {
    const { Book, Screen } = await import("./view.js");
    const book = new Book();
    let screen;
    return async (what, ...of) => {
      // The page gets a breath between two questions, as it has to do all by itself.
      await new Promise((done) => setTimeout(done));
      if (what === "screen") {
        screen = await Screen.on(of[0]);
        return screen.name();
      }
      return (what === "solid" ? book.solid(screen, ...of) : book[what](...of)) ?? null;
    };
  }
  let n = 0;
  const waits = new Map();
  worker.onmessage = ({ data: [i, made, wrong] }) => {
    // It may have been given up already.
    if (!waits.has(i)) return;
    const { done, fail } = waits.get(i);
    waits.delete(i);
    wrong ? fail(new Error(wrong)) : done(made);
  };
  worker.onerror = (e) => {
    e.preventDefault();
    for (const { fail } of waits.values()) fail(new Error(e.message));
    waits.clear();
    broke(e);
  };
  worker.postMessage(program);
  const ask = (what, ...of) => new Promise((done, fail) => {
    waits.set(++n, { done, fail });
    // A canvas is handed over, not copied.
    worker.postMessage([n, what, of], what === "screen" ? of : []);
  });
  return Object.assign(ask, { end: () => worker.terminate() });
}

// Asks one question at a time, what matters most first: the page and its stage, then where it leads to, the looks below
// it, the list. All but the first wait while the stage is `held` for its picture. A question that nobody waits for any
// more when its turn comes (`still`) is not asked, and its answer is undefined.
function inTurn(ask) {
  const lines = [[], [], [], []];
  let held = false;
  let busy = false;
  const next = async () => {
    if (busy) return;
    busy = true;
    for (;;) {
      const line = lines.find((l, rank) => l.length && !(held && rank));
      if (!line) break;
      const { still, of, done, fail } = line.shift();
      if (still()) await ask(...of).then(done, fail);
      else done();
    }
    busy = false;
  };
  return {
    ask: (rank, still, ...of) => new Promise((done, fail) => {
      lines[rank].push({ still, of, done, fail });
      next();
    }),
    hold(on) {
      held = on;
      next();
    },
  };
}
const [STAGE, PLACES, ASIDES, LIST] = [0, 1, 2, 3];

// A picture as the program sends it.
function picture(bytes) {
  if (!bytes) return null;
  const [w, h, waiting] = new Uint32Array(bytes.buffer, bytes.byteOffset, 3);
  const pixels = new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + 12, w * h * 4);
  return { w, h, waiting, data: new ImageData(pixels, w, h) };
}
// Shows it, every pixel of it as so many whole ones of the screen as fit.
function paint(canvas, p, w, h, most = 99) {
  const dots = devicePixelRatio || 1;
  const times = whole(Math.min(most, w * dots / p.w, h * dots / p.h));
  if (canvas.width !== p.w || canvas.height !== p.h) {
    canvas.width = p.w;
    canvas.height = p.h;
  }
  canvas.style.width = `${p.w * times / dots}px`;
  canvas.style.height = `${p.h * times / dots}px`;
  canvas.getContext("2d").putImageData(p.data, 0, 0);
}

export async function make(page) {
  await style("book.css");

  const search = make_("input", { type: "search", placeholder: "Search", autocomplete: "off", spellcheck: false });
  search.setAttribute("aria-label", "Search");
  const back = button("back", "Back", () => goBack());
  const close = button("close", "Close", () => dialog.close());
  const strip = make_("nav");
  strip.setAttribute("aria-label", "Kinds");
  const inner = make_("div");
  const rows = make_("div", { className: "rows", tabIndex: 0 }, inner);
  rows.setAttribute("role", "listbox");
  rows.setAttribute("aria-label", "Entries");
  // Says why there is no list.
  const none = make_("p", { className: "none", hidden: true });
  none.setAttribute("role", "status");
  const article = make_("article", { tabIndex: -1 });
  const dialog = make_("dialog", { id: "book" },
    make_("div", { className: "top" }, back, search, close), strip, rows, none, article);
  dialog.setAttribute("aria-label", "Encyclopedia");
  document.body.append(dialog);

  const asks = await asker(page);
  const turns = inTurn(asks);
  const ask = (...of) => turns.ask(STAGE, () => true, ...of);
  // This also configures a book first used for a single inventory icon.
  try {
    if (page.animation) await ask("animation", page.animation());
  } catch (error) {
    // The caller has no book to end yet.
    dialog.remove();
    asks.end?.();
    throw error;
  }

  // What there is.
  let kinds = [];
  let titles = new Map();
  let entries = [];
  let kind = "";
  let seen = [];
  let active = 0;
  let known = null;
  let whole = Promise.resolve();
  let trail = [];
  let told = null;

  const why = () => {
    const busy = dialog.classList.contains("busy");
    none.textContent = !busy ? "Nothing found" : page.made() < 1 ? "The world is still being made" : "Loading";
    none.hidden = seen.length > 0;
  };

  const take = (more) => {
    for (const e of more) {
      e.sort ??= titles.get(e.kind) ?? "";
      e.find = `${e.name} ${titles.get(e.kind) ?? ""} ${e.sort} ${e.tags}`.toLowerCase();
      e.low = e.name.toLowerCase();
    }
    entries = entries.concat(more.filter((e) => e.name));
    const place = new Map(kinds.map((k, i) => [k.key, i]));
    entries.sort((a, b) => place.get(a.kind) - place.get(b.kind) || (a.low < b.low ? -1 : a.low > b.low ? 1 : 0));
    drawKinds();
    sift(true);
  };
  // Reads a world, if it is another than the last one. False while there is none yet: without one, all that is found
  // would be said to be nowhere.
  async function load() {
    const now = page.made();
    if (now < 1) {
      dialog.classList.add("busy");
      why();
      return false;
    }
    if (known === now) return true;
    known = now;
    entries = [];
    clearPictures();
    resume = "";
    trail = [];
    // The same ids are something else there.
    goes.clear();
    looked.clear();
    leave();
    dialog.classList.add("busy");
    sift();
    await ask("open", page.world());
    const first = JSON.parse(await ask("index", 0));
    kinds = first.kinds;
    titles = new Map(kinds.map((k) => [k.key, k.title]));
    take(first.entries);
    whole = (async () => {
      for (let step = 1; known === now; step++) {
        const more = await ask("index", step);
        if (!more || known !== now) break;
        take(JSON.parse(more).entries);
      }
      if (known !== now) return;
      dialog.classList.remove("busy");
      why();
    })();
    whole.catch(page.broke);
    return true;
  }

  // Kinds.
  function drawKinds() {
    const many = new Map();
    for (const e of entries) many.set(e.kind, (many.get(e.kind) ?? 0) + 1);
    const chip = (key, title, n) => {
      const b = make_("button", {
        title,
        onclick: () => {
          kind = key;
          for (const c of strip.children) c.setAttribute("aria-pressed", c.dataset?.kind === key);
          sift();
          if (!WIDE.matches) leave();
        },
      }, icon(key || "all"), make_("span", { textContent: title }), make_("small", { textContent: n }));
      b.dataset.kind = key;
      b.setAttribute("aria-pressed", key === kind);
      return b;
    };
    const there = kinds.filter((k) => many.has(k.key));
    const chips = (main) => there.filter((k) => k.main === main).map((k) => chip(k.key, k.title, many.get(k.key)));
    strip.replaceChildren(chip("", "All", entries.length), ...chips(true), make_("hr"), ...chips(false));
  }

  // The list. Only the rows in sight are there.
  function sift(stay = false) {
    const text = search.value.trim().toLowerCase();
    const own = entries.filter((e) => !kind || e.kind === kind);
    if (text.startsWith("#")) {
      seen = own.filter((e) => ` ${e.tags} `.includes(` ${text.slice(1)} `));
    } else if (text) {
      const words = text.split(/\s+/);
      seen = own.filter((e) => words.every((w) => e.find.includes(w)));
      // Names that begin so, names that have it, and the rest.
      const rank = (e) => (e.low.startsWith(text) ? 0 : e.low.includes(text) ? 1 : 2);
      seen = seen.map((e) => [rank(e), e]).sort((a, b) => a[0] - b[0]).map((s) => s[1]);
    } else {
      seen = own;
    }
    inner.style.height = `${seen.length * ROW}px`;
    why();
    if (!stay) {
      active = 0;
      rows.scrollTop = 0;
    }
    drawRows();
  }
  const pool = new Map();
  function drawRows() {
    const from = Math.max(0, Math.floor(rows.scrollTop / ROW) - 3);
    const to = Math.min(seen.length, Math.ceil((rows.scrollTop + rows.clientHeight) / ROW) + 3);
    const keep = new Set();
    for (let i = from; i < to; i++) {
      const e = seen[i];
      keep.add(e.id);
      let row = pool.get(e.id);
      if (!row) {
        row = make_("div", { id: `b-${e.id}`, onclick: () => open(e.id) },
          make_("i", {}, make_("canvas")),
          make_("span", {}, make_("b", { textContent: e.name }), make_("small", { textContent: e.sort })),
          make_("small", { textContent: e.count ?? "" }));
        row.setAttribute("role", "option");
        pool.set(e.id, row);
        inner.append(row);
        thumb(e.id, row);
      }
      row.style.translate = `0 ${i * ROW}px`;
      row.classList.toggle("active", i === active);
      row.setAttribute("aria-selected", e.id === told?.id);
      row.setAttribute("aria-setsize", seen.length);
      row.setAttribute("aria-posinset", i + 1);
    }
    for (const [id, row] of pool) {
      if (!keep.has(id)) {
        row.remove();
        pool.delete(id);
      }
    }
    if (seen[active]) rows.setAttribute("aria-activedescendant", `b-${seen[active].id}`);
  }
  let due = false;
  rows.onscroll = () => {
    if (due) return;
    due = true;
    requestAnimationFrame(() => { due = false; drawRows(); });
  };
  new ResizeObserver(() => drawRows()).observe(rows);

  // Small pictures, one at a time, what came into view last first. Those that left it again are not made.
  const thumbs = new Map();
  const wanted = [];
  let making = false;
  let edition = 0;
  function clearPictures() {
    // Drop the actual canvases too. Rows with an unchanged id would otherwise keep their old image.
    edition++;
    thumbs.clear();
    wanted.length = 0;
    pool.clear();
    inner.replaceChildren();
  }
  function thumb(id, row) {
    if (thumbs.has(id)) {
      const p = thumbs.get(id);
      if (p) paint(row.querySelector("canvas"), p, 48, 48, 3 * (devicePixelRatio || 1));
    } else {
      wanted.push(id);
      drawThumbs();
    }
  }
  async function drawThumbs() {
    if (making) return;
    making = true;
    while (wanted.length && dialog.open) {
      const id = wanted.pop();
      if (!pool.has(id) || thumbs.has(id)) continue;
      const now = edition;
      const got = await turns.ask(LIST, () => now === edition && pool.has(id), "thumb", id).catch(() => null);
      if (now !== edition || got === undefined) continue;
      thumbs.set(id, picture(got));
      const row = pool.get(id);
      if (row) thumb(id, row);
    }
    making = false;
  }

  // A page.
  let run = 0;
  let show = null;
  let target = "";
  let resume = "";
  function leave() {
    run++;
    target = "";
    show = null;
    told = null;
    dialog.classList.remove("reading");
    article.replaceChildren();
    back.hidden = true;
    turns.hold(false);
  }
  function goBack() {
    trail.pop();
    const to = trail.pop();
    if (to) open(to);
    else {
      leave();
      drawRows();
      rows.focus();
    }
  }
  async function open(id) {
    target = id;
    resume = "";
    const mine = ++run;
    turns.hold(true);
    const entry = () => turns.ask(STAGE, () => mine === run, "entry", id, page.time()).catch(() => null);
    let text = await entry();
    if (!text) {
      // Somebody who is not known of yet.
      await whole;
      text = await entry();
    }
    if (mine !== run) return;
    if (!text) {
      turns.hold(false);
      return;
    }
    told = JSON.parse(text);
    if (trail.at(-1) !== told.id) trail.push(told.id);
    back.hidden = WIDE.matches && trail.length < 2;
    dialog.classList.add("reading");
    const at = seen.findIndex((e) => e.id === told.id);
    if (at >= 0) active = at;
    drawRows();
    // All of the page is made anew, also when it is the same.
    show = null;
    drawPage(told);
    // What one was at is gone with the last page, or on a phone lies beneath this one.
    if (dialog.open && (!WIDE.matches || !dialog.contains(document.activeElement))) article.focus({ preventScroll: true });
    look(looked.get(told.id) ?? { variant: 0, clip: "", view: BEST });
  }

  const link = ([text, to]) => {
    if (to.startsWith("0x")) {
      const s = make_("i", { className: "color" });
      s.style.background = `#${to.slice(2)}`;
      return s;
    }
    if (!to) return make_("span", { textContent: text });
    const act = to.startsWith("#") ? () => { search.value = to; kind = ""; drawKinds(); sift(); if (!WIDE.matches) leave(); } : () => open(to);
    return make_("button", { className: to.startsWith("#") ? "link tag" : "link", textContent: text, onclick: act });
  };
  let stage;
  let looks;
  function drawPage(t) {
    stage = make_("canvas");
    looks = make_("div", { className: "looks" });
    const facts = make_("dl");
    for (const [what, values] of t.facts) {
      const dd = make_("dd");
      values.forEach((v, i) => {
        if (i) dd.append(values.every((x) => x.length === 1 && x[0][1].startsWith("0x")) ? "" : ", ");
        v.forEach((bit, k) => dd.append(k ? " " : "", link(bit)));
      });
      facts.append(make_("div", {}, make_("dt", { textContent: what }), dd));
    }
    const groups = t.groups.map((g) => {
      const all = make_("p", { className: "links" }, ...g.of.map(([id, name]) => link([name, id])));
      if (g.all > g.of.length) all.append(make_("small", { textContent: `+${g.all - g.of.length}` }));
      return make_("section", {}, make_("h3", {}, g.title, make_("small", { textContent: g.all })), all);
    });
    const said = t.says.map(quote);
    article.replaceChildren(
      make_("div", { className: "stage" }, stage), looks, row(t.id, t.row),
      make_("p", { className: "note" }),
      make_("h2", {}, t.name, make_("small", { textContent: t.title })),
      make_("p", { textContent: t.about }), make_("p", { className: "means", textContent: t.means }), make_("div", { className: "go" }), facts, make_("ul", {}, ...said), ...groups);
    article.scrollTop = 0;
    drawGo(false);
  }
  // Several of its looks side by side. One of them chosen is on the stage.
  function row(id, many, names = []) {
    const all = Array.from({ length: many }, (_, i) =>
      make_("button", { title: names[i] || `${i + 1}`, onclick: () => look({ variant: i, clip: "", view: BEST }) }, make_("canvas", { width: 1, height: 1 })));
    const mine = run;
    (async () => {
      const pictures = [];
      for (const i of all.keys()) {
        pictures.push(picture(await turns.ask(ASIDES, () => mine === run, "thumb", `${id}:${i}`).catch(() => null)));
        if (mine !== run) return;
      }
      // All of them as many times as the largest has room for, so that one can tell big from small.
      const size = Math.max(...pictures.map((p) => (p ? Math.max(p.w, p.h) : 1)));
      const times = Math.max(1, Math.floor(64 * (devicePixelRatio || 1) / size));
      pictures.forEach((p, i) => p && paint(all[i].firstChild, p, 999, 999, times));
    })();
    return make_("div", { className: "row" }, ...all);
  }
  // Where each look of an entry leads to by now, and what was last looked at of it.
  const goes = new Map();
  const looked = new Map();

  // How many there are, and the way to one of them: to what is on the stage, or to one of the places it is at, with a
  // picture of that. `known` once it is known what is on the stage, if anything.
  function drawGo(known) {
    const t = told;
    const s = show;
    const box = article.querySelector(".go");
    const key = `${t.id}:${s?.variant ?? "-"}`;
    const of = `${key} ${known}`;
    if (box.dataset.of === of) return;
    box.dataset.of = of;
    const parts = [];
    if (t.count !== null) parts.push(make_("span", { textContent: `${t.count.toLocaleString("en")} ${t.unit || "in this world"}` }));
    const spots = s?.spots.length ? s.spots : t.spots;
    if (!spots.length && !t.event) {
      box.replaceChildren(...parts);
      return;
    }
    const many = t.event ? 1 : spots.length;
    // Whoever is shown for having it may be somewhere, while it is nowhere itself.
    const whose = s && !s.there && !t.spots.length && s.links[s.variant] ? s.variants[s.variant] : "";
    const one = t.event ? "Go to the next" : whose ? `Go to ${whose}` : "Go there";
    const pictured = known && !t.event && !s?.there;
    const small = make_("canvas");
    const said = make_("span");
    let n;
    const lead = async (to) => {
      const at = n = (to + many) % many;
      goes.set(key, at);
      said.textContent = many > 1 ? `Go to ${at + 1} of ${many}` : one;
      if (!pictured) return;
      const still = () => t === told && at === n;
      const p = picture(await turns.ask(PLACES, still, "place", ...spots[at].slice(0, 3)).catch(() => null));
      if (p && still()) paint(small, p, 48, 48, 3 * (devicePixelRatio || 1));
    };
    if (pictured) parts.push(small);
    const ways = [];
    if (many > 1) ways.push(button("back", "The place before", () => lead(n - 1)));
    ways.push(make_("button", { title: "Go there", onclick: () => {
      if (t.event) page.wish("event", t.event);
      else page.wish("goto", spots[n].join(","));
      dialog.close();
      document.getElementById("world").focus();
      // The next time leads to another.
      const last = n + 1 >= many;
      lead(n + 1);
      if (last && s?.apart && !t.event) other(1);
    } }, icon("go"), said));
    if (many > 1) ways.push(button("next", "The next place", () => lead(n + 1)));
    box.replaceChildren(...parts, make_("div", {}, ...ways));
    lead(goes.get(key) ?? 0);
  }

  // The stage. `look` asks for something to be on it; then picture follows picture, never one before the last is there.
  async function look(how) {
    const mine = run;
    const id = told.id;
    turns.hold(true);
    const got = await turns.ask(STAGE, () => mine === run, "show", id, how.variant, how.clip, how.view).catch(() => null);
    if (mine !== run) return;
    article.querySelector(".stage").hidden = !got;
    looks.hidden = !got;
    if (!got) {
      show = null;
      drawGo(true);
      turns.hold(false);
      return;
    }
    const fresh = !show || show.id !== id;
    show = { ...JSON.parse(got), id, since: performance.now() };
    looked.set(id, { variant: show.variant, clip: how.clip, view: show.view });
    if (fresh) {
      article.querySelector(".stage").classList.remove("there", "solid");
      face();
      // Those that only have what the page is about are known once they were looked for.
      article.querySelector(".note").textContent = show.note;
      if (!told.row && show.row && show.variants.length > 1) {
        article.querySelector(".row").replaceWith(row(id, Math.min(show.variants.length, ASIDE), show.variants));
      }
    }
    drawLooks();
    drawGo(true);
    if (!playing) play();
  }
  const turn = (by) => (bodily() ? spin(by * 30, 0) : show && show.views > 1 && look({ ...show, view: (show.view + by + 8) % 8 }));
  const other = (by) => show && show.variants.length > 1
    && look({ ...show, clip: show.row ? "" : show.clip, variant: (show.variant + by + show.variants.length) % show.variants.length });

  // As a body: drawn by the card for every picture of the screen, as it is at that moment. There is one canvas for it,
  // which goes from stage to stage, and it is only made when somebody wants to see one.
  let solid = false;
  let canSolid = typeof OffscreenCanvas !== "undefined" && !!HTMLCanvasElement.prototype.transferControlToOffscreen;
  let screen = null;
  let renewed = false;
  let eye = {};
  const CALM = matchMedia("(prefers-reduced-motion: reduce)");
  const bodily = () => solid && canSolid && !!show?.solid;
  const face = () => { eye = { turn: -28, down: NaN, near: 1, touched: false }; };
  function choose(on) {
    solid = on;
    if (!on) stage.parentElement.classList.remove("solid");
    drawLooks();
  }
  function spin(across, down) {
    eye.touched = true;
    eye.turn = (eye.turn + across) % 360;
    if (down) eye.down = Math.max(-25, Math.min(88, (Number.isNaN(eye.down) ? 14 : eye.down) + down));
  }
  function zoom(by) {
    eye.touched = true;
    eye.near = Math.max(0.5, Math.min(8, eye.near * by));
  }
  function makeScreen() {
    const canvas = make_("canvas", { className: "body", tabIndex: 0 });
    canvas.setAttribute("role", "img");
    const held = new Map();
    const wide = () => {
      const [a, b] = [...held.values()];
      return Math.hypot(a.x - b.x, a.y - b.y);
    };
    canvas.onpointerdown = (e) => {
      if (e.button) return;
      // Whoever held it when it went to another stage never let go of it.
      if (e.isPrimary) held.clear();
      held.set(e.pointerId, { x: e.clientX, y: e.clientY });
      canvas.setPointerCapture(e.pointerId);
      eye.touched = true;
    };
    canvas.onpointermove = (e) => {
      const last = held.get(e.pointerId);
      if (!last) return;
      const before = held.size === 2 ? wide() : 0;
      const [x, y] = [e.clientX - last.x, e.clientY - last.y];
      held.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (held.size === 1) spin(x * -0.5, y * 0.4);
      else if (held.size === 2 && before > 0) zoom(wide() / before);
    };
    canvas.onpointerup = canvas.onpointercancel = canvas.onlostpointercapture = (e) => held.delete(e.pointerId);
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)));
    }, { passive: false });
    const ready = ask("screen", canvas.transferControlToOffscreen());
    return { canvas, ready };
  }
  // No card that could: pixels it is.
  function give() {
    canSolid = false;
    stage.parentElement?.classList.remove("solid");
    if (show) drawLooks();
  }
  async function embody(s, now, before) {
    screen ??= makeScreen();
    try {
      await screen.ready;
    } catch {
      return give();
    }
    // Another page may be there already, and what is to be on its stage not yet.
    if (s !== show || s.id !== told.id) return;
    const { canvas } = screen;
    const box = stage.parentElement;
    if (!eye.touched && !CALM.matches && s.embodied) eye.turn = (eye.turn + Math.min(now - before, 100) * 0.014) % 360;
    const dots = devicePixelRatio || 1;
    const seconds = Math.max(0, now - s.since) / 1000;
    const down = await ask("solid", seconds, eye.turn, eye.down, eye.near,
      Math.round(box.clientWidth * dots), Math.round(box.clientHeight * dots)).catch(() => null);
    if (s !== show || s.id !== told.id || !solid) return;
    if (down === null) {
      // One picture may be lost, but not all of them.
      s.missed = (s.missed ?? 0) + 1;
      if (s.missed <= 20) return;
      // The card may be lost. Another canvas gets another one, once.
      if (renewed) return give();
      renewed = true;
      canvas.remove();
      screen = null;
      s.missed = 0;
      s.embodied = false;
      return;
    }
    s.missed = 0;
    if (Number.isNaN(eye.down)) eye.down = down;
    if (canvas.parentElement !== box) box.append(canvas);
    if (!s.embodied) {
      s.embodied = true;
      // From its beginning, however long it took to make.
      s.since = performance.now();
      canvas.setAttribute("aria-label", `${told.name} in 3D. Arrow keys turn it, plus and minus zoom.`);
    }
    // Each time: it may have been shown in pixels in between, or its stage may be a new one.
    box.classList.add("solid", "there");
    turns.hold(false);
  }
  function drawLooks() {
    const s = show;
    // The button that was pressed is made anew.
    const held = looks.contains(document.activeElement) && document.activeElement;
    const put = () => {
      looks.replaceChildren(...parts);
      if (held) [...looks.querySelectorAll("button")].find((b) => b.title === held.title && b.textContent === held.textContent)?.focus();
    };
    article.querySelectorAll(".row button").forEach((b, i) => b.setAttribute("aria-pressed", i === s.variant));
    const parts = [];
    if (s.solid && canSolid) {
      const choice = (title, on) => {
        const b = make_("button", { textContent: title, onclick: () => choose(on) });
        b.setAttribute("aria-pressed", on === solid);
        return b;
      };
      const both = make_("div", { className: "ways" }, choice("Pixels", false), choice("3D", true));
      both.setAttribute("role", "group");
      both.setAttribute("aria-label", "Shown as");
      parts.push(both);
    }
    if (s.views > 1 || bodily()) {
      parts.push(make_("div", {}, button("left", "Turn left", () => turn(1)), button("right", "Turn right", () => turn(-1))));
    }
    const name = s.variants[s.variant];
    const to = s.links[s.variant];
    const called = name && to && to !== told.id ? link([name, to]) : make_("span", { textContent: name });
    if (s.variants.length > 1) {
      parts.push(make_("div", {}, button("back", "The one before", () => other(-1)),
        called, make_("span", { textContent: `${name ? "\u00a0" : ""}${s.variant + 1}/${s.variants.length}` }),
        button("next", "The next one", () => other(1))));
    } else if (name) parts.push(make_("div", {}, called));
    if (s.clips.length > 1) {
      const all = s.clips.map((c, i) => {
        const b = make_("button", { textContent: s.titles[i], onclick: () => look({ ...show, clip: c }) });
        b.setAttribute("aria-pressed", c === s.clip);
        return b;
      });
      const clips = make_("div", { className: "clips" }, ...all);
      const before = looks.querySelector(".clips")?.scrollLeft ?? 0;
      parts.push(clips);
      put();
      clips.scrollLeft = before;
      return;
    }
    put();
  }
  let playing = false;
  async function play() {
    playing = true;
    let before = 0;
    while (show && dialog.open) {
      const now = await new Promise(requestAnimationFrame);
      const s = show;
      // The page may have been left in the meantime.
      if (!s) break;
      if (bodily()) {
        await embody(s, now, before);
        before = now;
        continue;
      }
      if (now - before < 60) continue;
      before = now;
      const p = picture(await turns.ask(STAGE, () => s === show, "frame", (now - s.since) / 1000, 30).catch(() => null));
      if (s !== show || bodily()) continue;
      // A body is whole in its first picture, a corner of the world when nothing in it is still to be drawn.
      if (!p || s.solid || !p.waiting) turns.hold(false);
      if (!p) continue;
      const box = stage.parentElement;
      paint(stage, p, box.clientWidth, box.clientHeight, 8 * (devicePixelRatio || 1));
      box.classList.add("there");
      if (p.waiting) s.since = Math.min(s.since, performance.now());
    }
    playing = false;
  }

  // Keys.
  const move = (by) => {
    if (!seen.length) return;
    active = Math.max(0, Math.min(seen.length - 1, active + by));
    const top = active * ROW;
    if (top < rows.scrollTop) rows.scrollTop = top;
    if (top + ROW > rows.scrollTop + rows.clientHeight) rows.scrollTop = top + ROW - rows.clientHeight;
    drawRows();
  };
  dialog.onkeydown = (e) => {
    // The world has keys of its own.
    e.stopPropagation();
    const typing = e.target === search;
    const listing = typing || e.target === rows;
    const page_ = Math.max(1, Math.floor(rows.clientHeight / ROW) - 1);
    const steps = { ArrowDown: 1, ArrowUp: -1, PageDown: page_, PageUp: -page_ };
    if (!typing && (e.key === "/" || (e.key === "f" && (e.ctrlKey || e.metaKey)))) {
      if (!WIDE.matches) leave();
      search.focus();
      search.select();
    } else if (listing && e.key in steps) {
      move(steps[e.key]);
    } else if (e.target === rows && (e.key === "Home" || e.key === "End")) {
      move(e.key === "Home" ? -seen.length : seen.length);
    } else if (listing && e.key === "Enter") {
      if (seen[active]) open(seen[active].id).then(() => !typing && article.focus());
    } else if (!typing && e.key === "Backspace") {
      if (told) goBack();
    } else if (!typing && bodily() && "+=-".includes(e.key) && !(e.ctrlKey || e.metaKey)) {
      zoom(e.key === "-" ? 1 / 1.2 : 1.2);
    } else if (bodily() && e.target === screen?.canvas && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      spin(0, e.key === "ArrowUp" ? -10 : 10);
    } else if (!typing && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      turn(e.key === "ArrowLeft" ? 1 : -1);
    } else {
      return;
    }
    e.preventDefault();
  };
  dialog.onclose = () => {
    // A stage closed before its first frame must not hold up the inventory.
    turns.hold(false);
    page.wish("behind", "");
  };
  dialog.oncancel = (e) => {
    if (told && !WIDE.matches) {
      e.preventDefault();
      goBack();
    } else if (search.value) {
      e.preventDefault();
      search.value = "";
      sift();
    }
  };
  dialog.onclick = (e) => {
    if (e.target === dialog) dialog.close();
  };
  search.oninput = () => {
    if (!WIDE.matches) leave();
    sift();
  };
  WIDE.onchange = () => { back.hidden = !told || (WIDE.matches && trail.length < 2); drawRows(); };

  // What was asked for before there was a world.
  let asked = "";
  async function fill(entry) {
    asked = entry;
    if (!await load()) return;
    asked = "";
    if (entry) {
      trail = [];
      await open(entry);
    } else if (resume) await open(resume);
    else if (told && !playing) play();
    // Room for a page that would stand empty.
    if (!told && WIDE.matches && seen.length) await open(seen[0].id);
    drawRows();
    drawThumbs();
  }
  return {
    // Item models come from the files. They need neither an open world nor a stage.
    async item(id, still = () => true) {
      const cached = thumbs.get(id);
      if (cached) return cached.data;
      const rank = dialog.open ? LIST : STAGE;
      return picture(await turns.ask(rank, () => dialog.isConnected && still(), "thumb", id))?.data;
    },
    open(entry) {
      if (!dialog.open) dialog.showModal();
      page.wish("behind", "yes");
      if (WIDE.matches) search.focus();
      else rows.focus();
      return fill(entry);
    },
    // Change the drawing rules in the same queue as frames. Neither stale replies nor
    // old canvases survive, while the entry, clip, direction, and search are kept.
    async redraw() {
      clearPictures();
      resume = target || resume;
      leave();
      const mine = run;
      await ask("animation", page.animation());
      if (mine !== run || !dialog.open || known !== page.made()) return;
      if (resume) await open(resume);
      drawRows();
      drawThumbs();
    },
    // There is another world than before.
    async remade() {
      if (dialog.open) await fill(asked || told?.id || "");
    },
    end() {
      dialog.close();
      dialog.remove();
      asks.end?.();
    },
  };
}
