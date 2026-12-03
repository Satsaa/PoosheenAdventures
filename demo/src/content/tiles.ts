// THE GROUND REGISTRY. One entry per ground (the T.* ids of a dimension's ground array) holding
// everything about it: what it is to the rules (floor, wall, liquid), where it belongs, how it
// blends with its neighbours, how its texture is baked, the face texture under it, the shape of
// its raised corners, its particles and how its water behaves. Code asks `tile(g).<property>`; it
// never compares a ground against a list of ids.
import type { DimKind } from '../core/types';
import type { WallMode } from '../core/shape';
import { T } from './ids';

/** How the ground texture is baked (render/bake/ground.ts turns a recipe into texels). */
export type BakeRecipe =
  /** short meadow grass with grain bumps */
  | { kind: 'grass' }
  /** wind ripples */
  | { kind: 'ripples' }
  /** earth with pebbles in a voronoi of `cells` cells per tile */
  | { kind: 'pebbles'; cells: number; seed: number }
  /** slabs of rock along voronoi edges; `seed` is added to the tile's seed, or `shared` replaces it (one pattern for every variant) */
  | { kind: 'slabs'; cells: number; seed: number; shared?: number }
  | { kind: 'snow' }
  /** clear, calm water: two close shades in broad blotches */
  | { kind: 'calm' }
  /** rough deep water: dark choppy ridges */
  | { kind: 'chop' }
  /** square floor tiles of `size` px with grout */
  | { kind: 'tiles'; size: number }
  /** flagstones of `size` px, rows offset by half a stone */
  | { kind: 'flagstones'; size: number }
  /** cave floor: voronoi cells with dark cracks */
  | { kind: 'cells'; cells: number; seed: number }
  | { kind: 'puffs' }
  | { kind: 'chasm' }
  /** molten rock with a cooled crust, emissive between the plates */
  | { kind: 'magma'; cells: number; seed: number }
  | { kind: 'planks' }
  /** marsh: grass tussocks with pools of water between */
  | { kind: 'pools' };

/** The face texture of a wall under a ground. */
export type FaceKind = 'stairs' | 'earth' | 'sandstone' | 'rock' | 'ice' | 'brick' | 'cave' | 'cloud' | 'wood' | 'water' | 'sea' | 'lava';
/** How the outer corners of raised ground are cut (render/bake/ground.ts SHAPE_R). */
export type CornerShape = 'round' | 'chamfer' | 'rock';
/** Material channel of the ground texture (render/bake/sheet.ts MAT). */
export type GroundMat = 'DIFFUSE' | 'WATER' | 'LAVA' | 'CLOUD' | 'FOLIAGE';
/** Rows of the wall table (core/shape.ts WALL_STYLES) a ground can ask for instead of its map's default. */
export type WallStyleName = 'outdoor' | 'rampart' | 'cave' | 'built';

/** Ambient particles a ground gives off (render/particles.ts). */
export type Emitter =
  /** fireflies and leaves near trees, pollen in the open */
  | { kind: 'meadow'; firefly: string }
  | { kind: 'snowfall' }
  | { kind: 'embers' }
  | { kind: 'dust' }
  | { kind: 'wisps' }
  | { kind: 'glints' }
  /** blown sand */
  | { kind: 'sandPollen' };

