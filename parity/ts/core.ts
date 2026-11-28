// Parity stages for demo/src/core (the Rust side is rust/crates/cli/src/core.rs, which must build the
// same inputs the same way):
//  core.rng       hashStr/childSeed, Rng streams for several seeds, valueNoise samples
//  core.settings  normalizeSettings/countChanges/landScreens/screensPerRegion of random raw objects
//  core.solve     solve/requiredFor on a generated world (per gen case)
//  core.view      stateAt at several spheres and hours (per gen case)
//  core.req       evalReq/openNow/fmtReq/reqItems/all/any/capacity over a world's requirements
import { Rng, childSeed, hashStr, valueNoise } from '../../demo/src/core/rng';
import { ITEM_SETTING_DEFS, SETTING_DEFS, countChanges, defaultSettings, landScreens, normalizeSettings, screensPerRegion } from '../../demo/src/core/settings';
import { solve, requiredFor } from '../../demo/src/core/solver';
import { stateAt } from '../../demo/src/core/view';
import { NONE, all, any, at, capacity, evalReq, fmtReq, has, openNow, reqItems, use, type Caps } from '../../demo/src/core/req';
import type { Req, World } from '../../demo/src/core/types';

const HASH_STRINGS = ['', 'a', 'seed0', 'é', '😀x', 'key:d1', 'ab'.repeat(500), '\u0000', '￿', 'Ωmega region 12'];
const SEEDS = [0, 1, 7, 12345, 0xffffffff, 2 ** 31, -5, 3.7, 2 ** 40 + 3, hashStr('seed0'), childSeed(hashStr('x'), 'region3'), childSeed(42, 'é😀'), NaN];

export function rngDump(): unknown {
  const hashes = HASH_STRINGS.map((s) => [hashStr(s), hashStr(s, 12345), childSeed(99, s), childSeed(-1.5, s)]);
  const list = ['a', 'b', 'c', 'd', 'e'];
  const nums = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
  const ws = [3, -1, 0.5, 2, 0, 7];
  const streams = SEEDS.map((seed) => {
    const r = new Rng(seed);
    const draws: unknown[] = [];
    for (let i = 0; i < 10000; i++) {
      switch (i % 7) {
        case 0: draws.push(r.next()); break;
        case 1: draws.push(r.int(17)); break;
        case 2: draws.push(r.range(-3, 9)); break;
        case 3: draws.push(r.chance(0.3)); break;
        case 4: draws.push(r.pick(list)); break;
        case 5: draws.push(r.shuffle(nums)); break;
        case 6: draws.push(r.weighted(ws, (x) => x - 1)); break;
      }
    }
    const children = [0, 1, 2].map((i) => {
      const c = new Rng(childSeed(seed, 'child' + i));
      return Array.from({ length: 1000 }, () => c.next());
    });
    return { draws, children };
  });
  const pr = new Rng(4242);
  const noise = SEEDS.map((seed) => {
    const out: number[] = [];
    for (let i = 0; i < 500; i++) out.push(valueNoise(seed, (pr.next() - 0.5) * 400, (pr.next() - 0.5) * 400));
    for (let i = 0; i < 50; i++) out.push(valueNoise(seed, i - 25, i * 0.5), valueNoise(seed, 1e10 + i * 0.25, -3e9 - i));
    return out;
  });
  return { hashes, streams, noise };
}

