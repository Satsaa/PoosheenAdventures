// Writes every shader of the TS renderer, as the renderer uses it, to rust/crates/gl/shaders/, and
// its numeric constants to consts.txt. The Rust renderer include_str!s these: one source for both.
//   node parity/out/shaders.cjs [--check]   (--check fails if the files are out of date)
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import * as S from '../../demo/src/render/lit/shaders';

const dir = 'rust/crates/gl/shaders';
const check = process.argv.includes('--check');
mkdirSync(dir, { recursive: true });
let stale = 0;
const put = (f: string, text: string) => {
  const p = `${dir}/${f}`;
  if (check) { if (!existsSync(p) || readFileSync(p, 'utf8') !== text) { console.error(`stale: ${p}`); stale++; } }
  else writeFileSync(p, text);
};
const consts: string[] = [];
for (const [k, v] of Object.entries(S).sort(([a], [b]) => (a < b ? -1 : 1))) {
  if (typeof v === 'string') put(`${k}.glsl`, v);
  else if (typeof v === 'number') consts.push(`${k} ${v}`);
}
put('consts.txt', consts.join('\n') + '\n');
if (stale) process.exit(1);
console.log(check ? 'shaders up to date' : `shaders written to ${dir}`);
