// The graph inspector: how the world hangs together, as its makers know it. Nothing of it is there before it is opened.
//
// What there is comes from the program (`graph_open`), and so does where it goes on paper (`graph_lay`). Here it is
// only drawn and told in words. No sort of place, find or lock is known by name but for its icon and color, and those
// nobody has thought of yet get a plain one.
import { act, state, graph_open, graph_lay, graph_rests } from "./view.js";
import { style, tell } from "./late.js";

const svgNS = "http://www.w3.org/2000/svg";
// Icons, 24 wide, drawn as lines, by sort.
const ICONS = {
  ground: "M3 17l5-6 4 4 4-7 5 9z",
  island: "M4 11h16l-5 8-3-3-3 4zM8 11c0-4 8-4 8 0",
  ledge: "M4 19V9h9v5h7v5",
  room: "M5 5h14v14H5z",
  city: "M3 20V10l4-4 3 3M7 20V10h10v10M9 10V6l3-4 3 4v4M14 9l3-3 4 4v10H3M11 20v-5h2v5",
  town: "M4 11l8-7 8 7M6 10v10h12V10M10 20v-6h4v6",
  dungeon: "M4 20V4h3v3h3V4h4v3h3V4h3v16zM9.5 20v-5a2.5 2.5 0 0 1 5 0v5",
  cave: "M3 20C3 10 7 5 12 5s9 5 9 15zM9 20c0-5 1-7 3-7s3 2 3 7",
  landmark: "M12 21c-4-5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6-6 11zM12 10h.01",
  scene: "M4 18l8-13 8 13zM12 11v3",
  ability: "M12 3l2.6 5.6 6 .8-4.4 4.2 1.1 6L12 16.7l-5.3 2.9 1.1-6L3.4 9.4l6-.8z",
  supply: "M14.5 9.5a4 4 0 1 0-4 4c.8 0 1.3-.2 2-.5l6 6h2v-3l-5-5c-.6-.6-1-1-1-1.5zM9.5 8.5h.01",
  signal: "M6 19h12M12 19L8 7M8 7a2 2 0 1 0 0-.1",
  hour: "M12 4a8 8 0 1 0 .1 0M12 8v4.5l3 2",
  treasure: "M4 10c0-5 16-5 16 0v9H4zM4 13h16M12 12v3",
  puzzle: "M5 9h4a2 2 0 1 1 4 0h5v4a2 2 0 1 0 0 4v3H5z",
  boss: "M8 20v-3c-2-1-3-3-3-6a7 7 0 0 1 14 0c0 3-1 5-3 6v3zM9.5 11h.01M14.5 11h.01",
  foes: "M5 5l14 14M19 5L5 19M4 16l4 4M20 16l-4 4",
  quest: "M12 4v10M12 19h.01",
  event: "M13 3L5 14h6l-1 7 9-12h-6z",
  way: "M4 12h16M15 7l5 5-5 5",
  weak: "M12 4l9 16H3zM12 10v4M12 17h.01",
  other: "M12 5l7 7-7 7-7-7z",
  region: "M4 7l5-2 6 2 5-2v12l-5 2-6-2-5 2z",
};
const COLORS = {
  city: "#ffe58f", town: "#ffc860", dungeon: "#ff7064", cave: "#8cbeff", landmark: "#aadc96", scene: "#aadc96", boss: "#ff64b8",
  ability: "#ffc860", supply: "#ffc860", signal: "#8ce0d0", hour: "#a9a4ff", treasure: "#e0b080", puzzle: "#c79cff",
  foes: "#d08078", quest: "#ffe08a", event: "#a9a4ff",
};
const [TEXT, QUIET, ON, BAR, RESTS, BACK, CARD] = ["#e8e4d8", "#9a94ac", "#ffc860", "#ff7064", "#ff64b8", "#0b0916", "#1b182c"];
const WHY = {
  route: "It opens the way on.", back: "A way back for whoever gets here.", shortcut: "A shortcut.",
  reward: "It leads to a reward.", second: "A second way, for when high water takes the first.",
};
const SORTS = {
  wrong: "Wrong", lost: "Out of reach", unused: "Hardly used", line: "No branches", empty: "Nothing there",
  thin: "Opens little", idle: "Useless lock", loose: "Open too early",
};
// As `lay.rs` counts them.
const [WIDE, TITLE, ROW] = [172, 26, 18];

