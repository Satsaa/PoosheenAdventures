# Poosheen Adventures · Graph audit

Default JS World Builder, seeds 1–20 at 320 × 240. [Interactive tables](index.html) · [Instance census](points.csv) · [Per-world statistics](stats.json)

Scores use 0–10. Current viability measures support for meaningful play. Proposed viability measures feasibility of the approach. Severity measures harm and importance measures impact on exploration. All scores are judgments.

## Findings

### 1 · Exploration and water

**Current viability 6 · Proposed viability 9 · Severity 7 · Importance 9**

20 starts, 720 gameplay zones, 736 inner areas. Cold and heat can split routes and require equipment. 364 waterfall crossings describe flowing water. None gives a traversal action.

Let a flow line propose a directed descent. Test the lip, full width, downstream landing and safe return with the inventory available on arrival. Let bank, current and adjacent space affect the odds of a usable fall, a lookout, or a concealed entrance.

**Failure modes** — An accidental drop could bypass a dungeon or strand the player. Keep optional scenery cheap. Validate the entire chain when one fall feeds another.

**Verification** — Trace a chain of falls both ways. Prove a safe return without assuming a future reward. Confirm that a protected route stays protected and that the flow follows diagonals.

gen.js • shapes.crossings, exposure.js, gameplay-regions.js, item-routes.js • survey. Rust web/src/map_api.rs • descend_waterfall follows drainage and falls back to a straight path.

### 2 · Crossings and movement

**Current viability 5 · Proposed viability 8 · Severity 9 · Importance 10**

179 of 315 bridges, 138 of 371 stairs and 58 of 144 openings are individually necessary for some access with all gear. 40 bridges stay local. Five voyages use ten docks, leaving 101 without a paired route. Removing launches alone cuts off 87 graph nodes across 18 worlds.

Give each crossing a measured benefit such as connecting new territory or saving a long walk. Let a berth serve a voyage or a visible local use. Use one bearing query for preview, collision, player movement and replay. Animate commitment, takeoff, arc, landing and recovery while preserving the exact radius.

**Failure modes** — An area edge only proves that some shot exists. It loses most valid bearings. Exact corner collision and landing ownership must agree across the JS and Rust runtimes. Rejecting a whole flower for one unsafe landing also suppresses useful sites.

**Verification** — Replay every sampled arc boundary and both neighboring bearings through the solver and runtime. Check full masks, blockers, height budget, landing cell and route back. Test the actual walk saved when removing a local bridge.

crossings.js • bridgeNetwork, actions.js • sectors, fire and generate, item-draw.js • showPaths, item-routes.js • safeMoves. Rust content/src/moves.rs, web/src/map_api.rs and map_frame.rs.

### 3 · Settlements and buildings

**Current viability 4 · Proposed viability 8 · Severity 6 · Importance 8**

28 cities, 203 villages, 10 abandoned settlements, 1,536 buildings and 1,099 doors. Only 16 of 1,913 building floors contain a pickup. There are 81 shops and no trade checks. Elmton on seed 17 has a generated door isolated from the start.

Assign a settlement a reason to exist on a route, such as a service, information, refuge, alternate entrance or exchange. Let reachable frontage, passing traffic, terrain and neighboring services bias the buildings that can deliver it. Allow inaccessible decorative facades and reuse vacant premises for discoveries.

**Failure modes** — Every service needs a reachable interaction tile. Reusing the same shop in every settlement erases character. Required purchases introduce currency and resupply dependencies.

**Verification** — Rebuild seed 17. The Garden hall at (271,82) faces (271,83). Area 32 has only entry:11/0 even with all gates removed. Check every assigned role after roads, walls, doors and equipment restrictions are final.

towns.json, settlement-grammar.js, architecture.js, landmarks.js • house shafts, interiors.js • plans, item-routes.js • portals.

### 4 · Caves, temples and dungeons

**Current viability 4 · Proposed viability 9 · Severity 8 · Importance 10**

