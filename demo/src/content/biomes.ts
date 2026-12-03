// THE BIOME REGISTRY. One entry per biome: its look (ground, rim, scenery and densities, ponds), and
// for the biomes a world's regions are drawn from, their names, heights, map colour and the gates
// that feel at home there, plus what lies beneath them in the underworld.
import type { ItemId } from '../core/types';
import { D, T } from './ids.ts';

/** How a region of the biome is built (gen/stackBase.ts, gen/stackFeatures.ts). */
export interface BiomeStyle {
  ground: number;
  /** what the solid rim of the region is made of */
  rim: number[];
  rimGround?: number;
  /** how far the rim stands above the region's ground (built walls) */
  rimRise?: number;
  solid: number[];
  soft: number[];
  density: number;
  pond?: number;
}

/** An overworld biome as the world plan chooses it. */
export interface Biome {
  id: string;
  name: string[];
  elev: number[];
  color: string;
  /** gate kinds that feel at home here get a bonus when choosing how to lock an edge */
  likes: ItemId[];
}

export interface BiomeDef extends BiomeStyle {
  /** a world's regions are drawn from these (in this order) */
  pick?: Omit<Biome, 'id'>;
  /** the underworld region below a region of this biome */
  under?: { id: string; name: string; color: string };
  /** share of a region's tiles that turns to lava when the world has lava */
  lavaShare?: number;
  /** its caves run with molten rock (where the world has lava) */
  molten?: boolean;
}

