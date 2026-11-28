// TS side of the parity harness: runs the reference engine over a tier's cases and writes, per case
// and checkpoint, the SHA-256 of its canonical encoding (and with --keep, the encoding itself).
//   node parity/out/dump.cjs <tier> [--only gen|bake|core|content|shape|render] [--case <id-prefix>] [--keep | --keep-worlds] [--deep]
// --keep-worlds keeps only each case's world.json (and its big arrays): what golden-in stages read.
// core: the core.* stages (parity/ts/core.ts) and the golden-in gen.* stages (parity/ts/gen.ts); per gen case they take the world generated in this
// run, or with --only core the one a kept earlier run left in parity/out/ts/<tier>/<case>/world.json.
// bake: the atlas (`sheet`, case bake/<scale>) and the bake.* stages (parity/ts/bake.ts).
// content: the content stage (parity/ts/content.ts), every registry and lookup; one case, `content`.
// render: the render.* stages (parity/ts/render.ts): two global cases, then per gen case (world generated in this run,
// or with --only render a kept one) and dimension, on the sheet baked at scale 1.
// shape: the shape stages (parity/ts/shape.ts): shape.global (one case, `shape`), and per gen case the terrain
// model and tile checker over every dimension, on the world generated in this run or, with --only shape, the one
// a kept earlier run left (as for core).
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync, appendFileSync } from 'node:fs';
import { canon } from './canon';
import type { Cases } from './cases';
import { setTraceSink } from '../../demo/src/core/trace';
import { generateWorld } from '../../demo/src/gen/index';
import { useSmallDefaults } from '../../demo/src/core/settings';
import { bakeAtlas } from '../../demo/src/render/bake/index';
import type { World } from '../../demo/src/core/types';
import { reqDump, rngDump, settingsDump, solveDump, viewDump } from './core';
import { lintsDump } from './gen';
import { contentDump } from './content';
import { graphicsDump, renderSheet, renderWorld, sunDump } from './render';
import { WALL_SCALES, charsDump, spritesDump, wallsDump } from './bake';
import { loadWorld, shapeDump, shapeGlobal } from './shape';

const args = process.argv.slice(2);
const tierName = args[0] ?? 'quick';
const flag = (k: string) => { const i = args.indexOf(k); return i < 0 ? null : args[i + 1] ?? ''; };
const keep = args.includes('--keep');
const keepWorlds = args.includes('--keep-worlds');
// the per-pass stack dumps are big and only needed to find where a difference starts
const deep = args.includes('--deep');
const shallow = (stage: string) => /^(attempt|blueprint|features|settled|tiles|solution|world)$/.test(stage);
const only = flag('--only');
const core = !only || only === 'core';
const render = !only || only === 'render';
const shape = !only || only === 'shape';
const prefix = flag('--case') ?? '';
const cases: Cases = JSON.parse(readFileSync(`parity/cases/${tierName}.json`, 'utf8'));
const dir = `parity/out/ts/${tierName}`;
mkdirSync(dir, { recursive: true });
const manifest = `${dir}/manifest.jsonl`;
writeFileSync(manifest, '');

/** big typed arrays, kept as raw files next to the dumps with --keep */
function big(sha: string, bytes: Uint8Array) {
  if (!keep) return;
  bigAlways(sha, bytes);
}
function bigAlways(sha: string, bytes: Uint8Array) {
  mkdirSync(`${dir}/big`, { recursive: true });
  writeFileSync(`${dir}/big/${sha}.bin`, bytes);
}

function emit(caseId: string, stage: string, text: string, keepIt = keep) {
  const sha = createHash('sha256').update(text).digest('hex');
  appendFileSync(manifest, JSON.stringify({ case: caseId, stage, sha, bytes: text.length }) + '\n');
  if (keepIt) {
    const f = `${dir}/${caseId}/${stage}.json`;
    mkdirSync(f.slice(0, f.lastIndexOf('/')), { recursive: true });
    writeFileSync(f, text);
  }
}

function runGen() {
  // cases with the small defaults go last: switching them is global and cannot be undone
  const ordered = [...cases.gen.filter((c) => !c.small), ...cases.gen.filter((c) => c.small)];
  let small = false;
  for (const c of ordered) {
    if (!c.id.startsWith(prefix)) continue;
    if (c.small && !small) { useSmallDefaults(); small = true; }
    const seen = new Map<string, number>();
    setTraceSink((stage, data) => {
      if (!deep && !shallow(stage)) return;
      const k = seen.get(stage) ?? 0;
      seen.set(stage, k + 1);
      let text: string;
      try { text = canon(data, big); } catch (e) { throw new Error(`${c.id} ${stage}: ${(e as Error).message}`); }
      emit(c.id, k ? `${stage}#${k}` : stage, text);
    });
    let world: ReturnType<typeof generateWorld> | null = null, error: string | null = null;
    try { world = generateWorld(c.seed, c.settings); } catch (e) { error = String((e as Error).message ?? e); }
    setTraceSink(null);
    if (world) world.stats.ms = 0; // (wall-clock time, not part of the result)
    let text: string;
    try { text = canon(world ?? { error }, keepWorlds ? bigAlways : big); } catch (e) { throw new Error(`${c.id} world: ${(e as Error).message}`); }
    emit(c.id, 'world', text, keep || keepWorlds);
    if (core && world) runCoreCase(c.id, world);
    if (render && world) runRenderCase(c.id, world);
    if (shape && world) shapeDump(world, (stage, v) => emit(c.id, stage, canon(v, big)));
  }
}