const icon = (d) => {
  const svg = document.createElementNS(svgNS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  const p = document.createElementNS(svgNS, "path");
  p.setAttribute("d", d);
  svg.append(p);
  return svg;
};
const shape = (sort) => ICONS[sort] ?? ICONS.other;
const paths = new Map();
const path = (sort) => {
  if (!paths.has(sort)) paths.set(sort, new Path2D(shape(sort)));
  return paths.get(sort);
};
const el = (name, props = {}, ...inside) => {
  const e = document.createElement(name);
  for (const [k, v] of Object.entries(props)) {
    if (k in e) e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...inside.filter((x) => x !== null && x !== undefined && x !== ""));
  return e;
};
const button = (label, d, onclick, props = {}) =>
  el("button", { className: "icon", title: label, "aria-label": label, onclick, ...props }, icon(d));
const many = (n, what) => `${n} ${what}${n === 1 ? "" : "s"}`;
const hue = (group) => (group * 137.5 + 20) % 360;

let ui = null; // The parts of the page, once there are any.
let made = -1;
let g = null; // The net that is open, and all that was worked out of it.
let trail = []; // The nets one came through.

// ---- What is known.

function load(inner) {
  const text = graph_open(inner);
  if (!text) return false;
  const told = JSON.parse(text);
  const { net, steps } = told;
  const first = new Map(); // By place, the step it is reached in.
  const by = new Map(); // By place, the way it is first reached by.
  const got = new Map(); // By key, the step it is first had in.
  for (const k of net.have) got.set(k, -1);
  steps.forEach((s, i) => {
    if (s.key !== null && s.node !== null) got.has(s.key) || got.set(s.key, i);
    else if (s.key === null && s.node !== null && !first.has(s.node)) {
      first.set(s.node, i);
      by.set(s.node, s.way);
    }
  });
  const ways = net.nodes.map(() => []);
  net.ways.forEach((w, i) => {
    ways[w.from].push(i);
    if (w.to !== w.from) ways[w.to].push(i);
  });
  const on = net.nodes.map(() => []);
  net.nodes.forEach((n, i) => n.on === null || on[n.on].push(i));
  const ties = net.nodes.map(() => []);
  told.ties.forEach((t, i) => {
    for (const s of t.stops) if (s.node !== null && !ties[s.node].includes(i)) ties[s.node].push(i);
  });
  g = {
    ...told, inner, first, by, got, ways, on, ties, ties_: told.ties, at: steps.length - 1, picked: null, light: null, from: null, rests: new Set(),
    folded: new Set(), found: null, panel: null, map: false, view: null, views: {},
  };
  lay();
  return true;
}

const lay = () => { g.lay = JSON.parse(graph_lay(new Uint32Array(g.folded))); index(); };
function index() {
  g.card = new Map();
  g.lay.cards.forEach((c, i) => [...c.nodes, ...c.rows].forEach((n) => g.card.set(n, i)));
}

const node = (i) => g.net.nodes[i];
const key = (i) => g.net.keys[i];
/** The name of a key, with where it lies if others are called the same. */
const nameOf = (k) => {
  g.names ??= g.net.keys.map((a, i) => {
    const twice = g.net.keys.some((b, j) => j !== i && b.name === a.name);
    const at = twice ? lies(i)[0] : undefined;
    return at === undefined ? a.name : `${node(at).name}: ${a.name}`;
  });
  return g.names[k];
};
const names = (keys) => keys.map(nameOf).join(" and ");
const isBarred = (w) => !w.asks.some((a) => !a.length);
const asked = (w) => (w.asks.length ? w.asks.map(names).join(" or ") : "never opens");
const reached = (n) => g.first.has(n) && g.first.get(n) <= g.at;
const had = (k) => (g.got.has(k) ? g.got.get(k) <= g.at : key(k).sort === "hour");
/** Whether a way lies open to whoever stands on this side with what is had by now. */
const lets = (w) => w.asks.some((a) => a.every(had));
/** Ways from what is reached by now to what is not. */
const edge = (i) => {
  const w = g.net.ways[i];
  if (w.sight || w.from === w.to) return false;
  const [a, b] = [reached(w.from), reached(w.to)];
  return (a && !b) || (b && !a && w.back);
};

// ---- Picking.

function pick(what, { fly = false, step = true } = {}) {
  g.picked = what;
  g.rests = new Set();
  g.light = null;
  if (what) {
    const [sort, id] = what;
    if (sort === "tie") {
      const t = g.ties_[id];
      g.light = { nodes: new Set(t.stops.map((s) => s.node).filter((n) => n !== null)), ways: new Set(t.stops.map((s) => s.way).filter((w) => w !== null)) };
    } else if (sort === "weak") {
      const w = g.weak[id];
      g.light = { nodes: new Set(w.nodes), ways: new Set(w.ways) };
      for (const k of w.keys) lies(k).forEach((n) => g.light.nodes.add(n));
    } else {
      g.rests = new Set(graph_rests(sort, id));
      if (sort === "node") {
        g.rests.delete(id);
        g.light = wayTo(id);
      } else if (sort === "way") {
        const w = g.net.ways[id];
        g.light = { nodes: new Set([w.from, w.to]), ways: new Set([id]) };
      } else {
        g.light = { nodes: new Set(lies(id)), ways: new Set(asks(id)) };
        for (const n of g.within[id]) g.light.nodes.add(n);
      }
    }
    if (step) {
      if (g.panel !== "picked") g.from = g.panel;
      g.panel = "picked";
    }
  } else if (g.panel === "picked") g.panel = null;
  side();
  if (what && fly) show([...g.light.nodes].filter((n) => what[0] !== "node" || n === what[1]));
  hand();
  draw();
}
const lies = (k) => g.net.nodes.flatMap((n, i) => (n.finds.some((f) => f.gives.includes(k)) ? [i] : []));
const asks = (k) => g.net.ways.flatMap((w, i) => (w.asks.some((a) => a.includes(k)) ? [i] : []));
/** The places and ways one comes by the first time. */
function wayTo(n) {
  const out = { nodes: new Set([n]), ways: new Set() };
  for (let at = n; g.by.get(at) != null;) {
    const i = g.by.get(at);
    const w = g.net.ways[i];
    at = w.from === at ? w.to : w.from;
    if (out.nodes.has(at)) break;
    out.ways.add(i);
    out.nodes.add(at);
  }
  return out;
}

// ---- Drawing.

const fits = (box, pad) => {
  const { w, h, top, bottom, right } = room();
  const scale = Math.min((w - right - 2 * pad) / Math.max(box[2] - box[0], 1), (h - top - bottom - 2 * pad) / Math.max(box[3] - box[1], 1));
  return { scale, x: (w - right) / 2, y: top + (h - top - bottom) / 2 };
};
/** The window, and how much of it something else lies on. */
function room() {
  const c = ui.canvas;
  const [w, h] = [c.clientWidth, c.clientHeight];
  const wide = w >= 800;
  const open = !ui.side.hidden;
  return { w, h, top: 56, bottom: ui.foot.offsetHeight + (open && !wide ? ui.side.offsetHeight + 8 : 0), right: open && wide ? 344 : 0 };
}
const look = (box, most = 1.1, pad = 24) => {
  const f = fits(box, pad);
  const scale = Math.min(f.scale, most);
  g.view = { scale, x: f.x - ((box[0] + box[2]) / 2) * scale, y: f.y - ((box[1] + box[3]) / 2) * tall(scale) };
};
/** How large heights are drawn. A world is far wider than high, so from afar it is pulled apart to fill the window. */
function tall(scale) {
  if (g.map) return scale;
  // Whether the panel is open makes no difference, or everything would jump.
  const h = ui.canvas.clientHeight - ui.foot.offsetHeight;
  return Math.max(scale, Math.min((h - 96) / (g.lay.bottom - g.lay.top + 54), scale * 5));
}
const whole = () => {
  if (g.map) {
    const m = land();
    return [0, 0, m.w, m.h];
  }
  return [-20, g.lay.top - 44, g.lay.right + 20, g.lay.bottom + 10];
};
/** Brings places into sight, staying as close as one is if that will do. */
function show(nodes) {
  if (!nodes.length) return;
  const all = nodes.map(boxOf);
  const box = [0, 1, 2, 3].map((i) => Math[i < 2 ? "min" : "max"](...all.map((b) => b[i])));
  const close = g.map ? 6 : 1;
  look(box, Math.max(g.view.scale, g.map ? 3 : 0.8), 40);
  g.view.scale > close * 2 && look(box, close * 2, 40);
  draw();
}
function boxOf(n) {
  if (g.map) {
    const [x, y] = spot(node(n).at) ?? [0, 0];
    return [x - 12, y - 12, x + 12, y + 12];
  }
  const c = g.lay.cards[g.card.get(n)];
  return [c.x, c.y - c.h / 2, c.x + WIDE, c.y + c.h / 2];
}

let asking = false;
const draw = () => {
  if (asking || !ui || ui.root.hidden) return;
  asking = true;
  requestAnimationFrame(() => {
    asking = false;
    if (g && !ui.root.hidden) paint();
  });
};

function paint() {
  const c = ui.canvas;
  const dots = devicePixelRatio || 1;
  const [w, h] = [c.clientWidth, c.clientHeight];
  if (c.width !== Math.round(w * dots) || c.height !== Math.round(h * dots)) [c.width, c.height] = [Math.round(w * dots), Math.round(h * dots)];
  const x = c.getContext("2d");
  x.setTransform(dots, 0, 0, dots, 0, 0);
  x.fillStyle = BACK;
  x.fillRect(0, 0, w, h);
  g.hits = [];
  if (!g.view) look(whole());
  x.lineCap = "round";
  x.lineJoin = "round";
  if (g.map) paintMap(x, w, h);
  else paintPaper(x, w, h);
}

/** How something looks by what is picked, searched for and reached. */
const dim = (n) => {
  if (g.light) return !g.light.nodes.has(n) && !g.rests.has(n);
  if (g.found) return !g.found.nodes.has(n);
  return false;
};
const alphaOf = (nodes) => (nodes.every(dim) ? 0.22 : 1) * (nodes.some(reached) ? 1 : g.at < g.steps.length - 1 ? 0.45 : nodes.some((n) => g.first.has(n)) ? 1 : 0.6);

const glyph = (x, sort, left, top, size, color = COLORS[sort] ?? TEXT) => {
  x.save();
  x.translate(left, top);
  x.scale(size / 24, size / 24);
  x.strokeStyle = color;
  x.lineWidth = 2;
  x.stroke(path(sort));
  x.restore();
};
const cut = new Map();
function write(x, text, left, middle, size, wide, color = TEXT, weight = 400) {
  x.font = `${weight} ${size}px system-ui, sans-serif`;
  x.fillStyle = color;
  x.textBaseline = "middle";
  // Measured at one size only, as that is slow.
  const id = `${weight} ${text} ${Math.round((wide / size) * 10)}`;
  let short = cut.get(id);
  if (short === undefined) {
    short = text;
    while (short.length > 1 && x.measureText(short + (short === text ? "" : "…")).width > wide) short = short.slice(0, -1);
    if (short !== text) short = `${short.trimEnd()}…`;
    if (cut.size > 5000) cut.clear();
    cut.set(id, short);
  }
  x.fillText(short, left, middle);
}

/** What a line is drawn like: open, asking for something, or only one way. */
function lineLook(ways) {
  const all = ways.map((i) => g.net.ways[i]);
  const open = all.some((w) => !isBarred(w) && !w.sight);
  return {
    barred: !open && all.some((w) => isBarred(w)),
    seen: all.every((w) => w.sight),
    land: all.every((w) => w.land),
    secret: all.every((w) => w.secret),
    one: all.every((w) => !w.back) && all.every((w) => w.from === all[0].from),
    lit: g.light && ways.some((i) => g.light.ways.has(i)),
    found: !g.light && g.found && ways.some((i) => g.found.ways.has(i)),
    edge: ways.filter(edge),
  };
}
function lineColor(l) {
  if (l.lit || l.found) return ON;
  if (g.at < g.steps.length - 1 && l.edge.length) return l.edge.some((i) => lets(g.net.ways[i])) ? ON : BAR;
  return l.barred ? "#b8605c" : "#6d668a";
}

function paintPaper(x, w, h) {
  const { scale: s, x: ox, y: oy } = g.view;
  const t = tall(s);
  const [X, Y] = [(v) => v * s + ox, (v) => v * t + oy];
  // Bands: what was found before each.
  for (const [i, b] of g.lay.bands.entries()) {
    const [left, wide] = [X(b.x), b.w * s];
    if (left > w || left + wide < 0) continue;
    x.fillStyle = b.round === null ? "#ff70640c" : i % 2 ? "#ffffff07" : "#ffffff00";
    x.fillRect(left, 0, wide, h);
  }
  // Lines: those beside the tree first, as they run beneath everything.
  const quiet = g.light || g.found;
  const order = [...g.lay.lines.keys()].sort((a, b) => g.lay.lines[a].tree - g.lay.lines[b].tree);
  for (const i of order) {
    const l = g.lay.lines[i];
    const [a, b] = [g.lay.cards[l.from], g.lay.cards[l.to]];
    const [ax, ay, bx, by] = [X(a.x + WIDE), Y(a.y), X(b.x), Y(b.y)];
    const how = lineLook(l.ways);
    const live = g.at < g.steps.length - 1 && how.edge.length > 0;
    const opens = live && how.edge.some((i) => lets(g.net.ways[i]));
    // The land has many ways round. They are no use to look at but one at a time.
    if (how.land && !l.tree && !how.lit && !how.found && !opens && !(g.picked?.[0] === "node" && l.ways.some((i) => [g.net.ways[i].from, g.net.ways[i].to].includes(g.picked[1])))) continue;
    x.strokeStyle = lineColor(how);
    x.globalAlpha = how.lit || how.found || opens || live && !how.land ? 1 : quiet ? 0.12 : l.tree ? 0.9 : 0.45;
    if (g.at < g.steps.length - 1 && ![...l.ways].some((i) => reached(g.net.ways[i].from) || reached(g.net.ways[i].to))) x.globalAlpha *= 0.35;
    x.lineWidth = Math.max((l.tree ? 2 : 1.4) * Math.min(Math.max(s, 0.5), 1.4), 0.8) * (how.lit ? 1.8 : 1);
    x.setLineDash(how.seen ? [1, 5] : how.secret ? [6, 5] : []);
    const bend = 30 * s;
    const curve = l.tree
      ? [[ax, ay], [ax + bend, ay], [ax + bend, by], [ax + 2 * bend, by], [bx, by]]
      : side2(a, b, X, Y, s);
    x.beginPath();
    x.moveTo(...curve[0]);
    x.bezierCurveTo(...curve[1], ...curve[2], ...curve[3]);
    if (curve[4]) x.lineTo(...curve[4]);
    x.stroke();
    x.setLineDash([]);
    const [mx, my] = l.tree ? [ax + bend, (ay + by) / 2] : mid(curve);
    if (how.one && s > 0.3) arrow(x, l.tree ? [bx - 2, by] : curve[3], g.net.ways[l.ways[0]].from === g.lay.cards[l.from].nodes[0] || !l.tree ? 0 : Math.PI, 6 * Math.min(s, 1.2));
    g.hits.push({ curve, what: ["line", i] });
    if (how.barred && s > 0.42 && (l.tree || how.lit)) {
      const first = g.net.ways[l.ways.find((i) => isBarred(g.net.ways[i]))];
      const sort = first.asks[0]?.length ? key(first.asks[0][0]).sort : "other";
      x.fillStyle = BACK;
      x.beginPath();
      x.arc(mx, my, 8 * s, 0, 7);
      x.fill();
      x.globalAlpha = Math.max(x.globalAlpha, 0.5);
      glyph(x, sort, mx - 6 * s, my - 6 * s, 12 * s, BAR);
      if (s > 0.62 && l.tree && bx - ax > 50 * s) write(x, asked(first), ax + 2 * bend - 52 * s, by - 8 * s, 9 * s, 52 * s, "#e08a84");
    }
    x.globalAlpha = 1;
  }
  for (const [i, c] of g.lay.cards.entries()) {
    const [left, wide, high] = [X(c.x), WIDE * s, c.h * (s < 0.42 ? t : s)];
    const top = Y(c.y) - high / 2;
    if (left > w || left + wide < 0 || top > h || top + high < 0) continue;
    paintCard(x, c, left, top, s, high);
  }
  // The heads of the bands stay in sight.
  for (const b of g.lay.bands) {
    const [left, wide] = [X(b.x), b.w * s];
    if (left > w || left + wide < 0 || wide < 14) continue;
    const from = Math.max(left, 0) + 8;
    const found = b.round === null ? "Nobody gets here" : b.round === 0 ? "Start" : g.steps.filter((t) => t.round === b.round - 1 && t.key !== null && t.node !== null).map((t) => nameOf(t.key)).join(", ") || g.steps.filter((t) => t.round >= b.round - 1 && t.round <= b.round && t.key !== null && t.node === null).map((t) => `${nameOf(t.key)} used`)[0] || "more";
    x.fillStyle = "#0b0916d0";
    x.fillRect(left + 1, 52, wide - 2, 20);
    write(x, b.round ? `+ ${found}` : found, from, 62, 11, left + wide - from - 4, b.round === null ? BAR : QUIET);
  }
}
/** A line beside the tree: out on the right and in on the left, or round the side where that is no way on. */
function side2(a, b, X, Y, s) {
  const back = b.x < a.x + WIDE;
  const [ax, ay] = [X(a.x + WIDE), Y(a.y)];
  const [bx, by] = [X(back ? b.x + WIDE : b.x), Y(b.y)];
  const far = back ? 46 * s : Math.max(40 * s, (bx - ax) * 0.4);
  return [[ax, ay], [ax + far, ay], [back ? bx + far : bx - far, by], [bx, by]];
}
const at = ([a, b, c, d], t) => [0, 1].map((i) => a[i] * (1 - t) ** 3 + 3 * b[i] * t * (1 - t) ** 2 + 3 * c[i] * t * t * (1 - t) + d[i] * t ** 3);
const mid = (curve) => at(curve, 0.5);
function arrow(x, [px, py], turn, size) {
  x.fillStyle = x.strokeStyle;
  x.beginPath();
  const c = Math.cos(turn);
  x.moveTo(px, py);
  x.lineTo(px - c * size * 1.6, py - size * 0.8);
  x.lineTo(px - c * size * 1.6, py + size * 0.8);
  x.fill();
}

function paintCard(x, c, left, top, s, high) {
  const n = node(c.nodes[0]);
  const group = c.group ?? n.group;
  const wide = WIDE * s;
  const far = s < 0.42;
  const all = [...c.nodes, ...c.rows];
  const color = `hsl(${hue(group)} 45% 55%)`;
  x.globalAlpha = alphaOf(all);
  x.beginPath();
  x.roundRect(left, top, wide, high, 6 * s);
  // So that lines beneath do not shine through.
  const alpha = x.globalAlpha;
  x.globalAlpha = 1;
  x.fillStyle = BACK;
  x.fill();
  x.globalAlpha = alpha;
  x.fillStyle = far ? `hsl(${hue(group)} 30% 22%)` : CARD;
  x.fill();
  x.fillStyle = color;
  x.fillRect(left, top + 4 * s, Math.max(3 * s, 1.5), high - 8 * s);
  const picked = g.picked?.[0] === "node" && c.nodes.includes(g.picked[1]);
  const rests = c.nodes.some((m) => g.rests.has(m));
  if (picked || rests || c.nodes[0] === g.net.start) {
    x.strokeStyle = picked ? ON : rests ? RESTS : TEXT;
    x.lineWidth = picked ? 2.5 : 1.3;
    x.stroke();
  }
  g.hits.push({ box: [left, top, wide, high], what: c.group === null ? ["node", c.nodes[0]] : ["group", c.group] });
  const name = c.group === null ? n.name : g.net.groups[c.group].name;
  // From afar only what there is of each sort can be made out.
  if (far) {
    const sorts = c.group === null ? [n.inside !== null ? n.sort : null, ...n.finds.map((f) => f.sort), ...c.rows.map((r) => node(r).sort)] : c.nodes.map((m) => node(m).sort).filter((t) => COLORS[t]);
    const named = wide >= 44 && high >= 11;
    if (named) write(x, name, left + 5, top + 7, 9, wide - 7);
    const size = Math.min(Math.max(5, 15 * s), Math.max(high - 2, 4));
    const per = Math.max(1, Math.floor((wide - 5) / (size + 1)));
    sorts.filter((t) => t && t !== "ledge").forEach((t, k) => {
      const [px, py] = [left + 4 + (k % per) * (size + 1), top + 1 + (named ? 12 : 0) + Math.floor(k / per) * (size + 1)];
      if (py + size > top + high + 1) return;
      x.fillStyle = COLORS[t] ?? QUIET;
      x.beginPath();
      x.arc(px + size / 2, py + size / 2, size * 0.36, 0, 7);
      x.fill();
    });
    x.globalAlpha = 1;
    return;
  }
  const px = (v) => v * s;
  glyph(x, c.group === null ? n.sort : "region", left + px(8), top + px(6), px(14), COLORS[n.sort] ?? color);
  const ties = c.group === null ? [...new Set(all.flatMap((m) => g.ties[m] ?? []))].length : 0;
  write(x, name, left + px(27), top + px(TITLE / 2 + 0.5), px(12), px(WIDE - 34 - (ties ? 16 : 0)), TEXT, 600);
  if (ties) glyph(x, "quest", left + px(WIDE - 18), top + px(6), px(13));
  if (c.group !== null) {
    write(x, `${many(c.nodes.length, "place")}`, left + px(27), top + px(TITLE + 6), px(10.5), px(WIDE - 34), QUIET);
  }
  let line = TITLE;
  if (c.group === null && n.finds.length) {
    n.finds.slice(0, 8).forEach((f, k) => glyph(x, f.sort, left + px(26 + k * 17), top + px(line - 1), px(13)));
    if (n.finds.length === 1) write(x, n.finds[0].name, left + px(43), top + px(line + 6), px(10.5), px(WIDE - 50), COLORS[n.finds[0].sort] ?? TEXT);
    line += ROW;
  }
  for (const r of c.rows) {
    const m = node(r);
    const y = top + px(line);
    const door = g.net.ways[g.ways[r].find((i) => g.net.ways[i].to === r) ?? g.ways[r][0]];
    const shut = door && isBarred(door);
    x.globalAlpha = alphaOf([r]);
    if (g.picked?.[0] === "node" && g.picked[1] === r || g.rests.has(r)) {
      x.strokeStyle = g.rests.has(r) ? RESTS : ON;
      x.lineWidth = 1.5;
      x.strokeRect(left + px(6), y, wide - px(10), px(ROW - 1));
    }
    glyph(x, m.sort, left + px(12), y + px(3), px(12));
    const right = (shut ? 15 : 0) + Math.min(m.finds.length, 3) * 14;
    write(x, m.name || m.sort, left + px(28), y + px(ROW / 2), px(10.5), px(WIDE - 34 - right), m.sort === "ledge" ? QUIET : TEXT);
    m.finds.slice(0, 3).forEach((f, k) => glyph(x, f.sort, left + px(WIDE - 18 - k * 14), y + px(3), px(12)));
    if (shut) glyph(x, key(door.asks[0]?.[0] ?? 0)?.sort ?? "other", left + px(WIDE - 18 - (right - 15)), y + px(3), px(12), had(door.asks[0]?.[0]) && g.at < g.steps.length - 1 ? QUIET : BAR);
    g.hits.push({ box: [left, y, wide, px(ROW)], what: ["node", r] });
    line += ROW;
  }
  x.globalAlpha = 1;
}

// ---- On the land itself.

/** The areas side by side, painted by region. */
function land() {
  if (g.land) return g.land;
  const areas = new Map();
  let [right, h] = [0, 0];
  for (const f of g.net.grounds) {
    areas.set(f.area, { ...f, x: right });
    right += f.w + 16;
    h = Math.max(h, f.h);
  }
  g.land = { areas, w: right - 16, h };
  return g.land;
}
const spot = (at) => {
  const a = at && land().areas.get(at.area);
  return a ? [a.x + at.x + 0.5, at.y + 0.5] : null;
};
const NONE = 4294967295;
function groundPicture(f) {
  // Drawn again when something else is reached or picked, as that is what it shows.
  const id = `${g.at} ${g.picked} ${g.found?.id ?? ""}`;
  if (f.id === id) return f.picture;
  f.id = id;
  f.picture ??= el("canvas", { width: f.w, height: f.h });
  const x = f.picture.getContext("2d");
  const data = x.createImageData(f.w, f.h);
  const all = new Uint32Array(data.data.buffer);
  const colors = g.net.nodes.map((n, i) => {
    const bright = dim(i) ? 0.35 : 1;
    const own = reached(i) ? 1 : 0.3;
    const [r, gr, b] = rgb(hue(n.group), g.rests.has(i) ? 0.75 : 0.32, (0.24 + (i % 5) * 0.018) * bright * own + 0.03);
    return (255 << 24) | (b << 16) | (gr << 8) | r;
  });
  let i = 0;
  for (const [n, long] of f.runs) {
    if (n !== NONE) all.fill(colors[n], i, i + long);
    i += long;
  }
  x.putImageData(data, 0, 0);
  return f.picture;
}
function rgb(h, s, l) {
  const f = (n) => {
    const k = (n + h / 30) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}
function paintMap(x, w) {
  const { scale: s, x: ox, y: oy } = g.view;
  const to = ([px, py]) => [px * s + ox, py * s + oy];
  x.imageSmoothingEnabled = false;
  for (const f of land().areas.values()) x.drawImage(groundPicture(f), ...to([f.x, 0]), f.w * s, f.h * s);
  const live = g.at < g.steps.length - 1;
  g.net.ways.forEach((way, i) => {
    const [a, b] = [spot(node(way.from).at), spot(node(way.to).at)];
    if (!a || !b || node(way.to).on === way.from) return;
    const over = [a, spot(way.at), spot(way.over), b].filter(Boolean);
    // Written down from the other side.
    if (over.length === 4 && Math.hypot(over[1][0] - a[0], over[1][1] - a[1]) > Math.hypot(over[2][0] - a[0], over[2][1] - a[1]) + 40) [over[1], over[2]] = [over[2], over[1]];
    const how = lineLook([i]);
    // As on paper: where the land lets one by is shown when it matters.
    if (way.land && !how.lit && !how.found && !(live && how.edge.length && lets(way))) return;
    x.strokeStyle = lineColor(how);
    x.globalAlpha = how.lit || how.found ? 1 : live && how.edge.length ? 0.95 : g.light || g.found ? 0.12 : 0.55;
    x.lineWidth = how.lit ? 3 : 1.4;
    x.beginPath();
    const on = over.map(to);
    on.forEach((p, k) => (k ? x.lineTo(...p) : x.moveTo(...p)));
    x.stroke();
    x.globalAlpha = 1;
    for (let k = 1; k < on.length; k++) g.hits.push({ curve: [on[k - 1], on[k - 1], on[k], on[k]], what: ["way", i] });
  });
  // What is picked and what is large comes last, on top.
  const rank = (n) => (g.picked?.[0] === "node" && g.picked[1] === n ? 9 : 0) + (dim(n) ? 0 : 4) + (COLORS[node(n).sort] ? 2 : 0) + (n === g.net.start ? 1 : 0);
  const all = [...g.net.nodes.keys()].filter((n) => node(n).sort !== "ledge" || !dim(n)).sort((a, b) => rank(a) - rank(b));
  const taken = [];
  for (const n of all) {
    const p = spot(node(n).at);
    if (!p) continue;
    const [px, py] = to(p);
    const plain = !COLORS[node(n).sort];
    const r = plain ? 4 : 9;
    const picked = g.picked?.[0] === "node" && g.picked[1] === n;
    x.globalAlpha = alphaOf([n]);
    x.beginPath();
    x.arc(px, py, r, 0, 7);
    x.fillStyle = plain ? `hsl(${hue(node(n).group)} 45% 60%)` : "#100e1ef0";
    x.fill();
    if (picked || g.rests.has(n) || n === g.net.start) {
      x.strokeStyle = picked ? ON : g.rests.has(n) ? RESTS : "#fff";
      x.lineWidth = 2;
      x.stroke();
    }
    if (!plain) glyph(x, node(n).sort, px - 6, py - 6, 12);
    g.hits.push({ box: [px - r - 3, py - r - 3, 2 * r + 6, 2 * r + 6], what: ["node", n] });
  }
  // Names, where there is room, what matters most first.
  for (const n of all.reverse()) {
    const p = spot(node(n).at);
    if (!p || (dim(n) && (g.light || g.found)) || (!COLORS[node(n).sort] && s < 3)) continue;
    const [px, py] = to(p);
    const box = [px + 11, py - 7, Math.min(node(n).name.length * 6.2, 150), 14];
    if (box[0] > w || taken.some((t) => box[0] < t[0] + t[2] && t[0] < box[0] + box[2] && box[1] < t[1] + t[3] && t[1] < box[1] + box[3])) continue;
    taken.push(box);
    x.globalAlpha = alphaOf([n]);
    x.shadowColor = "#000";
    x.shadowBlur = 4;
    write(x, node(n).name, box[0], py, 11, 150);
    x.shadowBlur = 0;
  }
  x.globalAlpha = 1;
}

// ---- Pointing.

function hit(px, py) {
  let near = null;
  for (const h of g.hits.toReversed()) {
    if (h.box) {
      const [l, t, w, k] = h.box;
      if (px >= l && px <= l + w && py >= t && py <= t + k) return h.what;
    } else {
      const c = h.curve;
      for (let i = 0; i <= 24; i++) {
        const [qx, qy] = at(c, i / 24);
        const far = Math.hypot(qx - px, qy - py);
        if (far < (near?.far ?? 9)) near = { far, what: h.what };
      }
      if (c[4] && py > c[4][1] - 6 && py < c[4][1] + 6 && px > c[3][0] && px < c[4][0]) near ??= { far: 6, what: h.what };
    }
  }
  return near?.what ?? null;
}
function tap(px, py) {
  const what = hit(px, py);
  if (what?.[0] === "group") {
    g.folded.delete(what[1]);
    const first = g.net.nodes.findIndex((n) => n.group === what[1] && n.on === null);
    lay();
    show([first]);
    side();
  } else if (what?.[0] === "line") {
    const ways = g.lay.lines[what[1]].ways;
    // Of several, the one that says most.
    pick(["way", ways.find((i) => i === g.picked?.[1] ? false : isBarred(g.net.ways[i])) ?? ways[0]]);
  } else pick(what && !(g.picked && g.picked[0] === what[0] && g.picked[1] === what[1]) ? what : null);
}
function zoom(by, px, py) {
  const v = g.view;
  const scale = Math.min(Math.max(v.scale * by, g.map ? 0.4 : 0.04), g.map ? 24 : 3);
  const [k, l] = [scale / v.scale, tall(scale) / tall(v.scale)];
  g.view = { scale, x: px - (px - v.x) * k, y: py - (py - v.y) * l };
  draw();
}
function listen(c) {
  const down = new Map();
  let moved = 0;
  c.onpointerdown = (e) => {
    c.setPointerCapture(e.pointerId);
    if (!down.size) moved = 0;
    down.set(e.pointerId, [e.clientX, e.clientY]);
  };
  c.onpointermove = (e) => {
    const was = down.get(e.pointerId);
    if (!was) {
      c.style.cursor = hit(e.clientX, e.clientY) ? "pointer" : "";
      return;
    }
    const now = [e.clientX, e.clientY];
    const other = [...down].find(([id]) => id !== e.pointerId)?.[1];
    moved += Math.hypot(now[0] - was[0], now[1] - was[1]);
    if (other) {
      const far = (p) => Math.hypot(p[0] - other[0], p[1] - other[1]) || 1;
      zoom(far(now) / far(was), (now[0] + other[0]) / 2, (now[1] + other[1]) / 2);
      moved = 99;
    } else if (moved > 6) {
      g.view.x += now[0] - was[0];
      g.view.y += now[1] - was[1];
      draw();
    }
    down.set(e.pointerId, now);
  };
  const up = (e) => {
    if (down.delete(e.pointerId) && !down.size && moved <= 6 && e.type === "pointerup") tap(e.clientX, e.clientY);
  };
  c.onpointerup = up;
  c.onpointercancel = up;
  c.addEventListener("wheel", (e) => {
    e.preventDefault();
    zoom(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0016)), e.clientX, e.clientY);
  }, { passive: false });
}

