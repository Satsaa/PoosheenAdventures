// The graphics settings: a row of presets, and behind a button all single ones. What there is comes from the program,
// which has the only list of them (settings.rs), so a new one shows up here by itself.
import { graphics } from "./view.js";

const $ = (id) => document.getElementById(id);

const svg = (lines) => {
  const make = (name) => document.createElementNS("http://www.w3.org/2000/svg", name);
  const all = make("svg");
  all.setAttribute("viewBox", "0 0 24 24");
  const path = make("path");
  path.setAttribute("d", lines);
  all.append(path);
  return all;
};

const isNumber = (name) => /^\d+$/.test(name);

const button = (lines, name) => {
  const b = document.createElement("button");
  b.className = "icon";
  b.setAttribute("aria-label", name);
  b.title = name;
  b.append(svg(lines));
  return b;
};

/// Makes the buttons, once the program runs. Answers with what shows the state of things on them.
export function settings(wish) {
  const known = JSON.parse(graphics());
  const name = (s, i) => `${s.name}: ${s.choices[i].name}`;
  let now = [];

  const presets = known.presets.map(([id, lines]) => {
    const b = button(lines, `Graphics: ${id}`);
    b.dataset.preset = id;
    b.onclick = () => wish("preset", id);
    return b;
  });
  $("presets").prepend(...presets);

  // Fingers cannot hover, so the last one touched is named below.
  const word = $("setting");
  let told = -1;
  const tell = (i) => {
    told = i;
    const s = known.settings[i];
    // What it takes of the work, at most.
    word.textContent = now[i] ? name(s, now[i][0]) + (s.cost ? ` · ${s.cost}%` : "") : "";
  };
  const singles = known.settings.map((s, i) => {
    const b = button(s.icon, s.name);
    const n = s.choices.length;
    const turn = (by) => {
      const to = (now[i][0] + by + n) % n;
      wish("set", `${s.id}=${s.choices[to].name}`);
    };
    // How much of it there is: a number where it is one, or else so many of so many marks.
    const much = document.createElement("i");
    if (!s.choices.some((c) => isNumber(c.name))) {
      much.append(...s.choices.slice(1).map(() => document.createElement("b")));
    }
    b.append(much);
    b.onclick = () => { turn(1); tell(i); };
    b.onfocus = b.onpointerenter = () => tell(i);
    b.onkeydown = (e) => {
      const by = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key];
      if (!by) return;
      e.preventDefault();
      turn(by);
    };
    return b;
  });
  $("singles").append(...singles);

  const more = $("tune");
  more.onclick = () => {
    const open = $("tuning").hidden;
    $("tuning").hidden = !open;
    more.setAttribute("aria-expanded", open);
  };

  let last = "";
  return (state) => {
    const text = JSON.stringify(state);
    if (text === last) return;
    last = text;
    now = state.at;
    for (const b of presets) {
      const id = b.dataset.preset;
      b.setAttribute("aria-pressed", id === state.preset);
      // Where it adapts, one sees to what.
      b.classList.toggle("found", id === state.level && id !== state.preset);
    }
    singles.forEach((b, i) => {
      const s = known.settings[i];
      const [at, own] = now[i];
      const said = name(s, at);
      b.setAttribute("aria-label", said);
      b.title = said;
      b.classList.toggle("least", at === 0 && s.choices[0].name === "off");
      b.classList.toggle("own", own);
      const much = b.lastChild;
      if (much.children.length) [...much.children].forEach((m, k) => m.classList.toggle("on", k < at));
      else much.textContent = isNumber(s.choices[at].name) ? s.choices[at].name : "∞";
    });
    if (told >= 0) tell(told);
  };
}