export interface TileDef {
  id: number;
  /** what the tile checker calls it */
  name: string;
  /** floor: can be stood on; wall: built or natural wall; liquid: water, lava; none: nothing there */
  is: 'floor' | 'wall' | 'liquid' | 'gap' | 'none';
  /** (is === 'liquid'): flat, low, gets shore foam, never blends with another liquid */
  liquid: boolean;
  /** (is === 'wall') */
  wall: boolean;
  /** the kinds of map it belongs on */
  on: DimKind[];
  /** wall patterns it has when it stands above its neighbours (every tile also has the lip) */
  faces: WallMode[];
  /** blend priority: higher bleeds into lower neighbours; < 0 never blends */
  prio: number;
  /** water: shallow (ponds, rivers, falls) or deep (the open sea) */
  water?: 'shallow' | 'deep';
  /** the ground texture's colour ramp, dark to light (none: the stone ramp stands in) */
  ramp?: string[];
  /** the rim colours of a raised top, where they are not the ground's own ramp */
  coping?: string[];
  mat: GroundMat;
  bake?: BakeRecipe;
  /** the texture of a wall face under this ground */
  face: FaceKind;
  /** a wall under this ground shows the face of that ground (earth under what grows or is trodden) */
  faceGround?: number;
  /** a cliff face under it starts with a lip of the ground itself, dripping over the edge */
  lip: boolean;
  /** corner shape of a raised top */
  shape: CornerShape;
  /** outer-corner radius in px of shader-drawn rims (+16 = chamfer instead of round) */
  cornerR: number;
  /** has baked rim pieces for raised edges */
  rims: boolean;
  /** the ground texture may be drawn mirrored (not for tiled, gridded or wall grounds) */
  flip: boolean;
  /** the wall table row it follows instead of its map's default */
  walls?: Partial<Record<DimKind, WallStyleName>>;
  particles?: Emitter;
  /** built by hand (not natural rock) */
  built?: boolean;
  /** molten rock: a liquid, but not water (it sets no water level) */
  molten?: boolean;
  /** glows: emissive in the overview, and lights its surroundings */
  glows?: boolean;
  /** tint of the shore foam around it */
  shoreTint?: readonly [number, number, number];
  /** foam where it falls from a higher tile of itself onto a lower one */
  fallFoam?: boolean;
  /** a deck (bridges and jetties): no wall under it, rails where it spans water */
  bridge?: boolean;
  /** natural open ground outdoors (not a path, a marsh or a deck) */
  natural?: boolean;
  /** soft ground a path is worn into */
  soft?: boolean;
  /** props that have a snowy look use it here */
  snowy?: boolean;
}

type Def = Omit<TileDef, 'id' | 'liquid' | 'wall' | 'flip' | 'lip' | 'rims' | 'shape' | 'cornerR' | 'mat' | 'face'> & Partial<Pick<TileDef, 'flip' | 'lip' | 'rims' | 'shape' | 'cornerR' | 'mat' | 'face'>>;

const ANY: DimKind[] = ['overworld', 'underworld', 'sky', 'interior'];
const OUT: WallMode[] = ['outdoor'], IN: WallMode[] = ['room'], BOTH: WallMode[] = ['room', 'outdoor'];
const COPING = ['#4a4458', '#6a6280', '#8a83a2', '#a8a2c0'];

