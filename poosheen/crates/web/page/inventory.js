import { el, svg } from "./dial.js";
import { itemIcon } from "./item-icon.js";
import { fieldbook } from "./fieldbook.js";
import { tell } from "./late.js";

const $ = (id) => document.getElementById(id);
const categories = {
  All: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  Gear: "M4 20l5-5m-4-3 7 7M8 14l9-10 4-1-1 5-10 8",
  Food: "M12 9c-9-6-12 5-5 12q2 1 5-1 3 2 5 1C24 14 21 3 12 9Zm0 0-2-6m3 3q0-4 6-4-1 4-6 4Z",
  Materials: "M3 9l5-6h8l5 6-9 12zM3 9h18M12 3 8 9l4 12 4-12z",
  Quest: "M5 21V4m0 1c5-5 9 4 15-1v10c-6 5-10-4-15 1",
  Other: "M3 7l9-4 9 4v10l-9 4-9-4zM3 7l9 4 9-4m-9 4v10M8 5l9 4",
  Favorites: "M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1z",
};
const names = Object.keys(categories);
const mark = (category) => svg(categories[category]);
const matches = (item, tab) => tab === "All" || tab === item.category
  || (tab === "Quest" && item.quests.length) || (tab === "Favorites" && item.favorite);

export function inventory(wish, journal) {
  const dialog = $("inventory");
  const tabs = $("bag-tabs");
  const grid = $("bag-grid");
  const info = $("bag-info");
  const description = $("bag-description");
  const equip = $("bag-equip");
  const favorite = $("bag-favorite");
  const help = dialog.querySelector(".bag-help");
  let made, bag, preview, selected;
  let tab = "All";
  let shown = [];

  const book = $("bag-book");
  const layout = $("bag-layout");
  const pageSize = 12;
  let unlocked = false, bound = false;
  let page = 0, pages = 0, guide, state;
  try { bound = localStorage.getItem("bag-layout") === "book"; } catch {}

  function read(action = "bag") {
    const raw = journal(action, -1, 2);
    if (!raw) {
      if (dialog.open) dialog.close();
      tell("The world is still being made.");
      return false;
    }
    bag = JSON.parse(raw).inventory;
    return true;
  }
  function open(id) {
    if (!read()) return;
    // The journal can show one missing item without adding anything to the player's bag.
    preview = id;
    state = { selectedId: id };
    unlocked = false;
    page = 0;
    // Don't also equip the item with the press that opened the preview.
    if (id) before = controller()?.buttons.map((b) => b.pressed) ?? [];
    tab = "All";
    $("bag-coins").value = bag.coins.toLocaleString();
    if (!dialog.open) {
      dialog.showModal();
      wish("behind", "yes");
    }
    draw(id);
    focusItem();
  }
  function update(s) {
    if (made === s.made) return;
    made = s.made;
    $("bag").disabled = !made;
    if (dialog.open) dialog.close();
  }
  function change(action, itemId) {
    if (guide) {
      if (!itemId) guide.action(action);
      else if (read(action + ":" + itemId)) draw(itemId);
      return;
    }
    if (!selected?.count || (action === "equip" && !selected.slot)) return;
    const id = selected.id;
    const focus = document.activeElement;
    if (!read(action + ":" + id)) return;
    draw(id);
    if ((focus === favorite || focus === equip) && !focus.hidden) return;
    focusItem();
  }

  function controls(pad) {
    const keys = pad ? ["D-pad", "LB / RB", "X", "A", "B"] : ["← ↑ ↓ →", "Q / E", "F", "Enter", "Esc"];
    const actions = ["Select", "Category", "Favorite", "Equip", "Close"];
    help.replaceChildren(...actions.map((a, i) => el("span", {}, el("kbd", {}, keys[i]), a)));
    dialog.classList.toggle("gamepad", pad);
  }
  controls(false);
  function details() {
    info.scrollTop = 0;
    const item = selected;
    equip.hidden = !item?.count || !item.slot;
    favorite.hidden = !item?.count;
    if (!item) {
      const empty = tab === "Favorites" ? "Choose an item and mark it as a favorite to keep it here."
        : tab === "All" ? "Items you collect on quests will appear here." : "Nothing in this category yet.";
      description.replaceChildren(el("div", { className: "bag-art" }, mark(tab)), el("h3", {}, tab), el("p", {}, empty));
      return;
    }
    if (item.found === false) {
      description.replaceChildren(
        el("div", { className: "bag-art locked" }, itemIcon(item.id, 128)),
        el("div", { className: "bag-caption" },
          el("small", {}, mark(item.category), item.category),
          el("h3", {}, "Undiscovered")),
        el("p", {}, "Collect this item to reveal its name and story."));
      return;
    }
    const label = item.count ? `×${item.count} in bag` : unlocked ? "Collected" : "Not in bag";
    const caption = el("div", { className: "bag-caption" },
      el("small", {}, mark(item.category), item.category, item.slot ? " · " + item.slot : ""),
      el("h3", {}, item.name),
      el("b", { className: item.count || unlocked ? "" : "missing" }, label, item.equipped ? "  ·  Equipped" : ""));
    const unseen = !item.count && bag.collection.some((e) => e.id === item.id && !e.found);
    const parts = [el("div", { className: unseen ? "bag-art locked" : "bag-art" }, itemIcon(item.id, 128)), caption];
    if (item.about) parts.push(el("p", {}, item.about));
    if (item.quests.length) {
      parts.push(el("div", { className: "bag-needed" }, el("small", {}, mark("Quest"), "Needed for"),
        ...item.quests.map((q) => el("div", {}, q))));
    }
    description.replaceChildren(...parts);
    equip.textContent = item.equipped ? "Unequip" : "Equip";
    favorite.setAttribute("aria-pressed", item.favorite);
    favorite.replaceChildren(mark("Favorites"), item.favorite ? "Favorited" : "Favorite");
  }

  function select(item) {
    selected = item;
    for (const [i, slot] of Array.from(grid.querySelectorAll("button")).entries()) {
      slot.tabIndex = shown[i] === item ? 0 : -1;
      slot.setAttribute("aria-pressed", shown[i] === item);
    }
    details();
  }
  function focusItem() {
    if (guide) return guide.focus();
    const focus = grid.querySelector("button[tabindex='0']") ?? tabs.querySelector("[aria-selected=true]");
    focus.focus({ preventScroll: true });
    focus.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function slot(item) {
    if (item.found === false) {
      const tile = el("button", { className: "bag-slot locked", onclick: () => select(item) },
        itemIcon(item.id, 64), el("span", {}, "???"));
      tile.setAttribute("aria-label", "Undiscovered " + item.category.toLowerCase());
      return tile;
    }
    const tile = el("button", { className: "bag-slot", title: item.name, onclick: () => select(item) },
      itemIcon(item.id, 64), el("span", {}, item.name));
    const label = [item.name, item.count ? item.count + " in bag" : "Not in bag"];
    if (!item.count && !unlocked) tile.classList.add("wanted");
    if (item.count > 1) tile.append(el("b", {}, "×" + item.count));
    if (item.favorite) {
      tile.append(el("i", { className: "star" }, mark("Favorites")));
      label.push("Favorite");
    }
    if (item.quests.length) {
      tile.append(el("i", { className: "flag" }, mark("Quest")));
      label.push("Needed for " + item.quests.join(", "));
    }
    if (item.equipped) {
      tile.append(el("i", { className: "worn" }, svg("M4 13l5 5L20 6")));
      label.push("Equipped");
    }
    tile.setAttribute("aria-label", label.join(", "));
    return tile;
  }
  const filters = () => unlocked ? names.filter((n) => n !== "Quest" && n !== "Favorites") : names;
  function draw(id) {
    layout.replaceChildren(bound ? mark("All") : svg("M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"), bound ? "Grid" : "Field guide");
    layout.setAttribute("aria-label", bound ? "Switch to grid" : "Switch to field guide");
    book.hidden = !bound;
    for (const part of [$("bag-sections"), tabs, dialog.querySelector(".bag-body"), help]) part.hidden = bound;
    if (bound) {
      // Detach the other layout's canvases so they leave the thumbnail queue.
      grid.replaceChildren();
      description.replaceChildren();
      guide = fieldbook(book, bag, state, change);
      return;
    }
    guide = null;
    book.replaceChildren();
    book.onkeydown = null;
    $("bag-owned").setAttribute("aria-pressed", !unlocked);
    $("bag-unlocks").setAttribute("aria-pressed", unlocked);
    const found = bag.collection.filter((e) => e.found).length;
    $("bag-progress").textContent = found + " / " + bag.collection.length;
    const owned = bag.items.filter((item) => item.count > 0)
      .sort((a, b) => names.indexOf(a.category) - names.indexOf(b.category) || a.name.localeCompare(b.name));
    const carried = new Map(owned.map((item) => [item.id, item]));
    const all = unlocked ? bag.collection.map((entry) => ({
      quests: [], count: 0, ...carried.get(entry.id), ...entry,
    })) : owned;
    for (const b of tabs.children) {
      b.hidden = !filters().includes(b.dataset.tab);
      const on = b.dataset.tab === tab;
      b.setAttribute("aria-selected", on);
      b.tabIndex = on ? 0 : -1;
      b.lastChild.textContent = all.filter((item) => matches(item, b.dataset.tab)).length;
      if (on) grid.setAttribute("aria-labelledby", b.id);
    }
    const filtered = all.filter((item) => matches(item, tab));
    pages = Math.ceil(filtered.length / pageSize);
    const at = filtered.findIndex((item) => item.id === id);
    page = at >= 0 ? Math.floor(at / pageSize) : Math.max(0, Math.min(page, pages - 1));
    shown = filtered.slice(page * pageSize, (page + 1) * pageSize);
    $("bag-pager").hidden = pages <= 1;
    $("bag-page").textContent = (page + 1) + " / " + pages;
    $("bag-prev").disabled = page === 0;
    $("bag-next").disabled = page + 1 >= pages;
    const needed = preview && bag.items.find((item) => item.id === preview && !item.count);
    const tiles = shown.map(slot);
    while (tiles.length < pageSize) tiles.push(el("span", { className: "bag-space" }));
    grid.replaceChildren(...tiles);
    // A request can be inspected without putting an unowned item in the grid.
    select(!unlocked && needed && id === preview ? needed : shown.find((item) => item.id === id) ?? shown[0]);
    if (selected === needed && needed) grid.querySelector("button")?.setAttribute("tabindex", "0");
  }
  function category(name, enter = false) {
    page = 0;
    tab = name;
    draw();
    grid.scrollTop = 0;
    if (enter) focusItem();
    else tabs.querySelector("[aria-selected=true]").focus();
  }
  for (const name of names) {
    const b = el("button", { id: "bag-tab-" + name, onclick: () => category(name) },
      mark(name), el("span", {}, name), el("small"));
    b.dataset.tab = name;
    b.setAttribute("role", "tab");
    b.setAttribute("aria-label", name);
    b.setAttribute("aria-controls", "bag-grid");
    tabs.append(b);
  }
  function cycle(by, enter) {
    if (guide) return guide.page(by);
    const list = filters();
    category(list[(list.indexOf(tab) + list.length + by) % list.length], enter);
  }
  function turn(by) {
    if (page + by < 0 || page + by >= pages) return;
    page += by;
    draw();
    grid.scrollTop = 0;
    focusItem();
  }
  function section(collection) {
    const id = selected?.count || collection ? selected?.id : undefined;
    unlocked = collection;
    tab = "All";
    page = 0;
    draw(id);
    focusItem();
  }
  $("bag-prev").onclick = () => turn(-1);
  $("bag-next").onclick = () => turn(1);
  $("bag-owned").onclick = () => section(false);
  $("bag-unlocks").onclick = () => section(true);
  layout.onclick = () => {
    if (!guide) state = { selectedId: selected?.id, source: unlocked ? "guide" : undefined };
    else unlocked = state.source === "guide";
    bound = !bound;
    tab = "All";
    page = 0;
    try { localStorage.setItem("bag-layout", bound ? "book" : "grid"); } catch {}
    draw(state.selectedId);
    focusItem();
  };
  function move(x, y) {
    if (guide) return guide.move(x, y);
    if (!shown.length) return cycle(x || y);
    const cols = getComputedStyle(grid).gridTemplateColumns.split(" ").length;
    const pos = shown.indexOf(selected) + x + y * cols;
    if (pos >= shown.length && page + 1 < pages) return turn(1);
    if (pos < 0 && page > 0) return turn(-1);
    const next = Math.min(shown.length - 1, Math.max(0, pos));
    if (shown[next] !== selected) select(shown[next]);
    focusItem();
  }

  $("bag").onclick = () => open();
  $("bag-close").onclick = () => dialog.close();
  equip.onclick = () => change("equip");
  favorite.onclick = () => change("favorite");
  dialog.onclose = () => {
    if (!$("journal").open) wish("behind", "");
  };
  const canOpen = () => !$("bag").disabled && !$("bag").closest("[inert]") && !document.querySelector("dialog[open]");
  addEventListener("keydown", (e) => {
    if (!e.repeat && !e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === "i"
      && !e.target.closest("input,textarea,select,[contenteditable]") && canOpen()) {
      e.preventDefault();
      open();
    }
  });
  dialog.onpointerdown = () => { if (dialog.classList.contains("gamepad")) controls(false); };
  dialog.onkeydown = (e) => {
    e.stopPropagation();
    if (dialog.classList.contains("gamepad")) controls(false);
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = e.key.toLowerCase();
    const x = Number(key === "arrowright") - Number(key === "arrowleft");
    const y = Number(key === "arrowdown") - Number(key === "arrowup");
    if (guide && key !== "i") return;
    if (x || y) {
      if (tabs.contains(e.target) && x) cycle(x);
      else if (tabs.contains(e.target)) focusItem();
      else move(x, y);
    } else if (pages > 1 && (key === "pageup" || key === "pagedown")) turn(key === "pageup" ? -1 : 1);
    else if (key === "pageup" || key === "pagedown") info.scrollBy(0, info.clientHeight * (key === "pageup" ? -.8 : .8));
    else if (key === "e" || key === "q") cycle(key === "e" ? 1 : -1, true);
    else if (key === "f") { if (!e.repeat) change("favorite"); }
    else if (key === "i") { if (!e.repeat) dialog.close(); }
    else if (key === "enter" && grid.contains(e.target)) { if (!e.repeat) change("equip"); }
    else return;
    e.preventDefault();
  };

  let before = [], polling = false;
  function controller() {
    try { return [...navigator.getGamepads()].find((p) => p?.mapping === "standard"); }
    catch { return null; } // Controller access can be disabled for embedded pages.
  }
  function poll() {
    const pad = controller();
    if (!pad) {
      polling = false;
      before = [];
      return;
    }
    const now = pad.buttons.map((b) => b.pressed);
    const down = (i) => now[i] && !before[i];
    if (dialog.open) {
      if (now.some(Boolean) && !dialog.classList.contains("gamepad")) controls(true);
      const x = Number(down(15)) - Number(down(14));
      const y = Number(down(13)) - Number(down(12));
      if (down(1) || down(9)) dialog.close();
      else if (down(8)) layout.click();
      else if (down(3) && !guide) section(!unlocked);
      else if (down(4) || down(5)) cycle(down(4) ? -1 : 1, true);
      else if (x || y) move(x, y);
      else if (down(0)) change("equip");
      else if (down(2)) change("favorite");
      else if (Math.abs(pad.axes?.[3]) > .3) {
        const notes = guide ? book.querySelector(".fb-notes") : info;
        notes.scrollBy(0, pad.axes[3] * 8);
      }
    } else if (down(9) && canOpen()) open();
    before = now;
    requestAnimationFrame(poll);
  }
  function connect() {
    if (!polling) {
      polling = true;
      requestAnimationFrame(poll);
    }
  }
  addEventListener("gamepadconnected", connect);
  if (navigator.getGamepads) connect();
  return { open, update };
}
