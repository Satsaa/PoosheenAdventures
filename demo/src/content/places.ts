// THE INTERIOR, ENTRANCE AND GATE REGISTRIES: per interior style what it is built of and how it is
// lit; per entrance style and per gate kind how it shows on the map (pin colour, the light it
// carries). Their models are in render/bake/models.ts (o:ent:<style>, o:gate:<kind>), their logic in gen/.
import { D, T } from './ids';

type RGB = [number, number, number];

/** The light of an interior of each style, over the dark of being indoors (render/lit/lights.ts moodFor). */
export interface InteriorMood { keyCol: RGB; ambTop: RGB; ambBot: RGB; bloom: number; bloomThr: number; shadowTint: RGB; highTint?: RGB }

/**
 * Interiors by style (the style of the entrance that leads in): what their rooms are built of, what
 * stands in them (one of `pillars`, picked at random where there are two), and their light.
 */
export const INTERIORS: Record<string, { floor: number; wall: number; pillars: number[]; mood: InteriorMood }> = {
  dungeon: {
    floor: T.FLOOR, wall: T.WALL, pillars: [D.PILLAR],
    mood: { keyCol: [0.18, 0.16, 0.26], ambTop: [0.19, 0.17, 0.27], ambBot: [0.06, 0.05, 0.09], bloom: 1.2, bloomThr: 0.55, shadowTint: [0.15, 0.3, 0.5] },
  },
  sanctum: {
    floor: T.STONE, wall: T.WALL, pillars: [D.PILLAR],
    mood: { keyCol: [0.2, 0.12, 0.35], ambTop: [0.16, 0.08, 0.28], ambBot: [0.05, 0.02, 0.09], bloom: 1.3, bloomThr: 0.55, shadowTint: [0.45, 0.1, 0.6], highTint: [1.0, 0.95, 1.1] },
  },
  cave: {
    floor: T.CAVE, wall: T.CAVEWALL, pillars: [D.STALAG, D.CRYSTAL],
    mood: { keyCol: [0.2, 0.16, 0.3], ambTop: [0.2, 0.16, 0.3], ambBot: [0.06, 0.05, 0.1], bloom: 1.2, bloomThr: 0.55, shadowTint: [0.3, 0.1, 0.5] },
  },
  shop: {
    floor: T.PLANK, wall: T.WALL, pillars: [D.PILLAR],
    mood: { keyCol: [0.45, 0.32, 0.2], ambTop: [0.42, 0.3, 0.2], ambBot: [0.16, 0.1, 0.08], bloom: 0.9, bloomThr: 0.7, shadowTint: [0.4, 0.2, 0.1], highTint: [1.08, 1.0, 0.86] },
  },
  house: {
    floor: T.PLANK, wall: T.WALL, pillars: [D.PILLAR],
    mood: { keyCol: [0.45, 0.32, 0.2], ambTop: [0.42, 0.3, 0.2], ambBot: [0.16, 0.1, 0.08], bloom: 0.9, bloomThr: 0.7, shadowTint: [0.4, 0.2, 0.1], highTint: [1.08, 1.0, 0.86] },
  },
};

/** Light at an entrance of each style: [radius, colour, pulse]. */
export const ENTRANCES: Record<string, { light: [number, RGB, number] }> = {
  house: { light: [2.4, [1.0, 0.65, 0.3], 0] },
  shop: { light: [2.6, [1.05, 0.7, 0.32], 0] },
  dungeon: { light: [2.6, [1.2, 0.5, 0.25], 4] },
  cave: { light: [2.0, [0.7, 0.45, 0.3], 0] },
  dock: { light: [1.8, [0.9, 0.6, 0.3], 0.6] },
  shrine: { light: [3.0, [1.4, 1.1, 0.45], 1.5] },
  sanctum: { light: [3.6, [0.45, 0.75, 1.8], 1.5] },
  'stairs-down': { light: [1.8, [0.6, 0.45, 0.8], 0] },
  'stairs-up': { light: [2.4, [1.0, 1.0, 0.8], 0] },
  'launch-flower': { light: [1.7, [0.46, 0.17, 0.28], 0.55] },
  beanstalk: { light: [3.0, [0.5, 1.3, 0.5], 1] },
  exit: { light: [2.6, [0.45, 1.3, 0.85], 1.2] },
};

/**
 * A gate's light, at (x, y + dy, ground + dz): only while closed, unless `always`. `by`: its colour
 * scales with the night (moon doors) or the day (sun doors).
 */
export interface GateLight { dy: number; dz: number; r: number; c: RGB; pulse: number; always?: boolean; by?: 'night' | 'day' }

export const GATE_KINDS: Record<string, { color: string; light?: GateLight }> = {
  bush: { color: '#4fbf4a' },
  boulder: { color: '#a4927c' },
  cracked: { color: '#c7b8a0' },
  water: { color: '#59c3ff', light: { dy: 0, dz: 0.2, r: 1.6, c: [0.3, 0.8, 1.1], pulse: 1 } },
  chasm: { color: '#6d5a8c' },
  dark: { color: '#7c5cc4', light: { dy: 0.3, dz: 0.4, r: 1.8, c: [0.5, 0.2, 1.0], pulse: 1 } },
  eye: { color: '#ffcf4a', light: { dy: 0.4, dz: 0.4, r: 2.2, c: [1.5, 0.6, 0.15], pulse: 1.5 } },
  locked: { color: '#ffb84a' },
  bossdoor: { color: '#ff4a5e' },
  seal: { color: '#ff5cf0', light: { dy: 0.2, dz: 0.5, r: 3.6, c: [1.7, 0.35, 1.6], pulse: 2.5 } },
  guard: { color: '#ff8a4a' },
  stairs: { color: '#d8d2c4' },
  ledge: { color: '#ffe08a' },
  portal: { color: '#b06cff', light: { dy: 0.2, dz: 0.5, r: 3.6, c: [0.9, 0.4, 2.0], pulse: 2 } },
  open: { color: '#ffffff' },
  waterfall: { color: '#8fd3f7', light: { dy: -0.3, dz: 0.6, r: 3.0, c: [0.22, 0.4, 0.6], pulse: 0.7, always: true } },
  moon: { color: '#9fb4ff', light: { dy: 0.2, dz: 0.6, r: 2.4, c: [0.5, 0.6, 1.3], pulse: 0.8, by: 'night' } },
  sun: { color: '#ffd45a', light: { dy: 0.2, dz: 0.6, r: 2.4, c: [1.5, 1.15, 0.4], pulse: 0.8, by: 'day' } },
  foes: { color: '#ff6a6a' },
};
