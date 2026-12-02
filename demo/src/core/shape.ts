// The shape of the terrain: how high every point of every tile is. ONE model, used by the
// renderer to position its wall triangles, by the
// tile checker, by the generator when it places things, and by the game. If the picture and the
// rules ever disagree about where a wall face is, it is a bug in whoever is not using this file.
//
// Raised ground is not a box. Toward lower ground it slopes, with a run that depends on the
// side; under the game's projection (a point at height z is drawn z further up the screen)
// that makes every wall of a room show a face. See "Walls seen from every side" in the README.
import { T, type Dimension, type DimKind } from './types';
import { isStairs, tile } from '../content';

/** built or natural wall (content/tiles.ts) */
export const isWallG = (g: number): boolean => tile(g).wall;
/** walls stand this much taller than their level says, so rooms read as solid blocks */
export const WALL_BOOST = 0.6;
/**
 * Land stands this much (in levels; about 3 px) above water and lava of its own level, so every
 * shore has a bank: a short slope from the land down into the liquid.
 */
export const BANK_RISE = 0;
/** the run of a bank in px, on every side; short enough that the middle of the tile stays level */
export const BANK_RUN = 4;
/** steps down to liquid of at most this many px are banks on the south side too (taller ones are cliffs there) */
export const BANK_STEP = 4;
/** px of lift per level (a tile is 16 px) */
export const LIFT_PX = 6.4;

/** Height of a tile in levels as drawn: its level, plus the boost for wall material. */
export const veAt = (dim: Dimension, i: number): number =>
  dim.elev[i] + (isWallG(dim.ground[i]) ? WALL_BOOST : 0) + (tile(dim.ground[i]).liquid ? 0 : BANK_RISE);
export const liftOf = (ve: number): number => Math.round(ve * LIFT_PX);
/** Lift of a tile's top in px. */
export const liftAt = (dim: Dimension, i: number): number => liftOf(veAt(dim, i));

// ---------------------------------------------------------------- wall patterns
/** How raised ground shows its sides on a kind of map. */
export type WallMode = 'room' | 'outdoor';
export const WALL_MODE: Record<DimKind, WallMode> = { overworld: 'outdoor', sky: 'outdoor', underworld: 'room', interior: 'room' };

/**
 * (south, unused, north, sideways): how far into the raised ground each face reaches, in px.
 * The main pattern gives the footprint per elevation level. A lip has a fixed footprint.
 */
export type WallPattern = [number, number, number, number];
export interface WallPatterns { main: WallPattern; lip: WallPattern; floor: number }
/** Face sizes in px (a tile is 16). */
export interface WallShape { room: number; south: number; north: number; side: number; lip: number }
/**
 * THE WALL TABLE. One row per kind of wall; everything else follows from it: how the terrain is
 * shaped and drawn, how deep the generator closes the ground behind a face, how small a raised
 * place may be (its walls plus one tile of top), where corners are cut, and what the checker
 * reports. To add a kind of wall, add a row and name it in `wallStyle` below.
 *   north / south / side: how many tiles each face reaches into the raised ground
 *   corners: 'cut' = outward corners at 45 degrees (a raised place ends up eight-sided),
 *            'run' = cut only matching steps in a diagonal wall, 'square' = keep all corners square
 * One limit: the depths belong to the kind of map (all walls of a map share them, the drawing
 * reads them once per map); corners can differ from ground to ground.
 */
export interface WallStyle { north: number; south: number; side: number; corners: 'cut' | 'run' | 'square' }
export const WALL_STYLES = {
  /** cliffs and hills under the open sky: one tile on three sides, two looking south */
  outdoor: { north: 1, south: 2, side: 1, corners: 'cut' },
  /** built walls under the open sky (a castle's ramparts and towers): the same depths, rectangular */
  rampart: { north: 1, south: 2, side: 1, corners: 'square' },
  /** caves and the underworld: one tile all round, rounded off */
  cave: { north: 1, south: 1, side: 1, corners: 'cut' },
  /** built rooms: one tile all round; only a staircase of corners makes a diagonal */
  built: { north: 1, south: 1, side: 1, corners: 'run' },
} as const satisfies Record<string, WallStyle>;
/** Which row of the wall table raised ground of this material follows on this kind of map. */
export function wallStyle(kind: DimKind, ground: number): WallStyle {
  // a ground can name its own row per kind of map (built walls: ramparts outdoors, built rooms indoors)
  const own = tile(ground).walls?.[kind];
  if (own) return WALL_STYLES[own];
  return WALL_MODE[kind] === 'outdoor' ? WALL_STYLES.outdoor : WALL_STYLES.cave;
}
export const DEFAULT_WALLS: WallShape = {
  room: WALL_STYLES.cave.south * 16, south: WALL_STYLES.outdoor.south * 16, north: WALL_STYLES.outdoor.north * 16, side: WALL_STYLES.outdoor.side * 16, lip: 1.5,
};

/**
 * Three ways a wall shows its sides:
 *  1 "room": all four faces about equally wide (dungeons, caves, the underworld);
 *  2 "outdoor": the face that looks south is tall, the other three are narrow;
 *  3 "lip": the face that looks south as in the map's own pattern, the others a thin bevel.
 * Every map has pattern 1 or 2; a tile can ask for the lip, and steps down to water use it.
 */
