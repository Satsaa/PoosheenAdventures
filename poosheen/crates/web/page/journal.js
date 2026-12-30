// The story supplies the available replies and all progress. The page only keeps reading position and preferences.
import { el, svg } from "./dial.js";
import { itemIcon } from "./item-icon.js";
import { ink, plain } from "./ink.js";
import { tell } from "./late.js";

const $ = (id) => document.getElementById(id);
const button = (label, onclick, className = "") => el("button", { type: "button", className, onclick }, label);
const pressed = (b, on) => b.setAttribute("aria-pressed", on);
const quiet = (line) => el("p", { className: "quiet" }, line);
const day = (t) => Math.floor(t / 24);
const clock = (t) => {
  const m = Math.min(1439, Math.floor((t % 24) * 60 + 0.00001));
  return [Math.floor(m / 60), m % 60].map((n) => String(n).padStart(2, "0")).join(":");
};
const KEPT = "poosheen.handholding.1";

function pages(line) {
  const parts = [];
  let start = 0, end = 0;
  for (const sentence of line.match(/.+?(?:[.!?](?= +)|$)/gs) ?? []) {
    if (end > start && end - start + sentence.length > 230) {
      parts.push([start, end]);
      start = end;
    }
    if (start === end) start += sentence.length - sentence.trimStart().length;
    end += sentence.length;
  }
  parts.push([start, end]);
  return parts;
}

// Checkmarks report observations. Only the corresponding simulated action can change them.
function task(o, visit) {
  const finished = o.done >= o.total;
  const row = el("span", { className: finished ? "task finished" : "task" });
  if (o.total === 1) {
    const box = el("span", { className: "check" });
    box.setAttribute("role", "img");
    box.setAttribute("aria-label", finished ? "Done" : "To do");
    if (finished) box.append(svg("M4 13l5 5L20 6"));
    row.append(box);
  }
  const words = el("span", {}, ink(o.label));
  if (o.total > 1) words.append(el("strong", {}, ` [${o.done}/${o.total}]`));
  if (o.optional) words.append(el("em", {}, "Optional"));
  if (plain(o.clue)) words.append(el("small", {}, ink(o.clue)));
  if (o.visit || plain(o.location)) {
    const pin = svg("M12 21C6 14 5 13 5 10a7 7 0 1 1 14 0c0 3-1 4-7 11ZM12 8a2 2 0 1 1 0 4 2 2 0 1 1 0-4");
    const where = o.visit ? button(pin, () => visit(o.visit), "bearing") : el("small", { className: "bearing" }, pin);
    if (o.visit) where.append(plain(o.location) ? "View · " : "View in world");
    where.append(ink(o.location));
    words.append(where);
  }
  row.append(words);
  return row;
}

