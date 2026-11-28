// TS side of the parity harness: runs the reference engine over a tier's cases and writes, per case
// and checkpoint, the SHA-256 of its canonical encoding (and with --keep, the encoding itself).
//   node parity/out/dump.cjs <tier> [--only gen|bake] [--case <id-prefix>] [--keep] [--deep]
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync, appendFileSync } from 'node:fs';
import { canon } from './canon';
import type { Cases } from './cases';
import { setTraceSink } from '../../demo/src/core/trace';
import { generateWorld } from '../../demo/src/gen/index';
import { useSmallDefaults } from '../../demo/src/core/settings';
import { bakeAtlas } from '../../demo/src/render/bake/index';

const args = process.argv.slice(2);
const tierName = args[0] ?? 'quick';
const flag = (k: string) => { const i = args.indexOf(k); return i < 0 ? null : args[i + 1] ?? ''; };
const keep = args.includes('--keep');
// the per-pass stack dumps are big and only needed to find where a difference starts
const deep = args.includes('--deep');
const shallow = (stage: string) => /^(attempt|blueprint|features|settled|tiles|solution|world)$/.test(stage);
const only = flag('--only');
const prefix = flag('--case') ?? '';
const cases: Cases = JSON.parse(readFileSync(`parity/cases/${tierName}.json`, 'utf8'));
const dir = `parity/out/ts/${tierName}`;
mkdirSync(dir, { recursive: true });
const manifest = `${dir}/manifest.jsonl`;
writeFileSync(manifest, '');

/** big typed arrays, kept as raw files next to the dumps with --keep */
function big(sha: string, bytes: Uint8Array) {
  if (!keep) return;
  mkdirSync(`${dir}/big`, { recursive: true });
  writeFileSync(`${dir}/big/${sha}.bin`, bytes);
}

function emit(caseId: string, stage: string, text: string) {
  const sha = createHash('sha256').update(text).digest('hex');
  appendFileSync(manifest, JSON.stringify({ case: caseId, stage, sha, bytes: text.length }) + '\n');
  if (keep) {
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
    try { text = canon(world ?? { error }, big); } catch (e) { throw new Error(`${c.id} world: ${(e as Error).message}`); }
    emit(c.id, 'world', text);
  }
}

function runBake() {
  for (const scale of cases.bake) {
    if (!`bake/${scale}`.startsWith(prefix)) continue;
    emit(`bake/${scale}`, 'sheet', canon(bakeAtlas(scale), big));
  }
}

if (!only || only === 'gen') runGen();
if (!only || only === 'bake') runBake();
console.log(`dumped ${tierName} -> ${manifest}`);
