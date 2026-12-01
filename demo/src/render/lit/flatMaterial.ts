// Each tile has four triangles from its centre to its sides. A corner cut assigns two of them
// to the same neighbor. Both sides of a tile boundary read the same underlying polygons.
import { tile } from '../../content';
import { T } from '../../core/types';
import { GROUND_PERIOD } from '../bake/ground';

const DIR = [
  [0, -1],
  [1, 0],
  [0, 1],
  [-1, 0],
] as const;
const priority = (a: number, b: number) => tile(a).prio - tile(b).prio || a - b;
type At = (x: number, y: number) => number;
export function groundPhase(x: number, y: number, seed: number, count: number) {
  const n = count >= GROUND_PERIOD * GROUND_PERIOD ? GROUND_PERIOD : count >= 4 ? 2 : 1;
  return ((x + Math.floor(seed)) & (n - 1)) + n * ((y + Math.floor(seed / n)) & (n - 1));
}

interface Layer {
  ground: number;
  shore: boolean;
  rows: number[];
}
export function materialMask(layer: Layer): [number, number] {
  const mode = !layer.shore ? 0 : tile(layer.ground).molten ? 2 : 1;
  return [-4 - layer.rows[0] - (mode << 12), layer.rows[1] | (layer.rows[2] << 12)];
}

export class FlatField {
  private wedges: Uint8Array;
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
    for (let y = this.y0; y < y1 + 1; y++)
      for (let x = this.x0; x < x1 + 1; x++) {
        const i = ((y - this.y0) * this.w + x - this.x0) * 4,
          g = ground(x, y),
          p = tile(g);
        this.wedges.fill(g, i, i + 4);
        if (p.prio < 0 || p.liquid) continue;
        const level = lift(x, y);
        const n = DIR.map(([dx, dy]) => (lift(x + dx, y + dy) === level ? ground(x + dx, y + dy) : T.VOID));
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
    return layers;
  }
}
