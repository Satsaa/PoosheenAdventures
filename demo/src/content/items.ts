// THE ITEM REGISTRY: items and the gates they open. Seeds pick order and variations.
import type { GateKind, ItemDef, ItemId, Req } from '../core/types';
import { at, has, use } from '../core/req';

const def = (id: string, name: string, kind: ItemDef['kind'], icon: string, color: string, extra: Partial<ItemDef> = {}): ItemDef =>
  ({ id, name, kind, icon, color, ...extra });

export const BASE_ITEMS: ItemDef[] = [
  def('sword', 'Sword', 'tool', '⚔', '#e8e4d8'),
  def('glove', 'Lifting Skill', 'skill', '✊', '#e0a35c'),
  def('bombBag', 'Bomb Bag', 'tool', '◉', '#6f8fd8'),
  def('bow', 'Bow', 'tool', '➶', '#c9a36a'),
  def('flippers', 'Swim Gear', 'tool', '≈', '#4fc4d8'),
  def('hookshot', 'Hookshot', 'tool', '⚓', '#b9c2cc'),
  def('lantern', 'Lantern', 'tool', '✦', '#ffcf5a'),
  def('sundial', 'Sun Dial', 'tool', '◐', '#ffd98a'),
  def('boat', 'Boat', 'tool', '⛵', '#8fd0ff'),
  def('wallet', 'Big Wallet', 'tool', '▣', '#7ed87e'),
  def('bombs', 'Bombs', 'consumable', '●', '#6f8fd8', { container: 'bombBag', baseCap: 10 }),
  def('arrows', 'Arrows', 'consumable', '↟', '#c9a36a', { container: 'bow', baseCap: 30 }),
  def('rupees', 'Rupees', 'consumable', '◆', '#5fe08a', { baseCap: 99, upgrades: [{ item: 'wallet', cap: 300 }] }),
  def('medallion', 'Medallion', 'collectible', '✪', '#ffb347'),
  def('heart', 'Heart Piece', 'collectible', '♥', '#ff6b81'),
  def('flag:victory', 'Victory', 'flag', '★', '#fff2a8'),
];

/** Tools that can be shuffled into the progression order. */
export const PROGRESSION_TOOLS: ItemId[] = ['sword', 'glove', 'bombBag', 'bow', 'flippers', 'hookshot', 'lantern', 'sundial', 'boat'];

/** Things that can beat an enemy, best first. */
export const WEAPONS: ItemId[] = ['sword', 'bow', 'bombBag'];

export interface GateSpec {
  gate: GateKind;
  req: Req;
  /** consumable spent by this gate, if any: a local source must be offered nearby */
  spends?: ItemId;
  label: string;
}

/** How an owned item can lock an edge. */
export const GATES: Record<ItemId, GateSpec> = {
  sword: { gate: 'bush', req: has('sword'), label: 'Thorn bushes' },
  glove: { gate: 'boulder', req: has('glove'), label: 'Heavy boulder' },
  bombBag: { gate: 'cracked', req: use('bombs'), spends: 'bombs', label: 'Cracked rock' },
  bow: { gate: 'eye', req: use('arrows'), spends: 'arrows', label: 'Eye switch gate' },
  flippers: { gate: 'water', req: has('flippers'), label: 'Deep water' },
  hookshot: { gate: 'chasm', req: has('hookshot'), label: 'Chasm' },
  lantern: { gate: 'dark', req: has('lantern'), label: 'Pitch-dark passage' },
  // free where time passes by itself (just wait for dusk); a real lock where it stands still
  sundial: { gate: 'moon', req: at('night'), label: 'Moon door' },
};

export function gateFor(item: ItemId): GateSpec | null {
  if (GATES[item]) return GATES[item];
  if (item.startsWith('bigkey:')) return { gate: 'bossdoor', req: has(item), label: 'Boss door' };
  if (item.startsWith('flag:favor')) return { gate: 'guard', req: has(item), label: 'Guard post' };
  return null;
}
