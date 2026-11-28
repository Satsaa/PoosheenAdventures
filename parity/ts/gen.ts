// Golden-in parity stages for demo/src/gen (the Rust side is rust/crates/cli/src/gen_stages.rs,
// which must build the same inputs the same way):
//  gen.lints  runLints over a generated world's graph, items, solution, NPCs and tree, with the
//             dimension kind of each zone taken from the world's dims (as gen/index.ts does); then
//             again on a solution without the first tool (unreachable zones and checks, NPCs that
//             never move), and on the graph with every seventh edge made one-way (the softlock lint)
import { runLints } from '../../demo/src/gen/validate';
import { solve } from '../../demo/src/core/solver';
import type { LogicGraph, World } from '../../demo/src/core/types';

export function lintsDump(w: World): unknown {
  const kind = new Map(w.dims.map((d) => [d.id, d.kind]));
  const dimOf = new Map(w.graph.locs.map((l) => [l.id, l.dim]));
  const dimKind = (loc: string) => kind.get(dimOf.get(loc)!) ?? 'interior';
  const tools = Object.keys(w.items).sort().filter((id) => w.items[id].kind === 'tool');
  const without = solve(w.graph, w.items, { without: new Set(tools.slice(0, 1)) });
  const drops: LogicGraph = { ...w.graph, edges: w.graph.edges.map((e, i) => (i % 7 === 3 ? { ...e, oneWay: true } : e)) };
  return [
    runLints(w.graph, w.items, w.solution, w.npcs, w.tree, dimKind),
    runLints(w.graph, w.items, without, w.npcs, w.tree, dimKind),
    runLints(drops, w.items, solve(drops, w.items), w.npcs, w.tree, dimKind),
  ];
}