// ---- In words.

const chip = (k, away = !had(k)) => el("button", {
  className: `key${away ? " away" : ""}`, onclick: () => pick(["key", k], { fly: true }),
  "aria-pressed": g.picked?.[0] === "key" && g.picked[1] === k,
}, icon(shape(key(k).sort)), nameOf(k));
const line = (sort, text, more, onclick) => {
  const i = icon(shape(sort));
  i.style.color = COLORS[sort] ?? "";
  return el("li", {}, el("button", { onclick }, i, el("span", {}, text, more ? el("small", { textContent: more }) : "")));
};
const part = (title, lines) => (lines.length ? [el("h3", { textContent: title }), el("ul", {}, ...lines)] : []);
const keys = (title, all) => (all.length ? [el("h3", { textContent: title }), el("div", { className: "keys" }, ...all.map((k) => chip(k, false)))] : []);
const say = (text, quiet) => el("p", { textContent: text, className: quiet ? "quiet" : "" });
const placeLine = (n, more = "") => line(node(n).sort, node(n).name || node(n).sort, more, () => pick(["node", n], { fly: true }));
const wayLine = (i, from) => {
  const w = g.net.ways[i];
  const there = from === w.from ? w.to : w.from;
  const what = [
    w.many > 1 ? `${w.many}×` : "",
    isBarred(w) ? `asks for ${asked(w)}` : "",
    w.sight ? "only seen" : w.back ? "" : from === w.from ? "no way back" : "only from there",
    w.secret ? "hidden" : "",
  ].filter(Boolean).join(", ");
  return line("way", from === undefined ? `${node(w.from).name} – ${node(w.to).name}` : `${w.name || "Path"} to ${node(there).name}`, what, () => pick(["way", i], { fly: true }));
};
const tieLines = (all) => all.map((i) => line(g.ties_[i].sort, g.ties_[i].title, g.ties_[i].about, () => pick(["tie", i], { fly: true })));
const round = (i) => {
  const r = g.steps[i]?.round;
  if (r === undefined) return "Nobody gets here.";
  return r === 0 ? "Open from the start." : `Reached after ${many(r, "find")}.`;
};
const restsLine = () => {
  const tops = [...g.rests];
  return tops.length ? [el("p", {}, el("span", { textContent: "● ", style: `color:${RESTS}` }), `${many(tops.length, "place")} cannot be reached without it.`)] : [say("Everything else can be reached without it.", true)];
};
const goTo = (at) => at && button("Show it in the world", "M12 21c-4-5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6-6 11zM12 10h.01", () => {
  act("goto", `${at.area},${at.x},${at.y}`);
  shut();
  document.getElementById("world").focus();
});