76 caves, all with one exit. 75 have a gate, 60 have layers, 10 have chasms and only 13 hold any pickup. 155 of 192 cave gates occur in caves with no pickup. 183 dungeons span nine purposes, 18 connect two entrances. Of 100 temples, 25 lack a gate, pickup or movement anchor.

Let the outer graph request a change in what the player can do or understand. Grow inward from entrances and backward from the payoff until the paths meet. A cave can reveal a route, bypass a barrier, teach a launch, conceal a reward or open a return. Keep occasional incidental hollows. Evaluate rooms by the decisions they create.

**Failure modes** — A second entrance can defeat a protected cut. A chamber called a vault may be empty. Extra locked corridors increase effort even when the branch changes nothing. A long dive can look safe on a room graph and fail on tiles.

**Verification** — For each intentional detour, compare reachability, time saved, knowledge or explicit reward before and after the visit. Solve all entrances, drops and returns at their first possible inventory. Simulate oxygen between real pockets with closed gates.

progression.js • dungeon roles, landmarks.js, interiors.js • plans, character, chambers and parts, oxygen.js • reach and fit. Shared entrances are assigned to dungeon complexes.

### 5 · Rewards, gates and encounters

**Current viability 3 · Proposed viability 9 · Severity 8 · Importance 10**

155 pickups and 727 gates solve from empty inventory. 671 gates individually protect at least one node with all gear. There are zero chest checks and zero default local state transitions. All 722 vault room labels describe shapes or room types. None promises loot.

Give each reward a stable check ID with a host, interaction tile, prerequisites, effects and persistent completion state. Hosts can include a chest, NPC, shop or discovery on the ground. Let the graph select a host that fits the encounter. Draw closed and opened states from that same ID.

**Failure modes** — Automatic collection overstates what a player can acquire. Branching purchases and spent resources can cause dead ends or inflate the search. Keep permanent gear monotone and solve limited state locally with explicit exits and recovery.

**Verification** — Verify reach of the actual interaction side, take each reward exactly once, leave and reload. Reject self-locking placements, duplicate payouts and unrecoverable spending. Check that the proof still holds with optional checks skipped.

items.json, items.js • optional tools and validation, item-routes.js • solve, actions.js • encounters, item-draw.js. Rust pcore/src/types.rs • CheckKind, gen/src/dungeon.rs • chest placement, bake/src/objects.rs • both chest states.

## Point inventory

Each type has one row. A location can contain many records, including a door, room, check and connector. Counts exclude rejected candidates and individual terrain tiles. Move counts are example paths retained for reachability. Zero can mean unobserved. Rows marked absent identify missing interactions.

### 1 · Exploration and water

