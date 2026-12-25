// The tab in which a world is made: its seed and how it is to be. What there is to choose comes from the program, which
// has it from the files in `content/dials`. Nothing is made before a button says so.
import { dials } from "./view.js";
import { copied, dial, el } from "./dial.js";

const $ = (id) => document.getElementById(id);

/// Makes the rows, once the program runs. Answers with what hears of the world that is shown.
export function create(wish) {
  const known = JSON.parse(dials());
  const told = $("told");
  // Whether something was chosen that no world was asked for with yet.
  let touched = false;
  let asked = "";
  let shown = "";
  // One world at a time.
  let busy = false;

  const rows = known.map((d) => {
    const word = el("output");
    const slider = el("input", { type: "range", min: 0, max: d.choices.length - 1, step: 1, value: d.usual });
    slider.setAttribute("aria-label", d.name);
    slider.title = d.about;
    const row = dial(d.icon, d.name, "", slider, word);
    const tell = () => { told.textContent = d.about; };
    row.onclick = slider.onfocus = tell;
    slider.oninput = () => { touched = true; tell(); draw(); };
    const at = () => Number(slider.value);
    const put = (choice) => {
      const i = d.choices.indexOf(choice);
      slider.value = i < 0 ? d.usual : i;
    };
    const draw = () => {
      word.textContent = d.choices[at()];
      slider.setAttribute("aria-valuetext", d.choices[at()]);
      row.classList.toggle("own", at() !== d.usual);
      look();
    };
    return { id: d.id, row, put, draw, said: () => (at() === d.usual ? "" : ` ${d.id}=${d.choices[at()]}`) };
  });
  let under = "";
  known.forEach((d, i) => {
    if (d.under !== under) $("dials").append(el("h3", { textContent: d.under }));
    under = d.under;
    $("dials").append(rows[i].row);
  });

  const seed = $("seed");
  const text = () => (seed.value.trim() || "1") + rows.map((r) => r.said()).sort().join("");
  const look = () => {
    $("dice").disabled = busy;
    $("make").textContent = busy ? "Being made" : "Make this world";
    $("make").disabled = busy || text() === shown || !seed.checkValidity();
    $("as-usual").disabled = rows.every((r) => !r.said());
  };
  const set = (number, choices) => {
    seed.value = number;
    for (const r of rows) r.put(choices[r.id]);
    for (const r of rows) r.draw();
  };
  const make = () => {
    // From here on they are those of the world to come. Should it be given up, they stay for another try.
    if (/^\d+$/.test(seed.value.trim())) seed.value = BigInt(seed.value.trim()); // 007 is 7
    asked = text();
    wish("make", text());
  };

  // Whoever was given a world pastes all of it, choices too.
  seed.onpaste = (e) => {
    const [number, ...words] = e.clipboardData.getData("text").trim().split(/\s+/);
    if (!/^\d{1,19}$/.test(number)) return;
    e.preventDefault();
    touched = true;
    if (words.length) set(number, Object.fromEntries(words.map((w) => w.split("="))));
    else seed.value = number;
    look();
  };
  seed.oninput = () => {
    touched = true;
    told.textContent = seed.checkValidity() ? "" : "A seed is a number of up to 19 digits.";
    look();
  };
  // No form: the frame the page may run in lets none be sent, and says nothing of it.
  $("make").onclick = make;
  seed.onkeydown = (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    seed.blur();
    if (!$("make").disabled) make();
  };
  $("dice").onclick = () => {
    seed.value = Math.floor(Math.random() * 100000);
    touched = true;
    make();
  };
  $("as-usual").onclick = () => {
    touched = true;
    set(seed.value, {});
    told.textContent = "All as usual.";
  };
  $("copy").onclick = async () => {
    const what = text();
    told.textContent = await copied(what) ? `Copied: ${what}` : what;
  };

  let broke = false;
  const hear = (s) => {
    if (s.broke !== broke && s.broke) told.textContent = "That world could not be made. Try another seed.";
    broke = s.broke;
    const now = s.seed + Object.entries(s.dials ?? {}).map(([d, c]) => ` ${d}=${c}`).sort().join("");
    // Before the first world there is nothing yet that it could be the same as.
    const is = s.made > 0 ? now : "";
    const works = s.progress !== null;
    if (is === shown && works === busy && seed.value) return;
    [shown, busy] = [is, works];
    if (is === asked && text() === asked) touched = false;
    if (touched) look();
    else set(s.seed, s.dials ?? {});
  };
  // For settings that come as text: what is chosen here, and to choose what they say.
  const fill = ({ seed, dials }) => {
    touched = true;
    set(seed, dials);
    told.textContent = "Chosen as the text says. Nothing is made yet.";
  };
  return Object.assign(hear, { text, fill });
}
