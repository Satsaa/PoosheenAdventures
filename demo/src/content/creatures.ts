// THE CREATURE REGISTRY: the enemy kinds, where they live and what they drop (models: render/bake/creatures.ts).
import type { ItemId } from '../core/types';

export interface EnemyKind {
  id: string;
  name: string;
  plural: string;
  icon: string;
  /** biomes it lives in; '*' = anywhere */
  biomes: string[];
  /** what beating it tends to drop (a renewable source) */
  drops: ItemId;
  /** only out at night */
  night?: boolean;
  /** only out by day */
  day?: boolean;
  /** how common, relative to the others in its biome */
  weight: number;
}

export const ENEMIES: EnemyKind[] = [
  { id: 'knoblin', name: 'Knoblin', plural: 'Knoblins', icon: '♞', biomes: ['plains', 'forest', 'badlands', 'dungeon'], drops: 'rupees', weight: 5 },
  { id: 'snapjaw', name: 'Snapjaw', plural: 'Snapjaws', icon: '≋', biomes: ['lake', 'beach', 'flooded'], drops: 'rupees', weight: 4 },
  { id: 'frostmite', name: 'Frostmite', plural: 'Frostmites', icon: '❄', biomes: ['snow'], drops: 'arrows', night: true, weight: 2 },
  { id: 'knoblin', name: 'Snow Knoblin', plural: 'Snow Knoblins', icon: '♞', biomes: ['snow'], drops: 'rupees', weight: 3 },
  { id: 'dustling', name: 'Dustling', plural: 'Dustlings', icon: '☼', biomes: ['desert', 'badlands'], drops: 'bombs', day: true, weight: 3 },
  { id: 'rockback', name: 'Sand Rockback', plural: 'Sand Rockbacks', icon: '◭', biomes: ['desert'], drops: 'bombs', weight: 2 },
  { id: 'rockback', name: 'Rockback', plural: 'Rockbacks', icon: '◭', biomes: ['mountain', 'crystal', 'magma'], drops: 'bombs', weight: 4 },
  { id: 'bat', name: 'Cave Bat', plural: 'Cave Bats', icon: '⌄', biomes: ['cavern', 'flooded', 'crystal', 'magma', 'cave', 'dungeon'], drops: 'rupees', weight: 4 },
  { id: 'puff', name: 'Cloud Puff', plural: 'Cloud Puffs', icon: '☁', biomes: ['sky'], drops: 'arrows', weight: 4 },
  { id: 'knoblin', name: 'Castle Guard', plural: 'Castle Guards', icon: '♞', biomes: ['castle'], drops: 'arrows', weight: 5 },
  { id: 'wisp', name: 'Wisp', plural: 'Wisps', icon: '✧', biomes: ['*'], drops: 'rupees', night: true, weight: 1.5 },
  { id: 'pinjata', name: 'Pinjata Poosheen', plural: 'Pinjata Poosheens', icon: '♛', biomes: ['*'], drops: 'rupees', weight: 0.3 },
];
