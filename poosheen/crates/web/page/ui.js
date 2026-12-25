import { workers } from "./hire.js";
import init, { start, act, state, places, portrait, world } from "./view.js";
import { settings } from "./settings.js";
import { create } from "./create.js";
import { tabs } from "./tabs.js";
import { share } from "./share.js";
import { tell } from "./late.js";

const $ = (id) => document.getElementById(id);
const canvas = $("world");

const wish = (what, value = "") => act(what, String(value));

// The keys of the world are only heard by it. So it has them again after a click, and when a button goes away.
const does = (b, what, value) => {
  b.onclick = (e) => {
    wish(what, value);
    if (e.detail || ["back", "stop", "unpick"].includes(what)) canvas.focus();
  };
};
for (const id of ["playing", "follow", "back", "stop", "map", "unpick", "follow-picked"]) does($(id), id);
for (const b of document.querySelectorAll("[data-act]")) does(b, b.dataset.act, b.dataset.value);
$("hour").oninput = (e) => wish("hour", e.target.value);
// The sheet opens by a tap on its handle or by pulling it. A pull ends in a click too, which must not undo it.
const sheet = $("sheet");
const narrow = () => innerWidth < 800;
const open = (yes) => {
  if (!yes && $("rest").contains(document.activeElement)) canvas.focus();
  sheet.classList.toggle("open", yes);
  // What is in it is only written while it is open.
  last = "";
  $("more").setAttribute("aria-expanded", yes);
  marks(yes);
};
const marks = tabs(open);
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
  if ($("signs").contains(document.activeElement)) canvas.focus();
  if (narrow()) open(false);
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
// What the colors mean while something else is shown than the picture.
function drawLegend(words) {
  $("legend").hidden = !words;
  // Written once, or it would be read aloud again and again.
  const [name, says] = words ?? ["", ""];
  if ($("legend").children[0].textContent === name) return;
  $("legend").children[0].textContent = name;
  $("legend").children[1].textContent = says;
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
// Fills the picture of an item in once it is made, every pixel of it as so many whole ones of the screen as fit.
function paintItem(canvas, entry, tries = 60) {
  const bytes = portrait(entry);
  if (!bytes) {
    if (tries > 0) setTimeout(() => paintItem(canvas, entry, tries - 1), 100);
    return;
  }
  const [w, h] = new Uint32Array(bytes.buffer, bytes.byteOffset, 2);
  const pixels = new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + 12, w * h * 4);
  const dots = devicePixelRatio || 1;
  const times = Math.max(1, Math.floor(Math.min(36 * dots / w, 36 * dots / h)));
  [canvas.width, canvas.height] = [w, h];
  canvas.style.width = `${w * times / dots}px`;
  canvas.style.height = `${h * times / dots}px`;
  canvas.getContext("2d").putImageData(new ImageData(pixels, w, h), 0, 0);
}
let picked;
function drawCard(s) {
  tip.hidden = !s.pointed;
  canvas.style.cursor = s.pointed ? "pointer" : "";
  if (s.pointed) {
    s.pointed.forEach((text, i) => { tip.children[i].textContent = text; });
    placeTip();
  }
  const card = $("card");
  const c = s.picked;
  card.hidden = !c;
  // On a phone the sheet and the card have the same room: the one that came last has it.
  if (c && c.name !== picked && narrow() && sheet.classList.contains("open")) open(false);
  picked = c?.name;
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
  $("holds").hidden = !c.holds;
  $("empty").hidden = !c.holds || c.holds.length > 0;
  list(card.querySelector("ol"), c.holds ?? [], ({ name, kind, many, entry }) => {
    const li = document.createElement("li");
    const row = document.createElement("button");
    const [pic, b, small, n] = ["canvas", "b", "small", "i"].map((n) => document.createElement(n));
    const box = document.createElement("span");
    paintItem(pic, entry);
    box.append(pic);
    b.textContent = name;
    small.textContent = kind;
    n.textContent = many > 1 ? `×${many}` : "";
    row.append(box, b, small, n);
    row.title = "Read about it";
    row.onclick = () => read(entry);
    li.append(row);
    return li;
  });
  list(card.querySelector("ul"), c.says, (text) => {
    const li = document.createElement("li");
    li.textContent = `“${text}”`;
    return li;
  });
}

let drawSettings;
let drawCreate;

// The book of everything is only fetched when somebody opens it.
let book;
let hire;
let program;
// It needs the program as well, which may still be on its way.
let begun;
const ready = new Promise((done) => { begun = done; });
async function read(entry = "") {
  $("book-open").setAttribute("aria-busy", "true");
  book ??= Promise.all([import("./book.js"), ready]).then(([m]) => m.make({
    hire, program, world, wish,
    made: () => made,
    time: () => JSON.parse(state()).time,
  }));
  try {
    (await book).open(entry);
  } catch (e) {
    book = undefined;
    console.error(e);
    tell("The encyclopedia did not load. Try it again.");
  }
  $("book-open").removeAttribute("aria-busy");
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
  drawLegend(s.legend);
  drawCreate(s);
  press("follow", s.following);
  $("back").hidden = !s.back;
  $("place").textContent = s.areas[s.area] ?? "";
  if (document.activeElement !== $("hour") || s.playing) $("hour").value = s.hour;
  const minutes = Math.floor(s.hour * 60);
  $("clock").textContent = `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
  $("days").hidden = s.date === null;
  $("date").textContent = s.date ?? "";
  covering(s);
  drawMaking(s);
  drawCard(s);
  if (s.made !== made) {
    made = s.made;
    known = JSON.parse(places() || "null") ?? known;
    book?.then((b) => b.remade()).catch(console.error);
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
  if (sheet.classList.contains("open") && !$("around").hidden) {
    drawPlaces(s);
    $("numbers").textContent = `${s.card} · ${s.cpu.toFixed(1)} · ${s.things} things · ${s.lights} lights`;
  }
}

// Escape shuts what is open, wherever in it one is. In the world the program hears it itself.
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented || e.target === canvas) return;
  if (sheet.classList.contains("open")) {
    open(false);
    ["places", "look", "create"].map($).find((b) => "last" in b.dataset).focus();
  } else if (!$("card").hidden) $("unpick").click();
});

const failed = (why) => {
  // Nothing may lie over it.
  $("book")?.close();
  $("failed").hidden = false;
  $("failed").textContent = why;
};
// A lost graphics card ends the program; the page must not just stand still then.
addEventListener("error", () => failed("The picture stopped. Load the page again to go on."));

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
  drawCreate = create(wish);
  const others = { wish, world: (w) => drawCreate.fill(w), recipe: () => drawCreate.text() };
  for (const at of document.querySelectorAll("[data-share]")) share(at, others);
  hire = await hired;
  start(canvas, program, hire);
  begun();
  canvas.focus();
  requestAnimationFrame(show);
} catch (e) {
  failed(String(e.message ?? e));
}
