import { T, D, tile } from '../content';
import { evalReq, type Caps } from '../core/req';
import type { Dimension, LogicGraph } from '../core/types';
import type { Rng } from '../core/rng';
import type { ST } from './stackBase';

export const FLOWER_RANGE = 4;
export const HOOKSHOT_RANGE = 5;

export function landings(dim: Dimension, from: number, range: number, blocked: (i: number) => boolean): number[] {
  const x = from % dim.w, y = Math.floor(from / dim.w), out: number[] = [];
  const at = (x: number, y: number) => y * dim.w + x;
  const clear = (i: number) => dim.region[i] === dim.region[from] && !blocked(i) &&
    ((!dim.solid[i] && Math.abs(dim.elev[i]-dim.elev[from]) <= 1) || ((tile(dim.ground[i]).liquid || dim.ground[i] === T.CHASM) && dim.elev[i] <= dim.elev[from]));
  if (dim.region[from] < 0 || dim.solid[from] || dim.ground[from] === T.CHASM || tile(dim.ground[from]).liquid || !clear(from)) return out;
  for (let ny = Math.max(0, y-range); ny <= Math.min(dim.h-1, y+range); ny++)
    for (let nx = Math.max(0, x-range); nx <= Math.min(dim.w-1, x+range); nx++) {
      const dx = nx-x, dy = ny-y, d2 = dx*dx+dy*dy, end = at(nx,ny);
      if (!d2 || d2 > range*range || dim.solid[end] || dim.ground[end] === T.CHASM || tile(dim.ground[end]).liquid || !clear(end)) continue;
      const ax = Math.abs(dx), ay = Math.abs(dy), sx = Math.sign(dx), sy = Math.sign(dy);
      let ix = 0, iy = 0, ok = true;
      while (ix < ax || iy < ay) {
        const cx = x+ix*sx, cy = y+iy*sy, tx = (2*ix+1)*ay, ty = (2*iy+1)*ax;
        if (tx === ty && (!clear(at(cx+sx,cy)) || !clear(at(cx,cy+sy)))) { ok = false; break; }
        if (tx <= ty) ix++;
        if (tx >= ty) iy++;
        if (!clear(at(x+ix*sx,y+iy*sy))) { ok = false; break; }
      }
      if (ok) out.push(end);
    }
  return out;
}

export function addFlower(dim: Dimension, i: number): void {
  dim.objects.push({id: `flower.${dim.id}.${i}`, kind: 'entrance', style: 'launch-flower', label: 'Launch flower',
    x: i % dim.w, y: Math.floor(i / dim.w)});
}

interface Chasm {
  cells: number[];
  banks: number;
  flowers: number[];
}

function around(w: number, h: number, i: number): number[] {
  const x = i % w, y = Math.floor(i / w), out: number[] = [];
  if (x > 0) out.push(i - 1);
  if (x + 1 < w) out.push(i + 1);
  if (y > 0) out.push(i - w);
  if (y + 1 < h) out.push(i + w);
  return out;
}

function surrounding(w: number, h: number, i: number): number[] {
  const x = i % w, y = Math.floor(i / w), out: number[] = [];
  for (let yy = Math.max(0, y - 1); yy <= Math.min(h - 1, y + 1); yy++) {
    for (let xx = Math.max(0, x - 1); xx <= Math.min(w - 1, x + 1); xx++) out.push(yy * w + xx);
  }
  return out;
}

function distance(w: number, a: number, b: number): number {
  return (a % w - b % w) ** 2 + (Math.floor(a / w) - Math.floor(b / w)) ** 2;
}