| Class | Type | Count | Worlds | Viability | Importance | Finding |
|---|---|---:|---:|---:|---:|---|
| Absent | Waterfall descent | 0 | 0 | 0 | 10 | Rust has directed travel along flow. JS has no waterfall action. |
| River | Waterfall | 364 | 20 | 1 | 10 | Hydraulic geometry only. Connect descent, a safe landing and a route back. |
| Start | Player | 20 | 20 | 8 | 10 | Single origin anchors each world. Validate the first useful decision from it. |
| Area | Gameplay zone | 720 | 20 | 7 | 8 | Area membership helps planning. A zone alone gives no objective. |
| Area | Inner area | 736 | 20 | 7 | 8 | Area membership helps planning. A zone alone gives no objective. |
| Exposure | Extreme heat | 51 | 17 | 8 | 8 | A whole region or subregion can require protection. Show a warning on every entry side. |
| Exposure | Severe cold | 110 | 18 | 8 | 8 | A whole region or subregion can require protection. Show a warning on every entry side. |
| Absent | Bank entry or shore wading | 0 | 0 | 0 | 7 | No default transition between walking and free swimming. |
| Region | coast | 25 | 14 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | desert | 33 | 19 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | forest | 106 | 20 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | highland | 72 | 20 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | hills | 27 | 17 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | lake | 8 | 6 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | marsh | 68 | 19 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | meadow | 96 | 20 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | peak | 28 | 17 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | taiga | 73 | 20 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Region | tundra | 59 | 19 | 7 | 7 | Terrain and gameplay biases influence opportunities. Check how often they alter a route. |
| Water body | Lake component | 63 | 19 | 5 | 7 | The lake mask constrains traversal and can host diving. An individual lake has no route objective. |
| River | Confluence | 69 | 19 | 3 | 6 | Flow merges. A current or safe crossing would give it a use. |
| River | Fork | 4 | 4 | 3 | 6 | The flow graph shapes water. A fork or outlet offers no direct player choice. |
| River | Lake inlet | 38 | 13 | 3 | 6 | The flow graph shapes water. A fork or outlet offers no direct player choice. |
| River | Sea mouth | 172 | 20 | 3 | 6 | The flow graph shapes water. A fork or outlet offers no direct player choice. |
| Subregion | badlands | 13 | 6 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | bluff | 0 | 0 | 6 | 6 | Configured, absent from this sample. Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | bog | 96 | 17 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | cedar hollow | 50 | 16 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | clearing | 93 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | coastal plain | 43 | 12 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | conifer woods | 118 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | dale | 27 | 12 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | downs | 49 | 12 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | dunes | 87 | 17 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | escarpment | 90 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | fen | 59 | 15 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | field | 170 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | floodplain | 68 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | frost crags | 34 | 15 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | headland | 9 | 5 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | heath | 80 | 16 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | hummocks | 14 | 10 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | lake water | 31 | 11 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | lowland | 0 | 0 | 6 | 6 | Configured, absent from this sample. Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | mesa | 93 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | oasis | 7 | 5 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | pass | 6 | 5 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | pasture | 100 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | pine glade | 42 | 18 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | reed beds | 0 | 0 | 6 | 6 | Configured, absent from this sample. Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | ridge | 17 | 8 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | salt flats | 9 | 7 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | scree | 160 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | shore | 56 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | slopes | 25 | 12 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | snowfield | 59 | 17 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | summit | 24 | 12 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | thicket | 126 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | upland | 199 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | valley | 193 | 20 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | waterway | 58 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Subregion | woods | 134 | 19 | 6 | 6 | Local bias can change opportunities. Names and boundaries alone give little feedback. |
| Landform | basin | 218 | 20 | 4 | 5 | Natural landmark. Can signal a destination or reveal a route. |
| Landform | knoll | 276 | 20 | 4 | 5 | Natural landmark. Can signal a destination or reveal a route. |
| Landform | pool | 31 | 16 | 4 | 5 | Natural landmark. Can signal a destination or reveal a route. |
| Landform | ridge | 496 | 20 | 4 | 5 | Natural landmark. Can signal a destination or reveal a route. |
| Source | lake | 32 | 18 | 3 | 5 | Feeds the river. No source-specific interaction. |
| Source | spring | 244 | 20 | 3 | 5 | Feeds the river. No source-specific interaction. |

### 2 · Crossings and movement

