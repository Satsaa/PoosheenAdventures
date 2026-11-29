// Determinism check: the same seed and settings give the same bytes natively, on any number of
// threads, run after run, and in wasm.
//   node parity/determinism.mjs [tier=quick] [--scales 1,2] [--no-build]
// Run from the repo root. The cases are the gen cases of parity/cases/<tier>.json (quick: 6 default,
// 3 small, 3 random settings) and the atlas baked at each of --scales. Each world and atlas is hashed
// as the parity dump hashes a stage (rust/crates/determinism):
//   native: `cli hashes` (release) twice on all threads, then with POOSHEEN_THREADS=1 and 2;
//   wasm:   the determinism crate for wasm32-unknown-unknown (profile release-wasm, as the page),
//           through wasm-bindgen --target nodejs, in this node.
// Every run must give every hash of the first. Exits 1 on any difference.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const tier = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--scales') ?? 'quick';
const scales = opt('--scales', '1,2').split(',').map(Number);
const build = !args.includes('--no-build');
const OUT = 'parity/out/determinism';
mkdirSync(OUT, { recursive: true });

const gen = JSON.parse(readFileSync(`parity/cases/${tier}.json`, 'utf8')).gen;
const casesFile = resolve(OUT, `${tier}.json`);
const casesText = JSON.stringify({ gen, bake: scales });
writeFileSync(casesFile, casesText);
console.log(`${gen.length} worlds (${gen.filter((c) => c.small).length} small), atlas at scales ${scales.join(', ')}`);

const run = (cmd, a, env = {}) => execFileSync(cmd, a, { cwd: 'rust', stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, ...env }, maxBuffer: 1 << 26 }).toString();
const timed = (name, f) => {
  const t0 = Date.now();
  const out = f();
  console.log(`  ${name}: ${((Date.now() - t0) / 1000).toFixed(1)}s`);
  writeFileSync(`${OUT}/${tier}.${name}.txt`, out);
  return out;
};

if (build) {
  run('cargo', ['build', '-q', '--release', '-p', 'cli']);
  run('cargo', ['build', '-q', '-p', 'determinism', '--target', 'wasm32-unknown-unknown', '--profile', 'release-wasm']);
  run('wasm-bindgen', ['--target', 'nodejs', '--no-typescript', '--out-dir', 'target/determinism-pkg', 'target/wasm32-unknown-unknown/release-wasm/determinism.wasm']);
}
const cli = (env) => () => run('target/release/cli', ['hashes', casesFile], env);
const runs = [
  ['native', cli({})],
  ['native-again', cli({})],
  ['native-1-thread', cli({ POOSHEEN_THREADS: '1' })],
  ['native-2-threads', cli({ POOSHEEN_THREADS: '2' })],
  ['wasm', () => createRequire(import.meta.url)(resolve('rust/target/determinism-pkg/determinism.js')).determinism_hashes(casesText)],
];
const results = runs.map(([name, f]) => [name, timed(name, f)]);

const parse = (text) => new Map(text.trim().split('\n').map((l) => { const [id, stage, sha] = l.split('\t'); return [`${id} ${stage}`, sha]; }));
const [first, ...rest] = results.map(([name, text]) => [name, parse(text)]);
let bad = 0;
for (const [name, m] of rest) {
  const diff = [...first[1]].filter(([k, sha]) => m.get(k) !== sha).map(([k]) => k);
  const extra = [...m.keys()].filter((k) => !first[1].has(k));
  if (diff.length || extra.length) {
    bad++;
    console.log(`FAIL ${name} differs from ${first[0]}: ${[...diff, ...extra.map((k) => k + ' (extra)')].join(', ')}`);
  } else console.log(` ok  ${name} = ${first[0]} (${m.size} hashes)`);
}
console.log(bad ? `determinism ${tier}: ${bad} of ${rest.length} runs differ` : `determinism ${tier}: native, every thread count and wasm give the same ${first[1].size} hashes`);
process.exit(bad ? 1 : 0);
