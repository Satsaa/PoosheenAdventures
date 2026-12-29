// The panel beside the atlas: which page, how large, and what is known of the picture somebody tapped. The pages
// themselves are drawn by the program (sheets.rs).
import { el, svg } from "./dial.js";

const $ = (id) => document.getElementById(id);

/// `shut` shuts the sheet, which would lie over the panel. Answers with what draws it.
export function atlas(wish, canvas, shut) {
  const panel = $("sheets");
  const icon = (label, lines, does) => {
    const b = el("button", { type: "button", className: "icon", title: label, onclick: does }, svg(lines));
    b.setAttribute("aria-label", label);
    return b;
  };
  const pages = el("div", { className: "pages" });
  pages.setAttribute("role", "group");
  pages.setAttribute("aria-label", "Pages");
  const zoom = el("output");
  const fit = el("button", { type: "button", textContent: "Fit", onclick: () => wish("sheet-fit") });
  const layer = el("select", { onchange: () => wish("sheet-layer", layer.value) });
  layer.setAttribute("aria-label", "What to show");
  const says = el("p", { className: "quiet" });
  const name = el("b");
  const facts = el("p", { className: "quiet" });
  const picked = el("div", { className: "picked" }, el("div", {}, name, facts), icon("Let go of it", "M6 6l12 12M18 6L6 18", () => wish("sheet-let-go")));
  const top = el("div", { className: "top" }, el("h2", { textContent: "Pictures on the card" }), icon("Close", "M6 6l12 12M18 6L6 18", () => {
    wish("set", "debug=off");
    canvas.focus();
  }));
  panel.append(top, pages, el("div", { className: "hands" },
    icon("Smaller", "M5 12h14", () => wish("sheet-zoom", -1)), zoom, icon("Larger", "M5 12h14M12 5v14", () => wish("sheet-zoom", 1)), fit, layer), says, picked);

  // What is left of the picture beside the panel and below the header. Told again whenever that changes.
  let under = "";
  const measure = () => {
    if (panel.hidden) return;
    const [r, head] = [panel, document.querySelector("header")].map((e) => e.getBoundingClientRect());
    const by = canvas.width / canvas.clientWidth;
    const beside = r.width < innerWidth * 0.6;
    const now = [0, head.bottom + 8, beside ? innerWidth - r.left + 8 : 8, beside ? 8 : innerHeight - r.top + 8]
      .map((v, i) => Math.round((i || beside ? v : 8) * by)).join();
    if (now === under) return;
    under = now;
    wish("sheet-under", now);
  };
  new ResizeObserver(measure).observe(panel);

  let drawn = "";
  let lists = "";
  return (s) => {
    const a = s.sheets;
    if (panel.hidden === Boolean(a)) {
      panel.hidden = !a;
      document.body.classList.toggle("sheets", Boolean(a));
      under = "";
      if (a) {
        shut();
        if (s.noting !== null) wish("note", "");
      }
    }
    if (!a) return;
    measure();
    const now = JSON.stringify(a);
    if (now === drawn) return;
    drawn = now;
    const key = JSON.stringify([a.page, a.full]);
    if (key !== lists) {
      lists = key;
      const held = [...pages.children].indexOf(document.activeElement);
      const at = pages.scrollLeft;
      const one = (words, more, page) => {
        const b = el("button", { type: "button", onclick: () => wish("sheet-page", page ?? "") }, words, el("small", { textContent: more }));
        b.setAttribute("aria-pressed", a.page === page);
        return b;
      };
      pages.replaceChildren(one("All", `${a.full.length} ${a.full.length === 1 ? "page" : "pages"}`, null), ...a.full.map((f, i) => one(`${i + 1}`, `${f}%`, i)));
      pages.scrollLeft = at;
      pages.children[held]?.focus();
    }
    if (!layer.children.length) layer.append(...a.layers.map(([n], i) => el("option", { value: i, textContent: n })));
    layer.value = a.layer;
    zoom.textContent = `${a.zoom}%`;
    fit.setAttribute("aria-pressed", a.fits);
    says.textContent = `${a.layers[a.layer][1]} ${a.pictures} pictures. Tap one to see what it is.`;
    picked.hidden = !a.picked;
    name.textContent = a.picked?.name ?? "";
    facts.textContent = (a.picked?.facts ?? []).map(([what, that]) => `${what}: ${that}`).join(" · ");
  };
}