export function patternsFor(kind: DimKind, s: WallShape = DEFAULT_WALLS, floor = 0): WallPatterns {
  const main: WallPattern = WALL_MODE[kind] === 'room' ? [s.room, 0, s.room, s.room] : [s.south, 0, s.north, s.side];
  return { main, lip: [main[0], main[1], s.lip, s.lip], floor };
}

// ---------------------------------------------------------------- tile kinds
export const KIND = { GROUND: 0, VOID: 1, LIQUID: 2, LIP: 4, SLOPED: 8, WALK: 16, CUT: 32 } as const;
/**
 * Two guarantees of the model, so that no tile can lose its top however faces crowd it:
 *  - a tile that can be walked on is level where things stand on it: no face ever runs across it.
 *    Its only slopes are the banks into water or lava beside it, BANK_RUN wide along that edge;
 *  - where faces rise from both sides of raised ground (a hill, a ridge, a thin wall), their runs
 *    shrink together until at least this much level top is left between them.
 * Both are about shape only: they never change which tiles can be walked on.
 */
export const MIN_TOP = 4;
/** water or lava (content/tiles.ts) */
export const isLiquidG = (g: number): boolean => tile(g).liquid;
/** What a tile is for the shape: ground, nothing, liquid; plus the lip flag. */
export const kindAt = (dim: Dimension, i: number): number =>
  dim.ground[i] === T.VOID ? KIND.VOID : isLiquidG(dim.ground[i]) ? KIND.LIQUID : (dim.lip?.[i] ? KIND.LIP : KIND.GROUND) | (dim.solid[i] || isStairs(dim.ground[i]) ? 0 : KIND.WALK) | (dim.cut?.[i] ? KIND.CUT : 0);

/** Per tile: its kind, and whether it has lower ground within reach of a slope (precomputed for drawing). */
export function tileKinds(dim: Dimension, liftPx: ArrayLike<number>): Uint8Array {
  const { w, h } = dim, n = w * h;
  const kind = new Uint8Array(n);
  let floor = Infinity;
  for (let i = 0; i < n; i++) {
    kind[i] = kindAt(dim, i);
    if ((kind[i] & 3) !== KIND.VOID) floor = Math.min(floor, liftPx[i]);
  }
  const walls = patternsFor(dim.kind, DEFAULT_WALLS, Number.isFinite(floor) ? floor : 0);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = y * w + x;
    if (kind[i] & 3) continue; // liquid and nothing have no sloped sides
    const walk = (kind[i] & KIND.WALK) !== 0; // walkable ground only banks into liquid right beside it
    const R = walk ? 1 : faceReach(walls, liftPx[i]);
    let sloped = (kind[i] & KIND.CUT) !== 0;
    for (let dy = -R; dy <= R && !sloped; dy++) for (let dx = -R; dx <= R; dx++) {
      const xx = x + dx, yy = y + dy;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
      const j = yy * w + xx;
      // lower ground within a face's reach, or a tile cut at 45 degrees close enough for its diagonal wall to cross this one
      if ((walk ? (kind[j] & 3) === KIND.LIQUID && liftPx[i] - liftPx[j] <= BANK_STEP : (kind[j] & 3) !== KIND.VOID) && liftPx[j] < liftPx[i]) { sloped = true; break; }
      if ((kind[j] & KIND.CUT) && liftPx[j] >= liftPx[i] && Math.abs(dx) <= (walk ? 1 : 2) && Math.abs(dy) <= (walk ? 1 : 2)) { sloped = true; break; }
    }
    if (sloped) kind[i] |= KIND.SLOPED;
  }
  return kind;
}

// ---------------------------------------------------------------- the surface
/** What the model looks at: how high each tile's top is and what kind of tile it is. Nothing else. */
export interface Field {
  w: number;
  h: number;
  lift: (j: number) => number;
  kind: (j: number) => number;
  pat: WallPatterns;
}

const NO_FIT = true;
/** liftOf rounds each end of a step separately. The bias also excludes a wall material's partial-level boost. */
export const levelsIn = (drop: number): number => Math.max(1, Math.floor(drop / LIFT_PX + 0.2));
export function faceReach(walls: WallPatterns, lift: number): number {
  const drop = lift - walls.floor;
  if (drop <= 0) return 0;
  const run = Math.max(Math.max(...walls.main) * levelsIn(drop), Math.max(...walls.lip), BANK_RUN);
  return Math.ceil(run / 16 - 1e-9);
}

/** Per-level wall and fixed lip footprints, measured against the actual lower ground. */
export function runOf(F: Field, lip: boolean, sideways: boolean, south: boolean, kq: number, dL: number, walk = false): number {
  // into water or lava on its own level: a bank. A real step down to water is a wall like any other.
  if (kq === KIND.LIQUID && dL <= BANK_STEP) return BANK_RUN;
  if (walk) return 0;
  const W = lip ? F.pat.lip : F.pat.main;
  const per = sideways ? W[3] : south ? W[0] : W[2];
  return lip ? per : per * levelsIn(dL);
}