function launchSites(w: number, cells: number[], free: boolean[], groups: number, circuit: boolean, rng: Rng): number[] | undefined {
  const sites: [number, number][][] = Array.from({ length: groups }, () => []);
  const edges: [number, number, number][] = [];
  for (let i = 0; i < cells.length; i++) {
    const a = cells[i];
    if (a < 0 || !free[i]) continue;
    let reaches = 0;
    for (let j = 0; j < cells.length; j++) {
      const b = cells[j];
      if (b < 0 || a === b) continue;
      const d = distance(w, i, j);
      if (d <= FLOWER_RANGE ** 2) {
        reaches |= 1 << b;
        if (a < b && free[j]) edges.push([d, i, j]);
      }
    }
    if (reaches) sites[a].push([i, reaches]);
  }
  if (sites.some(options => !options.length)) return;
  if (circuit) {
    const all = (1 << groups) - 1;
    for (let attempt = 0; attempt < 48; attempt++) {
      const chosen = sites.map(options => rng.pick(options));
      const asymmetric = chosen.some(([, to], a) => chosen.some(([, back], b) => (to & (1 << b)) && !(back & (1 << a))));
      if (asymmetric && chosen.every((_, start) => {
        let seen = 1 << start;
        for (let step = 0; step < groups; step++) {
          chosen.forEach(([, next], g) => { if (seen & (1 << g)) seen |= next; });
        }
        return seen === all;
      })) return chosen.map(([i]) => i);
    }
  }
  const components = sites.map((_, g) => g), flowers: number[] = [];
  edges.sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]);
  for (const [, i, j] of edges) {
    const a = cells[i], b = cells[j], from = components[a], to = components[b];
    if (from === to) continue;
    for (const [start, group, target] of [[i, a, b], [j, b, a]]) {
      if (!sites[group].some(([s, reach]) => flowers.includes(s) && (reach & (1 << target)))) flowers.push(start);
    }
    for (let g = 0; g < groups; g++) if (components[g] === to) components[g] = from;
  }
  if (components.every(id => id === components[0])) return flowers;
}

/** A single irregular shore, with radial lobes and inward rock spurs on every side. */
function cavernShore(w: number, h: number, free: boolean[], rng: Rng): number[] {
  const bearings = [[128, 0], [118, 49], [91, 91], [49, 118], [0, 128], [-49, 118], [-91, 91], [-118, 49],
  [-128, 0], [-118, -49], [-91, -91], [-49, -118], [0, -128], [49, -118], [91, -91], [118, -49]];
  const first = rng.int(16), second = (first + rng.range(5, 10)) % 16;
  const polygon = bearings.map(([dx, dy], i) => {
    const r = i === first || i === second ? rng.range(58, 72) : rng.range(88, 106);
    return [w * 128 + Math.trunc(dx * (w - 1) * r / 100), h * 128 + Math.trunc(dy * (h - 1) * r / 100)];
  });
  const cells = Array<number>(w * h).fill(0);
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const px = x * 256 + 128, py = y * 256 + 128;
    let inside = false;
    for (let k = 0; k < polygon.length; k++) {
      const [ax, ay] = polygon[k], [bx, by] = polygon[(k + 1) % polygon.length];
      if ((ay > py) !== (by > py)) {
        const cross = (bx - ax) * (py - ay) - (px - ax) * (by - ay);
        if (by > ay && cross > 0 || by < ay && cross < 0) inside = !inside;
      }
    }
    if (inside) cells[y * w + x] = -1;
  }
  for (let i = 0; i < cells.length; i++) {
    if (free[i] || cells[i] >= 0) continue;
    let nearest = Infinity, direction = 0;
    for (const step of [-1, 1, -w, w]) {
      let len = 1;
      while (cells[i + len * step] < 0) len++;
      if (len < nearest) { nearest = len; direction = step; }
    }
    for (let k = 0; k < nearest; k++) cells[i + k * direction] = 0;
  }
  return cells;
}

function taperedCavern(w: number, h: number, cells: number[]): boolean {
  const rows = Array<number>(h).fill(0), cols = Array<number>(w).fill(0);
  cells.forEach((v, i) => { if (v !== 0) { rows[Math.floor(i / w)]++; cols[i % w]++; } });
  const usedRows = rows.filter(n => n > 0), usedCols = cols.filter(n => n > 0);
  const area = usedRows.length * usedCols.length;
  return area < 80 || usedRows.reduce((a, b) => a + b, 0) * 100 <= area * 84
    && Math.max(usedRows[0], usedRows[usedRows.length - 1]) <= Math.ceil(usedCols.length / 2)
    && Math.max(usedCols[0], usedCols[usedCols.length - 1]) <= Math.ceil(usedRows.length / 2);
}

