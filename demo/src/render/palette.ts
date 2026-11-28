// Ground blending rules and the colours of map pins (gate pins: content/places.ts).
import { tile } from '../content';

/** How ground kinds meet: higher `prio` bleeds into lower neighbours (<0 never blends); liquids get shore foam. */
export interface GroundPal {
  prio: number;
  liquid?: boolean;
}

/** the blend rules of ground g (from its registry entry) */
export function pal(g: number): GroundPal {
  return tile(g);
}

/** Colours used for object markers / pins. */
export const OBJ_COL = {
  chest: '#f2b632',
  entrance: '#e9d7b4',
  npc: '#7fd1ff',
  source: '#8fe36b',
  boss: '#ff3b4e',
  start: '#ffffff',
  gate: '#c9a3ff',
  ledge: '#ffe08a',
  stairs: '#d8d2c4',
  enemy: '#ff7a5c',
} as Record<string, string>;
