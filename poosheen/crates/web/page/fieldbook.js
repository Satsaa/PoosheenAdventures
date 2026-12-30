import { el, svg } from "./dial.js";
import { itemIcon } from "./item-icon.js";

const pageSize = 12;
const number = (i) => String(i + 1).padStart(3, "0");
const star = () => svg("M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1z");
const flag = () => svg("M5 21V4m0 1c5-5 9 4 15-1v10c-6 5-10-4-15 1");
const node = (className, ...children) => el("div", { className }, ...children);
const button = (label, onclick, ...children) => {
  const b = el("button", { title: label, onclick }, ...children);
  b.setAttribute("aria-label", label);
  return b;
};

// The pack shows present quantities. The facing page keeps each discovery in a
// fixed position, even after the last copy has been given away.
export function fieldbook(root, bag, state, onAction) {
  const entries = bag.collection;
  const pack = bag.items.filter((item) => item.count > 0);
  const items = new Map(bag.items.map((item) => [item.id, item]));
  const total = Math.ceil(entries.length / pageSize);
  const found = entries.filter((entry) => entry.found).length;
  const focusBefore = root.contains(document.activeElement);
  const command = document.activeElement?.dataset.command;
  const scroll = root.querySelector(".fb-list")?.scrollTop ?? 0;
  const carried = node("fb-list");
  const plates = node("fb-plates");
  const details = el("article", { className: "fb-notes", tabIndex: 0 });
  details.setAttribute("aria-live", "polite");
  const leaf = el("span");
  const previous = button("Previous page", () => page(-1), svg("M15 5l-7 7 7 7"));
  const next = button("Next page", () => page(1), svg("M9 5l7 7-7 7"));
  const progress = el("progress", { value: found, max: entries.length || 1 });
  progress.setAttribute("aria-label", "Discovered");
  const left = node("fb-pack",
    node("fb-heading", el("h3", {}, "In your bag"), el("span", {}, String(pack.length))),
    carried);
  const right = node("fb-leaf",
    node("fb-heading", el("h3", {}, "Field guide"), el("span", {}, found + " / " + entries.length + " found")),
    progress, plates, node("fb-pager", previous, leaf, next), details);
  root.classList.add("fieldbook");
  root.replaceChildren(left, right);

  let currentPage = -1;
  function showPage(index) {
    if (index === currentPage) return;
    currentPage = index;
    const start = index * pageSize;
    plates.replaceChildren(...entries.slice(start, start + pageSize).map((entry, i) => {
      const n = number(start + i);
      const b = button(n + " · " + (entry.found ? entry.name : "Undiscovered"),
        () => select(entry.id, "guide"), itemIcon(entry.id, 48), el("small", {}, n));
      b.classList.toggle("fb-locked", !entry.found);
      return b;
    }));
    previous.disabled = !index;
    next.disabled = index + 1 >= total;
    leaf.textContent = total ? "Page " + (index + 1) + " of " + total : "No entries";
  }
  for (const item of pack) {
    const label = [item.name, item.count + " in bag"];
    const row = button("", () => select(item.id, "pack"), itemIcon(item.id, 36), el("span", {}, item.name));
    if (item.quests.length) {
      row.append(flag());
      label.push("Quest item");
    }
    if (item.favorite) {
      row.append(star());
      label.push("Favorite");
    }
    if (item.equipped) {
      row.append(svg("M4 13l5 5L20 6"));
      label.push("Equipped");
    }
    row.append(el("b", {}, "×" + item.count));
    row.title = label.join(", ");
    row.setAttribute("aria-label", row.title);
    carried.append(row);
  }
  if (!pack.length) carried.append(el("p", {}, "Your bag is empty."));

  function describe(index) {
    const entry = entries[index];
    const held = items.get(state.selectedId);
    // Inspecting a request from the journal does not unlock its plate.
    const locked = entry && !entry.found && state.source !== "request";
    const item = locked ? entry : held ?? entry;
    if (!item) return;
    const name = locked ? "Undiscovered" : item.name;
    const status = locked ? "Collect this item to reveal its entry."
      : item.count ? "×" + item.count + " in bag" + (item.equipped ? " · Equipped" : "") : "Not in bag";
    const caption = node("fb-caption",
      el("small", {}, index >= 0 ? "No. " + number(index) : "Quest item",
        locked ? "" : "  /  " + item.category + (item.slot ? " · " + item.slot : "")),
      el("h4", {}, name), el("b", {}, status));
    const picture = node("fb-print", itemIcon(item.id, 100));
    picture.classList.toggle("fb-locked", Boolean(entry && !entry.found));
    details.replaceChildren(picture, caption);
    if (!locked && item.about) details.append(el("p", {}, item.about));
    if (!locked && held?.quests.length) {
      details.append(node("fb-request", flag(), held.quests.join(" · ")));
    }
    if (held?.count && !locked) {
      const commands = node("fb-commands");
      if (held.slot) {
        const label = held.equipped ? "Unequip" : "Equip";
        const b = button(label, () => action("equip"), label);
        b.dataset.command = "equip";
        commands.append(b);
      }
      const favorite = button("Favorite", () => action("favorite"), star(), held.favorite ? "Favorited" : "Favorite");
      favorite.dataset.command = "favorite";
      favorite.setAttribute("aria-pressed", held.favorite);
      commands.append(favorite);
      details.append(commands);
    }
    details.scrollTop = 0;
  }
  function select(id, source) {
    const index = entries.findIndex((entry) => entry.id === id);
    state.selectedId = id;
    state.source = source;
    showPage(Math.max(0, Math.floor(index / pageSize)));
    for (const [group, at] of [[carried, pack.findIndex((item) => item.id === id)], [plates, index % pageSize]]) {
      for (const [i, b] of [...group.querySelectorAll("button")].entries()) {
        b.tabIndex = i === Math.max(0, at) ? 0 : -1;
        b.setAttribute("aria-pressed", i === at);
      }
    }
    describe(index);
  }
  function focus() {
    const group = state.source === "pack" ? carried : plates;
    const b = group.querySelector("button[tabindex='0']") ?? details;
    b.focus({ preventScroll: true });
    b.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function page(delta) {
    const index = currentPage + delta;
    if (index < 0 || index >= total) return;
    select(entries[index * pageSize].id, "guide");
    focus();
  }
  function move(x, y) {
    const packed = pack.findIndex((item) => item.id === state.selectedId);
    const at = entries.findIndex((entry) => entry.id === state.selectedId);
    const cols = getComputedStyle(plates).gridTemplateColumns.split(" ").length;
    if (state.source === "pack") {
      const across = getComputedStyle(carried).gridTemplateColumns.split(" ").length;
      const i = packed + x + y * across;
      const rightEdge = x > 0 && (i % across === 0 || !pack[i]);
      if ((rightEdge || (y > 0 && !pack[i])) && entries.length) {
        select(entries[Math.max(0, at)].id, "guide");
      } else if (pack[i]) select(pack[i].id, "pack");
    } else if (x < 0 && at % cols === 0 && pack.length) {
      select(pack[Math.max(0, packed)].id, "pack");
    } else {
      const entry = entries[at + x + y * cols];
      if (entry) select(entry.id, "guide");
    }
    focus();
  }
  function action(verb) {
    const item = items.get(state.selectedId);
    if (item?.count && (verb === "favorite" || (verb === "equip" && item.slot))) onAction(verb, item.id);
  }
  root.onkeydown = (e) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const key = e.key.toLowerCase();
    const x = Number(key === "arrowright") - Number(key === "arrowleft");
    const y = Number(key === "arrowdown") - Number(key === "arrowup");
    if (details === e.target && y) {
      e.stopPropagation();
      return;
    }
    if (x || y) {
      if (carried.contains(e.target) && state.source !== "pack") {
        const row = pack[[...carried.children].indexOf(e.target)];
        if (row) select(row.id, "pack");
      } else if (plates.contains(e.target)) state.source = "guide";
      move(x, y);
    } else if (key === "q" || key === "pageup") page(-1);
    else if (key === "e" || key === "pagedown") page(1);
    else if (key === "f") { if (!e.repeat) action("favorite"); }
    else if (key === "enter" && (plates.contains(e.target) || carried.contains(e.target))) {
      if (!e.repeat) {
        if (e.target.getAttribute("aria-pressed") === "true") action("equip");
        else e.target.click();
      }
    } else return;
    e.stopPropagation();
    e.preventDefault();
  };

  const seeded = items.get(state.selectedId);
  const initial = seeded ?? entries.find((entry) => entry.id === state.selectedId) ?? pack[0] ?? entries[0];
  select(initial?.id, state.source ?? (initial?.count ? "pack" : seeded ? "request" : "guide"));
  carried.scrollTop = scroll;
  if (focusBefore) {
    const button = command && details.querySelector("[data-command=" + command + "]");
    if (button) button.focus();
    else focus();
  }
  return { focus, move, page, action };
}