function told() {
  const [sort, id] = g.picked;
  if (sort === "node") {
    const n = node(id);
    const by = g.by.get(id);
    const sure = g.sure[id]?.filter((k) => !g.net.have.includes(k) && key(k).sort === "ability") ?? [];
    const inside = n.inside !== null && g.inner < 0 && button("Go in", "M13 4h6v16h-6M4 12h10M10 8l4 4-4 4", () => enter(n.inside));
    return [n.name || n.sort, `${n.sort}, ${g.net.groups[n.group]?.name ?? ""}`, [inside, goTo(n.at)], [
      say(`${round(g.first.get(id))}${id === g.net.start ? " It all begins here." : by != null ? ` First by ${(g.net.ways[by].name || "the path").toLowerCase()} from ${node(g.net.ways[by].from === id ? g.net.ways[by].to : g.net.ways[by].from).name}.` : ""}`),
      ...n.about.filter(Boolean).map((t) => say(t, true)),
      ...(id === g.net.start ? [] : restsLine()),
      ...g.net.loose.filter((l) => l[0] === id).map((l) => say(`One can come here without ${names(l[1])}, which was not planned.`)),
      ...part("Here", n.finds.map((f) => line(f.sort, f.name, f.about, () => f.gives.length && pick(["key", f.gives[0]], { fly: true })))),
      ...part("On it", g.on[id].map((m) => placeLine(m, node(m).finds.map((f) => f.name).join(", ")))),
      ...part("Ways", g.ways[id].filter((i) => { const w = g.net.ways[i]; return node(w.to).on !== id && w.from !== w.to; }).map((i) => wayLine(i, id))),
      ...part("Stories", tieLines([...new Set([id, ...g.on[id]].flatMap((m) => g.ties[m]))])),
      ...keys("Everybody here has", sure),
      ...(n.words.length ? [el("h3", { textContent: "Words" }), say(n.words.join(", "), true)] : []),
    ]];
  }
  if (sort === "way") {
    const w = g.net.ways[id];
    const others = g.net.ways.flatMap((o, i) => (i !== id && ((o.from === w.from && o.to === w.to) || (o.from === w.to && o.to === w.from)) ? [i] : []));
    return [w.name || "Path", isBarred(w) ? "barred" : "open", [goTo(w.at)], [
      say([w.land ? "Nobody made it: the land just lies so." : WHY[w.why] ?? w.why, w.sight ? "One only sees through." : w.back ? "" : `Only from ${node(w.from).name} to ${node(w.to).name}: no way back.`, w.secret ? "Easily missed." : "", w.many > 1 ? `There are ${w.many} like it.` : ""].filter(Boolean).join(" ")),
      ...(isBarred(w) ? [say(`${w.bars.length ? `${w.bars.join(", ")}: asks` : "Asks"} for ${asked(w)}.`)] : []),
      ...(w.sight ? [] : restsLine()),
      ...keys("Opens with", [...new Set(w.asks.flat())]),
      ...part("Between", [w.from, w.to].map((n) => placeLine(n, round(g.first.get(n))))),
      ...part("Also there", others.map((i) => wayLine(i, w.from))),
      ...part("Stories", tieLines(g.ties_.flatMap((t, i) => (t.stops.some((s) => s.way === id) ? [i] : [])))),
    ]];
  }
  if (sort === "key") {
    const k = key(id);
    const start = g.net.have.includes(id);
    return [k.name, k.sort, [], [
      ...(k.about ? [say(k.about, true)] : []),
      ...(start ? [say("Had on coming here.")] : g.got.has(id) ? [say(`Found after ${many(g.steps[g.got.get(id)].round, "other find")}.`)] : k.sort === "hour" ? [] : [say("Found nowhere in this world.")]),
      ...(k.kind === "spent" ? [say("One is used up on each lock.")] : []),
      ...(g.got.has(id) ? restsLine() : []),
      ...part("Lies at", lies(id).map((n) => placeLine(n, round(g.first.get(n))))),
      ...part("Asked for by", asks(id).map((i) => wayLine(i))),
      ...part("Asked for inside", g.within[id].map((n) => placeLine(n))),
    ]];
  }
  if (sort === "tie") {
    const t = g.ties_[id];
    return [t.title, t.sort, [], [say(t.about, true), ...part("Stops", t.stops.map((s) => line(s.way !== null ? "way" : node(s.node)?.sort ?? "other", s.says, [s.node !== null ? node(s.node).name : "", s.needs.length ? `needs ${s.needs.join(" or ")}` : ""].filter(Boolean).join(", "), () => pick(s.way !== null ? ["way", s.way] : s.node !== null ? ["node", s.node] : null, { fly: true }))))]];
  }
  const w = g.weak[id];
  return [SORTS[w.sort] ?? w.sort, "weak", [], [
    say(w.says), ...part("Places", w.nodes.map((n) => placeLine(n))), ...part("Ways", w.ways.map((i) => wayLine(i))), ...keys("Finds", w.keys),
  ]];
}

