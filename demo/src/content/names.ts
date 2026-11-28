// Name pools: places, people, quest things.
export const DUNGEON_NAMES = ['Temple of Naps', 'Baddie Keep', 'Hollow Bellows', 'Catacomb of Crumbs', 'Yarnspire'];
// (Toud is the Elder, so the name is not in the pool)
export const NPC_NAMES = ['Bober', 'Nibbles', 'Tutel', 'Monke', 'Hanko', 'Mimsy', 'Old Purrl', 'Biscuit'];
export const QUEST_ITEMS = [
  ['Lost Mitten', '🧤'], ['Honey Jar', '🍯'], ['Polished Shell', '🐚'], ['Lucky Acorn', '🌰'], ['Warm Scarf', '🧣'], ['Brass Bell', '🔔'],
] as const;

export const ISLAND_NAMES = ['Tuna Cay', 'Sardine Isle', 'Catnip Atoll', 'Whisker Key', 'Saucer Isle', 'Kibble Rock', 'Mackerel Isle', 'Yarnball Atoll', 'Nap Island', 'Anchovy Cay', 'Purrl Island', 'Hairball Holm'];
/** Names of what lies outside the land, by FILL kind (1 ocean, 2 range, 3 thicket, 4 wastes). */
export const FILLER_NAMES: Record<number, string[]> = {
  1: ['The Saucer Sea', 'Milkwater Deep', 'Tuna Reach', 'The Long Blue'],
  2: ['The Grumble Wall', 'Scratchpost Spires', 'The Cold Shoulders'],
  3: ['The Tanglewall', 'Hairball Thicket', 'Bramblehold'],
  4: ['The Empty Bowl', 'Litterbox Flats', 'The Dry Dish'],
};
export const FERRY_NAMES = ['Salty', 'Old Barnacle', 'Captain Purr', 'Driftwood', 'Skipper Mew'];

/** Regions that are built rather than grown. */
export const CASTLE_NAMES = ['Castle Grumblepaw', 'Fort Hiss', 'Clawstone Keep', 'Castle Fluffington', 'The Scratching Post'];
export const TOWN_NAMES = ['Mewton', 'Purrlington', 'Whiskerby', 'Tabby Cross', 'Nappington', 'Kibbleford'];
export const TOWN_LINES = [
  'Lovely day for a nap in the square.',
  'They say the castle guards never sleep. Imagine.',
  'My cousin sailed out to the islands and came back with a tan.',
  'If you find a yarn ball, somebody around here knits.',
  'The caves under the border? Quicker than the road, if you are not afraid of the dark.',
  'I counted the stairs in the old temple once. Lost count on the second floor down.',
];
