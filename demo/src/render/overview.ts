// Low-resolution overview of a whole dimension, built straight from tile data (no sprites):
// 1-4 px per tile with the same elevation lift and cliff faces as the full-res terrain.
// Used for zoomed-out views, as the placeholder for chunks not composed yet, and as the
// source of the stacked-world ghost layer. Shared by the lit (G-buffer layers) and flat
// (pre-shaded RGBA) paths.
import { T, type Dimension } from '../core/types';
import { prop } from '../content';
import { wallMaterial } from './wallMaterial';
import { lowOwner, lowsOf, overInfo, type Field } from '../core/shape';
import { KIND, type WallPatterns } from './terrain';

export type RGB = [number, number, number];

export interface OverviewColors {
  ground(g: number): RGB;
  face(g: number): RGB;
  /** colour a prop adds to its tile (null = none) */
  deco(d: number, g: number): RGB | null;
  /** emitted colour of a tile (lava, crystals, windows) */
  emit(g: number, d: number, x: number, y: number): RGB | null;
  /** material id of a ground (lit path) */
  mat(g: number): number;
}

export interface Overview {
  /** px per tile */
  opx: number;
  w: number;
  h: number;
  /** tiles above row 0 */
  topT: number;
  alb: Uint8Array;
  /** world normal + height (lit only) */
  nrm: Uint8Array | null;
  emi: Uint8Array | null;
  tid: Uint8Array | null;

  ms: number;
}

export function overviewPx(w: number, h: number, maxTex: number): number {
  const byMem = Math.floor(Math.sqrt(1.6e6 / Math.max(1, w * h)));
  const byTex = Math.floor((maxTex - 8) / Math.max(w, h + 8));
  return Math.max(1, Math.min(4, byMem, byTex));
}

/**
 * @param lift  per-tile lift in tiles (same as the full-res renderer uses)
 * @param voidLift lift of VOID / out-of-map (for faces at the map edge)
 * @param topT  tiles of margin above row 0 (must match the renderer's layout top / 16)
 * @param extraT tiles of margin below the last row
 */
