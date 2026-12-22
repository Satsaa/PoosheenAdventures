# Graph grammar

The World Builder uses a directed multigraph. Nodes and edges have IDs and types. Edges can share endpoints, so several possible spans can compete to serve the same destination. The reusable engine lives in [graph-grammar.js](graph-grammar.js). A rule can survey a footprint before committing its graph edit. A rejected site consumes no land.

## Regions and subregions

Enable **Settings → Regions → Region grammar** and press **Build**. The switch is saved locally and starts off to preserve the existing geography method. In code, pass `{regionGrammar: true}` to the builder. Both modes use the same world object rules.

[Regional rules](region-grammar.js) start with small patches grown over the terrain. A border edge records the length of their shared sides and how much of that boundary is a wall. Two corners meeting at a point have no edge.

- **Settle** starts a region. Climate, moisture, elevation and local relief weight its possible biomes. Physical lake, coast and peak sites keep their assigned type.
- **Join** extends a neighbouring territory. A long common border, little change in elevation and a small patch favour joining. Adjacent patches of the same biome coalesce.
- **Divide** starts a subregion inside its parent. **Join** can also extend a matching locality within that parent. Naming runs on the resulting localities.

With region influence enabled, the preliminary region graph also feeds the existing terrain pass. Changes to the switch can then alter relief and rivers. Region-specific terrain settings can have the same effect. With both effects absent the builder reuses the terrain, recalculates territories, shore depths and objects, and invalidates connectivity.

## Settlements and landmarks

[World rules](world-grammar.js) connect proposed sites to their host region, locality and nearby occupied sites. The sliders scale opportunities. Rules weigh the current neighbourhood against leaving the site open. For example, villages tend to give one another room. Temples favour settled country. Dungeon sites compete after the first exploration routes are known. [Landmark surveys](landmarks.js) supply cliff faces, cave mouths and open clearings for these rules.

[Town planning](town-plans.js) derives roof pitch, masonry, colors, spacing and street preferences from regional tendencies, the local environment and a seeded random stream. Junctions can keep a block intact or extend a lane. A new lane can spawn more junctions. Waterfront roads and courts need a connection to the street network. [The catalog](towns.json) supplies names. Each settlement generates local construction preferences for its building uses.

[Settlement rules](settlement-grammar.js) run inside the proposed layout. **Zone** assigns district uses from the market, neighbours, water frontage and docks. **Build** and **Yard** compete along streets, with trade weights influenced by local demand, frontage and nearby buildings. The tile fitter checks footprints, approaches and passages. A failed layout discards the tentative district graph and buildings together. After growth, each settlement competes between active and abandoned states. Properties are linked to their host and nearby properties in the same district. Abandonment changes wear and occupancy while preserving routes.

## How a crossing gets built

The [city grammar](city-grammar.js) survey returns possible footprints without reserving any tiles. Walking areas, proposed city sites and possible berths form the initial graph. Each city site has a home area and option edges to reachable destinations when crossing settings are enabled.

Sites with more potential destinations go first. The grammar completes one site at a time so that only successful routes influence the next city's travel costs.

1. The `bridge-preferences` step measures each span, the extra walking distance around it and competition from nearby bridges. It uses dry terrain triangles and already installed crossings. Savings beyond the local search budget receive full credit. A short deck to an unreachable bank has high weight. Nearby spans between the same two areas compete more strongly than branches to different areas.
2. Local, Gateway, Junction and Port compete at each site. Local needs no route, Gateway needs a land crossing, Junction needs distinct destinations and Port needs a berth. The strongest candidate per destination influences the role odds. A useful shortcut within the home area can compete at a reduced weight.
3. A selected option becomes a route requirement. Junctions and ports can extend. Each extension consumes an option and changes the odds of extending again. Routes must have disjoint footprints and distinct destinations.
4. The fitter checks landings and connects each one to the market before fitting lots. A failed plan can shed its routes and retry locally. A failed local site disappears.
5. An accepted plan becomes a city. Each selected route splits into a link to a crossing node and a landing edge. Only then does the commit hook install that crossing's tiles. A berth has no implied ferry connection.

[Building rules](architecture.js) start with a fitted lot. Each **Recess** removes a connected bay and can repeat the cut across either or both axes. **Enclose** fixes the footprint. **Raise** adds a floor and **Roof** stops upward growth. **Raise** becomes less likely as stories accumulate. After streets and footprints are complete, **SouthDoor** weights eligible bays by centrality and street access. **Closed** applies when there is no suitable south-facing bay. Only buildings with a door receive floor maps and paired stairs.

[Terrace rules](terraces.js) let cities and villages choose **Stay** or **Expand**. Expansion binds a wall crossing to a new district and records an `internal` edge on the world graph. The original city route remains intact when expansion reuses its landing. Independent crossing rules run after the settlement and landmark passes.

## Regions and inner areas

A terrace is physical floor at one height. The terrain survey identifies feasible links and lets adjacent patches grow together. A second draw across saddles can unite slopes that grew from different starting patches. The resulting gameplay region carries shared preferences for placement and travel.

The [inner area grammar](inner-areas.js) works with the actual landings left after settlement and landmark placement. It prefers to keep an ascent together. A junction, an isolated destination, a change in terrain or limited access can increase the chance of a branch. Destination requests propagate through the intermediate terraces needed to reach them. Ordinary internal links have lower obstacle odds.

After item placement, the builder resolves the intended groups against real travel. Walking areas in a group can share an inner area when they connect through freely reversible links in the same discovery round. A gate can separate two parts of the same climb. A free alternate path can keep them together. Each entrance retains its own direction and conditions. Unreachable ground is excluded from resolved inner areas.

## Planning in both directions