function runCoreCase(id: string, world: World) {
  emit(id, 'core.solve', canon(solveDump(world), big));
  emit(id, 'core.view', canon(viewDump(world), big));
  emit(id, 'core.req', canon(reqDump(world), big));
  emit(id, 'gen.lints', canon(lintsDump(world), big));
}

/** the core stages that do not need a world; `small`: after useSmallDefaults */
function runCoreGlobal(small: boolean) {
  if (!small && 'core/rng'.startsWith(prefix)) emit('core/rng', 'core.rng', canon(rngDump(), big));
  const id = small ? 'core/settings/small' : 'core/settings/shipped';
  if (id.startsWith(prefix)) emit(id, 'core.settings', canon(settingsDump(), big));
}

/** shape stages per gen case, on the worlds a kept earlier run left */
function runShapeKept() {
  for (const c of cases.gen) {
    if (!c.id.startsWith(prefix)) continue;
    const f = `${dir}/${c.id}/world.json`;
    if (!existsSync(f)) continue;
    const world = loadWorld(f, `${dir}/big`);
    if ('error' in world) continue;
    shapeDump(world, (stage, v) => emit(c.id, stage, canon(v, big)));
  }
}

/** core stages per gen case, on the worlds a kept earlier run left */
function runCoreKept() {
  for (const c of cases.gen) {
    if (!c.id.startsWith(prefix)) continue;
    const f = `${dir}/${c.id}/world.json`;
    if (!existsSync(f)) continue;
    const world = JSON.parse(readFileSync(f, 'utf8'));
    if (world.error !== undefined) continue;
    runCoreCase(c.id, world);
  }
}

function runRenderCase(id: string, world: World) {
  renderWorld(world, renderSheet(), (stage, v) => emit(id, stage, canon(v, big)));
}

/** render stages per gen case, on the worlds a kept earlier run left */
function runRenderKept() {
  for (const c of cases.gen) {
    if (!c.id.startsWith(prefix)) continue;
    const f = `${dir}/${c.id}/world.json`;
    if (!existsSync(f)) continue;
    const world = loadWorld(f, `${dir}/big`);
    if ('error' in world) continue;
    runRenderCase(c.id, world);
  }
}

function runBake() {
  for (const scale of cases.bake) {
    if (!`bake/${scale}`.startsWith(prefix)) continue;
    emit(`bake/${scale}`, 'sheet', canon(bakeAtlas(scale), big));
  }
  spritesDump(prefix, (id, v) => emit(id, 'bake.sprites', canon(v, big)));
  for (const scale of cases.bake) if (`chars/${scale}`.startsWith(prefix)) emit(`chars/${scale}`, 'bake.chars', canon(charsDump(scale), big));
  // bake.walls: on the worlds a kept earlier run left (--keep-worlds)
  for (const c of cases.gen) {
    if (!c.id.startsWith(prefix)) continue;
    const f = `${dir}/${c.id}/world.json`;
    if (!existsSync(f)) continue;
    const world = loadWorld(f, `${dir}/big`);
    if ('error' in world) continue;
    for (const scale of WALL_SCALES) wallsDump(world, scale, (dimId, v) => emit(`${c.id}/${dimId}/s${scale}`, 'bake.walls', canon(v, big)));
  }
}

if (core) runCoreGlobal(false);
if ((!only || only === 'content') && 'content'.startsWith(prefix)) emit('content', 'content', canon(contentDump(), big));
if (render && 'render/graphics'.startsWith(prefix)) emit('render/graphics', 'render.graphics', canon(graphicsDump(), big));
if (render && 'render/sun'.startsWith(prefix)) emit('render/sun', 'render.lights', canon(sunDump(), big));
if (shape && 'shape'.startsWith(prefix)) emit('shape', 'shape.global', canon(shapeGlobal(), big));
if (!only || only === 'gen') runGen();
else if (core) runCoreKept();
else if (shape) runShapeKept();
else if (render) runRenderKept();
if (core) { useSmallDefaults(); runCoreGlobal(true); }
if (!only || only === 'bake') runBake();
console.log(`dumped ${tierName} -> ${manifest}`);
