// What is drawn, checked without a screen: the terrain of generated worlds is composed exactly as
// the renderer composes it (same code, in Node), and the list of pieces it would draw is checked
// against the rules for walls, diagonals, fog and water.
//   node build.mjs --test   (or: esbuild src/test-render.ts ... && node dist/test-render.cjs [worlds])
import { generateWorld } from './gen/index';
import { useSmallDefaults } from './core/settings';
import { T, type Dimension } from './core/types';
import { tile } from './content';
import { KIND, wallCutAt, fieldOf, kindAt, liftAt, lowsOf, overInfo, surface, thinAt } from './core/shape';
import { bakeAtlas } from './render/bake';
import { WALL_FRAME_COUNT } from './render/bake/wallTiles';
import { AUTO, buildStatic, layout, FLOATS } from './render/lit/compose';
import { computeVe } from './render/terrain';
useSmallDefaults();

const N = Number(process.argv[2] || 30);
let failed = 0;
const fail = (m: string) => { failed++; console.log('FAILED:', m); };
const sheet = bakeAtlas(1);
const framesOf = (prefix: string) => { const s = new Set<number>(); for (const [k, fs] of sheet.frames) if (k.startsWith(prefix)) for (const f of fs) s.add(f.y * 65536 + f.x); return s; };
const liquid = (g: number) => tile(g).liquid;

const uncut = new Map<string, number>(), all = new Map<string, number>();
const tot = { wallTiles: 0, wallBaked: 0, wallLive: 0, faceFogOwn: 0, faceFogLower: 0, cutTiles: 0, cutWithHalf: 0, corners: 0, cornersCut: 0, shoreCorners: 0, shoreDiag: 0, rigidShores: 0, rigidSquare: 0, jambs: 0, jambsCut: 0, narrow: 0, narrowCut: 0, specks: 0, specksVoid: 0,
  shorePairs: 0, shoreFlush: 0, shoreWall: 0, bodies: 0, bodiesFlush: 0, bodiesEnclosed: 0, waterSteps: 0, waterfallSteps: 0, riverSeams: 0, crossings: 0, trenches: 0 };
