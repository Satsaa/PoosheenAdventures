// Scores are design judgments for the default World Builder. Evidence is tied to seeds 1–20.
exports.groups=[
 {name:'Exploration and water',now:6,fit:9,risk:7,importance:9,
  seen:'20 starts, 720 gameplay zones, 736 inner areas. Cold and heat can split routes and require equipment. 364 waterfall crossings describe flowing water. None gives a traversal action.',
  plan:'Let a flow line propose a directed descent. Test the lip, full width, downstream landing and safe return with the inventory available on arrival. Let bank, current and adjacent space affect the odds of a usable fall, a lookout, or a concealed entrance.',
  cost:'An accidental drop could bypass a dungeon or strand the player. Keep optional scenery cheap. Validate the entire chain when one fall feeds another.',
  test:'Trace a chain of falls both ways. Prove a safe return without assuming a future reward. Confirm that a protected route stays protected and that the flow follows diagonals.',
  refs:'gen.js • shapes.crossings, exposure.js, gameplay-regions.js, item-routes.js • survey. Rust web/src/map_api.rs • descend_waterfall follows drainage and falls back to a straight path.'},
 {name:'Crossings and movement',now:5,fit:8,risk:9,importance:10,
  seen:'179 of 315 bridges, 138 of 371 stairs and 58 of 144 openings are individually necessary for some access with all gear. 40 bridges stay local. Five voyages use ten docks, leaving 101 without a paired route. Removing launches alone cuts off 87 graph nodes across 18 worlds.',
  plan:'Give each crossing a measured benefit such as connecting new territory or saving a long walk. Let a berth serve a voyage or a visible local use. Use one bearing query for preview, collision, player movement and replay. Animate commitment, takeoff, arc, landing and recovery while preserving the exact radius.',
  cost:'An area edge only proves that some shot exists. It loses most valid bearings. Exact corner collision and landing ownership must agree across the JS and Rust runtimes. Rejecting a whole flower for one unsafe landing also suppresses useful sites.',
  test:'Replay every sampled arc boundary and both neighboring bearings through the solver and runtime. Check full masks, blockers, height budget, landing cell and route back. Test the actual walk saved when removing a local bridge.',
  refs:'crossings.js • bridgeNetwork, actions.js • sectors, fire and generate, item-draw.js • showPaths, item-routes.js • safeMoves. Rust content/src/moves.rs, web/src/map_api.rs and map_frame.rs.'},
 {name:'Settlements and buildings',now:4,fit:8,risk:6,importance:8,
  seen:'28 cities, 203 villages, 10 abandoned settlements, 1,536 buildings and 1,099 doors. Only 16 of 1,913 building floors contain a pickup. There are 81 shops and no trade checks. Elmton on seed 17 has a generated door isolated from the start.',
  plan:'Assign a settlement a reason to exist on a route, such as a service, information, refuge, alternate entrance or exchange. Let reachable frontage, passing traffic, terrain and neighboring services bias the buildings that can deliver it. Allow inaccessible decorative facades and reuse vacant premises for discoveries.',
  cost:'Every service needs a reachable interaction tile. Reusing the same shop in every settlement erases character. Required purchases introduce currency and resupply dependencies.',
  test:'Rebuild seed 17. The Garden hall at (271,82) faces (271,83). Area 32 has only entry:11/0 even with all gates removed. Check every assigned role after roads, walls, doors and equipment restrictions are final.',
  refs:'towns.json, settlement-grammar.js, architecture.js, landmarks.js • house shafts, interiors.js • plans, item-routes.js • portals.'},
 {name:'Caves, temples and dungeons',now:4,fit:9,risk:8,importance:10,
  seen:'76 caves, all with one exit. 75 have a gate, 60 have layers, 10 have chasms and only 13 hold any pickup. 155 of 192 cave gates occur in caves with no pickup. 183 dungeons span nine purposes, 18 connect two entrances. Of 100 temples, 25 lack a gate, pickup or movement anchor.',
  plan:'Let the outer graph request a change in what the player can do or understand. Grow inward from entrances and backward from the payoff until the paths meet. A cave can reveal a route, bypass a barrier, teach a launch, conceal a reward or open a return. Keep occasional incidental hollows. Evaluate rooms by the decisions they create.',
  cost:'A second entrance can defeat a protected cut. A chamber called a vault may be empty. Extra locked corridors increase effort even when the branch changes nothing. A long dive can look safe on a room graph and fail on tiles.',
  test:'For each intentional detour, compare reachability, time saved, knowledge or explicit reward before and after the visit. Solve all entrances, drops and returns at their first possible inventory. Simulate oxygen between real pockets with closed gates.',
  refs:'progression.js • dungeon roles, landmarks.js, interiors.js • plans, character, chambers and parts, oxygen.js • reach and fit. Shared entrances are assigned to dungeon complexes.'},
 {name:'Rewards, gates and encounters',now:3,fit:9,risk:8,importance:10,
  seen:'155 pickups and 727 gates solve from empty inventory. 671 gates individually protect at least one node with all gear. There are zero chest checks and zero default local state transitions. All 722 vault room labels describe shapes or room types. None promises loot.',
  plan:'Give each reward a stable check ID with a host, interaction tile, prerequisites, effects and persistent completion state. Hosts can include a chest, NPC, shop or discovery on the ground. Let the graph select a host that fits the encounter. Draw closed and opened states from that same ID.',
  cost:'Automatic collection overstates what a player can acquire. Branching purchases and spent resources can cause dead ends or inflate the search. Keep permanent gear monotone and solve limited state locally with explicit exits and recovery.',
  test:'Verify reach of the actual interaction side, take each reward exactly once, leave and reload. Reject self-locking placements, duplicate payouts and unrecoverable spending. Check that the proof still holds with optional checks skipped.',
  refs:'items.json, items.js • optional tools and validation, item-routes.js • solve, actions.js • encounters, item-draw.js. Rust pcore/src/types.rs • CheckKind, gen/src/dungeon.rs • chest placement, bake/src/objects.rs • both chest states.'}
];
const types={};
function rate(category,current,importance,problem,items){
  types[category]={current,importance,problem,items:items||{}};
}
rate('Start',8,10,'Single origin anchors each world. Validate the first useful decision from it.');
rate('Area',7,8,'Area membership helps planning. A zone alone gives no objective.');
rate('Region',7,7,'Terrain and gameplay biases influence opportunities. Check how often they alter a route.');
rate('Subregion',6,6,'Local bias can change opportunities. Names and boundaries alone give little feedback.');
rate('Landform',4,5,'Natural landmark. Can signal a destination or reveal a route.');
rate('Exposure',8,8,'A whole region or subregion can require protection. Show a warning on every entry side.');
rate('River',3,6,'The flow graph shapes water. A fork or outlet offers no direct player choice.',{
  Waterfall:[1,10,'Hydraulic geometry only. Connect descent, a safe landing and a route back.'],
  Confluence:[3,6,'Flow merges. A current or safe crossing would give it a use.']
});
rate('Source',3,5,'Feeds the river. No source-specific interaction.');
rate('Water body',5,7,'The lake mask constrains traversal and can host diving. An individual lake has no route objective.');
rate('bridge',7,9,'Real crossings. Measure time saved as well as newly reachable nodes.',{
  river:[7,9,'122 of 225 cut access when removed. Compare nearby walkable banks.'],
  water:[7,8,'53 of 85 cut access. Check endpoint approach and alternate routes.'],
  mountain:[7,8,'4 of 5 cut access. Very small sample. Verify elevation and chasm clearance.']
});
rate('opening',7,8,'A real passage. The graph sees connectivity, with little distinction between widths.');
rate('stairs',8,9,'Tier links provide elevation changes. Recheck nearby cheaper routes.');
rate('dock',3,8,'A pier does not imply a sailing route. Give unpaired piers a local reason to visit.');
rate('Travel',7,8,'Five paired routes. All five cut access when removed. Validate both berths with gear.');
rate('Anchor',5,10,'Aim uses a ring in JS. Runtime controls and collision still diverge.',{
 'Turbo flower':[4,9,'Only one anchor shows a +2 arc, seed 17 at (269,97). One anchor is unreachable.'],
 'Launch flower':[5,10,'11 anchors were unreachable. Normal distance 5, ascending distance 2.5, maximum climb 1.']
});
rate('Move',5,9,'One path can represent many bearings. Keep the true aim query for play.',{
 'Turbo launch':[5,9,'Range 10, ascending range 5, maximum climb 2. Show height and landing feedback.'],
 'Flower launch':[5,10,'Arbitrary bearings work in JS. Exact corner collision differs between sides.'],
 Grapple:[6,8,'First tagged target on a cardinal ray within 5. Show which anchor captures the ray.']
});
rate('Settlement',5,8,'Settlements influence placement. Many reachable streets lead to rooms without a service.');
rate('Public space',5,6,'Useful layout anchors. Check that public routes reach meaningful doors.');
rate('District',4,6,'Ward weights influence use and layout. District identity rarely changes player options.');
rate('Building',3,5,'Architectural use and optional floors. No distinct service in the default item plan.',{
 house:[5,7,'Eligible for a hidden dungeon connection. Verify the street and the return.'],
 shop:[2,9,'No priced inventory, vendor or transaction. 61 of 81 have a door.'],
 bazaar:[2,7,'No exchange or vendor. Separate optional trading from required purchases.'],
 inn:[2,7,'No rest or recovery action. Could support travel or return journeys.'],
 castle:[5,8,'Estate footprint and interior. No audience, defense or access objective.'],
 palace:[5,7,'Estate geometry. The approach has no court or audience interaction.'],
 abbey:[5,7,'Estate geometry. No sanctuary or discovery behavior.'],
 watchtower:[3,6,'No visibility or map discovery effect.'],
 archive:[3,6,'No information check. A clue could expose a previously overlooked route.'],
 shrine:[3,7,'Building label. No distinct activation or persistent blessing.'],
 gardenhall:[3,6,'The seed 17 Elmton example has a door but no route from the start.']
});
rate('Facade',7,8,'1,099 doors. An interior can be valid even when its street is unreachable.');
rate('Outside cave',4,9,'South-facing entrance leads to a self-contained floor. No through-cave contract.');
rate('Outside temple',5,7,'Exterior form varies. A sanctuary has no distinct encounter requirement.');
rate('Outside dungeon',7,9,'Graph-approved access. Communicate how the entrance works before entry.');
rate('Purpose',6,9,'Role biases placement and room growth. Verify that the player experiences the role.',{
 progression:[7,10,'Requires an unavoidable approach hurdle at planning time. Verify it against later abilities.'],
 regional:[6,8,'Low degree helps select a terminus. No explicit regional resolution.'],
 side:[4,7,'Proximity to a settlement stands in for a quest relationship.'],
 hidden:[4,7,'Entrance form biases secrecy. Discovery does not require player knowledge.'],
 challenge:[5,8,'Distance and branching bias difficulty. No measured encounter difficulty.'],
 early:[6,6,'Near the start. A smaller layout does not ensure a useful introduction.'],
 remote:[6,7,'Approach includes special geography. Check the return with current abilities.'],
 passage:[8,9,'Two entrances connect separated areas. Test traversal in both directions.'],
 shortcut:[7,8,'Two entrances substitute for a detour. Check time saved after every unlock.']
});
rate('Dungeon access',7,9,'Physical entrance with directed travel. Include all entrances when testing requirements.');
rate('Access mode',7,9,'Travel direction or return mechanism. Check access from both sides.',{
 drop:[7,10,'One-way ground hole. A separate way out must already work.'],
 light:[7,9,'Return through a light pedestal. Make the return visible from below.'],
 swim:[7,9,'Underwater entry. Check gear and oxygen, including alternate entrances.'],
 walk:[8,8,'South wall entrance. Test usable ground directly in front.']
});
rate('Interior',5,8,'Generated floor. Validate usable exits and the reason to visit.',{
 cave:[3,10,'63 of 76 have no pickup. All are single entrance. Most impose obstacles.'],
 house:[4,6,'1,913 building floors, 16 with a pickup. Check access before assigning a role.'],
 temple:[4,8,'17 of 100 have loot. 25 have neither a pickup, gate nor movement anchor.'],
 dungeon:[6,10,'67 of 183 have loot. 18 provide a passage or shortcut. No boss completion check.']
});
rate('Room',4,6,'A chamber has geometry and connections. No authored room interaction is implied.',{
 vault:[2,9,'A room label. No guaranteed reward host or unlock.'],
 grotto:[3,7,'A cave chamber. No distinct discovery or exit effect.']
});
rate('Seam',7,7,'A physical division can establish a graph edge. A door alone does not provide a challenge.');
rate('Hazard',5,8,'Chasms can host movement puzzles. They tend to interrupt optional loops.');
rate('Environment',7,9,'A submerged complex requires diving gear even through an alternate dry-looking entrance.');
rate('Resource',7,8,'Air refills on arrival. Oxygen budget 36, sector coverage within 17. Check timing pressure in play.');
rate('Portal',7,9,'Interior endpoint. Paired floors appear once at each end.');
rate('Pickup',6,9,'Automatically collected in the reachability proof. Needs a visible, persistent interaction.');
rate('Gate',6,8,'An inventory predicate on a route. Opening a route in the proof is not an animated state change.');
exports.types=types;
exports.missing=[
 [1,'Waterfall descent',10,'Rust has directed travel along flow. JS has no waterfall action.'],
 [1,'Bank entry or shore wading',7,'No default transition between walking and free swimming.'],
 [2,'Free-aim player flight',10,'JS has the bearing query and preview. Rust animates selected tile targets.'],
 [2,'One-way ledge jump',7,'Broken footholds impose a climbing check. A drop edge is a different action.'],
 [2,'Beanstalk',4,'Vertical travel style in Rust. No matching default action.'],
 [2,'Updraft',5,'Legacy JS feature. No active launch volume.'],
 [3,'Shop transaction',9,'Shop buildings exist. There is no priced check.'],
 [3,'NPC reward or dialogue',8,'No actor, conversation state or handoff.'],
 [3,'Service or quest giver',8,'No link between settlement demand and a persistent task.'],
 [4,'Cave passage',10,'Shared complexes currently belong to dungeon plans.'],
 [4,'Sanctum encounter',6,'Temple geometry can include a sanctum. No corresponding completion action.'],
 [4,'Boss',9,'No encounter or persistent victory check.'],
 [4,'Enemy',7,'No active enemy encounter or drop in the default graph.'],
 [5,'Chest',10,'Rust has chest checks and two poses. JS rewards have no container.'],
 [5,'Heart reward',5,'Legacy reward type. No default health progression.'],
 [5,'Currency reward',6,'Rust side chests can contain currency. No default economy.'],
 [5,'Renewable supply',7,'No refill source for persistent consumables. Air pockets have their own rules.'],
 [5,'Switch',8,'Custom actions support state, but no default switch is generated.'],
 [5,'Eye target',6,'No target-sensitive gate in the default rules.'],
 [5,'Small-key lock',7,'No spendable key check.'],
 [5,'Boss door',8,'No boss-key or encounter prerequisite.'],
 [5,'Seal',6,'No persistent seal release.'],
 [5,'Guard',6,'No actor-based permission gate.'],
 [5,'Day gate',5,'No time phase in the default route graph.'],
 [5,'Night gate',5,'No time phase in the default route graph.'],
 [5,'Clear enemies gate',7,'No encounter-clear flag.']
];
