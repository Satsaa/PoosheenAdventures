// The parity matrix: the same cases for both engines, written to parity/cases/<tier>.json. Settings are
// written out in full (normalised), so the Rust side never has to reproduce how they were chosen.
import { writeFileSync, mkdirSync } from 'node:fs';
import { Rng } from '../../demo/src/core/rng';
import { ITEM_SETTING_DEFS, SETTING_DEFS, defaultSettings, normalizeSettings, useSmallDefaults, type GenSettings } from '../../demo/src/core/settings';

export interface GenCase { id: string; seed: string; small: boolean; settings: GenSettings }
export interface Cases { tier: string; gen: GenCase[]; bake: number[] }

/** random settings, drawn the way test-settings draws them */
function randomSettings(rng: Rng): GenSettings {
  const s = defaultSettings() as GenSettings & Record<string, number | boolean>;
  for (const d of SETTING_DEFS) {
    if (!rng.chance(0.6)) continue;
    if (d.type === 'bool') s[d.key] = rng.chance(0.5);
    else s[d.key] = d.type === 'int' ? rng.range(d.min!, d.max!) : d.min! + rng.next() * (d.max! - d.min!);
  }
  for (const d of ITEM_SETTING_DEFS) {
    const it = (s.items as Record<string, Record<string, unknown>>)[d.id];
    if (it && rng.chance(0.3)) it.enabled = rng.chance(0.7);
  }
  return normalizeSettings(s);
}

function tier(name: string, nDefault: number, nSmall: number, nRandom: number): Cases {
  const gen: GenCase[] = [];
  for (let i = 0; i < nDefault; i++) gen.push({ id: `default/seed${i}`, seed: 'seed' + i, small: false, settings: normalizeSettings(defaultSettings()) });
  const rng = new Rng(12345);
  const random = Array.from({ length: nRandom }, () => randomSettings(rng));
  useSmallDefaults();
  for (let i = 0; i < nSmall; i++) gen.push({ id: `small/seed${i}`, seed: 'small' + i, small: true, settings: normalizeSettings(defaultSettings()) });
  random.forEach((s, i) => gen.push({ id: `random/${i}`, seed: 'rnd' + i, small: false, settings: s }));
  return { tier: name, gen, bake: [1, 2, 4, 8] };
}

mkdirSync('parity/cases', { recursive: true });
for (const [name, a, b, c] of [['quick', 6, 3, 3], ['std', 40, 20, 40], ['full', 300, 100, 300]] as const) {
  writeFileSync(`parity/cases/${name}.json`, JSON.stringify(tier(name, a, b, c)));
}
console.log('cases written');
