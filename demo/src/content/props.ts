// THE PROP REGISTRY. One entry per prop (the D.* ids of a dimension's deco array): what it is to the
// rules (solid, tall, where it belongs, what it needs), its model and looks, whether it is a flat
// decal or stands up, how it shows in the overview and the lights it carries. Code asks
// `prop(d)?.<property>`; it never compares a prop against a list of ids.
import type { DimKind } from '../core/types';
import type { NeedId } from '../core/tileset';
import { D } from './ids';
import { tile } from './tiles';

type RGB = [number, number, number];

/** colours of crystal light (and of crystals in the overview), by variant */
export const CRYSTAL_LIGHT: RGB[] = [[0.3, 0.85, 1.0], [0.95, 0.35, 1.0]];

/** A point light a prop carries, at (x + at[0], y + at[1], ground + at[2]). */
export interface PropLight {
  at: [number, number, number];
  r: number;
  /** a fixed colour, or (colors) the colour of the prop's variant scaled by k */
  c?: RGB;
  colors?: RGB[];
  k?: number;
  pulse: number;
  /** only lit underground (underworld, interiors) */
  under?: boolean;
}

export interface PropDef {
  id: number;
  name: string;
  /** blocks the way */
  solid: boolean;
  /** stands well above its tile */
  tall?: boolean;
  on: DimKind[];
  needs: NeedId[];
  /** what it becomes where a need is not met (default: it is removed) */
  instead?: Partial<Record<NeedId, number>>;
  /** its model (render/bake/models.ts DECO_MODELS) and how many variants are baked */
  model?: string;
  variants?: number;
  /** extra looks: `d:<id>:snow` on snowy ground, `d:<id>:glow` underground (n variants, bake salt) */
  snow?: { n: number; salt: number };
  glow?: { n: number; salt: number };
  /** flat on the ground, baked into the terrain chunks (standing props are drawn one by one) */
  decal?: boolean;
  /** a building piece: drawn from the building's own modular pieces, lit windows */
  building?: boolean;
  /** how far it pokes above its tile in the far-zoom overview (tiles) */
  pokes?: number;
  /** how many tiles across it stands in the far-zoom overview, where it is wider than its tile (a
  castle tower's drum): drawn there as an upright column of that width, `pokes` tall */
  spans?: number;
  /** its colour in the overview where it is not taken from its sprite */
  overviewColor?: RGB;
  /** what it emits in the overview: a fixed colour, or (crystal) its light's colour */
  emit?: { rgb?: RGB; crystal?: boolean; under?: boolean };
  light?: PropLight;
  /** sparkles (render/particles.ts) */
  glints?: boolean;
  /** trees: fireflies and falling leaves around it */
  forest?: boolean;
}

const ANY: DimKind[] = ['overworld', 'underworld', 'sky', 'interior'];
type Def = Omit<PropDef, 'id'>;
const tree = (name: string, extra: Partial<Def>): Def => ({ name, solid: true, tall: true, on: ['overworld'], needs: ['level', 'view'], instead: { view: D.ROCK }, ...extra });

/** Every prop by id (D.NONE, nothing, has no entry). */
export const PROPS: Record<number, PropDef> = {};
const DEFS: Record<number, Def> = {
  [D.TREE]: tree('Tree', { model: 'tree', variants: 5, pokes: 0.4, forest: true }),
  [D.PINE]: tree('Pine', { model: 'pine', variants: 3, pokes: 0.6, forest: true, snow: { n: 2, salt: 3 } }),
  [D.PALM]: tree('Palm', { model: 'palm', variants: 2, pokes: 0.4 }),
  [D.DEADTREE]: tree('Dead tree', { model: 'deadtree', variants: 1, pokes: 0.4 }),
  [D.CACTUS]: tree('Cactus', { model: 'cactus', variants: 1, pokes: 0.4 }),
  [D.ROCK]: { name: 'Rock', solid: true, on: ANY, needs: ['level'], model: 'rock', variants: 3 },
  [D.TUFT]: { name: 'Grass tuft', solid: false, on: ['overworld', 'underworld'], needs: ['level'], model: 'tuft', variants: 3, decal: true },
  [D.FLOWER]: { name: 'Flower', solid: false, on: ['overworld'], needs: ['level'], model: 'flower', variants: 5, decal: true },
  [D.REED]: { name: 'Reeds', solid: false, on: ['overworld'], needs: ['level'], model: 'reed', variants: 2 },
  [D.MUSHROOM]: {
    name: 'Mushroom', solid: false, on: ['overworld', 'underworld'], needs: ['level'], model: 'mushroom', variants: 3, glow: { n: 3, salt: 5 },
    emit: { rgb: [20, 90, 180], under: true }, light: { at: [0.5, 0.6, 0.3], r: 2.2, c: [0.25, 0.6, 1.2], pulse: 0.8, under: true },
  },
  [D.CRYSTAL]: {
    name: 'Crystal', solid: true, on: ['underworld', 'interior'], needs: ['level'], model: 'crystal', variants: 2, glints: true,
    emit: { crystal: true }, light: { at: [0.5, 0.55, 0.45], r: 3.4, colors: CRYSTAL_LIGHT, k: 1.5, pulse: 1.1 },
  },
  [D.STALAG]: { name: 'Stalagmite', solid: true, on: ['underworld', 'interior'], needs: ['level'], model: 'stalag', variants: 2, pokes: 0.4 },
  [D.GATEHOUSE]: { name: 'Raised portcullis', solid: false, on: ['overworld'], needs: [], overviewColor: [109,100,108] },
  [D.TURRET]: { name: 'Watchtower', solid: false, on: ['overworld'], needs: [], pokes: 1.5, spans: 3, overviewColor: [150,140,146] },
  [D.BARTIZAN]: { name: 'Bartizan', solid: false, on: ['overworld'], needs: [], pokes: 1, spans: 2, overviewColor: [150,140,146] },
  [D.PILLAR]: { name: 'Pillar', solid: true, tall: true, on: ['overworld', 'sky', 'interior'], needs: ['level'], model: 'pillar', variants: 1, pokes: 0.6 },
  [D.HOUSE]: {
    name: 'Building', solid: true, tall: true, on: ['overworld'], needs: ['level'], building: true, pokes: 0.6,
    overviewColor: [120, 36, 28], emit: { rgb: [90, 55, 18] },
  },
};
for (const [k, d] of Object.entries(DEFS)) PROPS[Number(k)] = { ...d, id: Number(k) };

/** The registry entry of prop d (undefined for nothing or an unknown id). */
export const prop = (d: number): PropDef | undefined => PROPS[d];
/** every prop, in id order */
export const PROP_IDS: number[] = Object.keys(PROPS).map(Number);
/** a prop that stands up (drawn one by one), not nothing and not a flat decal */
export const isStanding = (d: number): boolean => d !== D.NONE && !prop(d)?.decal;
/** a building piece */
export const isBuilding = (d: number): boolean => !!prop(d)?.building;

/** Sheet key of prop d's look on ground g: a snowy look on snowy ground, a glowing one underground. */
export function propKey(d: number, g: number, under: boolean): string {
  const p = prop(d);
  let key = 'd:' + d;
  if (p?.snow && tile(g).snowy) key += ':snow';
  if (p?.glow && under) key += ':glow';
  return key;
}
