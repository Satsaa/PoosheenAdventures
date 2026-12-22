'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const A=require('./actions.js');
const Steps=require('./steps.js');

function floor(width=17,height=17) {
  const tiles=()=>new Uint8Array(width*height);
  return {width,height,cells:tiles().fill(1),mask:tiles().fill(15),levels:tiles().fill(1),
    chasm:tiles(),water:tiles(),seed:9};
}
function gap(m,x,y,kind='chasm') {
  const i=y*m.width+x;
  m.mask[i]=m.cells[i]=0;
  m[kind][i]=1;
}
const flower=(x,y)=>({kind:'flower',x,y});
const aim=(m,id,x,y,u,v)=>A.aim(m,id,[x,y]).find(e=>e.path.at(-1).join()===u+','+v);

test('fixed distance accepts arbitrary bearings and rejects shorter flat hops',()=>{
  const m=floor(25,25),start=[12,12];
  m.anchors=[flower(...start)];
  const tiles=new Set(A.aim(m,'launch',start).map(e=>String(e.path.at(-1))));
  assert.ok(!tiles.has('12,16') && !tiles.has('13,13'));
  for(let i=0;i<719;i++) {
    const t=i*.008791;
    const e=A.fire(m,'launch',start,t);
    assert.ok(tiles.has(String(e.path.at(-1))));
    assert.deepEqual(e.path.at(-1),e.impact.map(Math.floor));
    assert.ok(Math.abs(Math.hypot(e.impact[0]-12.5,e.impact[1]-12.5)-5)<1e-10);
  }
  gap(m,13,13);gap(m,14,15,'water');
  assert.ok(aim(m,'launch',12,12,15,16));
  assert.ok(!aim(m,'launch',12,11,15,16));
  gap(m,15,16);
  assert.ok(!aim(m,'launch',12,12,15,16));
  m.blocked=new Set([12*25+13]);
  assert.ok(!A.fire(m,'launch',start,0));
});

test('both flower types cross real cliff faces only within the ascent budget',()=>{
  for(const [kind,id,range,height] of [['flower','launch',5,1],['turbo','boost',10,2]]) {
    const m=floor(25,25),start=[12,12],i=12*25+12;
    m.anchors=[{kind,x:12,y:12}];
    const fire=()=>A.fire(m,id,start,.11);
    assert.equal(fire().arc.radius,range);
    m.cliff=new Uint8Array(625);
    m.mask[i+1]=m.cells[i+1]=0;
    for(let d=1;d<=height+1;d++) {
      m.cliff[i+1]=1+d;
      for(let x=14;x<25;x++) for(let y=0;y<25;y++) {
        m.levels[y*25+x]=d+1;m.cells[y*25+x]=2;
      }
      const e=fire();
      if(d>height) {assert.equal(e,undefined);continue;}
      assert.equal(e.arc.radius,range/2);
      assert.equal(e.arc.rise,d);
      assert.equal(e.to,2);
      const p=A.generate(m);
      assert.ok(p.anchors[0].arcs.some(a=>a.rise===d));
      assert.ok(p.edges.some(e=>e.action===id && e.to===2));
      m.blocked=new Set([i+1]);
      assert.equal(fire(),undefined);
      delete m.blocked;
    }
  }
});

test('grappling takes the first cardinal anchor and leaves the launch available',()=>{
  const m=floor();
  m.anchors=[flower(8,8),flower(8,10),flower(7,8)];
  gap(m,8,5);
  const hits=A.aim(m,'hook',[8,4]);
  assert.deepEqual(hits.map(e=>e.path.at(-1)),[[8,8]]);
  assert.deepEqual(hits[0].needs,[['grapple']]);
  assert.ok(!aim(m,'hook',7,4,8,8));
  assert.ok(aim(m,'launch',8,8,8,3));
  m.mask[6*m.width+8]=0;
  assert.equal(A.aim(m,'hook',[8,4]).length,0);
});

test('native gap opportunities support separate anchors for parallel directed hops',()=>{
  const m=floor();
  for(let y=0;y<m.height;y++) {
    gap(m,7,y);
    gap(m,8,y);
    for(let x=9;x<m.width;x++) m.cells[y*m.width+x]=2;
  }
  m.anchors=[flower(6,5),flower(6,11)];
  const {edges}=A.generate(m);
  const launches=edges.filter(e=>e.action==='launch'&&e.to===2);
  assert.equal(new Set(launches.map(e=>e.anchor)).size,2);
  for(const e of launches) assert.equal(e.from,1);
  assert.equal(edges.filter(e=>e.action==='hook'&&e.from===2&&e.to===1).length,2);
  assert.ok(edges.every(e=>e.oneWay));
  delete m.anchors;
  m.rules=structuredClone(A.defaults);
  Object.assign(m.rules.anchors.flower,{weight:100,pairChance:1});
  m.reserved=new Set([6+m.width*5,9+m.width*5]);
  const trace=Steps.create({record:true});
  const result=A.generate({...m,steps:trace});
  assert.deepEqual(A.generate(m),result);
  assert.ok(result.anchors.length && result.anchors.every(a=>a.pair && !m.reserved.has(a.x+m.width*a.y)));
  assert.ok(trace.events.some(e=>e.key==='anchors' && e.indicators.pairs>0));
  assert.ok(result.edges.some(e=>e.action==='launch'&&e.from===2&&e.to===1));
  assert.ok(result.edges.some(e=>e.action==='launch'&&e.from===1&&e.to===2));
});

