import init, { start, act, state, places, world } from "./view.js";
import { settings } from "./settings.js";

const $ = (id) => document.getElementById(id);
const canvas = $("world");

const wish = (what, value = "") => act(what, String(value));

for (const id of ["playing", "follow", "back", "stop", "map", "unpick", "follow-picked"]) {
  $(id).onclick = () => wish(id);
}
for (const b of document.querySelectorAll("[data-act]")) {
  b.onclick = () => wish(b.dataset.act, b.dataset.value);
}
$("hour").oninput = (e) => wish("hour", e.target.value);
$("grow").onsubmit = (e) => {
  e.preventDefault();
  if ($("seed").value) wish("seed", $("seed").value);
  $("seed").blur();
};
$("dice").onclick = () => wish("seed", Math.floor(Math.random() * 100000));

// The sheet opens by a tap on its handle or by pulling it. A pull ends in a click too, which must not undo it.
const sheet = $("sheet");
const open = (yes) => {
  sheet.classList.toggle("open", yes);
  $("more").setAttribute("aria-expanded", yes);
};
let from = 0;
let way = 0;
$("more").onpointerdown = (e) => {
  from = e.clientY;
  way = 0;
  $("more").setPointerCapture(e.pointerId);
};
$("more").onpointerup = (e) => {
  way = e.clientY - from;
  if (Math.abs(way) > 12) open(way < 0);
};
$("more").onclick = () => {
  if (Math.abs(way) <= 12) open(!sheet.classList.contains("open"));
  way = 0;
};

$("places").onclick = () => {
  const there = sheet.classList.contains("open");
  open(!there);
  if (!there) $("sorts").scrollIntoView({ block: "start" });
};

// Marks on the map, and the list of places by their sort. The last sort is every area there is.
const icon = (name) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#s-${name}`);
  svg.append(use);
  return svg;
};
let known = { marks: [], sorts: [], lands: [] };
let made = -1;
let sort = "dungeon";
const go = (what, value) => {
  wish(what, value);
  if (innerWidth < 800) open(false);
};
function drawSigns(s) {
  $("signs").hidden = !s.map;
  if (!s.map) return;
  const all = [...s.signs];
  if (s.here) all.push([-1, ...s.here, ""]);
  const to = $("signs");
  while (to.children.length > all.length) to.lastChild.remove();
  while (to.children.length < all.length) {
    const b = document.createElement("button");
    b.append(document.createElement("span"));
    to.append(b);
  }
  all.forEach(([mark, x, y, side], i) => {
    const b = to.children[i];
    if (b.dataset.mark !== `${made} ${mark}`) {
      b.dataset.mark = `${made} ${mark}`;
      const [kind, name] = known.marks[mark] ?? ["here", "You were here"];
      b.className = kind;
      b.setAttribute("aria-label", name);
      b.title = name;
      b.replaceChildren(...(mark < 0 ? [] : [icon(kind)]), document.createElement("span"));
      b.lastChild.textContent = name;
      b.onclick = () => (mark < 0 ? wish("map") : go("visit", mark));
    }
    b.dataset.side = side;
    const by = canvas.clientWidth / canvas.width;
    b.style.translate = `${x * by}px ${y * by}px`;
  });
}
function drawCountries(s) {
  list($("countries"), s.map ? s.countries : [], ([lines, x, y]) => {
    const p = document.createElement("p");
    p.append(...lines.flatMap((l, i) => (i ? [document.createElement("br"), l] : [l])));
    const by = canvas.clientWidth / canvas.width;
    p.style.translate = `calc(${x * by}px - 50%) calc(${y * by}px - 50%)`;
    return p;
  });
}
function drawPlaces(s) {
  list($("sorts"), [...known.sorts, "area"].map((n) => [n, n === sort]), ([name, on]) => {
    const b = document.createElement("button");
    b.className = `icon ${name}`;
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", on);
    b.setAttribute("aria-label", name);
    b.title = name;
    b.append(icon(name));
    b.onclick = () => { sort = name; drawPlaces(s); };
    return b;
  });
  const items = sort === "area"
    ? s.areas.map((name, i) => [name, "", "area", i, i === s.area])
    : known.marks.flatMap(([kind, name, about], i) => (kind === sort ? [[name, about, "visit", i, false]] : []));
  list($("list"), items, ([name, about, what, i, here]) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.textContent = name;
    if (about) {
      const more = document.createElement("small");
      more.textContent = about;
      b.append(more);
    }
    if (here) b.setAttribute("aria-current", "true");
    b.onclick = () => go(what, i);
    li.append(b);
    return li;
  });
}