for (let s = 0; s < N; s++) {
  const world = generateWorld('render' + s);
  for (const dim of world.dims) {
    const { w, h } = dim, n = w * h;
    const { ve, voidElev } = computeVe(dim);
    const lay = layout(dim, ve, voidElev);
    const { inst } = buildStatic(dim, lay, sheet, 1);
    const dg = framesOf('dg:');
    const field = { w, h, lift: (j: number) => lay.liftPx[j], kind: (j: number) => lay.kind![j], pat: lay.walls! };
    const wallAt = new Map<number, [number, number]>(), halfAt = new Set<number>();
    const groundFrames = new Map<number,number>();
    for (const [k,fs] of sheet.frames) if (k.startsWith('g:')) for (const f of fs) groundFrames.set(f.y*65536+f.x,Number(k.slice(2)));
    // A cap and a stacked frame share an origin. Keep the variant in the lookup as well.
    const wallShapes = new Set<number>(), cutCells = new Set<number>();
    for (const [key, frames] of sheet.frames) if (key.startsWith('wall:')) {
      frames.forEach((f, variant) => {
        wallShapes.add((f.y * 65536 + f.x) * WALL_FRAME_COUNT + variant);
        if (variant >= 24 || f.w !== 32) return;
        for (let y = 0; y < f.h; y += 16) for (let x = 0; x < f.w; x += 16)
          cutCells.add(((f.y + y*f.s) * 65536 + f.x + x*f.s) * WALL_FRAME_COUNT + variant);
      });
    }
    const bases = new Uint8Array(n), dryWedges = new Uint8Array(n);
    for (let k = 0; k < inst.n; k++) {
      const o = k * FLOATS, f = inst.f;
      const x = Math.round(f[o] / 16), y = Math.round((f[o + 1] - lay.top) / 16), t = y * w + x;
      if (x<0 || y<0 || x>=w || y>=h) continue;
      const wallFlags = f[o+11] - AUTO.WALLFACE;
      if (wallFlags >= 0 && wallFlags < (4 << 15)) {
        const ends = wallFlags >> 15;
        const meta = f[o+15], chart = Math.abs(meta) >> 22;
        const tall = Number(meta < 0), joined = Number(f[o+7] < 0);
        const rotation = (Math.abs(meta) >> 20) & 3;
        const shape = chart >= 2 && tall ? 24 + chart - 2 + 2 * (rotation % 2)
          : ends ? 12 + (ends - 1) * 4 + tall + 2 * joined : chart + 4 * tall + 6 * joined;
        const origin = (f[o+5] % 8192)*65536 + (f[o+4] % 8192);
        const origins = f[o+2] < 0 ? cutCells : wallShapes;
        if (origins.has(origin * WALL_FRAME_COUNT + shape)) wallAt.set(t,[f[o+9] % 4096,f[o+10] % 4096]);
        else tot.wallLive++;
        continue;
      }
      if (f[o+6] === -3) tot.wallLive++;
      if (f[o+2]!==16 || f[o+3]!==16) continue;
      const material = groundFrames.get(f[o+5]*65536+f[o+4]);
      if (material !== undefined) {
        if (!bases[t]) bases[t] = material;
        if (f[o+6] <= -4 && f[o+7] >= 0 && (((-4-f[o+6]) >> 12) & 3) === 0 && !liquid(material)) dryWedges[t] |= (f[o+7] >> 4) & ((-4-f[o+6]) >> 20) & 15;
      }
      if (f[o+6] >= 0 && dg.has(f[o+7]*65536+f[o+6]) && (f[o+9] !== x || f[o+10] !== y)) halfAt.add(t);
    }
    for (let i = 0; i < n; i++) {
      const x = i % w, y = (i / w) | 0, L = liftAt(dim, i), k = lay.kind![i];
      // Each visible slope needs a baked frame. The flat low half of a cut belongs to its ground.
      if ((k & KIND.SLOPED) && !(k & 3)) {
        const at = wallAt.get(i);
        if (!at) {
          const lows = lowsOf(field, x, y), top = field.lift(i);
          const sx = lay.fits![2*i] / 255, sy = lay.fits![2*i+1] / 255;
          let missing = false;
          for (let py = 0; py < 16 && !missing; py++) {
            for (let px = 0; px < 16; px++) {
              const sample = overInfo(top, lows, px + .5, py + .5, sx, sy);
              if (sample.h > sample.lowL + .0001 && sample.h < top - .0001) { missing = true; break; }
            }
          }
          if (missing) tot.wallLive++;
        }
        if (at) {
          tot.wallBaked++;
          const j = at[1] * w + at[0];
          if (j !== i && liftAt(dim, j) < L) tot.faceFogLower++; else tot.faceFogOwn++;
        }
      }
      // ---- 45 degrees, walls: every outward corner of ground whose kind of wall is cut
      if (dim.solid[i] && !(kindAt(dim, i) & 3) && wallCutAt(dim, i)) {
        // a corner at a gap one tile wide is the jamb of a doorway or a gateway, and those stay upright
        let jamb = false;
        for (const d of [1, -1, w, -w]) { const t = i + d, u = t + d; if (t >= 0 && u >= 0 && t < n && u < n && dim.ground[t] !== T.VOID && liftAt(dim, t) < L && dim.ground[u] !== T.VOID && liftAt(dim, u) >= L) jamb = true; }
        if (jamb) { tot.jambs++; if (dim.cut?.[i]) tot.jambsCut++; }
        // raised ground no wider there than its walls and one tile of top: diagonals would leave the top no whole tile
        else if (thinAt(dim, i, 1)) { tot.narrow++; if (dim.cut?.[i]) tot.narrowCut++; }
        else {
          tot.corners++;
          all.set(dim.kind, (all.get(dim.kind) ?? 0) + 1);
          if (dim.cut?.[i]) tot.cornersCut++; else uncut.set(dim.kind, (uncut.get(dim.kind) ?? 0) + 1);
        }
      }
      if (dim.cut?.[i] && dim.solid[i]) { tot.cutTiles++; if (halfAt.has(i)) tot.cutWithHalf++; }
      // ---- 45 degrees, ground: land with water on its own level on two sides that meet (and land on the other two)
      if (!liquid(dim.ground[i]) && dim.ground[i] !== T.VOID && x > 0 && y > 0 && x < w - 1 && y < h - 1) {
        const wet = (j: number) => liquid(dim.ground[j]) && liftAt(dim, j) === L, dry = (j: number) => !liquid(dim.ground[j]) && dim.ground[j] !== T.VOID;
        for (const [dir,[a,b,c,d]] of [[i-w,i+1,i+w,i-1],[i+1,i+w,i-1,i-w],[i+w,i-1,i-w,i+1],[i-1,i-w,i+1,i+w]].entries()) {
          if (!(wet(a) && wet(b) && dim.ground[a] === dim.ground[b] && dry(c) && dry(d))) continue;
          if (tile(dim.ground[i]).prio < 0) {
            tot.rigidShores++;
            if (bases[i] === dim.ground[i] && !dryWedges[i]) tot.rigidSquare++;
          } else {
            tot.shoreCorners++;
            const land = 15 ^ ((1<<dir) | (1<<((dir+1)%4)));
            if (bases[i] === dim.ground[a] && dryWedges[i] === land) tot.shoreDiag++;
          }
          break;
        }
      }
    }
    // ---- specks: a patch of top smaller than a tile, cut off from any ground one can stand on
    {
      const W4 = w * 4, H4 = h * 4, F = fieldOf(dim), top = new Int16Array(W4 * H4).fill(-1), walk = new Uint8Array(W4 * H4);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = y * w + x, k = kindAt(dim, i);
        if (k & 3) continue;
        const L = liftAt(dim, i);
        for (let b = 0; b < 4; b++) for (let a2 = 0; a2 < 4; a2++) {
          const q = (y * 4 + b) * W4 + x * 4 + a2;
          if (k & KIND.WALK) { top[q] = L; walk[q] = 1; } else if (!(lay.kind![i] & KIND.SLOPED) || surface(F, x, y, a2 * 4 + 2, b * 4 + 2) >= L - 0.3) top[q] = L;
        }
      }
      const seen4 = new Uint8Array(W4 * H4);
      for (let s0 = 0; s0 < W4 * H4; s0++) {
        if (seen4[s0] || top[s0] < 0) continue;
        const q = [s0]; seen4[s0] = 1;
        let hasWalk = false, edge = false, byVoid = false;
        for (let k = 0; k < q.length; k++) {
          const c = q[k], x = c % W4, y = (c / W4) | 0;
          if (walk[c]) hasWalk = true;
          if (x < 8 || y < 8 || x >= W4 - 8 || y >= H4 - 8) edge = true;
          for (const t of [x > 0 ? c - 1 : -1, x < W4 - 1 ? c + 1 : -1, c - W4, c + W4]) {
            if (t < 0 || t >= W4 * H4) continue;
            if (dim.ground[((t / W4) >> 2) * w + ((t % W4) >> 2)] === T.VOID) byVoid = true;
            if (!seen4[t] && top[t] === top[s0]) { seen4[t] = 1; q.push(t); }
          }
        }
        if (!hasWalk && !edge && q.length < 16) {
          if (byVoid) tot.specksVoid++; else tot.specks++;
          if (process.env.SPECK && !byVoid) {
            // (for looking into one: level, then . open, # closed, W built wall, / cut, ~ liquid)
            const cx = (s0 % W4) >> 2, cy = ((s0 / W4) | 0) >> 2;
            console.log(`  speck: world ${s} ${dim.kind} at ${cx},${cy} (${q.length} sixteenths)`);
            for (let yy = cy - 4; yy <= cy + 4; yy++) {
              let row = '    ';
              for (let xx = cx - 5; xx <= cx + 5; xx++) {
                const j = yy * w + xx;
                row += xx < 0 || yy < 0 || xx >= w || yy >= h ? '   ' : dim.ground[j] === T.VOID ? ' __' : ` ${dim.elev[j]}${liquid(dim.ground[j]) ? '~' : dim.cut?.[j] ? '/' : dim.solid[j] ? (tile(dim.ground[j]).wall ? 'W' : '#') : '.'}`;
              }
              console.log(row);
            }
          }
        }
      }
    }
    // ---- water lies on the level of the land beside it
    const seen = new Uint8Array(n);
    for (let s0 = 0; s0 < n; s0++) {
      if (seen[s0] || !liquid(dim.ground[s0])) continue;
      const body = [s0]; seen[s0] = 1;
      let flush = false, enclosed = true, shore = 0;
      for (let q = 0; q < body.length; q++) {
        const i = body[q], x = i % w, Li = liftAt(dim, i);
        for (const j of [x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]) {
          if (j < 0 || j >= n || dim.ground[j] === T.VOID) continue;
          if (liquid(dim.ground[j])) {
            if (liftAt(dim, j) !== Li) {
              if (j > i) {
                tot.waterSteps++;
                if (dim.flow?.[i] || dim.flow?.[j]) tot.waterfallSteps++;
                // a step that runs along the river (its two sides lie across the flow) is no waterfall: it is a wall in the water
                const across = (f: number) => f > 0 && (j - i === 1 ? f === 1 || f === 3 : f === 2 || f === 4);
                if (across(dim.flow?.[i] ?? 0) && across(dim.flow?.[j] ?? 0)) tot.riverSeams++;
              }
              continue;
            }
            if (!seen[j]) { seen[j] = 1; body.push(j); }
            continue;
          }
          shore++; tot.shorePairs++;
          const dL = liftAt(dim, j) - Li;
          enclosed &&= dL > 0;
          if (dL === 0) { tot.shoreFlush++; flush = true; } else if (dL > 0) tot.shoreWall++;
        }
      }
      if (shore) {
        tot.bodies++; if (flush) tot.bodiesFlush++; else if (enclosed) tot.bodiesEnclosed++;
        else if (process.env.BODY) {
          // (for looking into one: level, then ~ liquid, # closed, . open)
          const cx = s0 % w, cy = (s0 / w) | 0;
          console.log(`  not flush: world ${s} ${dim.kind} at ${cx},${cy}, ${body.length} tiles, ground ${dim.ground[s0]}, flow ${dim.flow?.[s0] ?? 0}, region ${dim.region[s0]}, zone ${dim.zone[s0]}`);
          for (let yy = cy - 3; yy <= cy + 4; yy++) {
            let row = '    ';
            for (let xx = cx - 5; xx <= cx + 5; xx++) { const j = yy * w + xx; row += xx < 0 || yy < 0 || xx >= w || yy >= h ? '   ' : dim.ground[j] === T.VOID ? ' __' : ` ${dim.elev[j]}${liquid(dim.ground[j]) ? '~' : dim.solid[j] ? '#' : '.'}`; }
            console.log(row);
          }
        }
      }
    }
    // ---- no trench: from bank to bank, water lies on the level of the lower bank
    for (let i = 0; i < n; i++) {
      if (liquid(dim.ground[i]) || dim.ground[i] === T.VOID) continue;
      for (const d of [1, w]) {
        let j = i + d, k = 0;
        if (j >= n || (d === 1 && j % w === 0) || !liquid(dim.ground[j])) continue;
        const Lw = liftAt(dim, j);
        while (k < 8 && j < n && (d !== 1 || j % w !== 0) && liquid(dim.ground[j]) && liftAt(dim, j) === Lw) { j += d; k++; }
        if (j >= n || (d === 1 && j % w === 0) || liquid(dim.ground[j]) || dim.ground[j] === T.VOID) continue;
        tot.crossings++;
        if (liftAt(dim, i) > Lw && liftAt(dim, j) > Lw) tot.trenches++;
      }
    }
    for (let i = 0; i < n; i++) if ((lay.kind![i] & KIND.SLOPED) && !(lay.kind![i] & 3) && dim.solid[i]) tot.wallTiles++;
  }
}
const pct = (a: number, b: number) => `${a} of ${b} (${b ? ((a / b) * 100).toFixed(1) : '100.0'}%)`;
console.log(`composed the terrain of ${N} worlds`);
console.log('  tiles drawn with baked wall frames:',tot.wallBaked,'missing or unrecognized faces:',tot.wallLive);

