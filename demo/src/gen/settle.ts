// The generator's tidy-up, driven by the tile table (core/tileset.ts): wherever a prop's need is
// not met it becomes what the table names, or goes. It asks exactly the questions the checker
// asks, so what is settled here cannot be reported there, and nothing here knows about trees or
// cliffs. (That raised ground always keeps a top is not settled here: the terrain model itself
// fits faces to the room they have, see core/shape.ts.)
import { D, T, type Dimension } from '../core/types';
import { isBuilding, isStairs, tile } from '../content';
import { NEEDS, PROPS, tileCtx } from '../core/tileset';
import { faceDepth, surface, type Field, bareEdge, cornerAt, cornerDirection, wallCutAt, cutsOf, diagDepth, fieldOf, isWallG, levelAt, liftAt, shortFace, stepMask, thinAt, thinPairs, topShare, wallStyle } from '../core/shape';

/**
 * Would closing walkable tile c leave everything around it as connected as before? True when the
 * walkable tiles beside it can still reach each other without it, staying within three tiles of
 * it, so no path anywhere can have depended on c. (Steps of height are not walked without
 * stairs, and tiles with stairs are never offered here, so only equal heights count as joined.)
 */
let gateAt: (i: number) => boolean = () => false;
function spare(dim: Dimension, c: number, _keep: (i: number) => boolean): boolean {
  const { w, h } = dim, x = c % w, y = (c / w) | 0, R = 3;
  if (x < 1 || y < 1 || x >= w - 1 || y >= h - 1) return false; // the map's edge: leave it alone
  // (a gate's tile joins nothing: the ground on its two sides is two places)
  const sides = [c - w, c + 1, c + w, c - 1].filter((j) => !dim.solid[j] && !gateAt(j));
  // (nor is the ground right at a gate ever given up: it is the way to it)
  if (gateAt(c) || gateAt(c - w) || gateAt(c + 1) || gateAt(c + w) || gateAt(c - 1)) return false;
  if (sides.length <= 1) return true;
  const seen = new Set<number>([sides[0]]);
  const todo = [sides[0]];
  while (todo.length) {
    const k = todo.pop()!, kx = k % w, ky = (k / w) | 0;
    for (const [dx, dy] of [[0, -1], [1, 0], [0, 1], [-1, 0]]) {
      const xx = kx + dx, yy = ky + dy;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h || Math.abs(xx - x) > R || Math.abs(yy - y) > R) continue;
      const m = yy * w + xx;
      if (m === c || seen.has(m) || dim.solid[m] || gateAt(m) || dim.elev[m] !== dim.elev[k]) continue;
      seen.add(m); todo.push(m);
    }
  }
  return sides.every((k) => seen.has(k));
}

/**
 * Every body of still water is one level: that of the lowest shore it touches (land, or a river
 * that runs into it). That goes for the open sea and for every lake with deep water in it. Low
 * shores then meet the water with a bank, not a wall, and there is never a step, and so never a
 * wall, between two tiles of water. Higher ground that reaches the water ends in a cliff, as it
 * should. Rivers keep their own levels: they are the logic's, and they fall where they step.
 */
