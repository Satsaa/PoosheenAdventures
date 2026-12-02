// Authored sediment contours and cell-local chips in 16-pixel design coordinates.
import { pnoise } from './ground';

type Path = readonly (readonly [number, number])[];

const SIDE: Path[] = [
  [[0, 0], [0, 16]],
  [[2, 0], [2, 3], [1, 5], [2, 9], [2, 16]],
  [[4, 0], [5, 4], [4, 7], [4, 12], [3, 14], [4, 16]],
  [[6, 0], [7, 4], [6, 8], [5, 11], [6, 16]],
  [[7, 0], [9, 4], [8, 7], [7, 10], [7, 16]],
  [[10, 0], [11, 3], [10, 6], [10, 10], [9, 13], [10, 16]],
  [[12, 0], [13, 4], [11, 8], [12, 11], [12, 16]],
  [[15, 0], [14, 4], [14, 9], [15, 12], [15, 16]],
  [[16, 0], [16, 16]],
];

const JOG: Path[] = [
  [[16, 0], [0, 16]],
  [[18, 0], [16, 3], [12, 6], [9, 10], [5, 13], [2, 16]],
  [[20, 0], [19, 2], [14, 6], [11, 10], [7, 13], [4, 16]],
  [[22, 0], [19, 4], [17, 5], [12, 11], [9, 12], [6, 16]],
  [[23, 0], [21, 4], [18, 6], [14, 11], [11, 12], [7, 16]],
  [[26, 0], [23, 3], [21, 6], [18, 8], [15, 12], [10, 16]],
  [[28, 0], [25, 4], [22, 7], [19, 9], [16, 13], [12, 16]],
  [[31, 0], [27, 5], [24, 7], [21, 11], [17, 14], [15, 16]],
  [[32, 0], [16, 16]],
];

const SIDE_END: Path[] = [
  [[0, 0], [0, 16], [16, 32]],
  [[2, 0], [2, 6], [1, 12], [2, 16], [6, 20], [9, 24], [12, 26], [16, 30]],
  [[4, 0], [4, 4], [3, 9], [4, 14], [8, 18], [10, 21], [14, 24], [16, 26]],
  [[6, 0], [6, 5], [5, 9], [6, 13], [10, 17], [12, 20], [16, 23]],
  [[7, 0], [8, 4], [7, 9], [8, 12], [11, 15], [13, 18], [16, 20]],
  [[10, 0], [10, 3], [9, 6], [10, 10], [12, 12], [13, 14], [16, 16]],
  [[12, 0], [12, 4], [11, 6], [12, 8], [14, 9], [16, 11]],
  [[15, 0], [14, 2], [14, 4], [16, 6]],
  [[16, 0]],
];

const DIAGONAL: Path[] = [
  [[0, 32], [16, 48]],
  [[0, 30], [3, 33], [6, 35], [9, 39], [12, 41], [16, 46]],
  [[0, 26], [3, 29], [6, 30], [10, 35], [13, 37], [16, 42]],
  [[0, 23], [4, 26], [7, 27], [10, 31], [13, 34], [16, 39]],
  [[0, 20], [3, 23], [6, 24], [10, 28], [13, 32], [16, 36]],
  [[0, 16], [3, 19], [6, 20], [9, 24], [12, 26], [16, 32]],
  [[0, 11], [4, 15], [8, 17], [11, 21], [14, 23], [16, 27]],
  [[0, 6], [3, 8], [6, 10], [10, 15], [13, 18], [16, 22]],
  [[0, 0], [16, 16]],
];

const SOUTH_END: Path[] = [
  [[0, 32], [16, 48]],
  [[0, 30], [3, 33], [6, 35], [10, 40], [14, 46], [16, 46]],
  [[0, 26], [3, 28], [6, 31], [9, 36], [12, 41], [14, 42], [16, 42]],
  [[0, 23], [3, 26], [6, 28], [10, 34], [12, 38], [14, 39], [16, 39]],
  [[0, 20], [3, 22], [6, 26], [9, 30], [12, 35], [14, 36], [16, 36]],
  [[0, 16], [4, 19], [7, 22], [10, 27], [12, 30], [14, 32], [16, 32]],
  [[0, 11], [3, 14], [6, 15], [11, 22], [12, 26], [14, 27], [16, 27]],
  [[0, 6], [2, 7], [5, 9], [9, 14], [12, 21], [14, 22], [16, 22]],
  [[0, 0], [16, 16]],
];

const SOUTH: Path[] = [
  [[0, 32], [16, 32]],
  [[0, 30], [4, 30], [7, 29], [10, 30], [16, 30]],
  [[0, 26], [4, 27], [7, 25], [10, 25], [13, 26], [16, 26]],
  [[0, 23], [3, 23], [5, 24], [8, 22], [12, 22], [16, 23]],
  [[0, 20], [4, 21], [8, 19], [13, 19], [16, 20]],
  [[0, 16], [3, 17], [7, 16], [9, 14], [12, 15], [16, 16]],
  [[0, 11], [3, 12], [6, 11], [9, 9], [13, 10], [16, 11]],
  [[0, 6], [3, 7], [6, 7], [9, 5], [12, 4], [16, 6]],
  [[0, 0], [16, 0]],
];