/**
 * One piece of lower ground, as far as a tile's surface is concerned: a whole tile, or the cut
 * half of a tile cut at 45 degrees (then `cx, cy` is the corner the cut half lies at).
 * All positions are px relative to the tile's own north-west corner.
 */
export interface Low { ox: number; oy: number; Lq: number; dL: number; rx: number; ry: number; cx?: number; cy?: number }
/** the four corners of a tile, by the way they point */
/** Tile owning the level and fog below this face, including a cut tile's exposed floor. */
export function lowOwner(field: Field, x: number, y: number, low: Low): [number, number] {
  const lx = x + low.ox / 16, ly = y + low.oy / 16;
  if (low.cx === undefined || low.cy === undefined) return [lx, ly];
  const xx = lx + (low.cx > low.ox ? 1 : -1);
  return field.lift(ly * field.w + xx) === low.Lq ? [xx, ly] : [lx, ly + (low.cy > low.oy ? 1 : -1)];
}
export const CORNERS: [number, number][] = [[1, -1], [1, 1], [-1, 1], [-1, -1]];

/**
 * The cut halves of tile (qx, qy): for each corner where the ground beside it is lower on both
 * sides that meet there, [sx, sy, level of that lower ground, is it water on the tile's own level].
 */
export function cutsOf(F: Field, qx: number, qy: number, proposed = false): [number, number, number, boolean][] {
  const out: [number, number, number, boolean][] = [];
  if (!proposed && !(F.kind(qy * F.w + qx) & KIND.CUT)) return out;
  const top = F.lift(qy * F.w + qx);
  const beside = (x: number, y: number): [number, boolean] | null => {
    if (x < 0 || y < 0 || x >= F.w || y >= F.h) return null;
    const j = y * F.w + x, k = F.kind(j) & 3;
    return k === KIND.VOID || F.lift(j) >= top ? null : [F.lift(j), k === KIND.LIQUID];
  };
  for (const [sx, sy] of CORNERS) {
    const a = beside(qx + sx, qy), b = beside(qx, qy + sy);
    if (!a || !b) continue;
    const Lc = Math.max(a[0], b[0]);
    out.push([sx, sy, Lc, (a[1] || b[1]) && top - Lc <= BANK_STEP]);
  }
  return out;
}

/** Everything lower than tile (x, y) within a face's reach, looked up once. */
export function lowsOf(F: Field, x: number, y: number, solid = false): Low[] {
  const { w, h } = F, i = y * w + x, L = F.lift(i), lip = (F.kind(i) & KIND.LIP) !== 0, walk = !solid && (F.kind(i) & KIND.WALK) !== 0;
  const out: Low[] = [];
  const reach = walk ? 1 : faceReach(F.pat, L);
  for (let j = -reach; j <= reach; j++) for (let k = -reach; k <= reach; k++) {
    const xx = x + k, yy = y + j;
    if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
    const q = yy * w + xx, kq = F.kind(q) & 3;
    if (kq === KIND.VOID) continue;
    const Lq = F.lift(q);
    if (Lq < L) {
      if (!j && !k) continue;
      if (walk && (kq !== KIND.LIQUID || L - Lq > BANK_STEP)) continue;
      // lower ground diagonally beside this tile, reached past two tiles that are cut at 45 degrees:
      // the wall there is the diagonal one of those cuts, not a square corner around that ground
      if (j && k) {
        // (the two tiles that close that ground in on this tile's side: beside it and above or below it)
        const a = (yy - Math.sign(j)) * w + xx, b = yy * w + xx - Math.sign(k);
        if ((F.kind(a) & KIND.CUT) && (F.kind(b) & KIND.CUT) && F.lift(a) >= L && F.lift(b) >= L) continue;
      }
      const rx = runOf(F, lip, true, false, kq, L - Lq, walk), ry = runOf(F, lip, false, j > 0, kq, L - Lq, walk);
      // (too far for its face to reach any point of this tile: it changes nothing here)
      if ((Math.abs(k) - 1) * 16 >= rx || (Math.abs(j) - 1) * 16 >= ry) continue;
      out.push({ ox: k * 16, oy: j * 16, Lq, dL: L - Lq, rx, ry });
      continue;
    }
    // ground at least as high that is cut at 45 degrees: its cut half is lower ground too,
    // and the wall follows the diagonal
    if (!(F.kind(q) & KIND.CUT)) continue;
    for (const [sx, sy, Lc, bank] of cutsOf(F, xx, yy)) {
      if (Lc >= L || (walk && !bank)) continue;
      const kc = bank ? KIND.LIQUID : KIND.GROUND;
      const rx = runOf(F, lip, true, false, kc, L - Lc, walk), ry = runOf(F, lip, false, sy > 0, kc, L - Lc, walk);
      if ((Math.abs(k)-1)*16 >= rx || (Math.abs(j)-1)*16 >= ry) continue;
      out.push({ ox: k * 16, oy: j * 16, Lq: Lc, dL: L - Lc, rx, ry, cx: k * 16 + (sx > 0 ? 16 : 0), cy: j * 16 + (sy > 0 ? 16 : 0) });
    }
  }
  return out;
}