export function seaLevel(dim: Dimension, localShores = false): void {
  const { w, h } = dim, n = w * h;
  // a river or a pool lies on the level of its lower bank, never in a trench below both: each
  // water tile comes up to the lowest land beside it (tiles in mid-stream follow the ones at the
  // banks). Where the land steps down, so does the water, and it falls there.
  if (dim.kind === 'overworld' || dim.kind === 'underworld') {
    const wet = (i: number) => tile(dim.ground[i]).liquid;
    const want = new Int16Array(n).fill(-1);
    let front: number[] = [];
    for (let i = 0; i < n; i++) {
      if (!wet(i)) continue;
      const x = i % w;
      let low = 99;
      for (const j of [x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]) {
        if (j < 0 || j >= n || wet(j) || dim.ground[j] === T.VOID) continue;
        const r = dim.region[j];
        const e = localShores || !dim.solid[j] || r < 0 ? dim.elev[j] : dim.regions[r]?.elev ?? dim.elev[j];
        if (e < low) low = e;
      }
      if (low !== 99) want[i] = low;
    }
    // a river is one level from bank to bank: across its flow, every tile lies on the level of the
    // lower bank (the higher bank meets it with a cliff). Only along the flow does it step, and
    // there it falls over its whole width.
    if (dim.flow) {
      const low = want.slice();
      for (let i = 0; i < n; i++) {
        const f = dim.flow[i];
        if (!f || !wet(i)) continue;
        const across = f === 1 || f === 3 ? 1 : w, y = (i / w) | 0;
        let m = low[i] >= 0 ? low[i] : 99;
        for (const s of [-1, 1]) for (let k = 1; k <= 8; k++) {
          const j = i + s * across * k;
          if (j < 0 || j >= n || (across === 1 && ((j / w) | 0) !== y) || !wet(j)) break;
          if (low[j] >= 0 && low[j] < m) m = low[j];
        }
        if (m !== 99) want[i] = m;
      }
    }
    for (let i = 0; i < n; i++) if (want[i] >= 0) front.push(i);
    while (front.length) {
      const next: number[] = [];
      for (const i of front) {
        const x = i % w;
        for (const j of [x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]) {
          if (j < 0 || j >= n || !wet(j) || want[j] >= 0) continue;
          want[j] = want[i];
          next.push(j);
        }
      }
      front = next;
    }
    for (let i = 0; i < n; i++) if (want[i] >= 0 && want[i] !== dim.elev[i] && tile(dim.ground[i]).water !== 'deep') dim.elev[i] = want[i];
  }
  if (dim.kind === 'overworld') stillWater(dim, localShores);
  // and at a bend, or where a river runs along other water: it stands above the water beside it
  // only where it flows into it (once the sea and the lakes have their levels)
  if (dim.flow && (dim.kind === 'overworld' || dim.kind === 'underworld')) {
    const wet = (i: number) => tile(dim.ground[i]).liquid;
    for (let pass = 0; pass < 8; pass++) {
      let changed = false;
      for (let i = 0; i < n; i++) {
        const f = dim.flow[i];
        if (!f || !wet(i) || tile(dim.ground[i]).water === 'deep') continue;
        const x = i % w, down = f === 1 ? i - w : f === 2 ? i + 1 : f === 3 ? i + w : i - 1;
        for (const j of [x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]) {
          if (j < 0 || j >= n || j === down || !wet(j) || dim.elev[j] >= dim.elev[i]) continue;
          dim.elev[i] = dim.elev[j]; changed = true;
        }
      }
      if (!changed) break;
    }
  }
}

/** The open sea and every lake with deep water in it: one level each, that of its lowest shore. */
function stillWater(dim: Dimension, localShores = false): void {
  const { w, h } = dim, n = w * h;
  const water = (i: number) => !!tile(dim.ground[i]).water;
  const still = (i: number) => water(i) && !(dim.flow && dim.flow[i]) && (tile(dim.ground[i]).water === 'deep' || dim.region[i] < 0 || dim.zone[i] < 0);
  const seen = new Uint8Array(n);
  for (let s = 0; s < n; s++) {
    if (seen[s] || !still(s)) continue;
    const body = [s];
    seen[s] = 1;
    let level = 99, wet = 99, deep = false;
    for (let k = 0; k < body.length; k++) {
      const i = body[k], x = i % w;
      if (tile(dim.ground[i]).water === 'deep' || dim.region[i] < 0) {
        deep = true;
        if (localShores) level = Math.min(level, dim.elev[i]);
      }
      for (const j of [x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]) {
        if (j < 0 || j >= n || seen[j]) continue;
        if (still(j)) { seen[j] = 1; body.push(j); continue; }
        if (dim.ground[j] === T.VOID || tile(dim.ground[j]).molten) continue;
        const r = dim.region[j];
        // other water it touches (a lake's shallows, a river mouth) sets the level before any land does
        if (water(j)) { if (dim.elev[j] < wet) wet = dim.elev[j]; continue; }
        const e = localShores || !dim.solid[j] || r < 0 ? dim.elev[j] : dim.regions[r]?.elev ?? dim.elev[j];
        if (e < level) level = e;
      }
    }
    if (wet < level) level = wet;
    if (deep && level !== 99) for (const i of body) dim.elev[i] = level;
  }
  void h;
}

