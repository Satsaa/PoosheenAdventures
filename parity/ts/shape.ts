// Golden-in parity stages for demo/src/core/shape.ts and demo/src/core/tileset.ts (the Rust side is
// rust/crates/cli/src/shape_stages.rs, which must build the same value the same way):
//  shape.global  the tables and constants (wall table, patterns, KIND, NEEDS, OBJECTS, ...), liftOf,
//                wallStyle of every ground on every kind of map, and summariseIssues on made-up issues
//  shape         per gen case, on the world the TS engine made: for every dimension, and for a
//                perturbed copy of it (levels, grounds, props, solidity, cuts and lips changed on a
//                fixed pattern of tiles, unknown ids among them), everything the two modules work out
//                per tile (see dimDump), then summariseIssues over the world's issues
import { readFileSync } from 'node:fs';
import {
  BANK_RISE, BANK_RUN, BANK_STEP, CORNERS, DEFAULT_WALLS, KIND, LIFT_PX, MIN_TOP, REACH, WALL_BOOST, WALL_MODE, WALL_STYLES,
  bareEdge, cornerAt, cutsOf, diagDepth, faceDepth, facedAt, fieldOf, fitOf, frozenField, isLiquidG, isWallG, kindAt, levelAt,
  liftAt, liftOf, lowsOf, overInfo, patternsFor, reachesTop, shortFace, stepMask, surface, surfacePx, thinAt, thinPairs,
  tileFits, tileKinds, topShare, veAt, wallStyle,
} from '../../demo/src/core/shape';
import { NEEDS, OBJECTS, canHold, checkTiles, summariseIssues, tileCtx, type NeedId, type TileIssue } from '../../demo/src/core/tileset';
import type { DimKind, Dimension, MapObject, World } from '../../demo/src/core/types';

const KINDS: DimKind[] = ['overworld', 'underworld', 'sky', 'interior'];
const NEED_IDS: NeedId[] = ['level', 'view', 'footing'];
const OBJ_KINDS: MapObject['kind'][] = ['gate', 'chest', 'entrance', 'npc', 'source', 'ledge', 'stairs', 'boss', 'start', 'enemy'];
const DIRS: [number, number][] = [[0, 1], [0, -1], [1, 0], [-1, 0]];
/** texel grids: every tile with lower ground near it, and (on every 23rd tile) a finer one */
const GRID3 = [1.5, 8, 14.5];
const GRID7 = [0, 0.5, 3.25, 8, 12.75, 15.5, 16];

export function shapeGlobal(): unknown {
  const made = (what: string, lacks: string, x: number): TileIssue => ({ dim: 'd' + (x % 3), x, y: x * 2 + 0.5, what, lacks });
  const whats = ['Chest (Sword)', 'Chest (a (b) c)', 'Chest(x)', 'Chest (x) ', 'Chest (x\n)', 'Chest (x)\n', 'A (b) (c)', 'A (b', ' (x)', 'Ground 99', 'Prop 15', 'Tree'];
  const issues = whats.flatMap((w, k) => Array.from({ length: (k * 7) % 5 + 1 }, (_, m) => made(w, m % 2 ? 'level ground' : 'stairs', k * 10 + m)));
  return {
    consts: { WALL_BOOST, BANK_RISE, BANK_RUN, BANK_STEP, LIFT_PX, MIN_TOP, REACH, CORNERS, KIND: Object.entries(KIND) },
    WALL_MODE: KINDS.map((k) => WALL_MODE[k]),
    WALL_STYLES, DEFAULT_WALLS,
    patterns: KINDS.map((k) => [patternsFor(k), patternsFor(k, { room: 20, south: 28, north: 12, side: 9, lip: 2.5 }), patternsFor(k, { room: 60, south: 80, north: 50, side: 70, lip: 0 })]),
    wallStyle: KINDS.map((k) => Array.from({ length: 20 }, (_, g) => wallStyle(k, g))),
    isWallG: Array.from({ length: 256 }, (_, g) => isWallG(g)),
    isLiquidG: Array.from({ length: 256 }, (_, g) => isLiquidG(g)),
    liftOf: [-3, -1.6, -0.078125, -0.07, 0, 0.078125, 0.3, 0.6, 1, 1.6, 2.5, 7.6, 1e-9, -1e-9].map(liftOf),
    NEEDS: NEED_IDS.map((n) => NEEDS[n].wants),
    OBJECTS: OBJ_KINDS.map((k) => OBJECTS[k] ?? null),
    summarise: [summariseIssues(issues), summariseIssues(issues, 0), summariseIssues(issues, 100), summariseIssues([])],
  };
}