/** The surface at (px, py) of a tile whose top is at L, with its face runs scaled by (sx, sy). */
function over(L: number, lows: Low[], px: number, py: number, sx: number, sy: number): number {
  let out = L;
  for (const q of lows) {
    const gx = Math.max(q.ox - px, px - (q.ox + 16), 0), gy = Math.max(q.oy - py, py - (q.oy + 16), 0);
    const rx = q.rx * sx, ry = q.ry * sy;
    const dx = gx <= 0 ? 0 : rx < 0.25 ? 9 : gx / rx, dy = gy <= 0 ? 0 : ry < 0.25 ? 9 : gy / ry;
    let d = Math.max(dx, dy);
    if (q.cx !== undefined) {
      // A cut half is lower ground like any other, measured by the same rule: a wall reaches rx
      // sideways and ry up or down from the ground it rises from. From a diagonal edge that is
      // rx + ry measured across and down together, which is exactly the two straight walls on
      // either side of the corner carried round it. (One rule, so walls always meet.)
      const rd = rx + ry, past = Math.abs(px - q.cx) + Math.abs(py - q.cy!) - 16;
      d = Math.max(d, past <= 0 ? 0 : rd < 0.25 ? 9 : past / rd);
    }
    const hq = q.Lq + q.dL * Math.min(d, 1);
    if (hq < out) out = hq;
  }
  return out;
}

/**
 * The surface at a point with what a picture of it needs: its height, which way the face there
 * looks (0 top, 1 south, 2 north, 3 west, 4 east, 5..8 a 45 degree cut that faces NE, SE, SW, NW),
 * the level it rises from and how deep the face is.
 */
export function overInfo(L: number, lows: Low[], px: number, py: number, sx: number, sy: number): { h: number; dir: number; lowL: number; run: number; source?: Low } {
  const out = { source: undefined as Low | undefined, h: L, dir: 0, lowL: L, run: 0 };
  for (const q of lows) {
    const gx = Math.max(q.ox - px, px - (q.ox + 16), 0), gy = Math.max(q.oy - py, py - (q.oy + 16), 0);
    const rx = q.rx * sx, ry = q.ry * sy;
    const dx = gx <= 0 ? 0 : rx < 0.25 ? 9 : gx / rx, dy = gy <= 0 ? 0 : ry < 0.25 ? 9 : gy / ry;
    let d = Math.max(dx, dy), dd = -1, rd = 0;
    if (q.cx !== undefined) {
      rd = rx + ry;
      const past = Math.abs(px - q.cx) + Math.abs(py - q.cy!) - 16;
      dd = past <= 0 ? 0 : rd < 0.25 ? 9 : past / rd;
      d = Math.max(d, dd);
    }
    const hq = q.Lq + q.dL * Math.min(d, 1);
    if (hq >= out.h) continue;
    out.source = q; out.h = hq; out.lowL = q.Lq;
    if (q.cx !== undefined && dd >= Math.max(dx, dy)) {
      const east = q.cx > q.ox, south = q.cy! > q.oy;
      out.dir = east ? (south ? 6 : 5) : south ? 7 : 8; out.run = rd * Math.SQRT1_2;
    } else if (dx >= dy) { out.dir = q.ox < 0 ? 3 : 4; out.run = rx; } else { out.dir = q.oy > 0 ? 1 : 2; out.run = ry; }
  }
  return out;
}

/** Is any of the tile level top, with these scales? (A top of MIN_TOP px cannot slip between the samples.) */
function hasTop(L: number, lows: Low[], sx: number, sy: number): boolean {
  for (let py = 2; py < 16; py += 4) for (let px = 2; px < 16; px += 4) if (over(L, lows, px, py, sx, sy) >= L - 0.5) return true;
  return false;
}

/**
 * Faces along a row or a column share the room there is: where raised ground ends in a face on
 * both sides, the two runs shrink together until MIN_TOP of top is left between them.
 */
function axisFit(F: Field, x: number, y: number): [number, number] {
  const { w, h } = F, L = F.lift(y * w + x), lip = (F.kind(y * w + x) & KIND.LIP) !== 0;
  // how far the raised ground goes one way, and the run of the face at its end: lower ground ends
  // it with a face, nothing (the void, the map edge) without one; over two tiles away does not matter
  const end = (dx: number, dy: number): { k: number; run: number } | null => {
    for (let k = 1; k <= faceReach(F.pat,L); k++) {
      const xx = x + dx * k, yy = y + dy * k;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) return { k, run: 0 };
      const q = yy * w + xx, kq = F.kind(q) & 3;
      if (kq === KIND.VOID) return { k, run: 0 };
      if (F.lift(q) < L) return { k, run: runOf(F, lip, dx !== 0, dy > 0, kq, L - F.lift(q)) };
    }
    return null;
  };
  const fit = (a: { k: number; run: number } | null, b: { k: number; run: number } | null): number => {
    if (!a || !b || a.run + b.run <= 0) return 1;
    // (ground that ends at the void or the map's edge needs no top there: the face may run right up to it)
    const room = (a.k + b.k - 1) * 16 - (a.run > 0 && b.run > 0 ? MIN_TOP : 0);
    return a.run + b.run > room ? Math.max(room, 0) / (a.run + b.run) : 1;
  };
  return [fit(end(-1, 0), end(1, 0)), fit(end(0, -1), end(0, 1))];
}

