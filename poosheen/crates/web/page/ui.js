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

// The sheet opens by a tap on its handle or by pulling it.
const sheet = $("sheet");
const open = (yes) => {
  sheet.classList.toggle("open", yes);
  $("more").setAttribute("aria-expanded", yes);
};
let pulled = null;
$("more").onpointerdown = (e) => {
  pulled = e.clientY;
  $("more").setPointerCapture(e.pointerId);
};
$("more").onpointerup = (e) => {
  const way = e.clientY - (pulled ?? e.clientY);
  pulled = null;
  if (Math.abs(way) > 12) open(way < 0);
};
$("more").onclick = (e) => {
  if (!sheet.dataset.pulled) open(!sheet.classList.contains("open"));
};
$("more").addEventListener("pointerup", (e) => {
  delete sheet.dataset.pulled;
});
$("more").addEventListener("pointermove", (e) => {
  if (pulled !== null && Math.abs(e.clientY - pulled) > 12) sheet.dataset.pulled = "1";
});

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
    $("failed").hidden = false;
    $("failed").textContent = `Nothing can be drawn here: ${s.failed}`;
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
    $("numbers").textContent = `${s.card} · ${s.cpu.toFixed(1)} ms · ${s.things} things · ${s.lights} lights`;
  }
}

try {
  await init();
  start(canvas);
  canvas.focus();
  show();
} catch (e) {
  $("failed").hidden = false;
  $("failed").textContent = String(e.message ?? e);
}
