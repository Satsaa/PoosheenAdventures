// Parity stage for demo/src/content (the Rust side is rust/crates/cli/src/content_stages.rs, which must
// build the same value the same way):
//  content  every registry (entries, derived tables, the key order of each record) and every lookup
//           over its whole domain: tile/prop/isVoid/isLand/isStanding/isBuilding for every byte (ground
//           and deco arrays are Uint8Arrays), propKey over ids in and out of range, biome/interior/
//           entrance/gate lookups and gateFor for every key and for unknown ones.
// No registry entry holds a function (FUNCTIONS is empty); were there one, its name would be dumped.
import {
  BASE_ITEMS, BIOMES, BIOME_DEFS, CASTLE_NAMES, CRYSTAL_LIGHT, D, DUNGEON_NAMES, ENEMIES, ENTRANCES, FERRY_NAMES, FILLER_NAMES,
  GATES, GATE_KINDS, GROUND_IDS, INTERIORS, ISLAND_BIOMES, ISLAND_NAMES, NPC_NAMES, PROGRESSION_TOOLS, PROPS, PROP_IDS,
  QUEST_ITEMS, STYLES, T, TILES, TOWN_LINES, TOWN_NAMES, UNDER_BIOMES, WEAPONS, biome, gateFor, isBuilding, isLand,
  isStanding, isVoid, prop, propKey, tile,
} from '../../demo/src/content';

/** every value a ground or deco array can hold */
const BYTES = Array.from({ length: 256 }, (_, i) => i);
/** every GateKind (core/types.ts), in the order of the Rust enum */
const GATE_KIND_IDS = ['open', 'bush', 'boulder', 'cracked', 'water', 'chasm', 'dark', 'eye', 'locked', 'bossdoor', 'seal', 'guard',
  'stairs', 'ledge', 'portal', 'shore', 'waterfall', 'moon', 'sun', 'foes', 'dock'];
const UNKNOWN = ['', 'nope', 'cave', 'dungeon', 'shrine', 'Plains'];
/** functions held by registry entries (none): their names would be dumped instead of them */
const FUNCTIONS: string[] = [];

export function contentDump(): unknown {
  const lookup = <V>(keys: string[], f: (k: string) => V | undefined) => [...keys, ...UNKNOWN].map((k) => [k, f(k) ?? null]);
  const propKeys: string[] = [];
  for (let d = 0; d <= 16; d++) for (let g = 0; g <= 18; g++) for (const under of [false, true]) propKeys.push(propKey(d, g, under));
  const items = [...BASE_ITEMS.map((i) => i.id), 'bigkey:d1', 'bigkey:', 'flag:favor', 'flag:favor2', 'flag:favo', 'key:d1', 'boat', ''];
  return {
    ids: { T: Object.entries(T), D: Object.entries(D) },
    tiles: {
      TILES, keys: Object.keys(TILES), GROUND_IDS,
      tile: BYTES.map((g) => tile(g)), isVoid: BYTES.map(isVoid), isLand: BYTES.map(isLand),
    },
    props: {
      PROPS, keys: Object.keys(PROPS), PROP_IDS, CRYSTAL_LIGHT,
      prop: BYTES.map((d) => prop(d) ?? null), isStanding: BYTES.map(isStanding), isBuilding: BYTES.map(isBuilding), propKey: propKeys,
    },
    biomes: {
      BIOME_DEFS, keys: Object.keys(BIOME_DEFS), STYLES, styleKeys: Object.keys(STYLES),
      BIOMES, UNDER_BIOMES, underKeys: Object.keys(UNDER_BIOMES), ISLAND_BIOMES,
      biome: lookup(Object.keys(BIOME_DEFS), biome),
      under: lookup(Object.keys(BIOME_DEFS), (k) => UNDER_BIOMES[k]),
    },
    items: {
      BASE_ITEMS, PROGRESSION_TOOLS, WEAPONS, GATES, gateKeys: Object.keys(GATES),
      gate: items.map((i) => [i, GATES[i] ?? null]), gateFor: items.map((i) => [i, gateFor(i)]),
    },
    creatures: { ENEMIES },
    names: {
      DUNGEON_NAMES, NPC_NAMES, QUEST_ITEMS, ISLAND_NAMES, FILLER_NAMES, fillerKeys: Object.keys(FILLER_NAMES),
      filler: [0, 1, 2, 3, 4, 5].map((k) => FILLER_NAMES[k] ?? null), FERRY_NAMES, CASTLE_NAMES, TOWN_NAMES, TOWN_LINES,
    },
    places: {
      INTERIORS, interiorKeys: Object.keys(INTERIORS), interior: lookup(Object.keys(INTERIORS), (k) => INTERIORS[k]),
      ENTRANCES, entranceKeys: Object.keys(ENTRANCES), entrance: lookup(Object.keys(ENTRANCES), (k) => ENTRANCES[k]),
      GATE_KINDS, gateKindKeys: Object.keys(GATE_KINDS), gateKind: GATE_KIND_IDS.map((k) => [k, GATE_KINDS[k] ?? null]),
    },
    functions: FUNCTIONS,
  };
}
