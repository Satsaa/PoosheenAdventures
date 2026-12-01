import { T } from '../../core/types';
import { GROUND_RAMP, pnoise } from './ground';
import { rgb } from './sdf';
import { MAT, Sprite } from './sheet';

// Signed distance to the fractured top of a ledge. Shared edges stay open.
function outline(mask: number, x: number, y: number, inset: number): number {
  const edge = (dist: number, along: number, seed: number) => dist - inset - 1.6 * pnoise(along, 0, 4, seed);
  const n = mask & 1 ? 32 : edge(y - 0.8, x, 9);
  const e = mask & 2 ? 32 : edge(15.1 - x, y, 17);
  const s = mask & 4 ? 32 : edge(12.1 - y, x, 23);
  const w = mask & 8 ? 32 : edge(x - 1, y, 31);
  const a = Math.min(e, w),
    b = Math.min(n, s);
  return Math.min(a, b, (a + b - 1.6) * Math.SQRT1_2);
}

export function floatingRock(mask: number, scale: number, topMask: boolean): Sprite {
  const size = 16 * scale,
    sprite = new Sprite(size, size, 0, 0);
  sprite.scale = scale;
  const ramp = GROUND_RAMP[T.FLOATSTONE].map(rgb);
  for (let ty = 0; ty < size; ty++)
    for (let tx = 0; tx < size; tx++) {
      const x = (tx + 0.5) / scale,
        y = (ty + 0.5) / scale;
      const top = outline(mask, x, y, 0);
      if (top >= 0) {
        // The composer's world-seeded slab tile supplies the visible top surface and normal.
        if (topMask) sprite.alb[4 * (ty * size + tx) + 3] = 255;
        continue;
      }
      if (topMask) continue;
      const drop = 2.8 + 1.6 * pnoise(x, 0, 4, 42);
      const bottom = outline(mask, x, y - drop, 1.1);
      if (bottom < 0) continue;
      const depth = -top / (bottom - top);
      const facet = pnoise(x + depth * 2, y, 2, 55),
        grit = pnoise(x, y, 0.5, 73);
      const ledge = top > -0.55 ? 0.9 : 0;
      const value = Math.max(0, Math.min(2.99, 1.65 + facet + grit * 0.25 - depth * 1.95 + ledge));
      const k = Math.floor(value),
        t = value - k;
      const color = ramp[k].map((c, i) => c + (ramp[k + 1][i] - c) * t);
      sprite.set(tx, ty, color, (facet - 0.5) * 0.9, 0.55 + depth * 0.55, 0.8, -0.72 * depth, null, MAT.DIFFUSE);
      sprite.top[2 * (ty * size + tx) + 1] = Math.round((255 * value) / 3);
    }
  return sprite;
}