| Class | Type | Count | Worlds | Viability | Importance | Finding |
|---|---|---:|---:|---:|---:|---|
| Absent | Free-aim player flight | 0 | 0 | 0 | 10 | JS has the bearing query and preview. Rust animates selected tile targets. |
| Anchor | Launch flower | 1419 | 20 | 5 | 10 | 11 anchors were unreachable. Normal distance 5, ascending distance 2.5, maximum climb 1. |
| Move | Flower launch | 2414 | 20 | 5 | 10 | Arbitrary bearings work in JS. Exact corner collision differs between sides. |
| Anchor | Turbo flower | 134 | 19 | 4 | 9 | Only one anchor shows a +2 arc, seed 17 at (269,97). One anchor is unreachable. |
| bridge | river | 225 | 20 | 7 | 9 | 122 of 225 cut access when removed. Compare nearby walkable banks. |
| Move | Turbo launch | 229 | 19 | 5 | 9 | Range 10, ascending range 5, maximum climb 2. Show height and landing feedback. |
| stairs | North | 230 | 20 | 8 | 9 | Tier links provide elevation changes. Recheck nearby cheaper routes. |
| stairs | South | 141 | 20 | 8 | 9 | Tier links provide elevation changes. Recheck nearby cheaper routes. |
| bridge | mountain | 5 | 5 | 7 | 8 | 4 of 5 cut access. Very small sample. Verify elevation and chasm clearance. |
| bridge | water | 85 | 20 | 7 | 8 | 53 of 85 cut access. Check endpoint approach and alternate routes. |
| dock | complex | 39 | 15 | 3 | 8 | A pier does not imply a sailing route. Give unpaired piers a local reason to visit. |
| dock | simple | 72 | 19 | 3 | 8 | A pier does not imply a sailing route. Give unpaired piers a local reason to visit. |
| Move | Grapple | 212 | 20 | 6 | 8 | First tagged target on a cardinal ray within 5. Show which anchor captures the ray. |
| opening | 1 wide | 15 | 10 | 7 | 8 | A real passage. The graph sees connectivity, with little distinction between widths. |
| opening | 2 wide | 116 | 20 | 7 | 8 | A real passage. The graph sees connectivity, with little distinction between widths. |
| opening | 3 wide | 7 | 6 | 7 | 8 | A real passage. The graph sees connectivity, with little distinction between widths. |
| opening | 4 wide | 3 | 3 | 7 | 8 | A real passage. The graph sees connectivity, with little distinction between widths. |
| opening | 5 wide | 3 | 3 | 7 | 8 | A real passage. The graph sees connectivity, with little distinction between widths. |
| Travel | Voyage | 5 | 5 | 7 | 8 | Five paired routes. All five cut access when removed. Validate both berths with gear. |
| Absent | One-way ledge jump | 0 | 0 | 0 | 7 | Broken footholds impose a climbing check. A drop edge is a different action. |
| Absent | Updraft | 0 | 0 | 0 | 5 | Legacy JS feature. No active launch volume. |
| Absent | Beanstalk | 0 | 0 | 0 | 4 | Vertical travel style in Rust. No matching default action. |

### 3 · Settlements and buildings

| Class | Type | Count | Worlds | Viability | Importance | Finding |
|---|---|---:|---:|---:|---:|---|
| Absent | Shop transaction | 0 | 0 | 0 | 9 | Shop buildings exist. There is no priced check. |
| Building | shop | 81 | 20 | 2 | 9 | 61 with doors. No priced inventory, vendor or transaction. 61 of 81 have a door. |
| Absent | NPC reward or dialogue | 0 | 0 | 0 | 8 | No actor, conversation state or handoff. |
| Absent | Service or quest giver | 0 | 0 | 0 | 8 | No link between settlement demand and a persistent task. |
| Building | castle | 16 | 10 | 5 | 8 | 16 with doors. Estate footprint and interior. No audience, defense or access objective. |
| Facade | South door | 1099 | 20 | 7 | 8 | 1,099 doors. An interior can be valid even when its street is unreachable. |
| Settlement | city | 28 | 14 | 5 | 8 | Settlements influence placement. Many reachable streets lead to rooms without a service. |
| Settlement | village | 203 | 20 | 5 | 8 | Settlements influence placement. Many reachable streets lead to rooms without a service. |
| Building | abbey | 8 | 5 | 5 | 7 | 8 with doors. Estate geometry. No sanctuary or discovery behavior. |
| Building | bazaar | 67 | 18 | 2 | 7 | 47 with doors. No exchange or vendor. Separate optional trading from required purchases. |
| Building | house | 618 | 20 | 5 | 7 | 432 with doors. Eligible for a hidden dungeon connection. Verify the street and the return. |
| Building | inn | 47 | 18 | 2 | 7 | 34 with doors. No rest or recovery action. Could support travel or return journeys. |
| Building | palace | 5 | 4 | 5 | 7 | 5 with doors. Estate geometry. The approach has no court or audience interaction. |
| Building | shrine | 56 | 20 | 3 | 7 | 34 with doors. Building label. No distinct activation or persistent blessing. |
| Building | archive | 49 | 18 | 3 | 6 | 40 with doors. No information check. A clue could expose a previously overlooked route. |
| Building | gardenhall | 56 | 19 | 3 | 6 | 42 with doors. The seed 17 Elmton example has a door but no route from the start. |
| Building | watchtower | 45 | 14 | 3 | 6 | 29 with doors. No visibility or map discovery effect. |
| District | civic | 7 | 7 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | crafts | 15 | 8 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | gardens | 4 | 3 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | market | 28 | 14 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | residential | 44 | 14 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | riverfront | 8 | 7 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | temple | 12 | 6 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| District | village | 207 | 20 | 4 | 6 | Ward weights influence use and layout. District identity rarely changes player options. |
| Public space | Road exit | 790 | 20 | 5 | 6 | Useful layout anchors. Check that public routes reach meaningful doors. |
| Public space | Square | 231 | 20 | 5 | 6 | Useful layout anchors. Check that public routes reach meaningful doors. |
| Building | barn | 67 | 18 | 3 | 5 | 49 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | bathhouse | 41 | 14 | 3 | 5 | 29 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | courtyard | 42 | 14 | 3 | 5 | 32 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | guildhall | 46 | 17 | 3 | 5 | 33 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | hall | 66 | 18 | 3 | 5 | 48 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | lodge | 55 | 17 | 3 | 5 | 37 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | longhouse | 39 | 17 | 3 | 5 | 26 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | rowhouse | 55 | 18 | 3 | 5 | 42 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | warehouse | 25 | 14 | 3 | 5 | 17 with doors. Architectural use and optional floors. No distinct service in the default item plan. |
| Building | workshop | 52 | 15 | 3 | 5 | 38 with doors. Architectural use and optional floors. No distinct service in the default item plan. |