test('a same-area shortcut competes only where a walk would be lengthy',()=>{
  const m=floor(25,25);
  m.rules=structuredClone(A.defaults);
  Object.assign(m.rules.anchors.flower,{weight:100,shortcutWeight:1});
  gap(m,12,12,'water');
  assert.equal(A.generate(m).anchors.length,0);
  for(let y=1;y<24;y++) gap(m,12,y,'water');
  const {edges,anchors}=A.generate(m);
  assert.ok(anchors.length>0);
  assert.ok(edges.some(e=>e.from===e.to && e.gap));
});

test('custom modules bind ranged effects to bounded switch and resource state',()=>{
  const m=floor(8,3);
  for(let y=0;y<3;y++) {
    gap(m,3,y);
    for(let x=4;x<8;x++) m.cells[y*8+x]=2;
  }
  m.anchors=[{x:2,y:1,tags:['lever']},{x:5,y:1,tags:['socket']}];
  const aim={origin:{tags:['lever']},target:{tags:['socket']},
    shape:{type:'rays',range:3},over:['chasm']};
  m.rules={actions:{
    spark:{...aim,needs:[['zap'],['bow','fire']],costs:{charge:1},effects:[{op:'toggle',key:'open'}]},
    cross:{...aim,when:{open:1},effects:[{op:'move'}]},
    return:{...aim,origin:aim.target,target:aim.origin,when:{open:1},effects:[{op:'move'},{op:'set',key:'open',value:0}]}
  }};
  const graph=A.generate(m);
  assert.equal(graph.edges.length,0);
  assert.equal(graph.transitions.length,3);
  const local={...graph,start:1,abilities:['bow','fire'],bounds:{charge:1,open:1},initial:{charge:1}};
  const solved=A.solveLocal(local);
  assert.deepEqual([...solved.seen],[1,2]);
  assert.deepEqual(solved.unsafe,[]);
  assert.ok(solved.states.some(s=>s.at===1 && s.values.charge===0 && s.values.open===0));
  assert.deepEqual([...A.solveLocal({...local,abilities:['bow']}).seen],[1]);
  assert.deepEqual([...A.solveLocal({...local,initial:{charge:0}}).seen],[1]);
  const missingReturn=graph.transitions.filter(e=>e.action!=='return');
  assert.ok(A.solveLocal({...local,transitions:missingReturn}).unsafe.some(s=>s.at===2));
  assert.throws(()=>A.solveLocal({...local,limit:2}),/budget/);
  assert.throws(()=>A.solveLocal({...local,bounds:{charge:1}}),/Unbounded/);
});

test('component witnesses cover every reachable landing across a diagonal chasm and can return',()=>{
  const m=floor(11,11);
  const at=(x,y)=>y*m.width+x;
  // Isolated stepping stones exactly five tiles out in every octant.
  m.anchors=[flower(5,5)];
  for(let y=0;y<11;y++) for(let x=0;x<11;x++) {
    const d=(x-5)**2+(y-5)**2;
    if(d===25) {
      m.cells[at(x,y)]=m.anchors.push(flower(x,y));
    } else if(d) gap(m,x,y);
  }
  const {edges}=A.generate(m);
  const launches=edges.filter(e=>e.action==='launch');
  const fromCenter=launches.filter(e=>e.from===1);
  assert.equal(fromCenter.length,12);
  for(const a of m.anchors) {
    const legal=A.aim(m,'launch',[a.x,a.y]);
    const from=m.cells[at(a.x,a.y)];
    const generated=launches.filter(e=>e.from===from);
    assert.deepEqual(generated.map(e=>e.path),legal.map(e=>e.path));
    for(const e of generated) {
      const reverse=launches.find(r=>r.to===from && r.from===e.to);
      assert.ok(reverse && !reverse.needs);
      assert.deepEqual(e.path.at(-1),reverse.path[0]);
    }
  }
  const diagonal=fromCenter.find(e=>e.path.at(-1).join()==='8,9');
  assert.ok(diagonal?.gap);
  m.blocked=new Set([at(...diagonal.path[1])]);
  assert.ok(!A.generate(m).edges.some(e=>e.id===diagonal.id));
});

test('repeatable local sequences can supply a real item route, consumable traps cannot',()=>{
  const moves=[
    {id:'trigger',oneWay:true,from:1,to:1,needs:[['spark'],['fire','wind']],effects:[{op:'toggle',key:'gate'}]},
    {id:'out',oneWay:true,from:1,to:2,when:{gate:1},effects:[{op:'move'},{op:'set',key:'gate',value:0}]},
    {id:'back',oneWay:true,from:2,to:1,needs:[['spark'],['wind','fire']],effects:[{op:'move'}]}
  ];
  const state={bounds:{gate:1}};
  const result=A.encounters(moves,state);
  const routes=require('./item-routes.js');
  const graph={start:1,edges:result.edges};
  assert.deepEqual(result.transitions.map(e=>e.id),['trigger','out','back']);
  assert.deepEqual(result.edges.filter(e=>e.from===1).map(e=>e.sequence),[['trigger','out'],['trigger','out']]);
  assert.deepEqual([...routes.explore(graph,[],new Set(['fire']))],[1]);
  for(const keys of [['spark'],['fire','wind']]) {
    const plan=routes.solve(graph,[],[{node:1,id:'wand',grants:keys}]);
    assert.deepEqual(plan.waves.map(w=>w.reached),[[1],[2]]);
    assert.ok(routes.explore({...graph,start:2},[],new Set(keys)).has(1));
  }
  moves[0].costs={charges:1};
  assert.deepEqual(A.encounters(moves,{bounds:{gate:1,charges:1},initial:{charges:1}}).edges,[]);
});