/** A copy of the map with levels, grounds, props, solidity, cuts and lips changed on a fixed pattern of tiles. */
export function perturb(d: Dimension): Dimension {
  const n = d.w * d.h;
  const ground = d.ground.slice(), deco = d.deco.slice(), elev = d.elev.slice(), solid = d.solid.slice();
  const lip = d.lip ? d.lip.slice() : new Uint8Array(n), cut = d.cut ? d.cut.slice() : new Uint8Array(n);
  for (let i = 0; i < n; i++) {
    if (i % 17 === 3) elev[i] = elev[i] + 1;
    if (i % 23 === 5) ground[i] = (ground[i] + i) % 19;
    if (i % 29 === 7) deco[i] = i % 17;
    if (i % 31 === 11) solid[i] ^= 1;
    if (i % 37 === 13) cut[i] = 1;
    if (i % 41 === 2) lip[i] = 1;
  }
  return { ...d, name: d.name + '*', ground, deco, elev, solid, lip, cut };
}

function dimDump(dim: Dimension): { issues: TileIssue[] } & Record<string, unknown> {
  const { w, h } = dim, n = w * h;
  const ve = new Float64Array(n), lift = new Float64Array(n), kind = new Uint8Array(n), liftPx = new Int16Array(n);
  for (let i = 0; i < n; i++) { ve[i] = veAt(dim, i); lift[i] = liftAt(dim, i); kind[i] = kindAt(dim, i); liftPx[i] = liftAt(dim, i); }
  const kinds = tileKinds(dim, liftPx), pat = patternsFor(dim.kind), fits = tileFits(dim, liftPx, kinds, pat);
  const F = fieldOf(dim), Z = frozenField(dim);
  const frozen = new Float64Array(n * 2);
  for (let i = 0; i < n; i++) { frozen[i * 2] = Z.lift(i); frozen[i * 2 + 1] = Z.kind(i); }
  // the rules, per tile
  const R = 16, rules = new Int32Array(n * R), memo = new Int8Array(n), thin: number[][] = [];
  for (let i = 0; i < n; i++) {
    const r = i * R;
    rules[r] = +levelAt(dim, i); rules[r + 1] = +thinAt(dim, i); rules[r + 2] = +thinAt(dim, i, 1); rules[r + 3] = bareEdge(dim, i);
    DIRS.forEach(([dx, dy], k) => { rules[r + 4 + k] = shortFace(dim, i, dx, dy); });
    rules[r + 8] = +cornerAt(dim, i); rules[r + 9] = +facedAt(dim, i); rules[r + 10] = +reachesTop(dim, i); rules[r + 11] = +reachesTop(dim, i, memo, Z);
    rules[r + 12] = +canHold(dim, i, 'chest'); rules[r + 13] = +canHold(dim, i, 'entrance'); rules[r + 14] = +canHold(dim, i, 'gate');
    rules[r + 15] = wallStyle(dim.kind, dim.ground[i]).corners === 'cut' ? 1 : 0;
    for (const extra of [0, 1, 2]) for (const [b, a, m] of thinPairs(dim, i, extra)) thin.push([i, extra, b, a, m]);
  }
  // the surface, per tile
  const top = new Float64Array(n), lowIdx: number[] = [], lowVals: number[] = [], cuts: number[] = [];
  const s3: number[] = [], s7: number[] = [], surf: number[] = [];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = y * w + x;
    top[i] = topShare(F, x, y);
    const cs = cutsOf(F, x, y);
    if (cs.length) { cuts.push(i, cs.length); for (const [sx, sy, Lc, bank] of cs) cuts.push(sx, sy, Lc, bank ? 1 : 0); }
    const lows = lowsOf(F, x, y);
    if (!lows.length) continue;
    lowIdx.push(i, lows.length);
    for (const q of lows) lowVals.push(q.ox, q.oy, q.Lq, q.dL, q.rx, q.ry, q.cx ?? -9999, q.cy ?? -9999);
    const L = F.lift(i), [fx, fy] = fitOf(F, x, y);
    surf.push(fx, fy);
    for (const py of GRID3) for (const px of GRID3) {
      const o = overInfo(L, lows, px, py, 1, 1);
      s3.push(o.h, o.dir, o.lowL, o.run);
      surf.push(surface(F, x, y, px, py), surfacePx(dim, liftPx, kinds, fits, pat, x, y, px, py));
    }
    if (i % 23) continue;
    for (const [sx, sy] of [[1, 1], [0.6, 0.3], [0, 0.01]]) for (const py of GRID7) for (const px of GRID7) {
      const o = overInfo(L, lows, px, py, sx, sy);
      s7.push(o.h, o.dir, o.lowL, o.run);
    }
  }
  // the tile set's view of it
  const c = tileCtx(dim), ctx = new Uint8Array(n * 7);
  for (let i = 0; i < n; i++) {
    ctx[i * 7] = +c.land(i); ctx[i * 7 + 1] = +c.edge(i); ctx[i * 7 + 2] = +c.level(i); ctx[i * 7 + 3] = +c.underFace(i);
    NEED_IDS.forEach((need, k) => { ctx[i * 7 + 4 + k] = +NEEDS[need].holds(c, i); });
  }
  return {
    name: dim.name, ve, lift, kind, kinds, fits, frozen, rules, thin,
    steps: [0, 1, 2, 5].map((r) => stepMask(dim, r)),
    depth: [...DIRS.map(([dx, dy]) => faceDepth(dim, dx, dy)), faceDepth(dim, 0, 1, 30), diagDepth(dim, 1, 6.4), diagDepth(dim, -1, 6.4), diagDepth(dim, 0, 0)],
    top, cuts: new Float64Array(cuts), lowIdx: new Int32Array(lowIdx), lows: new Float64Array(lowVals),
    surf: new Float64Array(surf), s3: new Float64Array(s3), s7: new Float64Array(s7),
    ctx, ctxMode: c.mode, ctxLand: [c.land(-1), c.land(-w), c.land(n), c.land(n + 5)], joins: c.joins,
    issues: checkTiles(dim),
  };
}

