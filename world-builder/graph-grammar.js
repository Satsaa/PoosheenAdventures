'use strict';

// A directed multigraph. Parallel edges represent distinct ways to connect
// the same endpoints. IDs survive relabelling and edge redirection.
const GraphGrammar=(()=>{
  const Steps=typeof module!=='undefined' ? require('./steps.js') : GenerationSteps;

  function create(initial={}) {
    const nodes=new Map(),edges=new Map(),incident=new Map();
    const node=id=>nodes.get(id);
    const edge=id=>edges.get(id);
    function links(id,type,direction='out') {
      const result=[];
      for (const key of incident.get(id)||[]) {
        const e=edges.get(key);
        if (type && e.type!==type) continue;
        if (direction==='out' && e.from!==id || direction==='in' && e.to!==id) continue;
        result.push(e);
      }
      return result;
    }
    function index(items) {
      const ids=new Set();
      for (const {id,type} of items) {
        if (id==null || !type || ids.has(id)) throw new Error('Invalid or duplicate graph element '+id);
        ids.add(id);
      }
      return ids;
    }
    function apply({nodes:put=[],edges:join=[],dropNodes=[],dropEdges=[],wake=[]}) {
      // Validate the entire replacement before changing either index.
      const ids=index(put),keys=index(join);
      const removed=new Set(dropNodes),cut=new Set(dropEdges);
      const affected=new Set(wake);
      if (!ids.size && !keys.size && !removed.size && !cut.size) throw new Error('Empty graph rewrite');
      for (const id of removed) {
        if (!nodes.has(id) || ids.has(id)) throw new Error('Invalid node removal '+id);
        for (const k of incident.get(id)) if (!keys.has(k)) cut.add(k);
      }
      const exists=id=>ids.has(id) || (nodes.has(id) && !removed.has(id));
      for (const {id,from,to} of join) {
        if (!exists(from) || !exists(to)) throw new Error('Dangling edge '+id);
        if (edges.has(id)) cut.add(id);
      }
      for (const key of cut) if (!edges.has(key)) throw new Error('Unknown edge '+key);
      for (const key of cut) {
        const {from,to}=edges.get(key);
        incident.get(from).delete(key);
        incident.get(to).delete(key);
        affected.add(from); affected.add(to);
        edges.delete(key);
      }
      for (const id of removed) { nodes.delete(id); incident.delete(id); }
      for (const item of put) {
        nodes.set(item.id,Object.freeze({...item}));
        if (!incident.has(item.id)) incident.set(item.id,new Set());
        affected.add(item.id);
        for (const k of incident.get(item.id)) {
          const e=edges.get(k);
          affected.add(e.from); affected.add(e.to);
        }
      }
      for (const e of join) {
        edges.set(e.id,Object.freeze({...e}));
        incident.get(e.from).add(e.id);
        incident.get(e.to).add(e.id);
        affected.add(e.from); affected.add(e.to);
      }
      return affected;
    }
    const snapshot=()=>({nodes:[...nodes.values()],edges:[...edges.values()]});
    if (initial.nodes?.length || initial.edges?.length) apply(initial);
    return {node,edge,links,apply,snapshot,ids:()=>nodes.keys()};
  }

  // A production matches an anchor type and yields zero or more bindings
  // from its neighbourhood. Each binding competes with the other matches.
  // Revisit changed endpoints, including new nonterminals, until stable.
  function rewrite(graph,rules,{random,steps=Steps.idle,order=graph.ids(),limit=Infinity,
                               stepName=n=>n.type,describe,singleDraw=false}={}) {
    const byType=new Map();
    for (const rule of rules) {
      if (!byType.has(rule.at)) byType.set(rule.at,[]);
      byType.get(rule.at).push(rule);
    }
    const pending=new Set();
    function enqueue(id) {
      if (byType.has(graph.node(id)?.type)) pending.add(id);
    }
    for (const id of order) enqueue(id);
    let count=0;
    for (const id of pending) {
      pending.delete(id);
      const anchor=graph.node(id);
      if (!anchor || !byType.has(anchor.type)) continue;
      steps.run(stepName(anchor),()=>{
        const draw=()=>{
          if (!random) throw new Error('Weighted rewrites require a random source');
          const r=random(anchor);
          if (!(r>=0 && r<1)) throw new RangeError('Random draw outside [0,1)');
          return r;
        };
        const matches=[];
        for (const rule of byType.get(anchor.type)) {
          let total=0;
          const bindings=rule.match ? rule.match(graph,anchor) : [null];
          for (const binding of bindings) {
            const weight=typeof rule.weight==='function' ?
              rule.weight(graph,anchor,binding) : (rule.weight ?? 1);
            if (!Number.isFinite(weight) || weight<0) throw new RangeError('Invalid weight for '+rule.id);
            total+=weight;
            if (weight) matches.push({rule,binding,weight});
          }
          steps.indicator('weight.'+rule.id,total);
        }
        // A site trial gets one draw, including the possibility of leaving
        // the site empty. Other productions may retry in weighted order.
        let attempts=matches;
        if (singleDraw && matches.length>1) {
          const roll=draw();
          steps.indicator('draw',roll);
          let ticket=roll*matches.reduce((sum,m)=>sum+m.weight,0);
          attempts=[matches.find(m=>(ticket-=m.weight)<0) ?? matches.at(-1)];
        } else {
          for (const m of matches) m.rank=matches.length===1 ? 0 : -Math.log1p(-draw())/m.weight;
          matches.sort((a,b)=>a.rank-b.rank);
        }
        steps.indicator('anchor',id);
        steps.indicator('matches',matches.length);
        steps.snapshot('rules',()=>matches.map(({rule,weight,rank})=>({id:rule.id,weight,rank})));
        for (const {rule,binding,weight} of attempts) {
          if (count>=limit) throw new Error('Graph rewrite limit reached');
          const accepted=steps.run('rewrite',()=>{
            steps.indicator('rule',rule.id);
            steps.indicator('weight',weight);
            const patch=rule.replace(graph,anchor,binding,draw);
            if (!patch) return steps.reject('Match could not be realized');
            const affected=graph.apply(patch);
            // Materialize only accepted edits. Scanning the graph, ranking
            // alternatives and rejecting a match never invoke commit.
            rule.commit?.(graph,anchor,binding,patch);
            for (const changed of affected) enqueue(changed);
            steps.output('anchor',anchor);
            steps.output('patch',patch);
            steps.snapshot('graph',graph.snapshot);
            count++;
            return true;
          });
          if (accepted) {
            steps.indicator('rule',rule.id);
            describe?.(graph,anchor,rule,steps);
            return;
          }
        }
        steps.reject(matches.length ? 'No feasible match' : 'No applicable rule');
      });
    }
    return count;
  }
  return {create,rewrite};
})();
if (typeof module!=='undefined') module.exports=GraphGrammar;