export function quests(wish, journal, openInventory) {
  const dialog = $("journal");
  const errands = $("errands");
  const people = $("villagers");
  const search = $("find-person");
  const talk = $("conversation");
  const guidance = $("guidance");
  const time = $("sim-time");
  const reset = $("confirm-reset");
  const wide = matchMedia("(min-width: 760px)");
  // Do not let a second tap choose a reply that just appeared in the same spot.
  let last;
  dialog.addEventListener("click", (e) => {
    if (!e.detail || !e.target.closest(".replies button, .entry, button.bearing")) return;
    if (last && e.timeStamp - last.timeStamp < 350 && Math.hypot(last.clientX - e.clientX, last.clientY - e.clientY) < 20) {
      e.stopPropagation();
    } else last = e;
  }, true);
  try {
    const saved = localStorage.getItem(KEPT);
    if (/^[0-3]$/.test(saved)) guidance.value = saved;
  } catch { /* The preference then lasts as long as the page. */ }
  let made, picked, snapshot;
  let section = "quests";
  let origin = "";
  let page = 0;
  let reading = false;

  function layout() {
    dialog.dataset.view = snapshot.turn ? "talk" : section;
    $("journal-back").hidden = !snapshot.turn;
    pressed($("quest-list"), section === "quests");
    pressed($("people-list"), section === "people");
  }
  function select(where) {
    section = where;
    layout();
  }
  $("quest-list").onclick = () => select("quests");
  $("people-list").onclick = () => select("people");

  function drawPeople() {
    const keyword = search.value.trim().toLowerCase();
    const matches = snapshot.people.filter((p) => `${p.name} ${p.calling}`.toLowerCase().includes(keyword));
    const givers = new Set(snapshot.quests.map((q) => q.giver));
    const list = people.lastElementChild;
    list.replaceChildren();
    for (const [group, label] of [[false, "Neighbours"], [true, "Quest givers"]]) {
      const voices = matches.filter((p) => givers.has(p.id) === group);
      if (!voices.length) continue;
      list.append(el("h3", {}, label));
      for (const p of voices) {
        const key = `speak:${p.id}`;
        const b = button(el("b", {}, p.name), () => choose("people", key), "entry");
        b.dataset.key = key;
        if (p.calling) b.append(el("small", {}, p.calling));
        list.append(b);
      }
    }
    if (!matches.length) list.append(quiet(keyword ? "Nobody matches that search." : "Nobody is here to talk just now."));
  }
  search.oninput = () => { drawPeople(); people.scrollTop = 0; };

  function visit(spot) {
    wish("goto", spot.join(","));
    dialog.close();
    $("world").focus();
  }

  function questItems(entry, q) {
    if (!q.items.length) return;
    const items = el("div", { className: "quest-items" });
    for (const { id, status } of q.items) {
      const item = snapshot.inventory.items.find((i) => i.id === id);
      if (!item) continue;
      const b = button(itemIcon(id, 36), () => openInventory(id), "quest-item");
      b.append(el("span", {}, item.name, el("small", {}, status)));
      b.setAttribute("aria-haspopup", "dialog");
      b.title = "Inspect in inventory";
      items.append(b);
    }
    if (items.childElementCount) entry.append(items);
  }

  function drawQuests() {
    const names = new Map(snapshot.people.map((p) => [p.id, p.name]));
    const all = [];
    for (const [status, label] of [["active", "Active"], ["offer", "Offers"], ["done", "Completed"]]) {
      const entries = snapshot.quests.filter((q) => q.status === status);
      if (!entries.length && status !== "active") continue;
      all.push(el("h3", {}, label, el("span", {}, String(entries.length))));
      if (!entries.length) all.push(quiet(snapshot.quests.some((q) => q.status === "offer")
        ? "Talk to someone below to take on a quest." : "No active quests. Try talking to a neighbour or changing the hour."));
      for (const q of entries) {
        const key = `quest:${q.id}`;
        const b = button(el("b", {}, ink(q.title)), () => choose("quests", key), "entry");
        const entry = el("div", { className: "quest" }, b);
        b.dataset.key = key;
        if (snapshot.turn?.quest === q.id) b.setAttribute("aria-current", "true");
        if (names.has(q.giver)) b.append(el("small", {}, names.get(q.giver)));
        if (status === "active") {
          if (plain(q.note)) b.append(el("small", {}, ink(q.note)));
          for (const o of q.objectives) entry.append(task(o, visit));
          questItems(entry, q);
        }
        all.push(entry);
      }
    }
    errands.replaceChildren(...all);
  }

  function drawTurn() {
    const t = snapshot.turn;
    talk.replaceChildren();
    talk.scrollTop = 0;
    if (!t) return;
    if (reading && t.history.length) {
      talk.append(button("Back to conversation", back, "link"));
      for (const h of t.history) {
        const when = `Day ${day(h.time) + 1} · ${clock(h.time)}`;
        talk.append(el("h4", {}, h.speaker, el("small", {}, when)), el("p", {}, ink(h.line)));
      }
      return;
    }
    const q = snapshot.quests.find((q) => q.id === t.quest);
    const p = snapshot.people.find((p) => p.id === t.person && p.name === t.speaker);
    if (q) talk.append(el("h3", {}, ink(q.title)));
    const steps = q && q.status !== "offer" && (plain(q.note) || q.objectives.length);
    // The journal itself sometimes supplies the current objective as the whole turn.
    const text = plain(t.line);
    const repeat = steps && (plain(q.note) === text || q.objectives.some((o) => plain(o.label) === text));
    const lines = pages(repeat ? "" : text);
    page = Math.min(page, lines.length - 1);
    if (!repeat) {
      const name = el("h4", {}, t.speaker);
      if (p?.calling) name.append(el("small", {}, p.calling));
      talk.append(name, el("p", { className: "line" }, ink(t.line, ...lines[page])));
    }
    const actions = el("div", { className: "replies actions" });
    const replies = el("div", { className: "replies" });
    const more = page + 1 < lines.length;
    if (more) {
      replies.append(button(`Read on · ${page + 1}/${lines.length}`, () => { page++; drawTurn(); talk.focus(); }, "primary"));
    }
    for (const r of t.replies) {
      if (more && r.kind !== "leave") continue;
      const b = button(ink(r.label), () => send(r.id));
      if (r.kind === "perform") b.prepend("Simulate · ");
      b.dataset.kind = r.kind;
      const simulation = ["perform", "optional", "retry"].includes(r.kind);
      if (r.kind === "optional") b.prepend("Simulate · ");
      (simulation ? actions : replies).append(b);
    }
    if (replies.childElementCount) talk.append(replies);
    if (steps && !more) {
      const notes = el("section", { className: "quest-notes" });
      notes.append(el("h3", {}, q.status === "done" ? "Completed" : "Next steps"));
      if (plain(q.note)) notes.append(el("p", { className: "note" }, ink(q.note)));
      for (const o of q.objectives) notes.append(task(o, visit));
      questItems(notes, q);
      if (actions.childElementCount) notes.append(actions);
      talk.append(notes);
    }
    if (t.history.length) talk.append(button("Conversation history", () => {
      reading = true;
      drawTurn();
      talk.focus();
    }, "link"));
  }

  // Freezing the time here leaves the world's clock alone. A fresh visit starts at the world's current hour.
  function send(action, at = snapshot.time) {
    const raw = journal(action, at, Number(guidance.value));
    if (!raw) {
      dialog.close();
      tell("The world is still being made.");
      return;
    }
    snapshot = JSON.parse(raw);
    if (action || !snapshot.turn) {
      page = 0;
      reading = false;
    }
    $("journal-message").textContent = snapshot.message;
    $("sim-day").textContent = `Day ${day(snapshot.time) + 1}`;
    $("earlier").disabled = day(snapshot.time) <= 0;
    time.value = clock(snapshot.time);
    drawQuests();
    drawTurn();
    layout();
    if (!snapshot.turn) drawPeople();
    if (!dialog.open) {
      dialog.showModal();
      wish("behind", "yes");
      listen(dialog, back, time, guidance);
    }
    if (!action) return;
    if (snapshot.turn) {
      talk.focus();
      const selected = errands.querySelector("[aria-current]");
      if (wide.matches && selected) selected.scrollIntoView({ block: "nearest" });
    } else {
      const list = section === "people" ? people : errands;
      (list.querySelector(`[data-key="${origin}"]`) ?? list.querySelector("button") ?? $("journal-close")).focus();
    }
  }
  function choose(where, key) {
    origin = key;
    section = where;
    send(key);
  }
  function open(person) {
    search.value = "";
    errands.scrollTop = people.scrollTop = 0;
    origin = person == null ? "" : `speak:${person}`;
    section = person == null ? "quests" : "people";
    send(person == null ? "back" : `speak:${person}`, -1);
  }
  function back() {
    if (!reset.hidden) return confirm(false);
    if (reading || page) {
      if (reading) reading = false;
      else page--;
      drawTurn();
      talk.focus();
    } else if (snapshot.turn) {
      const previous = snapshot.turn.replies.find((r) => r.kind === "back");
      send(previous?.id ?? "back");
    } else if (search.value && people.offsetWidth) {
      search.value = "";
      search.oninput();
      search.focus();
    } else dialog.close();
  }
  $("journal-back").onclick = back;
  $("journal-close").onclick = () => dialog.close();
  $("quests").onclick = () => open(null);
  $("talk-picked").onclick = () => open(picked);
  dialog.oncancel = (e) => { e.preventDefault(); back(); };
  dialog.onclose = () => {
    confirm(false);
    wish("behind", "");
  };
  guidance.onchange = () => {
    try { localStorage.setItem(KEPT, guidance.value); } catch { /* Storage is optional. */ }
    send("");
  };
  time.onchange = () => {
    if (time.validity.valid) send("", day(snapshot.time) * 24 + time.valueAsNumber / 3600000);
    else time.value = clock(snapshot.time);
  };
  $("earlier").onclick = () => send("", snapshot.time - 24);
  $("later").onclick = () => send("", snapshot.time + 24);
  function confirm(on) {
    reset.hidden = !on;
    dialog.querySelector(".simulation").hidden = on;
    dialog.querySelector(".pages").inert = on;
    dialog.querySelector("nav").inert = on;
    guidance.disabled = on;
    if (dialog.open) $(on ? "keep-preview" : "reset-preview").focus();
  }
  $("reset-preview").onclick = () => confirm(true);
  $("keep-preview").onclick = () => confirm(false);
  $("clear-preview").onclick = () => { confirm(false); search.value = ""; send("reset", -1); };

  return (s) => {
    if (s.made !== made) {
      made = s.made;
      $("quests").disabled = !made;
      if (dialog.open) dialog.close();
    }
    if (picked !== s.picked?.speaker) {
      picked = s.picked?.speaker;
      $("talk-picked").hidden = picked == null;
    }
  };
}