const CHIPS: [string, number, Path][] = [
  ['V', 4, [[10, 1], [11, 3], [10, 6], [9, 7]]],
  ['V', 2, [[5, 8], [6, 10], [5, 14], [4, 12]]],
  ['<', 2, [[9, 12], [13, 8], [12, 11], [8, 15]]],
  ['>', 6, [[8, 5], [11, 2], [10, 5], [6, 9]]],
  ['J', 6, [[11, 8], [12, 10], [15, 13], [12, 12]]],
  ['j', 1, [[7, 5], [11, 9], [12, 11], [9, 8]]],
  ['A', 6, [[5, 9], [8, 10], [12, 15], [9, 13]]],
  ['M', 4, [[4, 6], [7, 7], [10, 11], [7, 9]]],
  ['B', 2, [[6, 1], [10, 5], [13, 9], [10, 7]]],
  ['E', 7, [[5, 7], [9, 10], [12, 14], [9, 12]]],
  ['K', 4, [[5, 6], [9, 10], [12, 14], [9, 12]]],
  ['L', 1, [[7, 4], [10, 7], [12, 11], [9, 8]]],
  ['T', 6, [[2, 8], [7, 7], [10, 5], [9, 7], [5, 9]]],
  ['F', 2, [[2, 9], [5, 10], [9, 8], [6, 11], [3, 11]]],
];

const rockShades = [61, 98, 75, 118, 92, 140, 163, 103];
const mod = (x: number, period: number) => x < 0 ? (x % period + period) % period : x % period;

function inside(path: Path, x: number, y: number) {
  let hit = false;
  for (let i = 0; i < path.length; i++) {
    const [ax, ay] = path[i], [bx, by] = path[(i + 1) % path.length];
    if ((ay > y) !== (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay)) hit = !hit;
  }
  return hit;
}

function crossing(path: Path, at: number, vertical: boolean) {
  for (let i = 1; i < path.length; i++) {
    const p = path[i - 1], q = path[i];
    const axis = vertical ? 1 : 0, other = 1 - axis;
    if (at <= q[axis] && p[axis] !== q[axis]) {
      return p[other] + (at - p[axis]) * (q[other] - p[other]) / (q[axis] - p[axis]);
    }
  }
  return path[path.length - 1][vertical ? 0 : 1];
}

function finish(beds: number[], id: string, x: number, y: number) {
  let k = 7;
  while (k > 0 && beds[k] < 0) k--;
  const u = mod(x, 16), v = mod(y, 16);
  const shade = CHIPS.find(([piece, , poly]) => id === piece && inside(poly, u, v))?.[1] ?? k;
  const grain = (pnoise(u, v, 4, 77) - 0.5) * 22 + (pnoise(u, v, 1, 37) - 0.5) * 17;
  const vein = Math.abs(pnoise(u, v, 4, 109) - 0.53);
  const fracture = Math.max(0, 1 - vein / 0.042) * Math.max(0, pnoise(u, v, 4, 231) - 0.35) * 60;
  const light = grain + 17 * Math.max(0, 1 - Math.abs(beds[k]) / 1.7)
    - 17 * Math.max(0, 1 - Math.abs(beds[k + 1]) / 1.3) - fracture;
  return Math.min(1, Math.max(0, (rockShades[shade] + light) / 255));
}

function straightBeds(along: number, down: number, depth: number): [number[], string, number, number] {
  along = mod(-along, 16);
  if (depth === 32) {
    return [SOUTH.map(line => crossing(line, along, false) - down), down < 16 ? 'T' : 'F', along, down];
  }
  const x = 16 - down;
  return [SIDE.map(line => x - crossing(line, along, true)), 'V', x, along];
}

export function straightStrata(along: number, down: number, depth: number, body: boolean) {
  return finish(...straightBeds(along, mod(down + (body ? depth / 2 : 0), depth), depth));
}

export function cutStrata(x: number, y: number, depth: number, ends: number, body: boolean) {
  const f = (16 - x - y) / (16 + depth), t = x / 16 + f;
  const south = x - (body ? 8 : 0), east = -y + (body ? depth / 2 : 0);
  const phase = mod(1 - f + (body ? 0.5 : 0), 1);
  const r = mod(-south, 16), v = mod(y + depth + (body ? depth / 2 : 0), 16);
  const distance = phase * (16 + depth);
  const southEnd = (ends & 1) !== 0 && t < 0.5, sideEnd = (ends & 2) !== 0 && t > 0.5;
  const along = mod(-y, 16);
  const beds = SIDE.map((line, k) => {
    const side = line[0][0], front = depth === 32 ? SOUTH[k][0][1] : 16 - side;
    const ripple = depth === 32
      ? crossing(DIAGONAL[k], r, false) - DIAGONAL[k][0][1] - r
      : 16 + side - along - crossing(JOG[k], along, true);
    return (16 - side + front + ripple - distance) / Math.SQRT2;
  });
  const row = Math.floor(mod(y + depth, 48) / 16);
  let id = depth === 32 ? 'AMB'[row] : x < 0 ? '<' : '>';
  if (southEnd || sideEnd) {
    const [arm, armId, ax, ay] = southEnd ? straightBeds(south, phase * depth, depth) : straightBeds(east, phase * 16, 16);
    const blend = Math.min(1, Math.max(0, southEnd ? 2 * t : 2 * (1 - t)));
    const w = blend * blend * (3 - 2 * blend);
    for (let k = 0; k < beds.length; k++) {
      const edge = SIDE_END[k];
      const turn = southEnd ? crossing(SOUTH_END[k], r, false) - crossing(DIAGONAL[k], r, false)
        : SIDE[k][0][0] - crossing(edge, Math.min(v, edge[edge.length - 1][1]), true);
      beds[k] = arm[k] + (beds[k] - arm[k]) * w + turn * w * (1 - w);
    }
    id = southEnd ? 'EKL'[row] : 'Jj'[Math.min(row, 1)];
    if (w < 0.5) return finish(beds, armId, ax, ay);
  }
  return finish(beds, id, r, v);
}