/** Everything there is to find: the words to look in, its sort, and what is picked by it. */
function everything() {
  g.all ??= [
    ...g.net.nodes.map((n, i) => ({ sort: n.sort, text: n.name || n.sort, more: g.net.groups[n.group]?.name, words: [n.name, n.sort, ...n.words, ...n.finds.map((f) => f.name)], what: ["node", i], nodes: [i] })),
    ...g.net.nodes.flatMap((n, i) => n.finds.map((f) => ({ sort: f.sort, text: f.name, more: n.name, words: [f.name, f.sort], what: ["node", i], nodes: [i] }))),
    // The hurdles there are, by what they ask for.
    ...g.net.ways.flatMap((w, i) => (isBarred(w) ? [{ sort: `lock: ${asked(w)}`, icon: "way", text: w.name || "Way", more: `${node(w.from).name} – ${node(w.to).name}, asks for ${asked(w)}`, words: [w.name, asked(w), ...w.bars], what: ["way", i], nodes: [w.from, w.to], ways: [i] }] : [])),
    ...g.net.ways.flatMap((w, i) => (!w.back && !w.sight ? [{ sort: "one way", icon: "way", text: w.name || "Way", more: `${node(w.from).name} to ${node(w.to).name}`, words: [w.name, "one way"], what: ["way", i], nodes: [w.from, w.to], ways: [i] }] : [])),
    ...g.ties_.map((t, i) => ({ sort: t.sort, text: t.title, more: t.about, words: [t.title, t.sort], what: ["tie", i], nodes: t.stops.map((s) => s.node).filter((n) => n !== null), ways: t.stops.map((s) => s.way).filter((w) => w !== null) })),
  ];
  return g.all;
}
function search() {
  const box = el("input", { id: "net-find", type: "search", placeholder: "Search", "aria-label": "Search", value: g.asked ?? "", autocomplete: "off" });
  const sorts = el("div", { id: "net-sorts" });
  const out = el("ul", {});
  const all = everything();
  const refresh = () => {
    g.asked = box.value;
    const low = box.value.trim().toLowerCase();
    const by = all.filter((a) => !low || a.words.some((w) => w.toLowerCase().includes(low)));
    const counts = new Map();
    for (const a of by) counts.set(a.sort, (counts.get(a.sort) ?? 0) + 1);
    if (g.sort && !counts.has(g.sort)) counts.set(g.sort, 0);
    const held = [...sorts.children].indexOf(document.activeElement);
    sorts.replaceChildren(...[...counts].map(([sort, n]) => {
      const known = all.find((a) => a.sort === sort);
      return el("button", { className: "key", "aria-pressed": g.sort === sort, onclick: () => { g.sort = g.sort === sort ? null : sort; refresh(); } }, icon(shape(known?.icon ?? sort)), `${sort} ${n}`);
    }));
    sorts.children[held]?.focus();
    const hits = by.filter((a) => !g.sort || a.sort === g.sort);
    const on = low || g.sort;
    g.found = on ? { id: `${low}/${g.sort}`, nodes: new Set(hits.flatMap((a) => a.nodes)), ways: new Set(hits.flatMap((a) => a.ways ?? [])) } : null;
    out.replaceChildren(...(on ? hits.slice(0, 200).map((a) => line(a.icon ?? a.sort, a.text, a.more, () => pick(a.what, { fly: true }))) : []));
    draw();
  };
  box.oninput = refresh;
  refresh();
  return ["Search", "", [], [box, sorts, out]];
}
function weakList() {
  const by = new Map();
  g.weak.forEach((w, i) => by.set(w.sort, [...(by.get(w.sort) ?? []), i]));
  const parts = [...by].flatMap(([sort, all]) => part(SORTS[sort] ?? sort, all.map((i) => line("weak", g.weak[i].says, "", () => pick(["weak", i], { fly: true })))));
  return ["Weak spots", "", [], parts.length ? parts : [say("None found.", true)]];
}
function regions() {
  const all = g.net.groups.map((r, i) => [r, i, g.net.nodes.filter((n) => n.group === i).length]).filter((r) => r[2]);
  const fold = (which) => { g.folded = new Set(which); g.views = {}; lay(); look(whole()); side(); draw(); };
  const lines = all.map(([r, i, n]) => {
    const li = line("region", r.name, `${many(n, "place")}${g.folded.has(i) ? ", folded" : ""}`, () => {
      const f = new Set(g.folded);
      f.delete(i) || f.add(i);
      fold(f);
    });
    li.querySelector("svg").style.color = `hsl(${hue(i)} 45% 60%)`;
    li.firstChild.setAttribute("aria-pressed", !g.folded.has(i));
    return li;
  });
  return ["Regions", "", [
    button("Fold all", "M7 4l5 5 5-5M7 20l5-5 5 5", () => fold(all.map((r) => r[1]))),
    button("Unfold all", "M7 9l5-5 5 5M7 15l5 5 5-5", () => fold([])),
  ], [el("ul", {}, ...lines)]];
}

