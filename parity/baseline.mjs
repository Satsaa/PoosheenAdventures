// TS against itself, for refactors of the reference engine (phase 0.5): the TS dumps after a change
// must equal the TS dumps before it.
//   node parity/baseline.mjs save <tier>    (dump the current TS and keep it as the baseline)
//   node parity/baseline.mjs check <tier>   (dump again and compare with the baseline)
import { execFileSync } from 'node:child_process';
import { copyFileSync, readFileSync, existsSync } from 'node:fs';

const [cmd, tier = 'quick', ...rest] = process.argv.slice(2);
execFileSync('node', ['parity/run.mjs', tier, '--ts-only', ...rest], { stdio: 'inherit' });
const cur = `parity/out/ts/${tier}/manifest.jsonl`, base = `parity/out/baseline-${tier}.jsonl`;
if (cmd === 'save') { copyFileSync(cur, base); console.log(`baseline saved: ${base}`); process.exit(0); }
if (!existsSync(base)) { console.error(`no baseline: run save first`); process.exit(2); }
const read = (f) => new Map(readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => { const r = JSON.parse(l); return [`${r.case} ${r.stage}`, r.sha]; }));
const a = read(base), b = read(cur);
let diff = 0;
for (const [k, sha] of a) if (b.get(k) !== sha) { if (diff++ < 20) console.log(`DIFF ${k}${b.has(k) ? '' : ' (missing)'}`); }
for (const k of b.keys()) if (!a.has(k)) { if (diff++ < 20) console.log(`NEW  ${k}`); }
console.log(diff ? `${diff} differences from the baseline` : `identical to the baseline (${a.size} checkpoints)`);
process.exit(diff ? 1 : 0);