const DEFS: Record<number, Def> = {
  [T.VOID]: { name: 'Nothing', is: 'none', on: ANY, faces: BOTH, prio: -1 },
  [T.GRASS]: {
    name: 'Grass', is: 'floor', on: ['overworld'], faces: OUT, prio: 6, natural: true, soft: true, rims: true, lip: true, mat: 'FOLIAGE',
    ramp: ['#1c3a2c', '#265238', '#336c40', '#478a44', '#69a84c'], bake: { kind: 'grass' },
    particles: { kind: 'meadow', firefly: 'rgb(255,230,120)' },
  },
  [T.SAND]: {
    name: 'Sand', is: 'floor', on: ['overworld'], faces: OUT, prio: 3, natural: true, soft: true, rims: true, lip: true, face: 'sandstone',
    ramp: ['#6a4c36', '#937046', '#ba955a', '#d8b975'], bake: { kind: 'ripples' }, particles: { kind: 'sandPollen' },
  },
  [T.DIRT]: {
    name: 'Dirt', is: 'floor', on: ['overworld'], faces: OUT, prio: 4, natural: true, soft: true, rims: true, lip: true, faceGround: T.GRASS,
    ramp: ['#38241a', '#52341f', '#6c4729', '#875c36'], bake: { kind: 'pebbles', cells: 4, seed: 4 },
  },
  [T.STONE]: {
    name: 'Stone', is: 'floor', on: ['overworld', 'underworld', 'interior'], faces: BOTH, prio: 3.5, natural: true, rims: true, face: 'rock',
    ramp: ['#2a2a36', '#3b3c4b', '#525465', '#6d7083'], bake: { kind: 'slabs', cells: 2, seed: 5 },
  },
  [T.SNOW]: {
    name: 'Snow', is: 'floor', on: ['overworld'], faces: OUT, prio: 7, natural: true, rims: true, lip: true, face: 'ice', snowy: true,
    ramp: ['#6a80a6', '#94abc9', '#c2d3e7', '#e8f1fb'], bake: { kind: 'snow' }, particles: { kind: 'snowfall' },
  },
  [T.WATER]: {
    name: 'Water', is: 'liquid', on: ANY, faces: BOTH, prio: 1, water: 'shallow', mat: 'WATER', face: 'water', fallFoam: true,
    ramp: ['#17507a', '#1f6a96', '#2a85ae', '#3fa3c6'], bake: { kind: 'calm' }, particles: { kind: 'glints' },
  },
  [T.DEEP]: {
    name: 'Deep water', is: 'liquid', on: ['overworld', 'interior'], faces: BOTH, prio: 0, water: 'deep', mat: 'WATER', face: 'sea',
    ramp: ['#050f26', '#081a3a', '#0c2550', '#123166'], bake: { kind: 'chop' },
  },
  [T.FLOOR]: {
    name: 'Dungeon floor', is: 'floor', on: ['interior'], faces: IN, prio: -1, rims: true, face: 'brick', shape: 'chamfer', cornerR: 0, flip: false,
    ramp: ['#36291f', '#4d3a2b', '#644c37', '#7b6046'], coping: COPING, bake: { kind: 'tiles', size: 8 }, particles: { kind: 'dust' },
  },
  [T.WALL]: {
    name: 'Built wall', is: 'wall', on: ['interior', 'overworld'], faces: BOTH, prio: -1, rims: true, face: 'brick', shape: 'chamfer', cornerR: 16 + 3, flip: false,
    ramp: ['#2c2838', '#3f394d', '#554e67', '#6d6582'], coping: COPING, bake: { kind: 'flagstones', size: 8 },
    // built walls under the open sky are ramparts; indoors, built rooms (in the underworld they follow the cave)
    walls: { overworld: 'rampart', sky: 'rampart', interior: 'built' }, built: true,
  },
  [T.CAVE]: {
    name: 'Cave floor', is: 'floor', on: ['underworld', 'interior'], faces: IN, prio: 3, rims: true, face: 'cave', shape: 'rock',
    ramp: ['#16131d', '#1f1a28', '#2a2434', '#362e42'], bake: { kind: 'cells', cells: 3, seed: 8 }, particles: { kind: 'dust' },
  },
  [T.CAVEWALL]: {
    name: 'Cave wall', is: 'wall', on: ['underworld', 'interior'], faces: IN, prio: -1, rims: true, face: 'cave', shape: 'rock', cornerR: 5, flip: false,
    // cave wall tops: one shared cell pattern for every variant, so a thick wall reads as one rock mass
    ramp: ['#272035', '#372e4c', '#4a3f63', '#5e5279'], bake: { kind: 'slabs', cells: 2, seed: 5, shared: 11 }, particles: { kind: 'dust' },
  },
  [T.CHASM]: {
    name: 'Cavern chasm', is: 'gap', on: ['underworld', 'interior'], faces: IN, prio: -1,
    ramp: ['#15131f', '#181622', '#1c1828', '#211c2c'], bake: { kind: 'chasm' }, face: 'cave',
  },
  [T.FLOATSTONE]: {
    name: 'Floating rock', is: 'floor', on: ['underworld', 'interior'], faces: IN, prio: -1, face: 'cave',
    shape: 'rock', natural: true, ramp: ['#3e3546', '#554955', '#75616c', '#9c8184'],
    bake: { kind: 'slabs', cells: 2, seed: 31 },
  },
  [T.MIST]: { name: 'Cloud sea', is: 'liquid', on: ['sky'], faces: OUT, prio: 0, face: 'cloud',
    ramp: ['#39495f', '#536682', '#6f829b', '#8698ad'] },
  [T.CLOUD]: {
    name: 'Cloud', is: 'floor', on: ['sky'], faces: OUT, prio: 2, rims: true, lip: true, mat: 'CLOUD', face: 'cloud', shape: 'rock',
    ramp: ['#8d9dd0', '#b5c2ea', '#d9e2fb', '#f3f6ff'], bake: { kind: 'puffs' }, particles: { kind: 'wisps' },
  },
  [T.PAVING]: {
    name: 'Courtyard flagstones', is: 'floor', on: ['overworld'], faces: OUT, prio: -1, built: true, flip: false,
    ramp: ['#554c49', '#70655c', '#8c8070', '#aa9a81'], bake: { kind: 'flagstones', size: 8 },
  },
  [T.PATH]: {
    name: 'Path', is: 'floor', on: ['overworld', 'interior'], faces: BOTH, prio: 2, rims: true, lip: true, faceGround: T.GRASS,
    ramp: ['#57402f', '#77593c', '#97744e', '#b08c60'], bake: { kind: 'pebbles', cells: 4, seed: 4 },
  },
  [T.LAVA]: {
    name: 'Lava', is: 'liquid', on: ['underworld', 'interior'], faces: IN, prio: 0, mat: 'LAVA', face: 'lava', molten: true, glows: true, shoreTint: [1.0, 0.55, 0.2],
    ramp: ['#3a0e06', '#771c08', '#c03a0b', '#ff7618'], bake: { kind: 'magma', cells: 3, seed: 6 }, particles: { kind: 'embers' },
  },
  [T.PLANK]: {
    name: 'Planks', is: 'floor', on: ANY, faces: BOTH, prio: -1, rims: true, face: 'wood', shape: 'chamfer', cornerR: 0, flip: false, bridge: true,
    ramp: ['#382011', '#58351b', '#784b27', '#916033'], bake: { kind: 'planks' },
  },
  [T.STAIRS]: {
    name: 'Stairs', is: 'floor', on: ANY, faces: BOTH, prio: -1, face: 'stairs', built: true,
    shape: 'chamfer', cornerR: 0, flip: false,
    ramp: ['#3b3644', '#58526a', '#7a7390', '#9d97b2'], bake: { kind: 'flagstones', size: 8 },
  },
  [T.SWAMP]: {
    name: 'Marsh', is: 'floor', on: ['overworld'], faces: OUT, prio: 5, rims: true, lip: true, faceGround: T.GRASS,
    ramp: ['#18281d', '#233628', '#304731', '#425c3a'], bake: { kind: 'pools' }, particles: { kind: 'meadow', firefly: 'rgb(170,255,120)' },
  },
  [T.RAMP_PATH]: {
    name: 'Cliff path', is: 'floor', on: ['overworld'], faces: OUT, prio: 4, natural: true, soft: true,
    ramp: ['#57402f', '#77593c', '#97744e', '#b08c60'], bake: { kind: 'pebbles', cells: 4, seed: 4 },
  },
  [T.RAMP]: {
    name: 'Cliff opening', is: 'floor', on: ['overworld'], faces: OUT, prio: 4, natural: true, soft: true,
    ramp: ['#786345', '#a18a62', '#baa57d'], bake: { kind: 'ripples' },
  },
};