/**
 * How much the faces of tile (x, y) are scaled, sideways and up-down, so that the raised ground
 * it belongs to always has a top. Rows and columns are fitted first. If neither this tile nor
 * the equally high ground within a face's reach ends up with any top (a ridge that runs
 * diagonally, a lone peak in a corner), the tile shrinks its own faces until it has one; with
 * the faces shrunk to nothing it is a plain block, so this always ends.
 */
export function fitOf(F: Field, x: number, y: number, lows: Low[] = lowsOf(F, x, y)): [number, number] {
  // Faces are never fitted: a wall is the depth the wall table gives, everywhere. That every raised
  // place has room for its walls and a top is the generator's business (it lays regions out with
  // that room, and the tile check reports any place that lacks it). Shrinking faces tile by tile to
  // force a top only made specks of top and odd stubs at corners.
  if (NO_FIT) return [1, 1];
  const { w, h } = F, i = y * w + x, L = F.lift(i);
  if ((F.kind(i) & (3 | KIND.WALK)) || !lows.length) return [1, 1];
  const [sx, sy] = axisFit(F, x, y);
  if (over(L, lows, 8, 8, sx, sy) >= L - 0.5 || hasTop(L, lows, sx, sy)) return [sx, sy];
  // equally high ground within reach that has a top: first what is cheap to tell (the map's edge,
  // the void, ground one can walk on, ground with nothing lower near it), then the rest
  const later: [number, number][] = [];
  for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
    for (let k = 1; k <= 2; k++) {
      const xx = x + dx * k, yy = y + dy * k;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) return [sx, sy]; // it ends at the map's edge
      const j = yy * w + xx;
      if ((F.kind(j) & 3) === KIND.VOID) return [sx, sy];             // or at the void: no top needed
      if ((F.kind(j) & 3) || F.lift(j) < L) break;
      if (F.kind(j) & KIND.WALK) return [sx, sy];
      later.push([xx, yy]);
    }
  }
  for (const [xx, yy] of later) {
    const j = yy * w + xx, lq = lowsOf(F, xx, yy);
    if (!lq.length) return [sx, sy];
    const [ax, ay] = axisFit(F, xx, yy);
    if (over(F.lift(j), lq, 8, 8, ax, ay) >= F.lift(j) - 0.5 || hasTop(F.lift(j), lq, ax, ay)) return [sx, sy];
  }
  for (const t of [0.7, 0.5, 0.3, 0.15]) if (hasTop(L, lows, sx * t, sy * t)) return [sx * t, sy * t];
  return [0, 0];
}

/** Lift in px of the surface at point (px, py) of tile (x, y), px and py in 0..16. */
export function surface(F: Field, x: number, y: number, px: number, py: number): number {
  const i = y * F.w + x;
  if (F.kind(i) & 3) return F.lift(i);
  const lows = lowsOf(F, x, y), [sx, sy] = fitOf(F, x, y, lows);
  return over(F.lift(i), lows, px, py, sx, sy);
}

/** How much of a tile is level top, in sixteenths (its neighbourhood is read once for all sixteen). */
export function topShare(F: Field, x: number, y: number): number {
  const i = y * F.w + x, L = F.lift(i);
  if (F.kind(i) & 3) return 16;
  const lows = lowsOf(F, x, y), [sx, sy] = fitOf(F, x, y, lows);
  if (!lows.length) return 16;
  let top = 0;
  for (let b = 0; b < 4; b++) for (let a = 0; a < 4; a++) if (over(L, lows, a * 4 + 2, b * 4 + 2, sx, sy) >= L - 0.3) top++;
  return top;
}

/** A map as the model sees it at the game's own face sizes: for rules, placement and checks. */
const GAME_WALLS: Record<DimKind, WallPatterns> = {
  overworld: patternsFor('overworld'), sky: patternsFor('sky'), underworld: patternsFor('underworld'), interior: patternsFor('interior'),
};
/** The same, with every tile's height and kind worked out once: for passes that ask about the whole of a map that no longer changes. */
export function frozenField(dim: Dimension): Field {
  const n = dim.w * dim.h, lift = new Int16Array(n), kind = new Uint8Array(n);
  for (let i = 0; i < n; i++) { lift[i] = liftAt(dim, i); kind[i] = kindAt(dim, i); }
  return { w: dim.w, h: dim.h, lift: (j) => lift[j], kind: (j) => kind[j], pat: GAME_WALLS[dim.kind] };
}
export const fieldOf = (dim: Dimension): Field => ({ w: dim.w, h: dim.h, lift: (j) => liftAt(dim, j), kind: (j) => kindAt(dim, j), pat: GAME_WALLS[dim.kind] });

// ---- for drawing: everything per tile worked out once
/** Per tile, the two fit factors as bytes (255 = full run): what the shader reads instead of working them out. */
export function tileFits(dim: Dimension, liftPx: ArrayLike<number>, kind: Uint8Array, pat: WallPatterns): Uint8Array {
  const F: Field = { w: dim.w, h: dim.h, lift: (j) => liftPx[j], kind: (j) => kind[j], pat };
  const n = dim.w * dim.h, out = new Uint8Array(n * 2).fill(255);
  for (let i = 0; i < n; i++) {
    if (!(kind[i] & KIND.SLOPED)) continue;
    const [sx, sy] = fitOf(F, i % dim.w, (i / dim.w) | 0);
    out[i * 2] = Math.floor(sx * 255); out[i * 2 + 1] = Math.floor(sy * 255);
  }
  return out;
}