const list = (to, items, make) => {
  const key = JSON.stringify(items);
  if (to.dataset.key === key) return;
  to.dataset.key = key;
  to.replaceChildren(...items.map(make));
};
function drawMaking(s) {
  canvas.classList.toggle("covered", cover !== null);
  $("making").hidden = s.progress === null && !cover;
  $("stop").hidden = s.progress === null;
  if (s.progress) {
    $("word").textContent = s.progress;
    $("share").value = s.share;
  } else if (cover) {
    $("word").textContent = "Drawing";
    $("share").value = cover.most ? 100 * (1 - s.waiting / cover.most) : 0;
  }
}
const press = (id, on) => $(id).setAttribute("aria-pressed", on);

// A place nobody has seen yet stays covered until all of it is drawn, as its ground would have holes meanwhile. Not
// for ever: when nothing more has come for a while, most of it is better than nothing.
const STUCK = 20000;
const LONGEST = 180000;
let scene = "";
let cover = null;
function covering(s) {
  const now = `${s.made} ${s.area} ${s.density}`;
  if (now !== scene && s.made > 0 && s.progress === null && !s.map) {
    scene = now;
    cover = { since: performance.now(), most: 0, left: Infinity, moved: performance.now() };
    wish("covered", "yes");
  }
  if (!cover) return;
  cover.most = Math.max(cover.most, s.waiting);
  const took = performance.now() - cover.since;
  // Something was done if fewer are missing, or if more came to be known of.
  if (s.waiting !== cover.left) {
    cover.left = s.waiting;
    cover.moved = performance.now();
  }
  const stuck = performance.now() - cover.moved > STUCK;
  // Nothing missing right at the beginning may only mean that nothing was asked for yet.
  const done = s.waiting === 0 && (cover.most > 0 || took > 500);
  if (done || s.map || s.progress !== null || stuck || took > LONGEST) {
    cover = null;
    wish("covered", "");
  }
}

// The name of what is pointed at goes with the pointer, and what was picked has a card.
const tip = $("tip");
let pointer = [0, 0];
const placeTip = () => {
  const [x, y] = pointer;
  const left = Math.min(x + 14, innerWidth - tip.offsetWidth - 8);
  const top = y + 20 + tip.offsetHeight > innerHeight ? y - tip.offsetHeight - 10 : y + 20;
  tip.style.translate = `${Math.max(left, 8)}px ${top}px`;
};
canvas.addEventListener("pointermove", (e) => {
  pointer = [e.clientX, e.clientY];
  if (!tip.hidden) placeTip();
});
function drawCard(s) {
  tip.hidden = !s.pointed;
  canvas.style.cursor = s.pointed ? "pointer" : "";
  if (s.pointed) {
    [tip.children[0].textContent, tip.children[1].textContent] = s.pointed;
    placeTip();
  }
  const card = $("card");
  const c = s.picked;
  card.hidden = !c;
  if (!c) return;
  card.querySelector("h2").textContent = c.name;
  card.querySelector("small").textContent = c.kind;
  card.querySelector("p").textContent = c.about;
  $("read-picked").hidden = !c.entry;
  $("read-picked").onclick = () => read(c.entry);
  $("follow-picked").hidden = !c.roams;
  press("follow-picked", s.following);
  list(card.querySelector("dl"), c.facts, ([what, that]) => {
    const row = document.createElement("div");
    const [dt, dd] = ["dt", "dd"].map((n) => document.createElement(n));
    dt.textContent = what;
    dd.textContent = that;
    row.append(dt, dd);
    return row;
  });
  list(card.querySelector("ul"), c.says, (text) => {
    const li = document.createElement("li");
    li.textContent = `“${text}”`;
    return li;
  });
}

let drawSettings;

// The book of everything is only fetched when somebody opens it.
let book;
let hire;
let program;
async function read(entry = "") {
  book ??= import("./book.js").then((m) => m.make({
    hire, program, world, wish,
    made: () => made,
    time: () => JSON.parse(last).time,
  }));
  try {
    (await book).open(entry);
  } catch (e) {
    book = undefined;
    console.error(e);
  }
}
$("book-open").onclick = () => read();