// A controller follows the same order as Tab. The d-pad can also set a clock that normally expects a keyboard.
function listen(dialog, back, time, guidance) {
  function move(by) {
    const all = [...dialog.querySelectorAll("button:enabled,input,select:enabled,article")]
      .filter((b) => b.offsetHeight && !b.closest("[inert]"));
    const i = all.indexOf(document.activeElement);
    const next = all[(i + by + all.length) % all.length];
    next.focus();
    next.scrollIntoView({ block: "nearest" });
  }
  dialog.onpointerdown = () => dialog.classList.remove("gamepad");
  dialog.onkeydown = (e) => {
    e.stopPropagation();
    if (e.repeat && ["Enter", " "].includes(e.key)) e.preventDefault();
    if (!e.target.matches("button,article")) return;
    if (e.target.matches("article") && e.target.scrollHeight > e.target.clientHeight) return;
    if (["ArrowDown", "ArrowUp"].includes(e.key)) {
      e.preventDefault();
      move(e.key === "ArrowDown" ? 1 : -1);
    }
  };
  let before = [];
  function poll() {
    if (!dialog.open) return;
    let pad;
    try { pad = [...navigator.getGamepads()].find((p) => p?.mapping === "standard"); }
    catch { return; } // The browser may forbid sharing controllers with a frame.
    if (pad) {
      const now = pad.buttons.map((b) => b.pressed);
      if ($("inventory").open) {
        before = now;
        requestAnimationFrame(poll);
        return;
      }
      const down = (i) => now[i] && !before[i];
      if (now.some(Boolean)) dialog.classList.add("gamepad");
      const focus = document.activeElement;
      const across = Number(down(15)) - Number(down(14));
      const along = Number(down(13)) - Number(down(12));
      if (down(1)) back();
      else if (down(0) && focus.matches("button") && dialog.contains(focus)) focus.click();
      else if (across && focus === guidance) {
        guidance.selectedIndex = Math.max(0, Math.min(3, guidance.selectedIndex + across));
        guidance.onchange();
      } else if (across && focus === time) {
        time.valueAsNumber = (time.valueAsNumber + across * 900000 + 86400000) % 86400000;
        time.onchange();
      } else if (along && focus.matches("article") && (along < 0 ? focus.scrollTop > 0 : focus.scrollTop + focus.clientHeight < focus.scrollHeight)) {
        focus.scrollBy(0, along * focus.clientHeight * 0.75);
      } else if (along || across) move(along || across);
      before = now;
    }
    requestAnimationFrame(poll);
  }
  if (navigator.getGamepads) requestAnimationFrame(poll);
}