/** The surface from precomputed arrays (what the renderer has). */
export function surfacePx(dim: Dimension, liftPx: ArrayLike<number>, kind: Uint8Array, fits: Uint8Array, pat: WallPatterns, x: number, y: number, px: number, py: number): number {
  const i = y * dim.w + x;
  if (!(kind[i] & KIND.SLOPED)) return liftPx[i];
  const F: Field = { w: dim.w, h: dim.h, lift: (j) => liftPx[j], kind: (j) => kind[j], pat };
  return over(liftPx[i], lowsOf(F, x, y), px, py, fits[i * 2] / 255, fits[i * 2 + 1] / 255);
}

// ---- for rules: straight from a map
/**
 * Where a thing stands on a tile: down its middle. A face along the tile's west or east side
 * is beside it, not under it, so a side face never stops something standing there; a face that
 * comes across from the north or south does.
 */
const FOOTPRINT: [number, number][] = [[8, 8], [8, 4], [8, 12]];
/** Is anything within a face's reach of the tile lower than it? Most tiles: no, and then they are simply flat. */
function lowerNear(dim: Dimension, i: number): boolean {
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  const reach = faceReach(GAME_WALLS[dim.kind], L);
  for (let dy = -reach; dy <= reach; dy++) for (let dx = -reach; dx <= reach; dx++) {
    const xx = x + dx, yy = y + dy;
    if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
    const j = yy * w + xx;
    if (dim.ground[j] !== T.VOID && liftAt(dim, j) < L) return true;
  }
  return false;
}

/** Is the tile level where something would stand on it: no face under the line down its middle? */
export function levelAt(dim: Dimension, i: number, solid = false): boolean {
  if ((kindAt(dim, i) & (3 | (solid ? 0 : KIND.WALK))) || !lowerNear(dim, i)) return true;
  const F = fieldOf(dim), x = i % dim.w, y = (i / dim.w) | 0, L = liftAt(dim, i);
  const lows = lowsOf(F, x, y, solid);
  // (faces are only ever fitted smaller: level under full-size faces is level, without working the fit out)
  if (FOOTPRINT.every(([px, py]) => over(L, lows, px, py, 1, 1) >= L - 0.5)) return true;
  const [sx, sy] = fitOf(F, x, y, lows);
  return FOOTPRINT.every(([px, py]) => over(L, lows, px, py, sx, sy) >= L - 0.5);
}

/**
 * A raised place is never smaller than its walls plus one tile of top: across, the west face,
 * a tile of top and the east face; up and down, the north face, a tile of top and the south
 * face. Outdoors that is 3 by 4 tiles (the south face is two tiles), indoors 5 by 5.
 * For the raised ground tile i is part of, this gives each direction in which it falls short:
 * the two lower tiles just beyond its ends, and how many tiles are missing. Ground that ends at
 * the void or the map's edge on one side has no face there and is not measured. Water or lava a
 * bank's height below is not "lower": a bank is not a wall.
 */
export function thinPairs(dim: Dimension, i: number, extra = 0): [number, number, number][] {
  if ((kindAt(dim, i) & (3 | KIND.WALK)) || isStairs(dim.ground[i])) return [];
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  const out: [number, number, number][] = [];
  const g = dim.ground, el = dim.elev;
  for (const [dx, dy] of [[1, 0], [0, 1]]) {
    const most = faceDepth(dim, -dx, -dy, L) + 1 + faceDepth(dim, dx, dy, L) + extra;
    // walk to both ends of the ground that is at least this high; -1: it ends at nothing, or it is
    // long enough this way alone
    const end = (s: number): [number, number] => {
      for (let k = 1; k < most; k++) {
        const xx = x + dx * k * s, yy = y + dy * k * s;
        if (xx < 0 || yy < 0 || xx >= w || yy >= h) return [-1, k - 1];
        const j = yy * w + xx, gj = g[j];
        if (gj === T.VOID) return [-1, k - 1];
        // (the same height as liftAt gives, without the rounding: only the comparison matters here)
        const liquid = tile(gj).liquid;
        if (el[j] === el[i] && gj === g[i]) continue;
        if (liftAt(dim, j) < L - (liquid ? BANK_STEP : 0)) return [j, k - 1];
      }
      return [-1, most];
    };
    const [a, na] = end(-1);
    if (a < 0) continue;
    const [b, nb] = end(1);
    if (b < 0) continue;
    const need = faceDepth(dim, -dx, -dy, L - liftAt(dim,a)) + 1 + faceDepth(dim, dx, dy, L - liftAt(dim,b)) + extra;
    if (na + nb + 1 < need) out.push([b, a, need - (na + nb + 1)]);
  }
  return out;
}
/** `extra`: ask for that many tiles more than the least (a place whose corners are cut needs one more, or the diagonals leave its top no whole tile) */
export const thinAt = (dim: Dimension, i: number, extra = 0): boolean => thinPairs(dim, i, extra).length > 0;