/** Grow isolated pieces of rock between two jagged banks, preserving protected walkable approaches. */
export function chasmLayout(w: number, h: number, enclosed: boolean, free: boolean[], rng: Rng): Chasm | undefined {
  if (w < 8 || h < 6) return;
  const banks = enclosed ? 1 : 2, circuit = rng.chance(0.20);
  for (let attempt = 0; attempt < 8; attempt++) {
    const cells = enclosed ? cavernShore(w, h, free, rng) : Array<number>(w * h).fill(-1);
    if (!enclosed) {
      let left = 1, right = 1;
      for (let y = 0; y < h; y++) {
        left = Math.max(1, Math.min(left + rng.range(-1, 1), Math.min(w >> 2, 4)));
        right = Math.max(1, Math.min(right + rng.range(-1, 1), Math.min(w >> 2, 4)));
        let l = left, r = w - right;
        for (let x = 0; x < w; x++) if (!free[y * w + x]) {
          if (x < (w >> 1)) l = Math.max(l, x + 1); else r = Math.min(r, x);
        }
        for (let x = 0; x < w; x++) {
          if (x < l) cells[y * w + x] = 0;
          else if (x >= r) cells[y * w + x] = banks - 1;
        }
      }
      if (cells.some((v, i) => v === 0 && around(w, h, i).some(j => cells[j] === 1))) continue;
    }
    const desired = w * h >= 140 ? 4 : w * h >= 90 ? 3 : 2, seeds: number[] = [];
    for (let n = 0; n < desired; n++) {
      const candidates = cells.flatMap((v, i) => i >= w && i < w * (h - 1) && v < 0 && surrounding(w, h, i).every(j => cells[j] < 0)
        && seeds.every(s => distance(w, s, i) >= 9) ? [i] : []);
      const seed = rng.pick(candidates);
      if (seed === undefined) break;
      cells[seed] = banks + n;
      seeds.push(seed);
    }
    if (seeds.length < 2) continue;
    const sizes: number[] = [];
    let irregular = 0;
    seeds.forEach((seed, n) => {
      const id = banks + n, target = n === 0 ? rng.range(2, 4) : rng.range(5, 11);
      let island = [seed];
      while (island.length < target) {
        const frontier: number[] = [];
        for (const i of island) for (const j of around(w, h, i)) {
          if (j < w || j >= w * (h - 1) || cells[j] >= 0 || frontier.includes(j)) continue;
          if (surrounding(w, h, j).every(k => cells[k] < 0 || cells[k] === id)) frontier.push(j);
        }
        const next = rng.pick(frontier);
        if (next === undefined) break;
        cells[next] = id;
        island.push(next);
      }
      const xs = island.map(i => i % w), ys = island.map(i => Math.floor(i / w));
      const x0 = Math.min(...xs), x1 = Math.max(...xs), y0 = Math.min(...ys), y1 = Math.max(...ys);
      if (x1 > x0 && y1 > y0) {
        if ((x1 - x0 + 1) * (y1 - y0 + 1) === island.length) {
          const corner = [y0 * w + x0, y0 * w + x1, y1 * w + x0, y1 * w + x1][rng.int(4)];
          cells[corner] = -1;
          island = island.filter(i => i !== corner);
        }
        irregular++;
      }
      sizes.push(island.length);
    });
    if (!irregular || sizes.every(s => s === sizes[0]) || enclosed && (sizes.filter(s => s >= 2).length < 2 || w * h >= 120 && irregular < 2)) continue;
    if (enclosed) {
      let start: number | undefined;
      for (let i = 0; i < cells.length && start === undefined; i++) if (cells[i] >= banks) start = around(w, h, i).find(j => cells[j] < 0);
      if (start === undefined) continue;
      const gap = new Set([start]), todo = [start];
      while (todo.length) for (const j of around(w, h, todo.pop()!)) {
        if (!gap.has(j) && cells[j] < 0) { gap.add(j); todo.push(j); }
      }
      if (cells.some((v, i) => v >= banks && surrounding(w, h, i).some(j => cells[j] < 0 && !gap.has(j)))) continue;
      cells.forEach((v, i) => { if (v < 0 && !gap.has(i)) cells[i] = 0; });
      if (!taperedCavern(w, h, cells)) continue;
    }
    const flowers = launchSites(w, cells, free, banks + seeds.length, circuit, rng);
    if (flowers) return { cells, banks, flowers };
  }
}