/** Every ground by id (ascending: the order grounds are baked and listed in). */
export const TILES: Record<number, TileDef> = {};
for (const [k, d] of Object.entries(DEFS)) {
  const id = Number(k);
  TILES[id] = {
    ...d, id, liquid: d.is === 'liquid', wall: d.is === 'wall',
    mat: d.mat ?? 'DIFFUSE', face: d.face ?? 'earth', lip: d.lip ?? false, rims: d.rims ?? false,
    shape: d.shape ?? 'round', cornerR: d.cornerR ?? 3, flip: d.flip ?? true,
  };
}

/** The registry entry of ground g (an id outside the table reads as stone). */
export const tile = (g: number): TileDef => TILES[g] || TILES[T.STONE];
/** every ground that exists, in id order (no VOID: nothing is drawn there) */
export const GROUND_IDS: number[] = Object.values(TILES).map((t) => t.id).filter((g) => g !== T.VOID);
/** the void beside and between maps: nothing there */
export const isVoid = (g: number): boolean => g === T.VOID;
/** A walkable flight following the face of its step. */
export const isStairs = (g: number): boolean => g === T.STAIRS;
/** land: neither nothing nor liquid */
export const isLand = (g: number): boolean => tile(g).is === 'floor' || tile(g).is === 'wall';
