## Rust reference

These are the complete object, check, place and gate vocabularies in [pcore](../../rust/crates/pcore/src/types.rs). This table maps the Rust names to the closest active JS concept. Similar names do not guarantee equivalent gameplay. Rust spawn frequencies were outside the census.

| Rust family | Members | World Builder counterpart or gap |
|---|---|---|
| Object | Start, Gate, Entrance, Stairs | Start, route requirement, portal, tier connection |
| Object | Chest, Npc, Source, Boss, Enemy | No matching reward container, conversation, renewable supply, boss or enemy object |
| Object | Ledge | Climb checks and one-way holes have different semantics |
| Check | Ground | Loose pickup |
| Check | Chest, Npc, Shop, Boss | No container, actor, purchase or victory check |
| Place | House, Shop, Shrine | Building uses, with optional south doors |
| Place | Cave, Grotto, Dungeon, Sanctum | Cave floor, chamber, dungeon, temple architecture. A sanctum is not a completion event |
| Place | StairsDown, StairsUp, Exit, Pedestal | Floor links, return portals and light returns |
| Place | Dock, LaunchFlower, Beanstalk | Pier, bearing-based flower, no beanstalk |
| Gate | Open, Stairs, Portal, Dock | Ordinary links, tier routes, interior transitions and paired voyages |
| Gate | Bush, Boulder, Cracked, Dark | Thorns, rockfall, cracked stone and light requirements |
| Gate | Water, Shore, Waterfall | Water affects placement, crossing and diving. No matching surface swimming or waterfall route |
| Gate | Chasm, Ledge | Gap actions and climb checks. No generic ledge jump |
| Gate | Eye, Locked, Bossdoor, Seal, Guard | No default target, key, boss, seal or permission check |
| Gate | Moon, Sun, Foes | No default time or encounter-clear check |
| Move | LaunchFlower, Hookshot | The Rust radius-4 disc accepts selected tiles. JS uses fixed radii, including turbo. Both have a cardinal pull |
| Legacy JS | Town, dungeon, stairsDown, updraft, cave, landforms | Towns correspond to settlements. Old stairs to a separate world and updrafts have no equivalent in the active builder |

The older [Rust dungeon generator](../../rust/crates/gen/src/dungeon.rs) gives chests a check ID. The [baker](../../rust/crates/bake/src/objects.rs) produces closed and opened states. The [legacy JS generator](../gen.js) also contains chests. The [active pipeline](../objects.js) constructs its rewards through [items.js](../items.js).

## Reproduction

Run `node survey.cjs` from this folder to rebuild the counts and tables. Run `node flower-probe.cjs` to reproduce the exact-angle discrepancies. Written assessments and ratings are tied to the audited revision. Each sample uses defaults with an explicit 320 × 240 world. A floor ID means local coordinates, including floor 0. Eligibility scopes use IDs. Cut counts measure nodes lost when suppressing one site with all generated gear. A local bridge can shorten a walk even at zero cut. Air, time and player decisions need separate simulation.
