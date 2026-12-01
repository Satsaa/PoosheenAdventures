// Each tile has four triangles from its centre to its sides. A corner cut assigns two of them
// to the same neighbor. Both sides of a tile boundary read the same underlying polygons.
import { tile } from '../../content';
import { T } from '../../core/types';
import { GROUND_VARIANTS } from '../bake/ground';

const DIR = [
  [0, -1],
  [1, 0],
  [0, 1],
  [-1, 0],
] as const;
const NEIGHBORS = [...DIR, [-1, -1], [1, -1], [1, 1], [-1, 1]];
const NEAR_PATH = 0x739c0; // central 3x3 of a 5x5 bit field
const priority = (a: number, b: number) => tile(a).prio - tile(b).prio || a - b;
type At = (x: number, y: number) => number;
export function groundPhase(x: number, y: number, seed: number, count: number) {
  if (count < GROUND_VARIANTS) {
    const n = count >= 4 ? 2 : 1;
    return ((x + Math.floor(seed)) & (n - 1)) + n * ((y + Math.floor(seed / n)) & (n - 1));
  }
  const vertex = (x: number, y: number) => {
    let h = Math.floor(seed) ^ Math.imul(x, 0x85ebca6b) ^ Math.imul(y, 0x27d4eb2d);
    h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
    h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
    return h >>> 31;
  };
  return vertex(x, y) | (vertex(x + 1, y) << 1) | (vertex(x, y + 1) << 2) | (vertex(x + 1, y + 1) << 3);
}

interface Layer {
  ground: number;
  shore: boolean;
  rows: number[];
  path?: number;
}
// A negative second word selects a 5x5 path neighbourhood. Ordinary materials
// carry three rows of wedge bits, with a nonnegative second word.
export function materialMask(layer: Layer): [number, number] {
  if (layer.path !== undefined) return [-4 - (layer.path & 4095), -1 - (layer.path >>> 12)];
  const mode = !layer.shore ? 0 : tile(layer.ground).molten ? 2 : 1;
  return [-4 - layer.rows[0] - (mode << 12), layer.rows[1] | (layer.rows[2] << 12)];
}

export class FlatField {
  private wedges: Uint8Array;
  private paths: Uint32Array;
  private w: number;
  private h: number;
  constructor(
    private x0: number,
    private y0: number,
    x1: number,
    y1: number,
    ground: At,
    lift: At,
  ) {
    this.x0--;
    this.y0--;
    this.w = Math.max(0, x1 + 1 - this.x0);
    this.h = Math.max(0, y1 + 1 - this.y0);
    this.wedges = new Uint8Array(this.w * this.h * 4);
    this.paths = new Uint32Array(this.w * this.h);
    // The path is drawn over the surrounding ground. At a wide path's interior
    // there is no exposed substrate, so its original full tile can stay.
    const substrate = (x: number, y: number) => {
      const g = ground(x, y);
      if (g !== T.PATH) return g;
      for (const [dx, dy] of NEIGHBORS) {
        const a = ground(x + dx, y + dy);
        if (a !== T.PATH && tile(a).is === 'floor' && tile(a).prio >= 0 && lift(x + dx, y + dy) === lift(x, y)) return a;
      }
      return g;
    };
    // Cache path cells (and the entrances to planks/stairs) outside the chunk too.
    const pitch = this.w + 4,
      routes = new Uint8Array(pitch * (this.h + 4));
    for (let y = -2; y < this.h + 2; y++)
      for (let x = -2; x < this.w + 2; x++) {
        const px = this.x0 + x,
          py = this.y0 + y,
          g = ground(px, py);
        const entry =
          (tile(g).bridge || (tile(g).built && tile(g).is === 'floor')) &&
          DIR.some(([dx, dy]) => ground(px + dx, py + dy) === T.PATH && lift(px + dx, py + dy) === lift(px, py));
        if (g === T.PATH || entry) routes[(y + 2) * pitch + x + 2] = 1;
      }
    for (let y = this.y0; y < y1 + 1; y++)
      for (let x = this.x0; x < x1 + 1; x++) {
        const i = ((y - this.y0) * this.w + x - this.x0) * 4,
          g = substrate(x, y),
          p = tile(g);
        this.wedges.fill(g, i, i + 4);
        if (p.is === 'floor' && p.prio >= 0) {
          let path = 0;
          const center = (y - this.y0 + 2) * pitch + x - this.x0 + 2,
            level = lift(x, y);
          for (let dy = -2; dy <= 2; dy++)
            for (let dx = -2; dx <= 2; dx++)
              if (routes[center + dy * pitch + dx] && lift(x + dx, y + dy) === level) path |= 1 << ((dy + 2) * 5 + dx + 2);
          this.paths[i / 4] = path;
        }
        if (p.prio < 0 || p.liquid) continue;
        const level = lift(x, y);
        const n = DIR.map(([dx, dy]) => (lift(x + dx, y + dy) === level ? substrate(x + dx, y + dy) : T.VOID));
        for (let d = 0; d < 4; d++) {
          const a = n[d],
            next = (d + 1) % 4;
          if (
            a !== T.VOID &&
            a !== g &&
            a === n[next] &&
            a !== n[(d + 2) % 4] &&
            a !== n[(d + 3) % 4] &&
            (tile(a).liquid || tile(a).prio > p.prio)
          )
            this.wedges[i + d] = this.wedges[i + next] = a;
        }
      }
  }