/** a map's terrain at some moment: what the wall rules read */
export interface Terrain { elev: Int8Array; solid: Uint8Array; ground: Uint8Array }

/** Make tile c part of the raised ground of tile i. */
function raise(dim: Dimension, c: number, i: number): void {
  dim.ground[c] = dim.ground[i]; dim.elev[c] = dim.elev[i]; dim.solid[c] = 1; dim.deco[c] = D.NONE; dim.zone[c] = -1;
  if (dim.lip) dim.lip[c] = dim.lip[i];
}

/**
 * The shape of raised ground, before anything is checked:
 *  - raised ground is never one tile wide: where it is, the lower ground on one side of it is
 *    raised to match, if that changes nothing about where one can walk;
 *  - caves get inner corners at 45 degrees (a floor corner becomes cave wall, cut diagonally);
 *  - every outward corner of raised ground is cut at 45 degrees, so a raised place ends up
 *    eight-sided and a staircase of tiles becomes one diagonal wall. Built walls indoors
 *    follow diagonal runs in the floor plan and keep isolated corners square.
 * `keep` names tiles that must stay as they are (gates, anchors of the logic, anything with an object).
 */
export function settleShape(dim: Dimension, keepTile: (i: number) => boolean = () => false, gate: (i: number) => boolean = () => false, since?: Terrain): void {
  gateAt = gate;
  const { w, h } = dim, n = w * h;
  const held = new Set(dim.objects.map((o) => o.y * w + o.x));
  const keep = (i: number) => held.has(i) || keepTile(i) || isBuilding(dim.deco[i]) || isStairs(dim.ground[i]);
  const liquid = (j: number) => tile(dim.ground[j]).liquid;
  // open sea (not a river or a lake, which the logic knows tile by tile) may give a tile to a wall
  const fixedWater = (j: number) => liquid(j) && !(dim.kind === 'overworld' && dim.region[j] < 0 && dim.zone[j] < 0);
  seaLevel(dim);
  // `since`: the terrain as the walls were last settled. Only what lies near a change since then
  // (water levels just set included) is looked at again; the rest still holds.
  let only: Uint8Array | undefined;
  if (since) {
    const R = 7;
    only = new Uint8Array(n);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = y * w + x;
      if (since.elev[i] === dim.elev[i] && since.solid[i] === dim.solid[i] && since.ground[i] === dim.ground[i]) continue;
      for (let yy = Math.max(0, y - R); yy <= Math.min(h - 1, y + R); yy++) only.fill(1, yy * w + Math.max(0, x - R), yy * w + Math.min(w - 1, x + R) + 1);
    }
  }
  const lowered = new Set<number>(); // what came down is not raised again, so this always settles
  /** tiles within a wall's reach of a step in height, along their row or column: the only ones a wall rule can concern */
  const nearSteps = (R = 5): Uint8Array => {
    // (`only`: the part of the map that changed since the walls were last settled; the rest still holds)
    const out = stepMask(dim, R);
    if (only) for (let i = 0; i < n; i++) if (!only[i]) out[i] = 0;
    return out;
  };
  const widen = (): void => {
  const cand = nearSteps(); // (once per call: what a pass changes lies well inside the margin around the steps there were)
  for (let pass = 0; pass < 8; pass++) {
    let changed = false;
    for (let i = 0; i < n; i++) {
      if (!cand[i]) continue;
      for (const [pa, pb, missing] of thinPairs(dim, i)) {
        const pair = [pa, pb];
        // one tile short: it grows by one; shorter than that it is no place at all and comes down
        const c = missing > 1 && !keep(i) ? undefined : pair.find((j) => !keep(j) && !lowered.has(j) && !liquid(j) && (dim.solid[j] ? true : spare(dim, j, keep)));
        if (c !== undefined) {
          // widen it, unless the new tile would itself stand alone
          const was = [dim.ground[c], dim.elev[c], dim.solid[c], dim.deco[c], dim.zone[c], dim.lip ? dim.lip[c] : 0];
          raise(dim, c, i);
          if (keep(i) || !thinAt(dim, i)) { changed = true; continue; }
          dim.ground[c] = was[0]; dim.elev[c] = was[1]; dim.solid[c] = was[2]; dim.deco[c] = was[3]; dim.zone[c] = was[4];
          if (dim.lip) dim.lip[c] = was[5];
        }
        // no room to widen it: it comes down to the ground beside it and stays closed (a boulder
        // stands on it), so nothing about where one can walk changes
        if (!thinAt(dim, i) || keep(i)) continue;
        lowered.add(i);
        const d = pair.filter((j) => !liquid(j)).sort((a, b) => liftAt(dim, b) - liftAt(dim, a))[0];
        if (d === undefined) {
          // a sliver with water or lava on both sides: it comes down to the water's level, a bank on each side
          const q = liftAt(dim, pair[0]) >= liftAt(dim, pair[1]) ? pair[0] : pair[1];
          dim.elev[i] = dim.elev[q];
          if (isWallG(dim.ground[i])) dim.ground[i] = dim.kind === 'overworld' ? T.STONE : T.CAVE;
          if (dim.lip) dim.lip[i] = 0;
          changed = true;
          continue;
        }
        if (isWallG(dim.ground[d]) || dim.solid[d]) {
          // the ground beside it is closed too (a lower wall, a lower ledge): it joins that, as it is
          if (!isWallG(dim.ground[d])) dim.ground[i] = dim.ground[d];
          dim.elev[i] = dim.elev[d];
          if (dim.lip) dim.lip[i] = dim.lip[d];
          changed = true;
          continue;
        }
        dim.ground[i] = dim.ground[d];
        dim.elev[i] = dim.elev[d];
        if (dim.lip) dim.lip[i] = 0;
        if (dim.kind !== 'sky') dim.deco[i] = D.ROCK;
        changed = true;
      }
    }
    if (!changed) break;
  }
  };
  // every face gets the depth of closed ground it needs behind its edge (two tiles for a face
  // that looks south and for every face indoors, one otherwise): the walkable tile behind it is
  // closed, or failing that the wall moves a tile outward
  const DIRS4: [number, number][] = [[0, 1], [0, -1], [1, 0], [-1, 0]];
  const deepen = (): boolean => {
    let any = false;
  const cand = nearSteps(1); // (a face that is cut short, or an edge without a wall, has lower ground right beside it)
  for (let pass = 0; pass < 3; pass++) {
    let changed = false;
    for (let i = 0; i < n; i++) {
      if (!cand[i] || dim.ground[i] === T.VOID) continue;
      if (!dim.solid[i]) {
        // walkable ground right at a drop: the wall needs closed ground. This tile closes, or the
        // lower tile in front of it comes up as wall; stairs, ledges and gates keep their step.
        const f = bareEdge(dim, i);
        if (f < 0 || tile(dim.ground[i]).bridge) continue; // (a bridge or a jetty has no wall)
        // the way onto a bridge (its gate included: only the ground changes): the deck begins at the
        // edge, so it carries on over the drop
        if (dim.ground[f] !== T.VOID && [i - 1, i + 1, i - w, i + w].some((j) => j >= 0 && j < n && tile(dim.ground[j]).bridge)) { dim.ground[i] = T.PLANK; changed = true; continue; }
        // closed lower ground beside it comes up to its level: nothing about where one can walk changes
        if (dim.solid[f] && !keep(f) && !liquid(f) && !lowered.has(f) && dim.ground[f] !== T.VOID) { raise(dim, f, i); changed = true; continue; }
        if (keep(i) || keep(f)) continue;
        if (spare(dim, i, keep)) { dim.solid[i] = 1; dim.zone[i] = -1; dim.deco[i] = D.NONE; changed = true; }

        else if (!fixedWater(f) && !lowered.has(f) && (dim.solid[f] || spare(dim, f, keep))) { raise(dim, f, i); changed = true; }
        continue;
      }
      for (const [dx, dy] of DIRS4) {
        const b = shortFace(dim, i, dx, dy);
        if (b < 0) continue;
        if (!keep(b) && spare(dim, b, keep)) { raise(dim, b, i); changed = true; continue; }
        const f = i + dx + dy * w;
        if (!(keep(f) || fixedWater(f) || lowered.has(f) || !(dim.solid[f] || spare(dim, f, keep)))) { raise(dim, f, i); changed = true; continue; }
      }
    }
    if (!changed) break;
    any = true;
  }
    return any;
  };
  // a building stands on level ground: closed ground within a wall's reach of it that lies lower
  // comes up to its level (before the walls are settled, so they form further out)
  for (let i = 0; i < n; i++) {
    if (!isBuilding(dim.deco[i]) || levelAt(dim, i)) continue;
    const x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
    for (let dy = -3; dy <= 3; dy++) for (let dx = -3; dx <= 3; dx++) {
      const xx = x + dx, yy = y + dy, j = yy * w + xx;
      if (xx < 0 || yy < 0 || xx >= w || yy >= h || !dim.solid[j] || liquid(j) || keep(j) || dim.ground[j] === T.VOID || liftAt(dim, j) >= L) continue;
      dim.elev[j] = dim.elev[i];
      if (isWallG(dim.ground[j]) !== isWallG(dim.ground[i])) dim.ground[j] = dim.ground[i];
    }
  }
  for (let round = 0; round < 10; round++) { widen(); if (!deepen()) break; }
  // where a building still has a wall face running under it (a river was cut close behind it),
  // the ground between takes the thin-bevel pattern: its far faces are a lip, not a wall
  for (let i = 0; i < n; i++) {
    if (!isBuilding(dim.deco[i]) || levelAt(dim, i)) continue;
    const lip = (dim.lip ??= new Uint8Array(n));
    const x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
    for (let dy = -3; dy <= 3; dy++) for (let dx = -3; dx <= 3; dx++) {
      const xx = x + dx, yy = y + dy, j = yy * w + xx;
      if (xx >= 0 && yy >= 0 && xx < w && yy < h && dim.solid[j] && liftAt(dim, j) === L) lip[j] = 1;
    }
  }
  // (the sides of a gap one tile wide stay square: a gateway or a doorway through a wall has upright jambs)
  const jamb = (i: number): boolean => {
    const L = liftAt(dim, i);
    for (const d of [1, -1, w, -w]) {
      const t = i + d, u = t + d;
      if (t < 0 || t >= n || u < 0 || u >= n) continue;
      if (dim.ground[t] !== T.VOID && liftAt(dim, t) < L && dim.ground[u] !== T.VOID && liftAt(dim, u) >= L) return true;
    }
    return false;
  };
  // (a building is placed whole and stands on level ground: no diagonal wall comes within its reach)
  const nearHouse = (i: number): boolean => {
    const x = i % w, y = (i / w) | 0;
    for (let dy = -3; dy <= 3; dy++) for (let dx = -3; dx <= 3; dx++) {
      const xx = x + dx, yy = y + dy;
      if (xx >= 0 && yy >= 0 && xx < w && yy < h && isBuilding(dim.deco[yy * w + xx])) return true;
    }
    return false;
  };
  // (settling again keeps the cuts there are, where they still are corners)
  const was = dim.cut;
  const cut = (dim.cut = new Uint8Array(n));
  if (was) for (let i = 0; i < n; i++) if (was[i]) { dim.cut[i] = 0; if (wallCutAt(dim, i) && !keep(i) && !jambAt(dim,i) && !(dim.solid[i] && (thinAt(dim, i, 1) || !diagRoom(dim,i)))) cut[i] = 1; }
  if (dim.kind === 'interior' || dim.kind === 'underworld') {
    const fills: [number, number][] = [];
    // a floor tile in the corner of a room: wall on two sides that meet, floor on the other two
    for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      if (dim.solid[i] || dim.deco[i] || dim.zone[i] < 0 || keep(i)) continue;
      for (const [sx, sy] of [[1, -1], [1, 1], [-1, 1], [-1, -1]]) {
        const a = i + sx, b = i + sy * w, c = i + sx + sy * w, oa = i - sx, ob = i - sy * w, oc = i - sx - sy * w;
        if (!isWallG(dim.ground[a]) || dim.ground[a] !== dim.ground[b] || dim.ground[a] !== dim.ground[c] || wallStyle(dim.kind, dim.ground[a]).corners !== 'cut') continue;
        // An existing diagonal already occupies this corner. Filling its lower side again
        // would move the entire wall further into the room every time the map settles.
        if ([a, b].some((j) => {
          const direction = cornerDirection(dim, j);
          return direction?.[0] === -sx && direction[1] === -sy;
        })) continue;
        if (dim.solid[oa] || dim.solid[ob] || dim.solid[oc] || dim.elev[oa] !== dim.elev[i] || dim.elev[ob] !== dim.elev[i] || dim.elev[oc] !== dim.elev[i]) continue;
        fills.push([i, a]);
        break;
      }
    }
    // found on the map as it was, so one filled corner cannot make the tile beside it a corner too
    const filled = new Set<number>();
    for (const [i, a] of fills) {
      if ([i - 1, i + 1, i - w, i + w].some((j) => filled.has(j)) || !spare(dim, i, keep)) continue;
      const g = dim.ground[i], e = dim.elev[i], z = dim.zone[i];
      raise(dim, i, a);
      if (cornerAt(dim, i) && !thinAt(dim, i)) { cut[i] = 1; filled.add(i); }
      else { dim.ground[i] = g; dim.elev[i] = e; dim.solid[i] = 0; dim.zone[i] = z; }
    }
  }
  const edge1 = stepMask(dim, 1); // (a corner has lower ground right beside it)
  for (let i = 0; i < n; i++) {
    // (which walls are cut is the wall table's business: core/shape.ts)
    // closed ground and walkable shores alike: any tile can be cut (what may be is cornerAt's business)
    if (!edge1[i] || !wallCutAt(dim, i) || keep(i) || jamb(i) || thinAt(dim, i, 1) || nearHouse(i) || !diagRoom(dim,i)) continue;
    cut[i] = 1;
  }
  // A diagonal wall is as deep as the straight walls it joins, so the edge of the top above it is
  // diagonal too: every tile the wall crosses is closed. Where a walkable tile is in the way and
  // cannot be closed, the corner is left square: a wall is never diagonal below and square above.
  const F = fieldOf(dim), square = new Set<number>();
  let edge2 = edge1;
  for (let round = 0; round < 4; round++) {
    let changed = false;
    for (let i = 0; i < n; i++) {
      if (!cut[i]) continue;
      const x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
      let ok = true;
      const close: number[] = [];
      for (const [sx, sy, Lc] of cutsOf(F, x, y)) {
        const rd = diagDepth(dim, sy, L - Lc);
        const reach = Math.ceil(rd/16);
        for (let a = 0; a <= reach && ok; a++) for (let b = 0; b <= reach-a; b++) {
          if ((!a && !b) || 16 * (a + b) - 16 >= rd - 0.01) continue;
          const xx = x - sx * a, yy = y - sy * b;
          if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
          const t = yy * w + xx;
          if (dim.solid[t] || dim.ground[t] === T.VOID || liftAt(dim, t) < L) continue;
          if (keep(t) || !spare(dim, t, keep)) { ok = false; break; }
          close.push(t);
        }
      }
      if (!ok) { cut[i] = 0; square.add(i); changed = true; continue; }
      // (one at a time, asking again each time: two tiles that can each be spared may not both be)
      for (const t of close) {
        if (dim.solid[t]) continue;
        if (!spare(dim, t, keep)) { cut[i] = 0; square.add(i); break; }
        dim.solid[t] = 1; dim.zone[t] = -1; dim.deco[t] = D.NONE; changed = true;
      }
    }
    if (!changed) break;
    edge2 = stepMask(dim, 1);
    // closing tiles can make new corners
    for (let i = 0; i < n; i++) {
      if (cut[i] || !edge2[i] || !wallCutAt(dim, i) || square.has(i) || keep(i) || jamb(i) || thinAt(dim, i, 1) || nearHouse(i) || !diagRoom(dim,i)) continue;
      cut[i] = 1;
    }
  }
  for (let i = 0; i < n; i++) if (cut[i] && (!wallCutAt(dim, i) || (dim.solid[i] && (jamb(i) || !diagRoom(dim,i))))) cut[i] = 0;
  // At a meeting of several tall faces, a diagonal can shave the only remaining
  // level tile down to a detached sliver. Keep that corner square if removing
  // its cut restores a whole tile of top. Other material and heights stay put.
  const share = (x: number, y: number, level: number) => {
    if (x < 0 || y < 0 || x >= w || y >= h || liftAt(dim,y*w+x) !== level) return 0;
    return topShare(F, x, y);
  };
  for (let i = 0; i < n; i++) {
    if (!cut[i] || !dim.solid[i]) continue;
    const x = i%w, y = Math.floor(i/w), level = liftAt(dim,i);
    for (const [sx, sy, low] of cutsOf(F, x, y)) {
      const run = diagDepth(dim,sy,level-low);
      for (let a = 0; a <= Math.ceil(run/16) && cut[i]; a++) {
        // Only tiles straddling this cut's crest can gain level top when it is squared.
        for (let b = Math.max(0, Math.floor(run/16)-a-1); b <= Math.ceil(run/16)-a; b++) {
          const xx = x-sx*a, yy = y-sy*b;
          const before = share(xx, yy, level);
          if (!before || before === 16) continue;
          if (share(xx-1,yy,level) || share(xx+1,yy,level) || share(xx,yy-1,level) || share(xx,yy+1,level)) continue;
          cut[i] = 0;
          if (share(xx,yy,level) === 16) break;
          cut[i] = 1;
        }
      }
      if (!cut[i]) break;
    }
  }

}

