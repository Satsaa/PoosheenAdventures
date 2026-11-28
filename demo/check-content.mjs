// Keeps every kind of thing in the world defined in one place: outside src/content/, no code matches on
// a ground (T.*) or prop (D.*) id. Fails (exit 1, file:line) on
//   - `case T.` / `case D.`                                   (a switch over ids)
//   - one expression comparing the same value with 2+ ids     (g === T.WATER || g === T.DEEP)
//   - a list of 2+ ids of one kind                            ([D.TUFT, D.FLOWER], new Set([T.WALL, ...]))
//   - a table keyed by id                                     ([T.GRASS]: ...)
// A single comparison (dim.ground[i] === T.VOID) and assigning an id (dim.ground[i] = T.PATH) are fine.
// Property questions go to the registries (tile(g).liquid, prop(d)?.solid); a question that is really
// about one id gets a named predicate in src/content/.
//   node check-content.mjs
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const root = new URL('./src/', import.meta.url).pathname;
const files = [];
const walk = (d) => {
  for (const f of readdirSync(d)) {
    const p = join(d, f);
    if (statSync(p).isDirectory()) { if (relative(root, p) !== 'content') walk(p); }
    else if (/\.tsx?$/.test(f)) files.push(p);
  }
};
walk(root);

const ID = String.raw`(?:T|D)\.[A-Z_]+`;
// an operand: a name with member accesses, indexes and calls (dim.ground[i - 1], gAt(x, y + 1), g)
const OPND = String.raw`[\w$.]+(?:\([^()]*\)|\[[^\]]*\])*`;
const leftCmp = new RegExp(String.raw`(${OPND})\s*[!=]==?\s*${ID}\b`, 'g');
const rightCmp = new RegExp(String.raw`\b${ID}\s*[!=]==?\s*(${OPND})`, 'g');
const caseRe = new RegExp(String.raw`\bcase\s+${ID}\b`);
const listRe = new RegExp(String.raw`\[\s*(T|D)\.[A-Z_]+\s*,\s*\1\.[A-Z_]+`);
const keyRe = new RegExp(String.raw`^\s*\[${ID}\]\s*:`);

const problems = [];
for (const f of files) {
  const raw = readFileSync(f, 'utf8').split('\n');
  // drop comments (line comments, and lines inside or opening a block comment)
  let inBlock = false;
  const lines = raw.map((l) => {
    if (inBlock) { if (l.includes('*/')) { inBlock = false; return l.slice(l.indexOf('*/') + 2); } return ''; }
    if (/^\s*\/\*/.test(l) && !l.includes('*/')) { inBlock = true; return ''; }
    return l.replace(/\/\*.*?\*\//g, '').replace(/(^|[^:'"`])\/\/.*$/, '$1');
  });
  // logical lines: a line continues when it ends with, or the next starts with, && || ? :
  for (let i = 0; i < lines.length; i++) {
    let text = lines[i], end = i;
    while (end + 1 < lines.length && (/(&&|\|\||\?|\()\s*$/.test(lines[end]) || /^\s*(&&|\|\||\?|:)/.test(lines[end + 1]))) text += ' ' + lines[++end];
    const at = `${relative(join(root, '..'), f)}:${i + 1}`;
    if (caseRe.test(text)) problems.push(`${at}: switch case on an id: ${text.trim()}`);
    if (listRe.test(text)) problems.push(`${at}: a list of ids: ${text.trim()}`);
    if (keyRe.test(text)) problems.push(`${at}: a table keyed by id: ${text.trim()}`);
    const seen = new Map();
    for (const re of [leftCmp, rightCmp]) for (const m of text.matchAll(re)) {
      const k = m[1].replace(/\s+/g, '');
      seen.set(k, (seen.get(k) ?? 0) + 1);
    }
    for (const [k, n] of seen) if (n >= 2) problems.push(`${at}: ${k} compared with ${n} ids: ${text.trim()}`);
    i = end;
  }
}
if (problems.length) {
  console.log(problems.join('\n'));
  console.log(`CONTENT ${problems.length} id matches outside src/content/: ask the registries (src/content/) instead`);
  process.exit(1);
}
console.log(`CONTENT ok (${files.length} files outside src/content/)`);