export function buildOverview(
  dim: Dimension, lift: Float32Array, _voidLift: number, topT: number, extraT: number, opx: number,
  col: OverviewColors, lit: boolean,
  /** the sloped sides of raised ground, as the full-detail terrain draws them */
  shape?: { liftPx: ArrayLike<number>; kind: Uint8Array; fits: Uint8Array; walls: WallPatterns },
): Overview {
  const t0 = performance.now();
  const { w, h, ground, deco } = dim;
  const OW = w * opx, OH = Math.ceil((topT + h + extraT) * opx);
  const n = OW * OH;
  const alb = new Uint8Array(n * 4);
  const nrm = lit ? new Uint8Array(n * 4) : null;
  const emi = lit ? new Uint8Array(n * 4) : null;
  const tid = lit ? new Uint8Array(n * 4) : null;

  const field: Field | undefined = shape && { w, h, lift: i => shape.liftPx[i], kind: i => shape.kind[i], pat: shape.walls };
  const diagonal = Math.SQRT1_2;
  const facing = [[0,0], [0,1], [0,-1], [-1,0], [1,0], [diagonal,-diagonal], [diagonal,diagonal], [-diagonal,diagonal], [-diagonal,-diagonal]];
  const put = (px: number, py: number, c: RGB, hgt: number, e: RGB | null, mat: number, tx: number, ty: number,
               face?: ReturnType<typeof overInfo>, crest = 0) => {
    if (px < 0 || py < 0 || px >= OW || py >= OH) return;
    const o = (py * OW + px) * 4;
    alb[o] = c[0]; alb[o + 1] = c[1]; alb[o + 2] = c[2]; alb[o + 3] = 255;
    if (nrm) {
      nrm[o] = 128; nrm[o + 1] = 128; nrm[o + 2] = 255;
      nrm[o + 3] = Math.max(0, Math.min(255, Math.round((hgt + 1) * 40)));
      emi![o] = e ? e[0] : 0; emi![o + 1] = e ? e[1] : 0; emi![o + 2] = e ? e[2] : 0; emi![o + 3] = mat;
      tid![o] = tx & 255; tid![o + 1] = ty & 255; tid![o + 2] = (tx >> 8) + (ty >> 8) * 16; tid![o + 3] = 0;
      if (face) {
        const rise = crest - face.lowL, len = Math.hypot(rise, face.run);
        const [dx, dy] = facing[face.dir];
        nrm[o] = Math.round(127.5 * (1 + dx * rise / len));
        nrm[o + 1] = Math.round(127.5 * (1 + dy * rise / len));
        nrm[o + 2] = Math.round(127.5 * (1 + face.run / len));
        const lean = 1 + Math.round(Math.atan2(rise, face.run) * 30 / (Math.PI / 2));
        tid![o + 2] |= 128;
        tid![o + 3] = (face.dir - 1) * 32 + lean;
        const distance = (face.h - face.lowL) / rise * face.run / 16;
        emi![o + 3] |= Math.min(15, Math.round(distance * 2)) << 4;
      }
    }
  };
  const mix = (a: RGB, b: RGB, t: number): RGB => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
  const mixCache = new Map<RGB, Map<RGB, RGB>>();
  const mixed = (a: RGB, b: RGB): RGB => { let m = mixCache.get(a); if (!m) mixCache.set(a, (m = new Map())); let c = m.get(b); if (!c) m.set(b, (c = mix(a, b, 0.75))); return c; };
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = y * w + x;
      const g = ground[i];
      if (g === T.VOID) continue;
      const L = lift[i];
      const oy0 = Math.round((topT + y) * opx);
      const base = col.ground(g);
      const d = deco[i];
      const dc = d ? col.deco(d, g) : null;
      const e = col.emit(g, d, x, y);
      const mat = col.mat(g);
      const sloped = shape && field && (shape.kind[i] & KIND.SLOPED);
      const lows = sloped ? lowsOf(field!, x, y) : [];
      const sx = sloped ? shape!.fits[2*i] / 255 : 1, sy = sloped ? shape!.fits[2*i+1] / 255 : 1;
      const crest = sloped ? shape!.liftPx[i] : 0;

      for (let py = 0; py < opx; py++) {
        for (let px = 0; px < opx; px++) {
          const ox = x * opx + px, oy = oy0 + py;
          if (lows.length) {
            const f = overInfo(crest, lows, (px + 0.5) * 16 / opx, (py + 0.5) * 16 / opx, sx, sy);
            if (f.source) {
              const [tx, ty] = lowOwner(field!, x, y, f.source);
              if (f.h > f.lowL) {
                const material = wallMaterial(field!, ground, x, y, f.source, f.dir) ?? g;
                put(ox, oy, col.face(material), f.h / 16, null, 0, tx, ty, f, crest);
              } else {
                const lower = ground[ty * w + tx];
                put(ox, oy, col.ground(lower), f.h / 16, col.emit(lower, 0, tx, ty), col.mat(lower), tx, ty);
              }
              continue;
            }
          }
          const decorated = dc && (opx === 1 || (px + py) % 2 === 0 || (!sloped && py === 0));
          put(ox, oy, decorated ? mixed(base, dc!) : base, L, e, mat, x, y);
        }
      }
      // tall props poke above their tile
      const up = prop(d)?.pokes;
      if (dc && up) {
        const n2 = Math.max(1, Math.round(up * opx));
        for (let py = 1; py <= n2; py++)
          for (let px = 0; px < opx; px++)
            if (opx < 3 || (px > 0 && px < opx - 1)) put(x * opx + px, oy0 - py, dc, L + 0.5, e, 5, x, y);
      }
    }
  }
  return { opx, w: OW, h: OH, topT, alb, nrm, emi, tid, ms: performance.now() - t0 };
}
