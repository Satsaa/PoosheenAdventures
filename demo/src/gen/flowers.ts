import { T, D, tile } from '../content';
import { evalReq, type Caps } from '../core/req';
import type { Dimension, LogicGraph } from '../core/types';
import type { ST } from './stackBase';

export const FLOWER_RANGE = 4;
export const HOOKSHOT_RANGE = 5;

export function landings(dim: Dimension, from: number, range: number, blocked: (i: number) => boolean): number[] {
  const x = from % dim.w, y = Math.floor(from / dim.w), out: number[] = [];
  const at = (x: number, y: number) => y * dim.w + x;
  const clear = (i: number) => dim.region[i] === dim.region[from] && !blocked(i) &&
    ((!dim.solid[i] && Math.abs(dim.elev[i]-dim.elev[from]) <= 1) || (tile(dim.ground[i]).liquid && dim.elev[i] <= dim.elev[from]));
  if (dim.region[from] < 0 || !clear(from)) return out;
  for (let ny = Math.max(0, y-range); ny <= Math.min(dim.h-1, y+range); ny++)
    for (let nx = Math.max(0, x-range); nx <= Math.min(dim.w-1, x+range); nx++) {
      const dx = nx-x, dy = ny-y, d2 = dx*dx+dy*dy, end = at(nx,ny);
      if (!d2 || d2 > range*range || dim.solid[end] || tile(dim.ground[end]).liquid || !clear(end)) continue;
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

export function seedUnderworld(st: ST): void {
  const d = st.dim, used = new Set(d.objects.map(o => o.y*d.w+o.x));
  for (const candidates of st.interior) {
    const longIsland = st.rng.chance(0.16);
    for (const c of candidates) {
      const x = c%d.w, y = Math.floor(c/d.w), iw = longIsland ? 4 : 2+x%2, ih = 2+y%2;
      if (x<2 || y<2 || x+iw+2>d.w || y+ih+2>d.h) continue;
      const area: number[] = [];
      for (let yy=y-2; yy<y+ih+2; yy++) for (let xx=x-2; xx<x+iw+2; xx++) area.push(yy*d.w+xx);
      if (!area.every(i => !d.solid[i] && d.region[i]===d.region[c] && d.elev[i]===d.elev[c] && d.ground[i]===T.CAVE &&
        !st.reserved[i] && !used.has(i) && !st.barriers.has(i) && !st.anchors.has(i))) continue;
      for (const i of area) {
        used.add(i);
        const xx = i%d.w, yy = Math.floor(i/d.w);
        if (xx===x-2 || yy===y-2 || xx===x+iw+1 || yy===y+ih+1) continue;
        d.deco[i] = D.NONE;
        if (xx<x || yy<y || xx>=x+iw || yy>=y+ih) { d.ground[i]=T.WATER; d.solid[i]=1; }
        else d.ground[i]=T.STONE;
      }
      d.deco[c-2] = D.NONE;
      addFlower(d,c-2); addFlower(d,longIsland ? c+iw-1+(ih-1)*d.w : c);
      break;
    }
  }
}

interface RouteLayer {
  dim: Dimension;
  barriers: Map<number, string>;
  anchors: Map<number, string>;
}

function neighbours(d: Dimension, i: number): number[] {
  const x = i % d.w, out: number[] = [];
  if (i >= d.w) out.push(i - d.w);
  if (i + d.w < d.ground.length) out.push(i + d.w);
  if (x > 0) out.push(i - 1);
  if (x + 1 < d.w) out.push(i + 1);
  return out;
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
      while (todo.length) for (const j of neighbours(d, todo.pop()!)) {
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
      while (todo.length) for (const j of neighbours(d, todo.pop()!)) {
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