  private index(x: number, y: number) {
    return ((y - this.y0) * this.w + x - this.x0) * 4;
  }
  base(x: number, y: number): number {
    const i = this.index(x, y);
    let g = this.wedges[i];
    for (let d = 1; d < 4; d++) if (priority(this.wedges[i + d], g) < 0) g = this.wedges[i + d];
    return g;
  }
  substrates(x: number, y: number): Map<number, number> {
    const i = this.index(x, y),
      groups = new Map<number, number>();
    for (let d = 0; d < 4; d++) {
      const g = this.wedges[i + d];
      groups.set(g, (groups.get(g) ?? 0) | (1 << d));
    }
    return groups;
  }
  layers(x: number, y: number, base: number, onLevel: (x: number, y: number) => boolean): Layer[] {
    const layers: Layer[] = [],
      p = tile(base);
    if (p.prio < 0) return layers;
    const shore: Layer = { ground: base, shore: true, rows: [0, 0, 0] };
    for (let dy = -1; dy <= 1; dy++)
      for (let dx = -1; dx <= 1; dx++) {
        if (!onLevel(x + dx, y + dy)) continue;
        if (dx && dy) {
          const open = (nx: number, ny: number) => onLevel(nx, ny) && tile(this.wedges[this.index(nx, ny)]).prio >= 0;
          if (!open(x + dx, y) || !open(x, y + dy)) continue;
        }
        const i = this.index(x + dx, y + dy),
          row = dy + 1;
        for (let d = 0; d < 4; d++) {
          const g = this.wedges[i + d];
          if (g === T.VOID || g === base) continue;
          const q = tile(g),
            bit = 1 << ((dx + 1) * 4 + d);
          if (p.liquid && !q.liquid) shore.rows[row] |= bit;
          if (q.prio <= p.prio || (p.liquid && q.liquid)) continue;
          let layer = layers.find((v) => v.ground === g);
          if (!layer) {
            layer = { ground: g, shore: false, rows: [0, 0, 0] };
            layers.push(layer);
          }
          layer.rows[row] |= bit;
        }
      }
    layers.sort((a, b) => priority(a.ground, b.ground));
    if (shore.rows.some(Boolean)) layers.unshift(shore);
    const path = this.paths[this.index(x, y) / 4];
    if (path & NEAR_PATH) layers.push({ ground: T.PATH, shore: false, rows: [0, 0, 0], path });
    return layers;
  }
}