function panel(name) {
  if (name !== "search") g.found = null;
  g.panel = g.panel === name ? null : name;
  if (g.panel !== "picked") pick(null, { step: false });
  side();
  draw();
}
function side() {
  const of = { picked: () => g.picked && told(), search, weak: weakList, regions }[g.panel]?.();
  ui.side.hidden = !of;
  for (const [name, b] of Object.entries(ui.tabs)) b.setAttribute("aria-pressed", g.panel === name || (name === "map" && g.map));
  // What one was at is made anew or goes away.
  const held = ui.side.contains(document.activeElement);
  if (!of) {
    if (held) ui.canvas.focus();
    return;
  }
  const [name, sort, buttons, inside] = of;
  ui.side.replaceChildren(
    el("div", {}, g.panel === "picked" && g.from ? button("Back to the list", "M14 5l-7 7 7 7", () => panel(g.from), { style: "margin-left:-12px" }) : null, el("div", { className: "head" }, el("h2", { textContent: name }), sort && el("small", { textContent: sort })), ...buttons.filter(Boolean),
      button("Close", "M6 6l12 12M18 6L6 18", () => { g.panel = null; g.found = null; pick(null); side(); })),
    el("div", { id: "net-more" }, ...inside.filter(Boolean)),
  );
  if (held) ui.side.focus();
}

