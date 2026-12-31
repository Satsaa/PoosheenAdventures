// The graphics tab: presets, and below them every single setting. What there is comes from the program, which has the
// only lists of them (settings.rs and knobs.rs), so a new one shows up here by itself.
import { graphics } from "./view.js";
import { dial, el, svg } from "./dial.js";

const $ = (id) => document.getElementById(id);
// Hundredths of the work below which nobody turns something off to save it.
const DEAR = 5;
const MANY = 4;
// Nor do more than these in one row.
const ROW = 10;

// Words of the program have dashes for spaces, as they go into commands and files.
const plain = (word) => word.replaceAll("-", " ");
const BACK = "M4 9h10a5.5 5.5 0 0 1 0 11H9M8 5L4 9l4 4";

/// The knobs of a setting: a slider for each amount, buttons for each choice, and a way back for both.
function fine(setting, wish) {
  const knobs = setting.knobs.map((k) => {
    const id = `knob-${k.id}`;
    const put = (value) => wish("set", `${k.id}=${value}`);
    const word = el("output");
    const back = el("button", { type: "button", className: "icon", title: "As usual", onclick: () => wish("usual", k.id) }, svg(BACK));
    back.setAttribute("aria-label", `${k.name}: as usual`);
    const hint = el("small", { id: `${id}-hint`, textContent: k.hint });
    let hand;
    let set;
    if (k.choices) {
      const all = k.choices.map((c) => el("button", { type: "button", textContent: plain(c), onclick: () => put(c) }));
      hand = el("span", { className: "choices" }, ...all);
      hand.setAttribute("role", "group");
      hand.setAttribute("aria-label", k.name);
      set = (value) => all.forEach((b, i) => b.setAttribute("aria-pressed", i === value));
    } else {
      const [min, max, step] = k.amount;
      hand = el("input", { type: "range", min, max, step });
      hand.setAttribute("aria-label", k.name);
      // What the program says of it comes a moment late, and must not pull at a slider that is being moved.
      let moved = 0;
      hand.oninput = () => { moved = performance.now(); put(hand.value); };
      set = (value, said) => {
        if (performance.now() - moved > 300) hand.value = value;
        word.textContent = said;
        hand.setAttribute("aria-valuetext", said);
      };
    }
    hand.setAttribute("aria-describedby", hint.id);
    const row = el("div", { className: "knob" }, el("span", {}, k.name), word, back, hand, hint);
    return {
      row,
      draw: ([value, said, usual]) => {
        set(value, said);
        back.disabled = usual;
        row.classList.toggle("own", !usual);
      },
    };
  });
  const all = el("div", { className: "knobs", hidden: true }, ...knobs.map((k) => k.row));
  all.setAttribute("role", "group");
  all.setAttribute("aria-label", `${setting.name}, custom`);
  return { all, draw: (values) => knobs.forEach((k, i) => k.draw(values[i])) };
}

/// A setting whose choices are steps of one amount. It has least of it on the left, which is the last choice: the most
/// work.
function sliding(setting, wish) {
  const last = setting.choices.length - 1;
  const word = el("small", { id: `${setting.id}-word` });
  const hand = el("input", { type: "range", min: 0, max: last, step: 1 });
  hand.setAttribute("aria-label", setting.name);
  const say = (at) => {
    word.textContent = setting.steps[at];
    hand.setAttribute("aria-valuetext", setting.steps[at]);
  };
  let moved = 0;
  hand.oninput = () => {
    moved = performance.now();
    const at = last - hand.value;
    say(at);
    wish("set", `${setting.id}=${setting.choices[at]}`);
  };
  const line = dial(setting.icon, setting.name, "", hand);
  line.classList.add("sliding");
  line.children[1].append(word);
  const row = el("div", { className: "single" }, line);
  const draw = ([at, own]) => {
    line.classList.toggle("own", own);
    if (performance.now() - moved < 300) return;
    hand.value = last - at;
    say(at);
  };
  return { row, draw };
}

/// Makes the buttons, once the program runs. Answers with what shows the state of things on them.
export function settings(wish) {
  const known = JSON.parse(graphics());

  const presets = known.presets.map(([id, lines]) => {
    const b = el("button", { onclick: () => wish("preset", id) }, svg(lines), id);
    b.dataset.preset = id;
    return b;
  });
  $("presets").append(...presets);

  const singles = known.settings.map((s) => {
    if (s.steps) return sliding(s, wish);
    const row = el("div", { className: "single" });
    const knobs = s.knobs.length ? fine(s, wish) : null;
    const choices = s.choices.map((name) => {
      const choose = () => wish("set", `${s.id}=${name}`);
      return el("button", { type: "button", textContent: plain(name), onclick: choose });
    });
    if (knobs) {
      // Show the controls on the first press too. Selecting Custom inherits
      // the active values so the drawing stays put until a value changes.
      const own = choices.at(-1);
      knobs.all.id = `knobs-${s.id}`;
      own.setAttribute("aria-controls", knobs.all.id);
      own.onclick = () => {
        if (own.getAttribute("aria-pressed") !== "true") {
          knobs.all.hidden = false;
          tell();
          return wish("set", `${s.id}=${s.choices.at(-1)}`);
        }
        knobs.all.hidden = !knobs.all.hidden;
        tell();
      };
    }
    const tell = () => choices.at(-1).setAttribute("aria-expanded", !knobs.all.hidden);
    const all = el("span", { className: "choices" }, ...choices);
    all.setAttribute("role", "group");
    all.setAttribute("aria-label", s.name);
    const line = dial(s.icon, s.name, s.cost >= DEAR ? `up to ${s.cost}% of the work` : "", all);
    // So many do not fit beside a name.
    line.classList.toggle("many", s.choices.length > MANY || s.id === "rig-pixels");
    line.classList.toggle("long", s.choices.length > ROW || s.id === "rig-rotation" || s.id === "animation");
    row.append(line, ...(knobs ? [knobs.all] : []));
    const draw = ([at, own, values, visible]) => {
      row.hidden = !visible;
      choices.forEach((b, k) => b.setAttribute("aria-pressed", k === at));
      line.classList.toggle("own", own);
      if (!knobs) return;
      const custom = at === choices.length - 1;
      if (!custom) knobs.all.hidden = true;
      else knobs.draw(values);
      choices.at(-1).title = custom ? "Show or hide its values" : "";
      tell();
    };
    return { row, draw };
  });
  // Group only the visible rows. State updates still use the original indices.
  const groups = new Map();
  known.settings.forEach(({ section: [order, name] }, i) => {
    if (!groups.has(order)) {
      const title = el("summary", {}, name);
      groups.set(order, el("details", { open: order === 0 }, title));
    }
    groups.get(order).append(singles[i].row);
  });
  const ordered = [...groups].sort(([a], [b]) => a - b);
  $("singles").append(...ordered.map(([, group]) => group));

  let last = "";
  return (state) => {
    const text = JSON.stringify(state);
    if (text === last) return;
    last = text;
    for (const b of presets) {
      const id = b.dataset.preset;
      b.setAttribute("aria-pressed", id === state.preset);
      // Where it adapts, one sees to what.
      b.classList.toggle("found", id === state.level && id !== state.preset);
    }
    singles.forEach((s, i) => s.draw(state.at[i]));
  };
}