export function settleTiles(dim: Dimension, keepTile?: (i: number) => boolean, gate?: (i: number) => boolean, since?: Terrain): void {
  settleShape(dim, keepTile, gate, since);
  settleProps(dim);
}

export function settleProps(dim: Dimension): void {
  const c = tileCtx(dim);
  const n = dim.w * dim.h;
  for (let i = 0; i < n; i++) {
    // a replacement has needs of its own, so look again (a few times is plenty: chains are short)
    for (let pass = 0; pass < 3 && dim.deco[i]; pass++) {
      const spec = PROPS[dim.deco[i]];
      if (!spec || isBuilding(dim.deco[i])) break; // buildings are placed whole, never tidied away
      const unmet = spec.needs.find((need) => !NEEDS[need].holds(c, i));
      if (!unmet) break;
      dim.deco[i] = spec.instead?.[unmet] ?? D.NONE;
    }
  }
}

export function jambAt(dim: Dimension, i: number): boolean {
    const w=dim.w, n=w*dim.h;
    const L = liftAt(dim, i);
    for (const d of [1, -1, w, -w]) {
      const t = i + d, u = t + d;
      if (t < 0 || t >= n || u < 0 || u >= n) continue;
      if (dim.ground[t] !== T.VOID && liftAt(dim, t) < L && dim.ground[u] !== T.VOID && liftAt(dim, u) >= L) return true;
    }
    return false;
}
/** A partial cut-crest tile must meet a dry top along one of its four sides. */
export function hasDryCrest(dim: Dimension, field: Field, i: number): boolean {
  const corner = cornerDirection(dim,i);
  if (!corner) return true;
  const [sx,sy] = corner, {w,h} = dim, x = i%w, y = Math.floor(i/w);
  const level = field.lift(i), rise = level-Math.max(field.lift(i+sx),field.lift(i+sy*w));
  const cx = x-sx*faceDepth(dim,sx,0,rise), cy = y-sy*faceDepth(dim,0,sy,rise);
  const dry = (x:number,y:number) => x>=0 && y>=0 && x<w && y<h && !(field.kind(y*w+x)&3) && field.lift(y*w+x)===level;
  if (!dry(cx,cy) || !dim.solid[cy*w+cx]) return true;
  const area = topShare(field,cx,cy);
  if (area===0 || area===16) return true;
  for (const [dx,dy] of [[0,-1],[1,0],[0,1],[-1,0]]) {
    const nx=cx+dx, ny=cy+dy;
    if (!dry(nx,ny)) continue;
    for (const t of [2,6,10,14]) {
      const px=dx===0?t:8+6*dx, py=dy===0?t:8+6*dy;
      if (surface(field,cx,cy,px,py)>=level-0.3 && surface(field,nx,ny,px-12*dx,py-12*dy)>=level-0.3) return true;
    }
  }
  return false;
}

  // (a cut corner's diagonal face needs room behind it, measured along the diagonal: its own depth,
  // the depth of the face at the far side, and a tile of top between. Rows and columns are measured
  // by thinAt; a band that runs at 45 degrees can be wide enough across them and still too thin here.)