export function paintChasm(d: Dimension, tiles: number[], plan: Chasm): void {
  for (let k = 0; k < tiles.length; k++) {
    const i = tiles[k], land = plan.cells[k];
    if (land < 0) { d.ground[i] = T.CHASM; d.solid[i] = 1; d.deco[i] = D.NONE; }
    else if (land >= plan.banks) { d.ground[i] = T.FLOATSTONE; d.deco[i] = D.NONE; }
  }
  for (const site of plan.flowers) {
    const i = tiles[site];
    d.deco[i] = D.NONE;
    addFlower(d, i);
  }
}

export function seedUnderworld(st: ST): void {
  const d = st.dim, used = new Set(d.objects.map(o => o.y * d.w + o.x));
  for (const candidates of st.interior) {
    sizes: for (const [w, h] of [[18, 13], [13, 18], [16, 11], [11, 16], [13, 10], [10, 13], [12, 8], [8, 12], [10, 8], [8, 10], [8, 7]]) {
      const cut = Math.floor(Math.min(w, h) / 3);
      const inset = (k: number) => Math.min(k % w, w - 1 - k % w) + Math.min(Math.floor(k / w), h - 1 - Math.floor(k / w));
      const footprint = Array.from({ length: w * h }, (_, k) => k).filter(k => inset(k) >= cut);
      for (const c of candidates) {
        const x = c % d.w - (w >> 1), y = Math.floor(c / d.w) - (h >> 1);
        if (x < 0 || y < 0 || x + w > d.w || y + h > d.h) continue;
        const at = (k: number) => (y + Math.floor(k / w)) * d.w + x + k % w;
        if (!footprint.every(k => {
          const i = at(k);
          return !d.solid[i] && d.region[i] === d.region[c] && d.elev[i] === d.elev[c] && !st.barriers.has(i);
        })) continue;
        const tiles = Array.from({ length: w * h }, (_, k) => at(k));
        const free = tiles.map((i, k) => inset(k) > cut && d.ground[i] === T.CAVE && !st.reserved[i] && !used.has(i) && !st.anchors.has(i));
        if (free.filter(Boolean).length < Math.floor(w * h / 3)) continue;
        const plan = chasmLayout(w, h, true, free, st.rng);
        if (plan) { paintChasm(d, tiles, plan); break sizes; }
      }
    }
  }
}

interface RouteLayer {
  dim: Dimension;
  barriers: Map<number, string>;
  anchors: Map<number, string>;
}

function reachable(start: number, edges: Set<number>[]): Set<number> {
  const seen = new Set([start]), todo = [start];
  while (todo.length) for (const j of edges[todo.pop()!]) {
    if (!seen.has(j)) { seen.add(j); todo.push(j); }
  }
  return seen;
}