let last = "";
function show() {
  requestAnimationFrame(show);
  const text = state();
  if (text && text === last && cover) {
    // The viewer may rest while the cover still has to go.
    const s = JSON.parse(text);
    covering(s);
    if (!cover) drawMaking(s);
  }
  if (!text || text === last) return;
  last = text;
  const s = JSON.parse(text);
  if (s.failed) {
    failed(`Nothing can be drawn here: ${s.failed}`);
    return;
  }
  press("playing", s.playing);
  drawSettings(s.graphics);
  press("follow", s.following);
  $("back").hidden = !s.back;
  $("place").textContent = s.areas[s.area] ?? "";
  if (document.activeElement !== $("hour") || s.playing) $("hour").value = s.hour;
  const minutes = Math.floor(s.hour * 60);
  $("clock").textContent = `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
  $("days").hidden = s.date === null;
  $("date").textContent = s.date ?? "";
  if (document.activeElement !== $("seed")) $("seed").value = s.seed;
  covering(s);
  drawMaking(s);
  drawCard(s);
  if (s.made !== made) {
    made = s.made;
    known = JSON.parse(places() || "null") ?? known;
  }
  press("map", s.map);
  drawSigns(s);
  drawCountries(s);
  $("lands").hidden = !s.map || known.lands.length < 2;
  list($("lands"), known.lands.map(([i, name]) => [i, name, i === s.area]), ([i, name, on]) => {
    const b = document.createElement("button");
    b.textContent = name;
    b.setAttribute("aria-pressed", on);
    b.onclick = () => wish("land", i);
    return b;
  });
  // What goes on comes first, as the row shows only a few at a time.
  list($("events"), [...s.events].sort((a, b) => b[2] - a[2]), ([name, title, on]) => {
    const b = document.createElement("button");
    b.textContent = title;
    b.setAttribute("aria-pressed", on);
    b.onclick = () => wish("event", name);
    return b;
  });
  if (sheet.classList.contains("open")) {
    drawPlaces(s);
    $("numbers").textContent = `${s.card} · ${s.cpu.toFixed(1)} · ${s.things} things · ${s.lights} lights`;
  }
}

const failed = (why) => {
  $("failed").hidden = false;
  $("failed").textContent = why;
};
// A lost graphics card ends the program; the page must not just stand still then.
addEventListener("error", () => failed("The picture stopped. Load the page again to go on."));

// How workers are to be had: from their own files, or, in a frame that counts as nobody's, from a copy of them. Where
// neither works there is no answer, and the page does everything by itself.
async function workers(compiled) {
  const files = ["worker.js", "bake.js", "keep.js", "book-worker.js"];
  const own = (name) => new Worker(new URL(name, import.meta.url), { type: "module" });
  const text = async (name) => (await fetch(new URL(name, import.meta.url))).text();
  const copies = async () => {
    const program = await text("view.js");
    const urls = {};
    for (const f of files) {
      const code = (await text(f)).replace(/^import .*$/m, "");
      urls[f] = URL.createObjectURL(new Blob([program, "\n", code], { type: "text/javascript" }));
    }
    return (name) => new Worker(urls[name], { type: "module" });
  };
  const works = (hire) => new Promise((done) => {
    const w = hire(files[0]);
    const late = setTimeout(() => end(false), 5000);
    const end = (yes) => {
      clearTimeout(late);
      w.onmessage = w.onerror = null;
      if (!yes) w.terminate();
      done(yes ? w : null);
    };
    w.onmessage = () => end(true);
    w.onerror = (e) => { e.preventDefault(); end(false); };
  });
  for (const way of [async () => own, copies]) {
    try {
      const hire = await way();
      let first = await works(hire);
      if (!first) continue;
      // The one that was tried makes the first world, and gets ready for it meanwhile.
      first.postMessage(await compiled);
      return (name) => {
        const w = name === files[0] && first ? first : hire(name);
        if (w === first) first = null;
        return w;
      };
    } catch {
      // Not this way.
    }
  }
}

try {
  // Compiled once, for the page and its workers.
  // Not every server says that this is a program, which streaming insists on.
  const load = async () => {
    const file = await fetch(new URL("./view_bg.wasm", import.meta.url));
    if (!file.ok) throw new Error(`the program did not load (${file.status})`);
    return WebAssembly.compile(await file.arrayBuffer());
  };
  const compiled = load();
  const hired = workers(compiled);
  program = await compiled;
  await init({ module_or_path: program });
  drawSettings = settings(wish);
  hire = await hired;
  start(canvas, program, hire);
  canvas.focus();
  requestAnimationFrame(show);
} catch (e) {
  failed(String(e.message ?? e));
}
