// The graphics tab: presets, and below them every single setting. What there is comes from the program, which has the
// only list of them (settings.rs), so a new one shows up here by itself.
import { graphics } from "./view.js";
import { dial, el, svg } from "./dial.js";

const $ = (id) => document.getElementById(id);
// Hundredths of the work below which nobody turns something off to save it.
const DEAR = 5;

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
    const choices = s.choices.map(({ name }) =>
      el("button", { textContent: name, onclick: () => wish("set", `${s.id}=${name}`) }));
    const all = el("span", { className: "choices" }, ...choices);
    all.setAttribute("role", "group");
    all.setAttribute("aria-label", s.name);
    const row = dial(s.icon, s.name, s.cost >= DEAR ? `up to ${s.cost}% of the work` : "", all);
    return { row, choices };
  });
  $("singles").append(...singles.map((s) => s.row));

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
    singles.forEach(({ row, choices }, i) => {
      const [at, own] = state.at[i];
      choices.forEach((b, k) => b.setAttribute("aria-pressed", k === at));
      row.classList.toggle("own", own);
    });
  };
}