// ---- The order of things.

function step(to) {
  g.at = Math.max(0, Math.min(to, g.steps.length - 1));
  ui.slider.value = g.at;
  hand();
  draw();
}
/** To the find before or after this one. */
function jump(by) {
  const marks = [0, ...g.steps.flatMap((s, i) => (s.key !== null && s.node !== null ? [i] : [])), g.steps.length - 1];
  const to = by > 0 ? marks.find((m) => m > g.at) : marks.findLast((m) => m < g.at);
  step(to ?? g.at);
  const s = g.steps[g.at];
  if (s.node !== null && g.at < g.steps.length - 1) {
    const box = boxOf(s.node);
    const { w, h, top, bottom, right } = room();
    const [cx, cy] = [((box[0] + box[2]) / 2) * g.view.scale + g.view.x, ((box[1] + box[3]) / 2) * tall(g.view.scale) + g.view.y];
    // Only as far as needed to have it in sight.
    if (cx < 40 || cx > w - right - 40 || cy < top + 30 || cy > h - bottom - 30) {
      g.view.x += (w - right) / 2 - cx;
      g.view.y += (h - bottom + top) / 2 - cy;
    }
  }
}
function hand() {
  const s = g.steps[g.at];
  const places = g.net.nodes.reduce((n, _, i) => n + reached(i), 0);
  ui.count.textContent = `${places} / ${g.net.nodes.length}`;
  ui.slider.setAttribute("aria-valuetext", s?.node != null ? `${key(s.key)?.name ?? "to"} ${node(s.node).name}` : "");
  const order = [...g.net.keys.keys()].filter((k) => g.got.has(k) || asks(k).length).sort((a, b) => (g.got.get(a) ?? 1e9) - (g.got.get(b) ?? 1e9));
  const held = [...ui.hand.children].indexOf(document.activeElement);
  ui.hand.replaceChildren(...order.map((k) => chip(k)));
  ui.hand.children[held]?.focus({ preventScroll: true });
}

