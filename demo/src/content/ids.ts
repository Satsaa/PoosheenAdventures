// The ids of grounds (T) and props (D) as they are stored in a dimension's ground and deco arrays.
// What each one is lives in content/tiles.ts and content/props.ts: code asks those registries, it
// does not compare ids.
export const T = {
  VOID: 0, GRASS: 1, SAND: 2, DIRT: 3, STONE: 4, SNOW: 5, WATER: 6, DEEP: 7,
  FLOOR: 8, WALL: 9, CAVE: 10, CAVEWALL: 11, CLOUD: 12, PATH: 13, LAVA: 14, PLANK: 15, SWAMP: 16, STAIRS: 17, MIST: 18, CHASM: 19, FLOATSTONE: 20, PAVING: 21, RAMP: 22, RAMP_PATH: 23,
} as const;

export const D = {
  NONE: 0, TREE: 1, PINE: 2, ROCK: 3, TUFT: 4, FLOWER: 5, CACTUS: 6, CRYSTAL: 7,
  MUSHROOM: 8, PILLAR: 9, REED: 10, HOUSE: 11, STALAG: 12, PALM: 13, DEADTREE: 14, GATEHOUSE: 15, TURRET: 16, BARTIZAN: 17,
} as const;