/** Condense walking. Directed flights and free physical exits can complete different return routes. */
export function checkRoutes(layers: RouteLayer[], graph: LogicGraph, problems: string[]): void {
  if (!layers.some(l => l.dim.objects.some(f => f.style === 'launch-flower'))) return;
  let count = 0;
  const areas = layers.map(({ dim: d, barriers }) => {
    const area = new Int32Array(d.ground.length).fill(-1);
    const floor = (i: number) => !d.solid[i] && !barriers.has(i) && d.zone[i] >= 0;
    for (let start = 0; start < area.length; start++) {
      if (area[start] >= 0 || !floor(start)) continue;
      const id = count++, todo = [start];
      area[start] = id;
      while (todo.length) for (const j of around(d.w, d.h, todo.pop()!)) {
        if (area[j] < 0 && d.zone[j] === d.zone[start] && floor(j)) {
          area[j] = id; todo.push(j);
        }
      }
    }
    return area;
  });
  const forward = Array.from({ length: count }, () => new Set<number>());
  const backward = Array.from({ length: count }, () => new Set<number>());
  const join = (a: number, b: number) => {
    if (a >= 0 && b >= 0 && a !== b) { forward[a].add(b); backward[b].add(a); }
  };
  const emptyCaps: Caps = { inv: new Map(), renewable: new Set(), anyTime: graph.timeFlows };
  const free = new Map(graph.edges.filter(e => !e.lock && evalReq(e.req, emptyCaps, {})).map(e => [e.id, e]));
  const dims = new Map(layers.map((l, k) => [l.dim.id, k]));
  const flowerZones: { loc: string; anchor: number; parts: Set<number> }[] = [];
  layers.forEach(({ dim: d, barriers, anchors }, k) => {
    const area = areas[k], zones = new Map<number, Set<number>>();
    for (const f of d.objects) {
      const i = f.y * d.w + f.x;
      if (f.style === 'launch-flower') {
        const targets = landings(d, i, FLOWER_RANGE, j => barriers.has(j) || !d.solid[j] && d.zone[j] !== d.zone[i]);
        if (area[i] < 0 || !targets.length) {
          problems.push(`${f.id} has no accessible flower landing in ${d.name}`);
          continue;
        }
        if (!zones.has(d.zone[i])) zones.set(d.zone[i], new Set());
        for (const j of targets) join(area[i], area[j]);
      } else if (f.to && f.edgeId) {
        const e = free.get(f.edgeId), dest = dims.get(f.to.dim);
        if (!e || dest === undefined || f.req && !evalReq(f.req, emptyCaps, {})) continue;
        const target = layers[dest].dim, j = f.to.y * target.w + f.to.x;
        const here = d.zoneLoc[d.zone[i]], there = target.zoneLoc[target.zone[j]];
        if (here === e.a && there === e.b || !e.oneWay && here === e.b && there === e.a) join(area[i], areas[dest][j]);
      }
    }
    const visited = new Set<number>();
    for (const [start, id] of barriers) {
      const e = free.get(id);
      if (!e || visited.has(start)) continue;
      const a = new Set<number>(), b = new Set<number>(), todo = [start];
      visited.add(start);
      while (todo.length) for (const j of around(d.w, d.h, todo.pop()!)) {
        if (barriers.get(j) === id && !visited.has(j)) { visited.add(j); todo.push(j); }
        if (area[j] < 0) continue;
        const loc = d.zoneLoc[d.zone[j]];
        if (loc === e.a) a.add(area[j]);
        if (loc === e.b) b.add(area[j]);
      }
      for (const from of a) for (const to of b) {
        join(from, to);
        if (!e.oneWay) join(to, from);
      }
    }
    if (zones.size) {
      area.forEach((part, i) => { if (part >= 0) zones.get(d.zone[i])?.add(part); });
      for (const [z, parts] of zones) {
        const loc = d.zoneLoc[z], tile = [...anchors].find(([, id]) => id === loc)?.[0];
        flowerZones.push({ loc, anchor: tile === undefined ? -1 : area[tile], parts });
      }
    }
  });
  for (const { loc, anchor, parts } of flowerZones) {
    if (anchor < 0) problems.push(`Flower zone ${loc} has no accessible anchor`);
    else if (parts.size > 1) {
      const from = reachable(anchor, forward), to = reachable(anchor, backward);
      if ([...parts].some(i => !from.has(i) || !to.has(i))) {
        problems.push(`Flower landings in ${loc} leave an unreachable or trapped walking area`);
      }
    }
  }
}