// ---- Coming and going.

function start() {
  if (!g.view) {
    const box = whole();
    look(box);
    // On a phone the whole is a mere smudge: the beginning of it, as large as shows how it branches.
    if (!g.map && g.view.scale < 0.18 && ui.canvas.clientWidth < 800) {
      const { h, top, bottom } = room();
      const middle = (top + h - bottom) / 2;
      g.view = { scale: 0.18, x: 12, y: middle - ((box[1] + box[3]) / 2) * tall(0.18) };
    }
  }
}
function opened() {
  ui.name.textContent = g.net.name;
  ui.back.hidden = !trail.length;
  ui.slider.max = g.steps.length - 1;
  ui.slider.value = g.at;
  ui.tabs.map.hidden = !g.net.grounds.length;
  ui.tabs.weak.replaceChildren(icon(ICONS.weak), ...(g.weak.length ? [el("b", { textContent: g.weak.length })] : []));
  side();
  hand();
  start();
  draw();
}
function open(inner) {
  if (!load(inner)) return false;
  opened();
  return true;
}
function enter(inner) {
  const from = g;
  if (!open(inner)) return;
  trail.push(from);
  ui.back.hidden = false;
}
function leave() {
  const to = trail.pop();
  if (!to) return shut();
  // The program has to know as well which one is open.
  graph_open(to.inner);
  g = to;
  opened();
}
let watch = 0;
/** Nothing beneath can be reached while the graph lies over it. */
const others = (inert) => {
  for (const e of document.body.children) if (e !== ui.root && e.id !== "failed") e.inert = inert;
};
function shut() {
  ui.root.hidden = true;
  clearInterval(watch);
  act("behind", "");
  others(false);
  document.getElementById("graph").focus();
}

function build() {
  const canvas = el("canvas", { tabIndex: 0, "aria-label": "How it hangs together" });
  const tabs = {
    weak: button("Weak spots", ICONS.weak, () => panel("weak")),
    search: button("Search", "M10.5 4a6.5 6.5 0 1 0 .1 0M15.5 15.5L20 20", () => { panel("search"); if (innerWidth >= 800) document.getElementById("net-find")?.focus(); }),
    regions: button("Regions", ICONS.region, () => panel("regions")),
    map: button("On the map", "M9 4L3 6.5V20l6-2.5 6 2.5 6-2.5V4l-6 2.5zM9 4v13.5M15 6.5V20", () => {
      g.views[g.map] = g.view;
      g.map = !g.map;
      g.view = g.views[g.map] ?? null;
      side();
      start();
      draw();
    }),
  };
  const back = button("Back", "M14 5l-7 7 7 7", leave);
  const name = el("span", { id: "net-name" });
  const slider = el("input", { type: "range", min: 0, step: 1, "aria-label": "How far one has come", oninput: () => step(+slider.value) });
  const count = el("output", { title: "Places reached" });
  const hands = el("div", { id: "net-hand", role: "group", "aria-label": "What one has" });
  const foot = el("div", { id: "net-foot" }, el("div", { className: "row" },
    button("The find before", "M14 5l-7 7 7 7", () => jump(-1)), slider, button("The next find", "M10 5l7 7-7 7", () => jump(1)), count,
    button("All of it", "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", () => { look(whole()); draw(); })), hands);
  const sidePart = el("section", { id: "net-side", "aria-live": "polite", tabIndex: -1, hidden: true });
  const root = el("section", { id: "net", tabIndex: -1, hidden: true, "aria-label": "How the world hangs together" }, canvas,
    el("div", { id: "net-top" }, el("div", {}, back, el("span", { style: "width:8px" }), name), el("div", {}, ...Object.values(tabs), button("Close", "M6 6l12 12M18 6L6 18", shut))),
    sidePart, foot);
  root.onkeydown = (e) => {
    if (e.key === "Escape") g.panel || g.picked ? (g.panel = null, g.found = null, pick(null)) : leave();
    else if (e.target === canvas && e.key === "ArrowRight") jump(1);
    else if (e.target === canvas && e.key === "ArrowLeft") jump(-1);
    else if (e.target === canvas && "+-".includes(e.key)) zoom(e.key === "+" ? 1.3 : 1 / 1.3, canvas.clientWidth / 2, canvas.clientHeight / 2);
    else return;
    e.stopPropagation();
  };
  listen(canvas);
  document.body.append(root);
  new ResizeObserver(draw).observe(canvas);
  ui = { root, canvas, name, back, tabs, slider, count, hand: hands, foot, side: sidePart };
}
async function begin() {
  if (!ui) {
    try {
      await style("graph.css");
    } catch {
      return tell("This did not load. Try it again.");
    }
    if (!ui) build();
  }
  if (worlds() < 1) return tell("The world is still being made.");
  ui.root.hidden = false;
  if (!fresh()) {
    ui.root.hidden = true;
    return tell("Nothing is known of how this world hangs together.");
  }
  draw();
  // Nobody sees the world beneath, so it need only be drawn now and then.
  act("behind", "yes");
  others(true);
  // Another world may be on its way.
  clearInterval(watch);
  watch = setInterval(fresh, 500);
  ui.canvas.focus({ preventScroll: true });
}
/** How many worlds there were by now. The program itself may not have come yet. */
function worlds() {
  try {
    return JSON.parse(state() || "{}").made ?? 0;
  } catch {
    return 0;
  }
}
/** Sees to it that what is open is of the world there is now. */
function fresh() {
  const now = worlds();
  if (now === made) return true;
  if (!open(-1)) return false;
  // Not of the world before.
  trail = [];
  ui.back.hidden = true;
  made = now;
  return true;
}
document.getElementById("graph").onclick = begin;