### 4 · Caves, temples and dungeons

| Class | Type | Count | Worlds | Viability | Importance | Finding |
|---|---|---:|---:|---:|---:|---|
| Absent | Cave passage | 0 | 0 | 0 | 10 | Shared complexes currently belong to dungeon plans. |
| Access mode | drop | 5 | 5 | 7 | 10 | One-way ground hole. A separate way out must already work. |
| Interior | cave | 76 | 18 | 3 | 10 | 63 of 76 have no pickup. All are single entrance. Most impose obstacles. |
| Interior | dungeon | 183 | 20 | 6 | 10 | 67 of 183 have loot. 18 provide a passage or shortcut. No boss completion check. |
| Purpose | progression | 104 | 20 | 7 | 10 | Requires an unavoidable approach hurdle at planning time. Verify it against later abilities. |
| Absent | Boss | 0 | 0 | 0 | 9 | No encounter or persistent victory check. |
| Access mode | light | 175 | 20 | 7 | 9 | Return through a light pedestal. Make the return visible from below. |
| Access mode | swim | 10 | 8 | 7 | 9 | Underwater entry. Check gear and oxygen, including alternate entrances. |
| Dungeon access | dive | 10 | 8 | 7 | 9 | Physical entrance with directed travel. Include all entrances when testing requirements. |
| Dungeon access | house | 22 | 13 | 7 | 9 | Physical entrance with directed travel. Include all entrances when testing requirements. |
| Dungeon access | shaft | 158 | 20 | 7 | 9 | Physical entrance with directed travel. Include all entrances when testing requirements. |
| Dungeon access | wall | 11 | 9 | 7 | 9 | Physical entrance with directed travel. Include all entrances when testing requirements. |
| Environment | Submerged | 17 | 12 | 7 | 9 | A submerged complex requires diving gear even through an alternate dry-looking entrance. |
| Outside cave | fissure | 76 | 18 | 4 | 9 | South-facing entrance leads to a self-contained floor. No through-cave contract. |
| Outside dungeon | dive | 10 | 8 | 7 | 9 | Graph-approved access. Communicate how the entrance works before entry. |
| Outside dungeon | fissure | 11 | 9 | 7 | 9 | Graph-approved access. Communicate how the entrance works before entry. |
| Outside dungeon | shaft | 158 | 20 | 7 | 9 | Graph-approved access. Communicate how the entrance works before entry. |
| Portal | dive | 10 | 8 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | door | 1199 | 20 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | down | 22 | 13 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | shaft | 180 | 20 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | stairs-down | 814 | 20 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | stairs-up | 814 | 20 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Portal | wall | 87 | 18 | 7 | 9 | Interior endpoint. Paired floors appear once at each end. |
| Purpose | passage | 11 | 9 | 8 | 9 | Two entrances connect separated areas. Test traversal in both directions. |
| Room | vault | 722 | 20 | 2 | 9 | A room label. No guaranteed reward host or unlock. |
| Access mode | walk | 11 | 9 | 8 | 8 | South wall entrance. Test usable ground directly in front. |
| Hazard | Chasm | 30 | 15 | 5 | 8 | Chasms can host movement puzzles. They tend to interrupt optional loops. |
| Interior | temple | 100 | 19 | 4 | 8 | 17 of 100 have loot. 25 have neither a pickup, gate nor movement anchor. |
| Purpose | challenge | 8 | 7 | 5 | 8 | Distance and branching bias difficulty. No measured encounter difficulty. |
| Purpose | regional | 11 | 10 | 6 | 8 | Low degree helps select a terminus. No explicit regional resolution. |
| Purpose | shortcut | 7 | 6 | 7 | 8 | Two entrances substitute for a detour. Check time saved after every unlock. |
| Resource | Air pocket | 225 | 12 | 7 | 8 | Air refills on arrival. Oxygen budget 36, sector coverage within 17. Check timing pressure in play. |
| Absent | Enemy | 0 | 0 | 0 | 7 | No active enemy encounter or drop in the default graph. |
| Outside temple | fortified | 27 | 13 | 5 | 7 | Exterior form varies. A sanctuary has no distinct encounter requirement. |
| Outside temple | hall | 6 | 6 | 5 | 7 | Exterior form varies. A sanctuary has no distinct encounter requirement. |
| Outside temple | rock sanctuary | 5 | 3 | 5 | 7 | Exterior form varies. A sanctuary has no distinct encounter requirement. |
| Outside temple | winged | 62 | 19 | 5 | 7 | Exterior form varies. A sanctuary has no distinct encounter requirement. |
| Purpose | hidden | 4 | 4 | 4 | 7 | Entrance form biases secrecy. Discovery does not require player knowledge. |
| Purpose | remote | 4 | 4 | 6 | 7 | Approach includes special geography. Check the return with current abilities. |
| Purpose | side | 31 | 13 | 4 | 7 | Proximity to a settlement stands in for a quest relationship. |
| Room | grotto | 168 | 18 | 3 | 7 | A cave chamber. No distinct discovery or exit effect. |
| Seam | corridor | 981 | 20 | 7 | 7 | A physical division can establish a graph edge. A door alone does not provide a challenge. |
| Seam | door | 3758 | 20 | 7 | 7 | A physical division can establish a graph edge. A door alone does not provide a challenge. |
| Seam | Layer stairs | 114 | 17 | 7 | 7 | A physical division can establish a graph edge. A door alone does not provide a challenge. |
| Absent | Sanctum encounter | 0 | 0 | 0 | 6 | Temple geometry can include a sanctum. No corresponding completion action. |
| Interior | house | 1913 | 20 | 4 | 6 | 1,913 building floors, 16 with a pickup. Check access before assigning a role. |
| Purpose | early | 3 | 3 | 6 | 6 | Near the start. A smaller layout does not ensure a useful introduction. |
| Room | Building room | 4017 | 20 | 4 | 6 | A chamber has geometry and connections. No authored room interaction is implied. |
| Room | entry | 359 | 20 | 4 | 6 | A chamber has geometry and connections. No authored room interaction is implied. |
| Room | gallery | 886 | 20 | 4 | 6 | A chamber has geometry and connections. No authored room interaction is implied. |
| Room | hall | 772 | 20 | 4 | 6 | A chamber has geometry and connections. No authored room interaction is implied. |