/** The per-world shape stages, one per dimension and variant (`shape.<k>` plain, `shape.<k>p` perturbed: a whole
 *  world's dump outgrows a JS string on the bigger worlds), then `shape` with the issue summaries. */
export function shapeDump(world: World, out: (stage: string, v: unknown) => void): void {
  const issues: TileIssue[] = [], mixed: TileIssue[] = [];
  world.dims.forEach((d, k) => {
    const a = dimDump(d);
    out(`shape.${k}`, a);
    issues.push(...a.issues);
    const b = dimDump(perturb(d));
    out(`shape.${k}p`, b);
    mixed.push(...b.issues);
  });
  out('shape', { summary: [summariseIssues(issues), summariseIssues(mixed), summariseIssues(mixed, 1000)] });
}

/** A world dumped with --keep-worlds, read back: typed arrays (and their big side files) restored. */
export function loadWorld(file: string, bigDir: string): World | { error: string } {
  const TA: Record<string, new (b: ArrayBuffer) => ArrayLike<number>> = {
    u8: Uint8Array, u8c: Uint8ClampedArray, i8: Int8Array, u16: Uint16Array, i16: Int16Array, u32: Uint32Array, i32: Int32Array, f32: Float32Array, f64: Float64Array,
  };
  const revive = (v: unknown): unknown => {
    if (Array.isArray(v)) return v.map(revive);
    if (v === null || typeof v !== 'object') return v;
    const o = v as Record<string, unknown>;
    if (typeof o.$ta === 'string') {
      const buf = o.b64 !== undefined ? Buffer.from(o.b64 as string, 'base64') : readFileSync(`${bigDir}/${o.sha256}.bin`);
      const ab = buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength);
      return new TA[o.$ta](ab as ArrayBuffer);
    }
    return Object.fromEntries(Object.entries(o).map(([k, x]) => [k, revive(x)]));
  };
  return revive(JSON.parse(readFileSync(file, 'utf8'))) as World;
}
