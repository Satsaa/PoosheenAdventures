// Parity gate: dumps the TS reference and the Rust engine over a tier and compares them.
//   node parity/run.mjs [tier=quick] [--only gen|bake|core|content|render] [--case <prefix>] [--ts-only] [--rs-only] [--keep | --keep-worlds]
//   node parity/run.mjs --only gl [parity/gl.mjs options]   the GL gate (parity/gl.mjs; see parity/README.md)
//   node parity/run.mjs [tier] --only ui [--case <prefix>] [--no-build] [--steps <regexp>]   the page gate (parity/ts/ui-check.mjs): stages ui.<step>
// Run from the repo root. Writes parity/out/{ts,rs}/<tier>/manifest.jsonl; on a difference, rerun
// with --case <id> --keep and `node parity/compare.mjs <tier> <case> <stage>` to see where.
import { build } from '../demo/node_modules/esbuild/lib/main.js';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, mkdirSync } from 'node:fs';

const args = process.argv.slice(2);
const tier = args.find((a) => !a.startsWith('--') && !/^\d/.test(a) && args[args.indexOf(a) - 1] !== '--only' && args[args.indexOf(a) - 1] !== '--case' && args[args.indexOf(a) - 1] !== '--views' && args[args.indexOf(a) - 1] !== '--max' && args[args.indexOf(a) - 1] !== '--steps') ?? 'quick';
const pass = args.filter((a) => a !== tier);
mkdirSync('parity/out', { recursive: true });
const bundle = async (entry, out) => build({ entryPoints: [entry], loader: { '.bmp': 'binary' }, bundle: true, platform: 'node', outfile: out, logLevel: 'warning' });

if (!existsSync(`parity/cases/${tier}.json`)) {
  await bundle('parity/ts/cases.ts', 'parity/out/cases.cjs');
  execFileSync('node', ['parity/out/cases.cjs'], { stdio: 'inherit' });
}
// one shader source for both engines: the Rust copies must be what the TS renderer uses
await bundle('parity/ts/shaders.ts', 'parity/out/shaders.cjs');
execFileSync('node', ['parity/out/shaders.cjs', '--check'], { stdio: 'inherit' });
if (args[args.indexOf('--only') + 1] === 'gl' && args.includes('--only')) {
  const rest = args.filter((a, i) => !(a === '--only' || args[i - 1] === '--only') && a !== tier);
  try { execFileSync('node', ['parity/gl.mjs', ...rest], { stdio: 'inherit' }); } catch { process.exit(1); }
  process.exit(0);
}
if (args[args.indexOf('--only') + 1] === 'ui' && args.includes('--only')) {
  const rest = args.filter((a, i) => !(a === '--only' || args[i - 1] === '--only') && a !== tier);
  try { execFileSync('node', ['parity/ts/ui-check.mjs', tier, ...rest], { stdio: 'inherit' }); } catch { process.exit(1); }
  process.exit(0);
}
if (!args.includes('--rs-only')) {
  await bundle('parity/ts/dump.ts', 'parity/out/dump.cjs');
  execFileSync('node', ['--stack-size=8000', 'parity/out/dump.cjs', tier, ...pass], { stdio: 'inherit' });
}
if (!args.includes('--ts-only')) {
  execFileSync('cargo', ['run', '-q', '--release', '--manifest-path', 'rust/Cargo.toml', '-p', 'cli', '--', 'dump', tier, ...pass], { stdio: 'inherit' });
}
if (args.includes('--ts-only')) process.exit(0); // (nothing to compare against)
const read = (side) => {
  const f = `parity/out/${side}/${tier}/manifest.jsonl`;
  const m = new Map();
  if (existsSync(f)) for (const l of readFileSync(f, 'utf8').split('\n')) if (l) { const r = JSON.parse(l); m.set(`${r.case} ${r.stage}`, r.sha); }
  return m;
};
const ts = read('ts'), rs = read('rs');
let same = 0, diff = 0, missing = 0;
const byStage = new Map();
for (const [k, sha] of ts) {
  const base = k.split(' ')[1].replace(/#\d+$/, '');
  const stage = base.startsWith('render.') ? base : base.replace(/\.(over|under|sky)\w*$/, '');
  const s = byStage.get(stage) ?? { same: 0, diff: 0, missing: 0, first: null };
  byStage.set(stage, s);
  if (!rs.has(k)) { missing++; s.missing++; s.first ??= k + ' (missing)'; }
  else if (rs.get(k) === sha) { same++; s.same++; }
  else { diff++; s.diff++; s.first ??= k; }
}
for (const [stage, s] of byStage) console.log(`${s.diff || s.missing ? 'FAIL' : ' ok '} ${stage.padEnd(22)} same ${s.same}  diff ${s.diff}  missing ${s.missing}${s.first ? '  first: ' + s.first : ''}`);
console.log(`parity ${tier}: ${same} same, ${diff} different, ${missing} missing on the Rust side`);
process.exit(diff || missing ? 1 : 0);
