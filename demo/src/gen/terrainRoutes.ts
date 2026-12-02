import { D, T } from '../core/types';
import { frozenField, fieldOf, lowsOf, faceReach, liftAt, stepMask, wallCutAt, isWallG, thinPairs } from '../core/shape';
import { tile } from '../content';
import { hasDryCrest, diagRoom, jambAt } from './settle';
import { thinAt } from '../core/shape';
import type { ST } from './stackBase';

const fitsCut = (dim: ST['dim'], i: number) => wallCutAt(dim,i) && !jambAt(dim,i) && !thinAt(dim,i,1) && diagRoom(dim,i);

function fitStream(st: ST, start: number, level: number, changed: number[]): boolean {
  const { dim, flow, river, w } = st, n = flow.length, dir = flow[start];
  const across = dir % 2 ? 1 : w, section = [start];
  const neighbors = (i: number) => [i % w ? i - 1 : -1, i % w + 1 < w ? i + 1 : -1, i - w, i + w].filter(j => j >= 0 && j < n);
  if (dir) for (const delta of [-across, across]) for (let j = start + delta; j >= 0 && j < n; j += delta) {
    if ((across === 1 && Math.floor(j / w) !== Math.floor(start / w)) || !flow[j] || flow[j] % 2 !== dir % 2 || !tile(dim.ground[j]).liquid) break;
    section.push(j);
  }
  if (section.some(i => neighbors(i).some(j => !tile(dim.ground[j]).liquid && dim.elev[j] < level))) {
    const adjoining = neighbors(start).filter(j => river[j] === river[start]);
    if (section.length < 2 || !adjoining.length) return false;
    const around = [adjoining[0]];
    for (let k = 0; k < around.length; k++) for (const j of neighbors(around[k])) {
      if (j !== start && Math.abs(j % w - start % w) <= 1 && Math.abs(Math.floor(j / w) - Math.floor(start / w)) <= 1 &&
          river[j] === river[start] && !around.includes(j)) around.push(j);
    }
    if (!adjoining.every(j => around.includes(j))) return false;
    dim.ground[start] = dim.kind === 'underworld' ? T.CAVE : T.STONE;
    dim.elev[start] = level;
    river[start] = 0; flow[start] = 0;
    if (dim.flow) dim.flow[start] = 0;
  } else {
    for (const j of section) if (dim.elev[j] < level) { dim.elev[j] = level; changed.push(j); }
  }
  return true;
}

// Extend clipped headlands into adjacent sea using the existing rock elevation.
// Structural walls can borrow space at their own footing or end at the cliff.
export function fitCoast(st: ST): void {
  const bed = st.terrain;
  if (!bed) return;
  const { dim, w, h } = st,
    n = w * h,
    walk = dim.solid.slice();
  dim.solid.fill(1);
  const field = fieldOf(dim);
  let highest = 0;
  for (let i = 0; i < n; i++) highest = Math.max(highest, liftAt(dim, i));
  const reach = Math.max(1, faceReach(field.pat, highest));
  let mask = stepMask(dim, reach);
  const foundation = new Uint8Array(n);
  while (true) {
    const next: number[] = [];
    for (let i = 0; i < n; i++) {
      if (!mask[i] || tile(dim.ground[i]).liquid) continue;
      for (const [a, b] of thinPairs(dim, i)) {
        let changed = false;
        for (const j of [a, b]) {
          if (dim.ground[j] === T.DEEP && walk[j] && !st.reserved[j] && bed[j] > dim.elev[j]) {
            dim.elev[j] = bed[j];
            dim.ground[j] = T.STONE;
            st.fillAt[j] = -1;
          } else if (st.river[j] && tile(dim.ground[j]).liquid && bed[j] > dim.elev[j]) {
            if (st.reserved[j] || st.barriers.has(j) || !fitStream(st, j, bed[j], next)) continue;
          } else if (
            isWallG(dim.ground[i]) &&
            st.owner[i] >= 0 &&
            st.owner[i] === st.owner[j] &&
            bed[i] === bed[j] &&
            !tile(dim.ground[j]).liquid &&
            walk[j] &&
            !st.reserved[j] &&
            !foundation[j] &&
            !isWallG(dim.ground[j])
          ) {
            dim.elev[j] = dim.elev[i];
            dim.ground[j] = dim.ground[i];
            walk[j] = 1;
            st.border[j] = 1;
            dim.deco[j] = 0;
          } else continue;
          next.push(j, i);
          changed = true;
          break;
        }
        if (!changed && isWallG(dim.ground[i])) {
          dim.elev[i] = bed[i];
          dim.ground[i] = dim.kind === 'underworld' ? T.CAVE : T.STONE;
          foundation[i] = 1;
          next.push(i);
        }
      }
    }
    if (!next.length) break;
    mask = new Uint8Array(n);
    for (const i of next) {
      const x = i % w,
        y = Math.floor(i / w);
      mask.fill(1, y * w + Math.max(0, x - reach), y * w + Math.min(w, x + reach + 1));
      for (let t = Math.max(0, y - reach); t <= Math.min(h - 1, y + reach); t++) mask[t * w + x] = 1;
    }
  }
  dim.solid = walk;
}