export function diagRoom(dim: Dimension, i: number): boolean {
    const {w,h}=dim;
    const F0 = fieldOf(dim), x = i % w, y = (i / w) | 0, L = liftAt(dim, i);
    for (const [sx, sy, low] of cutsOf(F0, x, y, true)) {
      const front = diagDepth(dim, sy, L-low);
      const search = Math.ceil((front + diagDepth(dim, -sy, L)) / 32 + 1);
      for (let k = 1; k < search; k++) {
        const xx = x - sx*k, yy = y - sy*k, t = yy*w + xx;
        if (xx < 0 || yy < 0 || xx >= w || yy >= h || dim.ground[t] === T.VOID) break;
        const back = liftAt(dim,t);
        // A cut on the far side starts inside its own tile. Measure from
        // corner to corner, reserving 32 diagonal pixels for one full tile.
        if (back === L && dim.solid[t] && wallCutAt(dim, t)) {
          const other = cornerDirection(dim, t);
          if (other?.[0] === -sx && other[1] === -sy) {
            const low = Math.max(liftAt(dim, t - sx), liftAt(dim, t - sy * w));
            if (32 * k < front + diagDepth(dim, -sy, L - low) + 32) return false;
          }
        }
        if (back >= L) continue;
        if (k < (front + diagDepth(dim, -sy, L-back)) / 32 + 1) return false;
        break;
      }
    }
    return true;
}
