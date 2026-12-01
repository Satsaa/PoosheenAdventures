import { generateWorld } from './gen/index';
import { T, D } from './core/types';
import { tile } from './content';
import { useSmallDefaults } from './core/settings';
import { Rng } from './core/rng';
import { chasmLayout } from './gen/flowers';

// Exercise both a cavern surrounded by dry floor and a dungeon room with two distinct banks.
for (const continuousShore of [false, true]) {
  const width = 16, height = 12;
  const approaches = [2 * width + 1, 3 * width + 1];
  const free = Array.from({ length: width * height }, (_, i) => !approaches.includes(i));
  const plan = chasmLayout(width, height, continuousShore, free, new Rng(91));
  if (!plan) throw new Error('Expected the spacious flower chamber to fit');
  if (approaches.some(i => plan.cells[i] !== 0 || plan.flowers.includes(i))) throw new Error('Flower chamber covered a door approach');
  const islands = new Set(plan.cells.filter(id => id >= plan.banks));
  const sizes = new Set<number>();
  let nonrectangular = 0;
  for (const id of islands) {
    const cells = plan.cells.flatMap((v, i) => v === id ? [i] : []);
    const xs = cells.map(i => i % width), ys = cells.map(i => Math.floor(i / width));
    const box = (Math.max(...xs) - Math.min(...xs) + 1) * (Math.max(...ys) - Math.min(...ys) + 1);
    sizes.add(cells.length);
    if (box > cells.length) nonrectangular++;
  }
  for (let bank = 0; bank < plan.banks; bank++) {
    if (plan.cells.filter(id => id === bank).length <= Math.max(...sizes)) throw new Error('Expected broad wall shelves');
  }
  if (islands.size < 3 || sizes.size < 2 || nonrectangular < 2) throw new Error('Expected varied floating island silhouettes');
  if (continuousShore) {
    const opening = plan.cells.flatMap((id, i) => id !== 0 ? [[i % width, Math.floor(i / width)]] : []);
    const xs = opening.map(p => p[0]), ys = opening.map(p => p[1]);
    const [west, east, north, south] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const cavityW = east - west + 1, cavityH = south - north + 1;
    const narrowSides = [west, east].every(x => xs.filter(v => v === x).length <= Math.ceil(cavityH / 2));
    const narrowEnds = [north, south].every(y => ys.filter(v => v === y).length <= Math.ceil(cavityW / 2));
    if (opening.length * 100 > 84 * cavityW * cavityH || !narrowSides || !narrowEnds) throw new Error('Cavern outline lost its inlets');
  }
}
useSmallDefaults();
const N = Number(process.argv[2] ?? 200); let bad = 0; const why = new Map<string, number>();
for (let i = 0; i < N; i++) {
  const w = generateWorld('dng' + i, JSON.parse(process.argv[3] ?? '{}'));
  if (!w.ok) { bad++; for (const l of w.lints.filter((x) => !x.ok)) { const k = l.id + ': ' + l.detail.split(';')[0].replace(/[a-z]+\d+[\w.]*/g, '#').slice(0, 110); why.set(k, (why.get(k) ?? 0) + 1); } }
  for (const d of w.dims) {
    if (d.kind !== 'interior' || !d.regions.some(r => r.biome === 'dungeon') || !d.objects.some(o => o.id.startsWith('s.ledge.'))) continue;
    const crest = d.elev.reduce((highest, e, j) => d.ground[j] === T.FLOOR ? Math.max(highest, e + 1) : highest, -Infinity);
    const seam = d.elev.findIndex((e, j) => d.ground[j] === T.WALL && e !== crest);
    if (seam >= 0) throw new Error(`Extra masonry tier in dng${i} ${d.id} at ${seam % d.w},${Math.floor(seam / d.w)}`);
  }
  if (i === Number(process.argv[4] ?? -1)) {
    const d = w.dims.find((x) => x.kind === 'interior' && x.zoneLoc.length > 4)!;
    const ch = (t: number) => { const o = d.objects.find((q) => q.y * d.w + q.x === t);
      if (o) return o.kind === 'gate' ? (o.gate === 'open' ? '_' : 'G') : o.kind === 'chest' ? 'C' : o.kind === 'enemy' ? 'e' : o.kind === 'boss' ? 'B' : o.kind === 'entrance' ? 'X' : 'o';
      if (tile(d.ground[t]).water === 'shallow') return '~'; if (d.ground[t] === T.VOID) return d.region[t] >= 0 ? ':' : ' ';
      if (d.solid[t]) return d.deco[t] === D.PILLAR ? 'i' : '#'; return '.'; };
    console.log(d.name, d.w + 'x' + d.h);
    for (let y = 0; y < d.h; y++) console.log(Array.from({ length: d.w }, (_, x) => ch(y * d.w + x)).join(''));
  }
}
console.log([...why].sort((a, b) => b[1] - a[1]).slice(0, 8).map(([k, v]) => v + 'x ' + k).join('\n'));
console.log('DUNGEONS', JSON.stringify({ N, bad }));
if (bad > N * 0.02) process.exitCode = 1;