/**
 * Does walkable tile i stand at the edge of a drop with no wall under it: is the ground right
 * beside it lower by more than a bank? Every step down is a wall, and a wall is closed ground;
 * a walkable tile at a bare edge would show an upright sliver. Returns the lower tile, or -1.
 * (Where stairs, a ledge or a gate joins the two heights is the caller's to excuse.)
 */
export function bareEdge(dim: Dimension, i: number): number {
  if (!(kindAt(dim, i) & KIND.WALK)) return -1;
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  for (const [dx, dy] of [[0, 1], [0, -1], [1, 0], [-1, 0]]) {
    const xx = x + dx, yy = y + dy;
    if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
    const j = yy * w + xx, k = kindAt(dim, j) & 3;
    if (k !== KIND.VOID && liftAt(dim, j) < L - BANK_STEP) return j;
  }
  return -1;
}

/** How deep a wall is across a 45 degree cut that looks south (sy > 0) or north, for a step of dL px: as the model draws it. */
export function diagDepth(dim: Dimension, sy: number, dL: number): number {
  const W = GAME_WALLS[dim.kind].main;
  return (W[3] + (sy > 0 ? W[0] : W[2])) * levelsIn(dL);
}

/**
 * Which tiles lie within R tiles, along their row or column, of a step in height: the only ones a
 * wall rule can concern. Everything else is flat ground among flat ground, and is skipped.
 */
export function stepMask(dim: Dimension, R: number): Uint8Array {
  const { w, h } = dim, out = new Uint8Array(w * h);
  const differs = (a: number, b: number) => dim.elev[a] !== dim.elev[b] || isWallG(dim.ground[a]) !== isWallG(dim.ground[b]);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = y * w + x;
    if (x + 1 < w && differs(i, i + 1)) for (let k = -R; k <= R + 1; k++) if (x + k >= 0 && x + k < w) out[i + k] = 1;
    if (y + 1 < h && differs(i, i + w)) for (let k = -R; k <= R + 1; k++) if (y + k >= 0 && y + k < h) out[i + k * w] = 1;
  }
  return out;
}

/** How many tiles of closed raised ground a face needs behind its edge: its footprint in whole tiles. */
export function faceDepth(dim: Dimension, dx: number, dy: number, dL = LIFT_PX): number {
  const W = GAME_WALLS[dim.kind].main;
  return Math.ceil((dx !== 0 ? W[3] : dy > 0 ? W[0] : W[2]) * levelsIn(dL) / 16 - 1e-6);
}

/**
 * Is the face that tile i shows toward (dx, dy) cut short: does walkable ground begin behind the
 * edge before the face has the depth it needs? (Raised ground that is simply thin is `thinAt`'s
 * business; the void and the map's edge end a wall without spoiling its face.)
 * Returns the tile that would have to be closed for the face to fit, or -1.
 */
export function shortFace(dim: Dimension, i: number, dx: number, dy: number): number {
  if (kindAt(dim, i) & (3 | KIND.WALK)) return -1;
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  const fx = x + dx, fy = y + dy;
  if (fx < 0 || fy < 0 || fx >= w || fy >= h) return -1;
  const f = fy * w + fx, kf = kindAt(dim, f) & 3;
  if (kf === KIND.VOID || liftAt(dim, f) >= L - (kf === KIND.LIQUID ? BANK_STEP : 0)) return -1; // no face this way
  for (let k = 1, D = faceDepth(dim, dx, dy, L - liftAt(dim, f)); k < D; k++) {
    const bx = x - dx * k, by = y - dy * k;
    if (bx < 0 || by < 0 || bx >= w || by >= h) return -1;
    const b = by * w + bx, kb = kindAt(dim, b);
    if ((kb & 3) === KIND.VOID) return -1;
    if ((kb & KIND.WALK) && liftAt(dim, b) >= L - 0.5) return b;
    if ((kb & 3) || liftAt(dim, b) < L) return -1;
  }
  return -1;
}

/**
 * Can this tile be cut at 45 degrees? Any ground can: lower ground on exactly two sides that
 * meet, and ground at least as high on the other two, so the half that stays joins the rest.
 * Closed ground is cut toward any lower ground. Ground one can walk on is cut only toward
 * water or lava on its own level (a shore), never toward a drop.
 */
export function cornerDirection(dim: Dimension, i: number): [number, number] | undefined {
  const ki = kindAt(dim, i);
  if (ki & 3) return undefined;
  const walk = (ki & KIND.WALK) !== 0;
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  const side = (xx: number, yy: number): number => {   // 1 lower, 0 as high or higher, -1 nothing or not allowed
    if (xx < 0 || yy < 0 || xx >= w || yy >= h) return -1;
    const j = yy * w + xx, k = kindAt(dim, j) & 3;
    if (k === KIND.VOID) return -1;
    if (liftAt(dim, j) >= L) return 0;
    return walk && !(k === KIND.LIQUID && L - liftAt(dim, j) <= BANK_STEP) ? -1 : 1;
  };
  const n = side(x, y - 1), e = side(x + 1, y), s = side(x, y + 1), wst = side(x - 1, y);
  if (n === 1 && e === 1 && s === 0 && wst === 0) return [1, -1];
  if (e === 1 && s === 1 && wst === 0 && n === 0) return [1, 1];
  if (s === 1 && wst === 1 && n === 0 && e === 0) return [-1, 1];
  if (wst === 1 && n === 1 && e === 0 && s === 0) return [-1, -1];
}

