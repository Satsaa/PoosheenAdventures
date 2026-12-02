// The wall triangles give the exact toe and crest, including where another face clips them.
// A strip on the adjoining flat ground uses the north contact artwork in this edge's coordinates.
import type { Frame } from '../bake/sheet';
import { AUTO, FLOATS, InstBuf } from './compose';

type Point = [number, number];
type Strip = { level: number; x: number; y: number; length: number; dir: number; upper: boolean; cliff: boolean };

export class WallContacts {
  private strips = new Map<number, Strip[]>();
  readonly diagonal = new Set<number>();
  constructor(
    private w: number,
    private h: number,
    private foot?: Frame,
    private cap?: Frame,
    private cliff?: Frame,
  ) {}

  edge(x: number, y: number, dir: number, a: Point, b: Point, level: number, upper: boolean, cliff: boolean) {
    // Orient the texture tangent a quarter turn from the inward normal.
    const tx = dir === 5 || dir === 8 ? 1 : -1;
    if ((b[0] - a[0]) * tx < 0) [a, b] = [b, a];
    const ax = 16 * x + a[0],
      ay = 16 * y + a[1],
      bx = 16 * x + b[0],
      by = 16 * y + b[1];
    const length = Math.round(Math.abs(bx - ax) * 16);
    if (!length) return;
    // The mask occupies one 16 px frame in the direction perpendicular to the wall.
    const nx = dir < 7 ? -1 : 1,
      ny = tx,
      side = upper ? 1 : -1;
    const ex = (side * nx * 16) / Math.SQRT2,
      ey = (side * ny * 16) / Math.SQRT2;
    const left = Math.min(ax, bx) + Math.min(0, ex),
      right = Math.max(ax, bx) + Math.max(0, ex);
    const top = Math.min(ay, by) + Math.min(0, ey),
      bottom = Math.max(ay, by) + Math.max(0, ey);
    for (let yy = Math.max(0, Math.floor(top / 16)); yy < Math.min(this.h, Math.ceil(bottom / 16)); yy++)
      for (let xx = Math.max(0, Math.floor(left / 16)); xx < Math.min(this.w, Math.ceil(right / 16)); xx++) {
        const key = yy * this.w + xx;
        let list = this.strips.get(key);
        if (!list) this.strips.set(key, (list = []));
        list.push({
          level,
          x: Math.round((ax - 16 * xx + 16) * 16),
          y: Math.round((ay - 16 * yy + 16) * 16),
          length,
          dir,
          upper,
          cliff,
        });
      }
  }

  ground(inst: InstBuf, x: number, y: number, level: number) {
    const strips = this.strips.get(y * this.w + x);
    if (!strips) return;
    const start = (inst.n - 1) * FLOATS;
    const source = inst.f.subarray(start, start + FLOATS);
    for (const s of strips) {
      const standard = s.upper ? this.cap : this.foot;
      const frame = s.cliff ? this.cliff ?? standard : standard;
      if (s.level !== level || !frame) continue;
      // Keep the original material, its connected layers and any cardinal contact masks.
      const offset = inst.n * FLOATS;
      inst.append(source);
      inst.f[offset + 2] = frame.x * 1024 + s.x;
      inst.f[offset + 3] = frame.y * 1024 + s.y;
      const meta = s.length | ((s.dir - 5) << 9) | (+s.upper << 11) | (source[11] & AUTO.BASE);
      inst.f[offset + 11] = -1 - meta;
    }
  }
}