console.log('  wall pieces that take the fog of lower ground they face:', pct(tot.faceFogLower, tot.faceFogLower + tot.faceFogOwn));
console.log('  outward corners of raised ground cut at 45 degrees:', pct(tot.cornersCut, tot.corners));
console.log('    by kind of map (cut of all):', [...all].map(([k, v]) => `${k} ${v - (uncut.get(k) ?? 0)} of ${v}`).join(', '), '(a corner stays square only where an object, a gate or a building stands on or beside it)');
console.log('  doorway and gateway jambs (kept upright):', tot.jambs, '| cut by mistake:', tot.jambsCut);
if (tot.cornersCut / Math.max(1, tot.corners) < 0.95) fail('outward corners are not cut at 45 degrees');
console.log('  corners of raised ground too narrow for diagonals (kept square, so its top stays a whole tile):', tot.narrow, '| cut by mistake:', tot.narrowCut);
if (tot.jambsCut) fail('a doorway jamb was cut');
if (tot.narrowCut) fail('a corner was cut where that leaves no whole tile of top');
console.log('  cut corners that show the lower ground on their cut half:', pct(tot.cutWithHalf, tot.cutTiles));
console.log('  shore corners (water on two sides that meet) drawn as a 45 degree line:', pct(tot.shoreDiag, tot.shoreCorners));
console.log('  rigid deck or floor corners beside water kept square:', pct(tot.rigidSquare, tot.rigidShores));
console.log(`  specks of top (smaller than a tile, among wall faces): ${tot.specks} in ${N} worlds; at the edge of the rock outside a cave: ${tot.specksVoid}`);
if (tot.specks / N > 0.1) fail('walls leave specks of top');
console.log('  bodies of water and lava with a shore flush with the land:', pct(tot.bodiesFlush, tot.bodies));
console.log('  shore, tile by tile: flush', pct(tot.shoreFlush, tot.shorePairs), '| under a wall of higher land', tot.shoreWall, '| land below the water', tot.shorePairs - tot.shoreFlush - tot.shoreWall);
console.log('  steps between two water tiles:', tot.waterSteps, '(of which on a flowing river, a waterfall:', tot.waterfallSteps + ')');
console.log('  steps that run along a river instead of across it (a wall in the water):', tot.riverSeams);
console.log('  water crossed from bank to bank with a wall on both sides (a canyon through a raised rim, a channel through a wall):', pct(tot.trenches, tot.crossings));
if (tot.riverSeams / N > 0.5) fail('walls run along inside rivers');
if (tot.wallLive || !tot.wallBaked) fail('missing or unrecognized baked wall faces');
if (tot.faceFogLower / Math.max(1, tot.faceFogLower + tot.faceFogOwn) < 0.97) fail('wall faces do not take the fog of the ground they face');
if (tot.cutWithHalf / Math.max(1, tot.cutTiles) < 0.99) fail('cut corners do not show the lower ground on their cut half');
if (tot.rigidSquare !== tot.rigidShores) fail('water cuts a rigid deck or floor corner');
if (tot.shoreDiag !== tot.shoreCorners) fail('shore corners are not drawn as 45 degree lines');
if ((tot.bodiesFlush + tot.bodiesEnclosed) / Math.max(1, tot.bodies) < 0.97) fail('water body lacks a flush shore or a continuous enclosing cliff');
if ((tot.shorePairs - tot.shoreFlush - tot.shoreWall) / Math.max(1, tot.shorePairs) > 0.001) fail('land lies below the water beside it');
console.log(failed ? `RENDER ${failed} failed` : 'RENDER ok');
if (failed) process.exit(1);