The physical survey sends possible spans and landings forward. Destinations send demand back through feasible approaches. Enabled surface interaction rules compete for the approaches between inner areas. Matching crossing types and widths get priority. Removing an ability provider can therefore change which physical crossing gets built.

Before committing, the planner checks the proposed footprints together. If a later landing is blocked, the search revisits the earlier conflicting choice. When the remaining alternatives fail, the planner removes the incompatible connection from the search and tries a different route. After construction, an obstructed destination may send a request back to the settlement and landmark fitters to leave approach space open. The refit must keep the start, regain access to a requested location, preserve previously reachable town centers and landmark landing locations, and maintain or improve total reachable floor. Terrain remains fixed throughout.

A requested interaction is a preference. Equipment placement still protects independent returns and can drop a barrier that lacks a reachable provider. The realized gates and rounds in the Items view determine final access.

## Exploration and dungeon purposes

[Progression rules](progression.js) choose one start. Inhabited settlements have higher weight. An open tile remains an option, including when cities and villages are disabled. The survey uses the fitted settlements, required exits and independent landmarks to resolve physical walking areas.

The [crossing planner](route-demand.js) groups candidates by the pair of areas they could connect. Larger areas and places with buildings or entrances are more likely to attract a route. It finds low-cost paths from all currently reachable areas and propagates the demand for each destination back along its path. This can justify a stair across an otherwise uninteresting ledge. If the starting area has an available exit and the draw selected no reachable target, the planner requests an escape route.

Each requested link chooses among physically feasible spans and wall cuts. Short spans, clear banks and local preferences affect the draw. Construction reserves both approaches. A conflict triggers a new path search. Setting a crossing weight to zero excludes that type. Extra links and unpaired piers remain optional.

A [sea route](voyages.js) needs two docks. If a walking area has no nominated sea pier, the planner can request one from the unused shoreline. A continuous cardinal path must fit between the two heads without running over a deck. A voyage adds a reversible route and can create new inland demand.

The crossing grammar expands from the reachable frontier. The resulting paths identify river and ravine bridges, open water crossings, changes in tier and underground passages. A hurdle is required when removing its route prevents access. The remaining crossings compete after dungeon planning. They take underground alternatives into account and cannot skip a protected hurdle or reduce the planned access distance.

Each legal entrance competes with leaving the site open. Current access, regional demand, terrain, neighbouring routes, landmarks and other selected entrances affect the weights. These are roles for the room generator, with no fixed floor plans.

- **Progression** requires an unavoidable hurdle. **Regional** favours a branch ending in the region. **Challenge** favours a deeper detour with few onward routes.
- **Side** links to a settlement or landmark on the same walking area. **Hidden** uses a house or wall entrance. **Early** starts on the initial walking area.
- **Remote** follows special traversal such as crossing water, a ravine or a passage.
- **Passage** connects a reachable entrance to a separate component. Some passages require visiting an already accessible branch first. The requirement persists once met.
- **Shortcut** joins accessible branches with an existing detour. Its entrances must preserve earlier progression requirements.

A passage into new territory always supports the trip back. For a shortcut the grammar weighs reversible travel against individual drop directions in one draw. Final validation reconstructs actual walking areas, checks the connections inside houses and dungeons and proves a return route for every drop with that shortcut removed. The [Progression view](connectivity.md) shows the starting area and each destination's route.

## Add a rule

This example splits a path by inserting a waypoint. It works independently of the tile generator.

```js
const Grammar = require('./graph-grammar.js')
const graph = Grammar.create({
  nodes: [{id: 1, type: 'start'}, {id: 2, type: 'goal'}],
  edges: [{id: 'way', type: 'path', from: 1, to: 2}]
})
const split = {
  id: 'split',
  at: 'start',
  match: (g, n) => g.links(n.id, 'path').filter(e => g.node(e.to).type === 'goal'),
  replace: (g, n, e) => ({
    nodes: [{id: 3, type: 'waypoint'}],
    edges: [{...e, to: 3}, {id: 'next', type: 'path', from: 3, to: e.to}]
  })
}
Grammar.rewrite(graph, [split])
console.log(graph.snapshot())
```

- A rule's `at` type selects anchor nodes. Its optional `match` function returns an iterable of bindings. With no matcher the rule gets one binding per anchor.
- Each binding has a nonnegative `weight`, given as a number or a function of graph, anchor and binding. Zero disables a match. For competing matches provide a seeded `random(anchor)` function returning values in [0, 1). The engine samples without replacement until a match succeeds or the alternatives run out. Setting `singleDraw: true` selects once across all weighted bindings. This lets a failed site stay vacant.
- `replace(graph, anchor, binding, draw)` returns a patch or declines the match by returning null. The patch can upsert `nodes` and `edges` and remove IDs with `dropNodes` and `dropEdges`. Node deletion removes incident edges. Graph edits are validated before application. Use `commit` for effects that require an accepted rewrite.
- Changed endpoints and neighbours of relabelled nodes are reconsidered. Use `wake` for additional IDs when a matcher has dependencies beyond its immediate neighbourhood. Supply `order` for the initial work list. Rules should consume opportunities or reach terminal types. The optional `limit` throws on runaway derivations.

## Replay

The [step recorder](steps.md) exposes the weighted matches, chosen rule, original anchor, applied patch and graph at the selected rewrite. The full graph snapshot is created only on request. Replay `objects` for the final object graph or a specific `region-grammar`, `subregion-grammar` or `districts` event for its local graph.

```js
const build = require('./objects.js').createBuilder()
build(2, 320, 240)
const trace = build.capture()
const entry = trace.events.find(e => e.key === 'rewrite' && e.indicators.rule === 'Junction')
const {anchor, patch, graph} = trace.replay(entry.id).outputs
```