### 5 · Rewards, gates and encounters

| Class | Type | Count | Worlds | Viability | Importance | Finding |
|---|---|---:|---:|---:|---:|---|
| Absent | Chest | 0 | 0 | 0 | 10 | Rust has chest checks and two poses. JS rewards have no container. |
| Pickup | Breaker | 20 | 20 | 6 | 9 | Grants break. 2 available at the start. No chest. |
| Pickup | Briar blade | 15 | 15 | 6 | 9 | Grants cut. 7 available at the start. No chest. |
| Pickup | Climbing line | 19 | 19 | 6 | 9 | Grants climb. 3 available at the start. No chest. |
| Pickup | Desert tunic | 17 | 17 | 6 | 9 | Grants cooling. 1 available at the start. No chest. |
| Pickup | Ember rod | 6 | 6 | 6 | 9 | Grants burn + light. 1 available at the start. No chest. |
| Pickup | Grappling hook | 16 | 16 | 6 | 9 | Grants grapple. 0 available at the start. No chest. |
| Pickup | Scuba mask | 12 | 12 | 6 | 9 | Grants dive. 1 available at the start. No chest. |
| Pickup | Stone gloves | 20 | 20 | 6 | 9 | Grants lift. 6 available at the start. No chest. |
| Pickup | Sun lamp | 14 | 14 | 6 | 9 | Grants light. 8 available at the start. No chest. |
| Pickup | Winter tunic | 16 | 16 | 6 | 9 | Grants warmth. 7 available at the start. No chest. |
| Absent | Boss door | 0 | 0 | 0 | 8 | No boss-key or encounter prerequisite. |
| Absent | Switch | 0 | 0 | 0 | 8 | Custom actions support state, but no default switch is generated. |
| Gate | Broken footholds | 39 | 17 | 6 | 8 | Needs climb. 2 bypassable with full gear. |
| Gate | Collapsed arch | 239 | 20 | 6 | 8 | Needs lift or break. 23 bypassable with full gear. |
| Gate | Cracked stone | 47 | 18 | 6 | 8 | Needs break. 5 bypassable with full gear. |
| Gate | Dark shaft | 41 | 17 | 6 | 8 | Needs light + climb. 1 bypassable with full gear. |
| Gate | Fallen lintel | 58 | 17 | 6 | 8 | Needs lift. 1 bypassable with full gear. |
| Gate | Rockfall | 66 | 19 | 6 | 8 | Needs lift or break. 4 bypassable with full gear. |
| Gate | Rootbound boulders | 37 | 18 | 6 | 8 | Needs cut + lift or burn + lift. 6 bypassable with full gear. |
| Gate | Rough passage | 2 | 2 | 6 | 8 | Needs light. 0 bypassable with full gear. |
| Gate | Thorns | 113 | 20 | 6 | 8 | Needs cut or burn. 10 bypassable with full gear. |
| Gate | Unlit passage | 85 | 20 | 6 | 8 | Needs light. 4 bypassable with full gear. |
| Absent | Clear enemies gate | 0 | 0 | 0 | 7 | No encounter-clear flag. |
| Absent | Renewable supply | 0 | 0 | 0 | 7 | No refill source for persistent consumables. Air pockets have their own rules. |
| Absent | Small-key lock | 0 | 0 | 0 | 7 | No spendable key check. |
| Absent | Currency reward | 0 | 0 | 0 | 6 | Rust side chests can contain currency. No default economy. |
| Absent | Eye target | 0 | 0 | 0 | 6 | No target-sensitive gate in the default rules. |
| Absent | Guard | 0 | 0 | 0 | 6 | No actor-based permission gate. |
| Absent | Seal | 0 | 0 | 0 | 6 | No persistent seal release. |
| Absent | Day gate | 0 | 0 | 0 | 5 | No time phase in the default route graph. |
| Absent | Heart reward | 0 | 0 | 0 | 5 | Legacy reward type. No default health progression. |
| Absent | Night gate | 0 | 0 | 0 | 5 | No time phase in the default route graph. |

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