export function cornerAt(dim: Dimension, i: number): boolean {
  return cornerDirection(dim, i) !== undefined;
}

/** Masonry follows matching steps in the floor plan. An isolated room corner stays square. */
export function wallCutAt(dim: Dimension, i: number): boolean {
  const corner = cornerDirection(dim, i);
  if (!corner) return false;
  const policy = wallStyle(dim.kind, dim.ground[i]).corners;
  if (policy !== 'run') return policy === 'cut';
  const [sx, sy] = corner, { w, h } = dim, x = i % w, y = Math.floor(i / w);
  return [[x + sx, y - sy], [x - sx, y + sy]].some(([xx, yy]) => {
    if (xx < 0 || yy < 0 || xx >= w || yy >= h) return false;
    const j = yy * w + xx;
    if (dim.ground[i] !== dim.ground[j] || dim.elev[i] !== dim.elev[j]) return false;
    const other = cornerDirection(dim, j);
    return other?.[0] === sx && other[1] === sy;
  });
}

/** Does the tile show a face at all: is anything beside it lower? (Walkable ground and liquid never do.) */
export function facedAt(dim: Dimension, i: number): boolean {
  if (kindAt(dim, i) & (3 | KIND.WALK)) return false;
  const { w, h } = dim, x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
  for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
    const xx = x + dx, yy = y + dy;
    if ((!dx && !dy) || xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
    const j = yy * w + xx;
    if ((kindAt(dim, j) & 3) !== KIND.VOID && liftAt(dim, j) < L) return true;
  }
  return false;
}

/**
 * Does raised ground reach its full height here: is some of this tile, or of the equally high
 * ground within a face's reach of it (two tiles, along either axis), level top? A tile may be
 * all face when the ground behind it carries the top; what may not happen is ground that is
 * marked high and never gets there.
 */
export function reachesTop(dim: Dimension, i: number, memo?: Int8Array, field?: Field): boolean {
  const F = field ?? fieldOf(dim), { w, h } = dim, L = F.lift(i), x = i % w, y = (i / w) | 0;
  if (F.kind(i) & (3 | KIND.WALK)) return true;
  const topOn = (xx: number, yy: number): boolean => {
    const j = yy * w + xx;
    if (F.kind(j) & KIND.WALK) return true;
    if (memo && memo[j]) return memo[j] === 1;
    const lows = lowsOf(F, xx, yy), Lj = F.lift(j);
    // (faces are only ever fitted smaller: a top under full-size faces is a top, without working the fit out)
    let ok = !lows.length || over(Lj, lows, 8, 8, 1, 1) >= Lj - 0.5 || hasTop(Lj, lows, 1, 1);
    if (!ok) { const [sx, sy] = fitOf(F, xx, yy, lows); ok = hasTop(Lj, lows, sx, sy); }
    if (memo) memo[j] = ok ? 1 : 2;
    return ok;
  };
  // first what is cheap to tell: the middle of this tile, or of equally high ground within reach,
  // is level under full-size faces (faces are only ever fitted smaller, so that is a top)
  const quick = (xx: number, yy: number): boolean => {
    const j = yy * w + xx;
    if (F.kind(j) & KIND.WALK) return true;
    if (memo && memo[j]) return memo[j] === 1;
    // nothing lower within two tiles: certainly level (asked first, it settles most tiles at once)
    let flat = xx >= 2 && yy >= 2 && xx < w - 2 && yy < h - 2;
    const Lj = F.lift(j);
    for (let dy = -2; dy <= 2 && flat; dy++) for (let dx = -2; dx <= 2; dx++) { const q = j + dy * w + dx; if (F.lift(q) < Lj && (F.kind(q) & 3) !== KIND.VOID) { flat = false; break; } }
    if (flat) { if (memo) memo[j] = 1; return true; }
    const lows = lowsOf(F, xx, yy);
    if (lows.length && over(Lj, lows, 8, 8, 1, 1) < Lj - 0.5) return false;
    if (memo) memo[j] = 1;
    return true;
  };
  if (quick(x, y)) return true;
  for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
    for (let k = 1; k <= 2; k++) {
      const xx = x + dx * k, yy = y + dy * k;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) return true;
      const j = yy * w + xx;
      if ((F.kind(j) & 3) === KIND.VOID) return true;
      if ((F.kind(j) & 3) || F.lift(j) < L) break;
      if (quick(xx, yy)) return true;
    }
  }
  if (topOn(x, y)) return true;
  for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
    for (let k = 1; k <= 2; k++) {
      const xx = x + dx * k, yy = y + dy * k;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) return true;
      const j = yy * w + xx;
      if ((F.kind(j) & 3) === KIND.VOID) return true;
      if ((F.kind(j) & 3) || F.lift(j) < L) break;
      if (topOn(xx, yy)) return true;
    }
  }
  return false;
}
