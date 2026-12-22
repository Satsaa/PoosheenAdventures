import init, { start, act, state } from "./view.js";

const $ = (id) => document.getElementById(id);
const canvas = $("world");

const wish = (what, value = "") => act(what, String(value));

for (const id of ["lamps", "shadows", "particles", "playing", "follow", "density", "back", "stop"]) {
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

const list = (to, items, make) => {
  const key = JSON.stringify(items);
  if (to.dataset.key === key) return;
  to.dataset.key = key;
  to.replaceChildren(...items.map(make));
};
const press = (id, on) => $(id).setAttribute("aria-pressed", on);

let last = "";
function show() {
  requestAnimationFrame(show);
  const text = state();
  if (!text || text === last) return;
  last = text;
  const s = JSON.parse(text);
  if (s.failed) {
    failed(`Nothing can be drawn here: ${s.failed}`);
    return;
  }
  for (const id of ["lamps", "shadows", "particles", "playing"]) press(id, s[id]);
  press("follow", s.following);
  $("back").hidden = !s.back;
  $("place").textContent = s.areas[s.area] ?? "";
  $("density").textContent = s.density;
  if (document.activeElement !== $("hour") || s.playing) $("hour").value = s.hour;
  const minutes = Math.floor(s.hour * 60);
  $("clock").textContent = `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
  $("days").hidden = s.date === null;
  $("date").textContent = s.date ?? "";
  if (document.activeElement !== $("seed")) $("seed").value = s.seed;
  $("making").hidden = s.progress === null;
  if (s.progress) $("word").textContent = s.progress;
  list($("events"), s.events, ([name, title, on]) => {
    const b = document.createElement("button");
    b.textContent = title;
    b.setAttribute("aria-pressed", on);
    b.onclick = () => wish("event", name);
    return b;
  });
  list($("areas"), s.areas.map((name, i) => [name, i === s.area]), ([name, here], i) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.textContent = name;
    if (here) b.setAttribute("aria-current", "true");
    b.onclick = () => wish("area", i);
    li.append(b);
    return li;
  });
  if (sheet.classList.contains("open")) {
    $("numbers").textContent = `${s.card} · ${s.cpu.toFixed(1)} · ${s.things} things · ${s.lights} lights`;
  }
}

const failed = (why) => {
  $("failed").hidden = false;
  $("failed").textContent = why;
};
// A lost graphics card ends the program; the page must not just stand still then.
addEventListener("error", () => failed("The picture stopped. Load the page again to go on."));

try {
  // Compiled once, for the page and its workers.
  // Not every server says that this is a program, which streaming insists on.
  const file = await fetch(new URL("./view_bg.wasm", import.meta.url));
  if (!file.ok) throw new Error(`the program did not load (${file.status})`);
  const program = await WebAssembly.compile(await file.arrayBuffer());
  await init({ module_or_path: program });
  start(canvas, program);
  canvas.focus();
  show();
} catch (e) {
  failed(String(e.message ?? e));
}
