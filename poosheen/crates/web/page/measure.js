// Finds out what the graphics settings cost on this device, for whoever wants to send that to somebody. How it is done
// and written down is the program's business (gauge.rs).
import { measured } from "./view.js";
import { copied, el } from "./dial.js";

const EVERY = 200;

/// What the page knows of itself and the card, and nothing of who looks at it.
async function about() {
  const build = import.meta.url.match(/\/(v-[^/]+)\//)?.[1] ?? "unknown";
  let card = "";
  try {
    const { vendor, architecture } = (await navigator.gpu?.requestAdapter())?.info ?? {};
    card = [vendor, architecture].filter(Boolean).join(" ");
  } catch { /* Then it stays unsaid. */ }
  return `build ${build}${card && `, card by ${card}`}`;
}

/// Fills its place in the tab. `line` is seen over the picture, whatever tab is open.
export function measure(to, line, wish) {
  const said = el("p");
  said.setAttribute("role", "status");
  const bar = el("progress", { max: 1, value: 0, hidden: true });
  const box = el("textarea", { rows: 12, readOnly: true, spellcheck: false, hidden: true });
  box.setAttribute("aria-label", "What was measured, as text");
  const copy = el("button", { type: "button", textContent: "Copy", className: "main" });
  const shut = el("button", { type: "button", textContent: "Close" });
  const hands = el("div", { className: "hands", hidden: true }, copy, shut);
  const open = el("div", { className: "open", hidden: true }, said, bar, box, hands);
  const go = el("button", { type: "button", textContent: "Measure" });
  go.title = "Tries each graphics setting for a second in this view";
  const live = el("button", { type: "button", textContent: "Show times" });
  live.setAttribute("aria-pressed", "false");
  to.className = "share";
  to.append(el("div", { className: "row" }, go, live), open);

  let runs = false;
  // The program begins with the next picture, and until then tells of the time before.
  let begun = false;
  let shows = false;
  let timer = 0;
  const show = (text) => {
    bar.hidden = !runs;
    go.textContent = runs ? "Stop" : "Measure";
    box.hidden = hands.hidden = !text;
    box.value = text;
  };
  const look = () => {
    const now = JSON.parse(measured() || "{}");
    if (shows && now.live) {
      const [frame, card, cpu] = now.live.map((v) => v?.toFixed(1) ?? "not told");
      line.textContent = `frame ${frame}  gpu ${card}  cpu ${cpu} ms`;
    }
    if (runs && now.step) {
      begun = true;
      const [what, at, of] = now.step;
      said.textContent = `${at} of ${of}: ${what}. Leave the view as it is.`;
      bar.value = (at - 1) / of;
    } else if (runs && begun) {
      runs = false;
      said.textContent = now.found ? "Done. Everything is as it was." : "Stopped. Everything is as it was.";
      show(now.found ?? "");
    }
    tick();
  };
  const tick = () => {
    clearTimeout(timer);
    if (runs || shows) timer = setTimeout(look, EVERY);
  };

  go.onclick = async () => {
    if (runs) {
      runs = false;
      wish("measure-stop");
      said.textContent = "Stopped. Everything is as it was.";
      return show("");
    }
    [runs, begun] = [true, false];
    open.hidden = false;
    said.textContent = "This takes about half a minute.";
    bar.value = 0;
    show("");
    const page = await about();
    if (!runs) return;
    wish("measure", page);
    tick();
  };
  live.onclick = () => {
    shows = !shows;
    live.setAttribute("aria-pressed", shows);
    line.hidden = !shows;
    line.textContent = "";
    wish("times", shows ? "yes" : "");
    tick();
  };
  copy.onclick = async () => {
    const done = await copied(box.value);
    box.focus();
    box.select();
    said.textContent = done ? "Copied. Paste it wherever you like." : "This page may not copy by itself. The text is selected: copy it by hand.";
  };
  shut.onclick = () => {
    open.hidden = true;
    go.focus();
  };
}
