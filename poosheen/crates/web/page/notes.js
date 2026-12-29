// Notes: tap what looks odd, say what is wrong with it, and copy all of it as text. What a thing is and how it was made
// is the program's to say (notes.rs); here is only what somebody thinks of it.
import { copied, el, svg } from "./dial.js";

const $ = (id) => document.getElementById(id);
const KEPT = "poosheen.notes.1";
const TAGS = ["Wrong place", "Looks wrong", "Too many", "Too few", "Doesn't work", "Like this"];
// Which build this is, where its folder says so.
const BUILD = /\/v-(\w+)\//.exec(import.meta.url)?.[1] ?? "";

/// `shut` shuts the sheet, which would lie over the panel. Answers with what draws it.
export function notes(wish, canvas, shut) {
  const panel = $("noting");
  const area = $("note-area");
  const frame = area.firstChild;
  let all = [];
  try { all = JSON.parse(localStorage.getItem(KEPT)) ?? []; } catch { /* Then it begins with none. */ }
  if (!Array.isArray(all)) all = [];
  const keep = () => {
    try { localStorage.setItem(KEPT, JSON.stringify(all)); } catch { /* Full or forbidden: then they last as long as the page. */ }
  };
  const text = () => {
    const head = `poosheen notes${BUILD && ` (build ${BUILD})`}\n`;
    return head + all.map((n, i) => {
      const says = [...n.tags, ...(n.words ? [JSON.stringify(n.words)] : [])].join(", ");
      return `\nnote ${i + 1}: ${says || "no words"}\n${n.text}`;
    }).join("");
  };

  const button = (words, does, more = {}) => el("button", { type: "button", textContent: words, onclick: does, ...more });
  const cross = (label, does) => {
    const b = el("button", { type: "button", className: "icon", title: label, onclick: does }, svg("M6 6l12 12M18 6L6 18"));
    b.setAttribute("aria-label", label);
    return b;
  };
  const toggle = (on) => $("notes").setAttribute("aria-pressed", on);

  let tags = [];
  let asked = "";
  const picks = el("ul");
  const tagRow = el("div", { className: "tags" });
  const words = el("textarea", { rows: 2, placeholder: "Anything to add?" });
  words.setAttribute("aria-label", "Note");
  const hint = el("p", { className: "quiet" });
  hint.setAttribute("role", "status");
  const mark = button("Mark an area", () => marking(area.hidden));
  const save = button("Save note", () => {
    asked = `${Date.now()}`;
    wish("note-take", asked);
  }, { className: "main" });
  const list = el("ol");
  const box = el("textarea", { rows: 5, readOnly: true, hidden: true });
  box.setAttribute("aria-label", "All notes as text");
  const send = button("Copy for Claude", async () => {
    box.value = text();
    box.hidden = false;
    const done = await copied(box.value);
    box.focus();
    box.select();
    // What is said at the top may be out of sight.
    send.textContent = done ? "Copied" : "Copy it by hand";
    setTimeout(() => { send.textContent = "Copy for Claude"; }, 2500);
    say(done ? "Copied. Paste it into the chat." : "This page may not copy by itself. The text is selected: copy it by hand.");
  }, { className: "main" });
  const clear = button("Delete all", () => {
    // Asked twice, as nothing brings them back.
    if (clear.textContent === "Delete all") {
      clear.textContent = "Really delete all?";
      return;
    }
    all = [];
    keep();
    drawList();
  });
  const saved = el("div", { className: "saved" }, el("h3", { textContent: "Saved" }), list, el("div", { className: "hands" }, send, clear), box);
  panel.append(
    el("div", { className: "top" }, el("h2", { textContent: "Notes" }), cross("Close", () => $("notes").click())),
    hint, picks, tagRow, words, el("div", { className: "hands" }, save, mark), saved,
  );
  const HINT = "Tap what looks wrong. Tap it again to let go.";
  const say = (what) => { hint.textContent = what; };

  const drawTags = () => tagRow.replaceChildren(...TAGS.map((t) => {
    const b = button(t, () => {
      tags = tags.includes(t) ? tags.filter((o) => o !== t) : [...tags, t];
      b.setAttribute("aria-pressed", tags.includes(t));
    });
    b.setAttribute("aria-pressed", tags.includes(t));
    return b;
  }));
  const drawList = () => {
    saved.hidden = !all.length;
    clear.textContent = "Delete all";
    box.hidden = true;
    list.replaceChildren(...all.map((n) => {
      const line = [n.names.join(", "), ...n.tags].join(" · ");
      const see = el("button", { type: "button", title: "Go there", onclick: () => wish("note-see", n.text) }, line);
      if (n.words) see.append(el("small", { textContent: n.words }));
      return el("li", {}, see, cross("Delete this note", () => {
        all = all.filter((o) => o !== n);
        keep();
        drawList();
      }));
    }));
  };

  // An area is drawn with one finger or the mouse, over the picture, which must not move meanwhile.
  let from = null;
  let to = null;
  const marking = (on) => {
    area.hidden = !on;
    frame.hidden = true;
    from = null;
    mark.setAttribute("aria-pressed", on);
    say(on ? "Drag over the picture." : HINT);
  };
  const draw = () => {
    const [x, y] = [0, 1].map((i) => Math.min(from[i], to[i]));
    Object.assign(frame.style, { left: `${x}px`, top: `${y}px`, width: `${Math.abs(to[0] - from[0])}px`, height: `${Math.abs(to[1] - from[1])}px` });
    frame.hidden = false;
  };
  area.onpointerdown = (e) => {
    if (from) return;
    from = to = [e.clientX, e.clientY];
    area.setPointerCapture(e.pointerId);
    draw();
  };
  area.onpointermove = (e) => {
    if (!from) return;
    to = [e.clientX, e.clientY];
    draw();
  };
  area.onpointercancel = () => marking(false);
  area.onpointerup = () => {
    if (!from) return;
    const by = canvas.width / canvas.clientWidth;
    wish("note-box", [...from, ...to].map((v) => v * by).join());
    marking(false);
  };

  $("notes").onclick = () => {
    const on = panel.hidden;
    wish("note", on ? "yes" : "");
    if (on) shut();
    else canvas.focus();
  };

  let drawn = "";
  // What was picked last, by name.
  let before = [];
  drawTags();
  drawList();
  say(HINT);
  return (s) => {
    const now = s.noting !== null;
    toggle(now);
    if (panel.hidden === now) {
      panel.hidden = !now;
      document.body.classList.toggle("noting", now);
      marking(false);
    }
    if (!now) return;
    // It comes once, with the name that this one was asked for with.
    if (asked && s.noted?.[0] === asked) {
      asked = "";
      all.push({ tags, words: words.value.trim(), names: before, text: s.noted[1] });
      keep();
      tags = [];
      words.value = "";
      drawTags();
      drawList();
      say(`Saved as note ${all.length}.`);
    }
    save.disabled = !s.noting.length;
    mark.disabled = s.map;
    const key = JSON.stringify(s.noting);
    if (key === drawn) return;
    drawn = key;
    if (s.noting.length) before = s.noting.map((p) => p.name || p.entry);
    picks.replaceChildren(...s.noting.map((p, i) => {
      const all = button("All like it", () => wish("note-alike", i), { hidden: !p.entry });
      all.setAttribute("aria-pressed", p.alike);
      return el("li", {}, el("span", {}, p.name || p.entry), all, cross(`Let go of ${p.name}`, () => wish("note-drop", i)));
    }));
  };
}