export const BIOME_DEFS: Record<string, BiomeDef> = {
  plains: {
    ground: T.GRASS, rim: [D.TREE], solid: [D.TREE, D.ROCK], soft: [D.TUFT, D.FLOWER, D.FLOWER], density: 0.025,
    pick: { name: ['Pusheen Meadow', 'Whisker Fields', 'Sunny Commons'], elev: [1], color: '#7fc866', likes: ['sword'] },
    under: { id: 'cavern', name: 'Burrow Network', color: '#6b5a48' },
  },
  forest: {
    ground: T.GRASS, rim: [D.TREE, D.PINE], solid: [D.TREE, D.PINE], soft: [D.TUFT, D.MUSHROOM], density: 0.08,
    pick: { name: ['Mossback Woods', 'Gnawwood Thicket', 'Tangle Grove'], elev: [1, 2], color: '#3f8f52', likes: ['sword', 'lantern'] },
    under: { id: 'cavern', name: 'Root Cellars', color: '#6b5a48' },
  },
  mountain: {
    ground: T.STONE, rim: [D.ROCK], solid: [D.ROCK], soft: [D.TUFT], density: 0.05,
    pick: { name: ['Stonepaw Crags', 'Knoblin Heights', 'Grumble Peaks'], elev: [3, 4, 5, 6, 7], color: '#9a8f86', likes: ['glove', 'bombBag', 'hookshot'] },
    under: { id: 'crystal', name: 'Crystal Deeps', color: '#7a6fc0' },
  },
  lake: {
    ground: T.SWAMP, rim: [], rimGround: T.DEEP, solid: [D.REED], soft: [D.REED, D.TUFT], density: 0.03, pond: T.WATER,
    pick: { name: ['Shellback Marsh', 'Glimmer Ponds', 'Reedwater'], elev: [1], color: '#4a9fb8', likes: ['flippers'] },
    under: { id: 'flooded', name: 'Drowned Hollows', color: '#3d6f8a' },
  },
  desert: {
    ground: T.SAND, rim: [D.ROCK, D.CACTUS], solid: [D.CACTUS, D.ROCK], soft: [], density: 0.035,
    pick: { name: ['Sunspill Dunes', 'Dry Crumb Flats', 'Sunbaked Reach'], elev: [1, 2], color: '#d9b96a', likes: ['bombBag', 'glove'] },
    under: { id: 'magma', name: 'Ember Tunnels', color: '#b4543a' },
  },
  snow: {
    ground: T.SNOW, rim: [D.PINE], solid: [D.PINE, D.ROCK], soft: [], density: 0.045,
    pick: { name: ['Frostpaw Ridge', 'Cold Nap Tundra', 'Shiver Shelf'], elev: [2, 3, 4, 5, 6], color: '#cfe3ee', likes: ['hookshot', 'bow'] },
    under: { id: 'crystal', name: 'Glacier Vault', color: '#7a6fc0' },
  },
  badlands: {
    ground: T.DIRT, rim: [D.ROCK], solid: [D.DEADTREE, D.ROCK], soft: [D.TUFT], density: 0.045,
    pick: { name: ['Echo Canyon', 'Rustrock Gulch', 'Cracked Mesa'], elev: [2, 3, 4], color: '#b8694a', likes: ['hookshot', 'bombBag', 'bow'] },
    under: { id: 'magma', name: 'Cinder Warrens', color: '#b4543a' },
  },
  beach: {
    ground: T.SAND, rim: [], rimGround: T.DEEP, solid: [D.PALM, D.ROCK], soft: [D.TUFT], density: 0.03,
    pick: { name: ['Saltwhisker Shore', 'Seashell Strand', 'Driftwood Cove'], elev: [1], color: '#e6d59a', likes: ['flippers', 'glove'] },
    under: { id: 'flooded', name: 'Tidal Grotto', color: '#3d6f8a' },
  },
  // the underworld
  cavern: { ground: T.CAVE, rim: [], rimGround: T.CAVEWALL, solid: [D.STALAG], soft: [D.MUSHROOM], density: 0.04, lavaShare: 0.012 },
  flooded: { ground: T.CAVE, rim: [], rimGround: T.CAVEWALL, solid: [D.STALAG], soft: [D.MUSHROOM], density: 0.02, pond: T.WATER },
  crystal: { ground: T.CAVE, rim: [], rimGround: T.CAVEWALL, solid: [D.CRYSTAL, D.STALAG], soft: [], density: 0.05, lavaShare: 0.006 },
  magma: { ground: T.CAVE, rim: [], rimGround: T.CAVEWALL, solid: [D.STALAG], soft: [], density: 0.02, pond: T.LAVA, lavaShare: 0.07, molten: true },
  // built places: a castle stands on the screen grid inside straight stone walls; a town is a meadow with streets
  castle: {
    ground: T.STONE, rim: [], rimGround: T.WALL, rimRise: 1, solid: [D.PILLAR], soft: [D.TUFT], density: 0.01,
    under: { id: 'cavern', name: 'Castle Catacombs', color: '#6b5a48' },
  },
  town: {
    ground: T.GRASS, rim: [D.TREE], solid: [D.TREE], soft: [D.FLOWER, D.FLOWER, D.TUFT], density: 0.012,
    under: { id: 'cavern', name: 'Town Cellars', color: '#6b5a48' },
  },
  sky: { ground: T.CLOUD, rim: [], rimGround: T.MIST, solid: [D.PILLAR], soft: [], density: 0.015 },
};

/** The look of every biome, by id. */
export const STYLES: Record<string, BiomeStyle> = BIOME_DEFS;
/** The registry entry of biome id. */
export const biome = (id: string): BiomeDef | undefined => BIOME_DEFS[id];

/** The overworld biomes a world's regions are drawn from, in their order (the first is the start's). */
export const BIOMES: Biome[] = Object.entries(BIOME_DEFS).filter(([, b]) => b.pick).map(([id, b]) => ({ id, ...b.pick! }));
/** What lies beneath a region of each overworld biome. */
export const UNDER_BIOMES: Record<string, { id: string; name: string; color: string }> = Object.fromEntries(
  Object.entries(BIOME_DEFS).filter(([, b]) => b.under).map(([id, b]) => [id, b.under!]));
/** Islands are regions too; they take a look from this list and a name of their own. */
export const ISLAND_BIOMES = ['beach', 'beach', 'forest', 'plains', 'desert'];