/** a raw (partial, possibly broken) settings object, as a saved file or the UI could hand over */
function rawSettings(i: number): unknown {
  if (i === 0) return null;
  if (i === 1) return {};
  if (i === 2) return defaultSettings();
  const r = new Rng(childSeed(777, 'settings' + i));
  const o: Record<string, unknown> = {};
  for (const d of SETTING_DEFS) {
    const min = d.min ?? 0, max = d.max ?? 1;
    switch (r.int(9)) {
      case 0: break;
      case 1: o[d.key] = min + r.next() * (max - min); break;
      case 2: o[d.key] = (r.next() - 0.5) * 4000; break;
      case 3: o[d.key] = r.chance(0.5); break;
      case 4: o[d.key] = 'x'; break;
      case 5: o[d.key] = null; break;
      case 6: o[d.key] = r.chance(0.5) ? NaN : -Infinity; break;
      case 7: o[d.key] = r.range(min - 5, max + 5); break;
      case 8: o[d.key] = min + r.int(Math.round((max - min) * 2) + 1) / 2; break;
    }
  }
  switch (r.int(4)) {
    case 0: break;
    case 1: o.items = null; break;
    case 2: o.items = 5; break;
    case 3: {
      const items: Record<string, unknown> = {};
      for (const d of ITEM_SETTING_DEFS) {
        switch (r.int(6)) {
          case 0: break;
          case 1: items[d.id] = 0; break;
          case 2: items[d.id] = 7; break;
          case 3: items[d.id] = {}; break;
          default: items[d.id] = {
            enabled: r.chance(0.2) ? 'yes' : r.chance(0.5),
            order: r.pick(['start', 'early', 'any', 'late', 'bogus']),
            home: r.pick(['any', 'overworld', 'dungeon', 'x']),
            cap: r.chance(0.2) ? '5' : (r.next() - 0.3) * 20000,
          };
        }
      }
      o.items = items;
    }
  }
  return o;
}

export function settingsDump(): unknown {
  const cases = [];
  for (let i = 0; i < 200; i++) {
    const input = rawSettings(i);
    const out = normalizeSettings(input as never);
    cases.push({ input, out, changes: countChanges(out), land: landScreens(out), spr: screensPerRegion(out) });
  }
  return { defaults: defaultSettings(), cases };
}

export function solveDump(w: World): unknown {
  const sol = solve(w.graph, w.items);
  const tools = Object.keys(w.items).sort().filter((id) => w.items[id].kind === 'tool');
  const last = sol.spheres[sol.spheres.length - 1];
  const target = last?.newLocs[0] ?? w.graph.start;
  const required = requiredFor(w.graph, w.items, target, tools);
  const locs = w.graph.locs;
  const blocked = new Set(locs.filter((_, i) => i % 97 === 50).map((l) => l.id));
  const skipChecks = new Set(w.graph.checks.filter((_, i) => i % 5 === 1).map((c) => c.id));
  const opt = solve(w.graph, w.items, { inv: [['sword', 1], ['key:d1', 2]], blocked, skipChecks, without: new Set(['bow']) });
  const from = solve(w.graph, w.items, { start: locs[Math.floor(locs.length / 2)]?.id });
  return { sol, target, required, opt, from };
}

export function viewDump(w: World): unknown {
  const ws = { ...w, solution: solve(w.graph, w.items) };
  const n = ws.solution.spheres.length;
  const ks = [-1, 0, 1, Math.floor(n / 2), n - 1, n + 3, 2.5];
  const hs = [10, 3, 18, 6, 17.99, 24, 0];
  return ks.flatMap((k, i) => [stateAt(ws, k), stateAt(ws, k, hs[i])]);
}

export function reqDump(w: World): unknown {
  const sol = solve(w.graph, w.items);
  const sp = sol.spheres[Math.floor(sol.spheres.length / 2)];
  const caps: Caps = { inv: new Map(Object.entries(sp?.inv ?? {})), renewable: new Set(sp?.renewable ?? []), anyTime: false };
  const reqs: Req[] = [
    ...w.graph.edges.map((e) => e.req), ...w.graph.checks.map((c) => c.req), ...w.graph.sources.map((s) => s.req),
    ...w.npcs.flatMap((n) => n.stages.map((s) => s.when)),
  ].slice(0, 3000);
  const evals = reqs.map((r, i) => [
    fmtReq(r, w.items), [...reqItems(r)], evalReq(r, caps, w.items), openNow(r, caps, w.items, 'day'), openNow(r, caps, w.items, 'night'),
    fmtReq(all(r, reqs[(i + 1) % reqs.length], NONE), w.items), fmtReq(any(r, reqs[(i + 3) % reqs.length]), w.items),
  ]);
  const made = [has('bombs', 3), has('x', 1), has('y'), use('arrows', 2), use('a'), at('night'), at('day'), all(), any(), any(NONE, has('a')), all(has('a')), any(has('a'), any(has('b'), has('c')))];
  const caps2 = Object.keys(w.items).sort().map((id) => capacity(w.items, caps.inv, id));
  return { evals, made, made2: made.map((r) => fmtReq(r, w.items)), caps: caps2 };
}