// Label natural landings, grow across the faces between them, then open the
// shortest flights needed to connect those landings within each playable region.
export function shapeRoutes(st: ST): void {
  const { dim, w, h } = st,
    n = w * h;
  const face = new Uint8Array(n),
    terminal = new Uint8Array(n);
  const adjacent = (i: number) => [i % w ? i - 1 : -1, (i % w) + 1 < w ? i + 1 : -1, i >= w ? i - w : -1, i + w < n ? i + w : -1];

  const oldSolid = dim.solid;
  dim.solid = new Uint8Array(n).fill(1);
  dim.cut = Uint8Array.from(dim.solid, (_, i) => Number(fitsCut(dim, i)));
  const field = fieldOf(dim);
  let highest = 0;
  for (let i = 0; i < n; i++) highest = Math.max(highest, liftAt(dim, i));
  const near = stepMask(dim, Math.max(1, faceReach(field.pat, highest)));
  const gap = (v: number) => Math.max(-v, v - 16, 0);
  for (let i = 0; i < n; i++) {
    if (oldSolid[i] || !near[i] || tile(dim.ground[i]).liquid) continue;
    const lows = lowsOf(field, i % w, Math.floor(i / w));
    face[i] = Number(
      lows.some(
        (q) =>
          Math.max(q.ox - 16, -q.ox - 16) < q.rx &&
          Math.max(q.oy - 16, -q.oy - 16) < q.ry &&
          (q.cx === undefined || q.cy === undefined || gap(q.cx) + gap(q.cy) < 16 + q.rx + q.ry),
      ),
    );
  }
  dim.solid = oldSolid;
  for (const gate of st.barriers.keys()) {
    terminal[gate] = 1;
    for (const j of adjacent(gate)) if (j >= 0) terminal[j] = 1;
  }
  for (const mouths of st.mouths) for (const i of mouths) terminal[i] = 1;
  const passable = (i: number) => !dim.solid[i] && !st.barriers.has(i);
  const landing = (i: number) => !face[i] || terminal[i] || tile(dim.ground[i]).liquid || st.bridge[i];
  const label = new Int32Array(n).fill(-1),
    queue: number[] = [],
    groups: number[] = [];
  for (let start = 0; start < n; start++) {
    if (label[start] >= 0 || !passable(start) || !landing(start)) continue;
    const id = groups.length;
    groups.push(id);
    label[start] = id;
    let cursor = queue.length;
    queue.push(start);
    while (cursor < queue.length) {
      const i = queue[cursor++];
      for (const j of adjacent(i))
        if (j >= 0 && label[j] < 0 && passable(j) && landing(j) && st.owner[j] === st.owner[i] && dim.elev[j] === dim.elev[i]) {
          label[j] = id;
          queue.push(j);
        }
    }
  }
  const prev = new Int32Array(n).fill(-1),
    dist = new Int32Array(n);
  const crossings: [number, number, number][] = [];
  for (let k = 0; k < queue.length; k++) {
    const i = queue[k];
    for (const j of adjacent(i)) {
      if (j < 0 || !passable(j) || st.owner[j] !== st.owner[i]) continue;
      if (label[j] < 0) {
        label[j] = label[i];
        prev[j] = i;
        dist[j] = dist[i] + 1;
        queue.push(j);
      } else if (label[j] !== label[i] && i < j) crossings.push([dist[i] + dist[j], i, j]);
    }
  }
  const root = (i: number) => {
    while (i !== groups[i]) {
      groups[i] = groups[groups[i]];
      i = groups[i];
    }
    return i;
  };
  const stairs = new Uint8Array(n);
  crossings.sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]);
  for (const [, i, j] of crossings) {
    const a = root(label[i]),
      b = root(label[j]);
    if (a === b) continue;
    groups[b] = a;
    for (let t of [i, j])
      while (t >= 0 && face[t] && !stairs[t]) {
        stairs[t] = 1;
        t = prev[t];
      }
  }
  for (let i = 0; i < n; i++) {
    if (!face[i] || dim.solid[i] || tile(dim.ground[i]).liquid || st.bridge[i]) continue;
    if (stairs[i] || terminal[i]) {
      dim.deco[i] = D.NONE;
      dim.ground[i] = T.STAIRS;
    } else {
      dim.solid[i] = 1;
      st.border[i] = 1;
    }
  }
  dim.cut = Uint8Array.from(dim.solid, (solid, i) => Number(!!solid && fitsCut(dim, i)));
}

export function finishRoutes(st: ST): void {
  const dim = st.dim;
  const { w, h } = dim,
    joins = new Set(dim.objects.filter((o) => o.kind === 'stairs' || o.kind === 'ledge' || o.kind === 'gate').map((o) => o.y * w + o.x));
  for (let i = 0; i < w * h; i++) {
    if (dim.solid[i] || joins.has(i) || dim.ground[i] === T.STAIRS) continue;
    const adjacent = [i % w ? i - 1 : -1, (i % w) + 1 < w ? i + 1 : -1, i - w, i + w];
    if (adjacent.some((j) => j >= 0 && j < w * h && !dim.solid[j] && !joins.has(j) && dim.ground[j] !== T.STAIRS && dim.elev[j] < dim.elev[i])) {
      if (tile(dim.ground[i]).bridge || tile(dim.ground[i]).liquid) dim.objects.push({ id: 'stair.' + i, kind: 'stairs', x: i % w, y: Math.floor(i / w), label: 'Stairs' });
      else {dim.ground[i] = T.STAIRS; dim.deco[i] = D.NONE;}
      joins.add(i);
    }
  }
  if (dim.cut) {
    for (let i=0;i<dim.cut.length;i++) if (dim.cut[i] && !fitsCut(dim,i)) dim.cut[i]=0;
    const field = frozenField(dim);
    for (let i=0;i<dim.cut.length;i++) if (dim.cut[i] && !hasDryCrest(dim,field,i)) dim.cut[i]=0;
  }
}
