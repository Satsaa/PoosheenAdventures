'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const TD = require('./gen.js');

test('geography counts are sampled in proportion to tile area', () => {
  const sums = [{}, {}], ranges = {};
  for (let seed = 1; seed <= 120; seed++) {
    for (let i = 0; i < 2; i++) {
      const m = TD.generateGeography(seed, i + 1).map;
      const stats = {
        regions: m.regions.length, subs: m.subs.length, relief: m.features.length,
        basins: m.features.filter(f => f.kind === 'basin').length,
        coasts: m.regions.filter(r => r.kind === 'coast').length,
        shores: m.subs.filter(s => s.kind === 'shore').length,
        mountains: m.regions.filter(r => r.kind === 'peak').length
      };
      for (const [k,v] of Object.entries(stats)) {
        sums[i][k] = (sums[i][k] || 0) + v;
        if (!i) (ranges[k] ||= new Set()).add(v);
      }
    }
  }
  for (const key of ['regions','subs','relief','basins','coasts','shores','mountains']) {
    const ratio = sums[1][key] / sums[0][key];
    // Allow sampling error in rarer kinds. Coast, for example, occurs only
    // a few dozen times in the smaller maps in this set.
    const tolerance = 3 * 4 * Math.sqrt(1/sums[0][key] + 1/sums[1][key]);
    assert.ok(Math.abs(ratio - 4) < tolerance, key + ' population ratio ' + ratio);
  }
  for (const key of ['basins','coasts','shores','mountains']) {
    assert.ok(ranges[key].has(0), key + ' can be absent');
    assert.ok([...ranges[key]].some(v => v > 1), key + ' can occur repeatedly');
  }
});

test('one transform moves the height field, coast, hollows and offshore sites together', () => {
  const w=100,h=80,mask=new Uint8Array(w*h), z=new Float32Array(w*h);
  const rain=new Float32Array(w*h), hollow=new Uint8Array(w*h);
  // Off-centre footprint 30 by 12, including an outlying islet. The
  // width limits the fit to exactly 3x, leaving extra room vertically.
  for(let y=10;y<22;y++) for(let x=14;x<44;x++) {
    if (x>=34 && x<40) continue;
    const i=y*w+x;
    mask[i]=1; z[i]=x-13; rain[i]=y/32;
  }
  hollow[12*w+21]=1;
  const sites=[{site:12*w+21},{site:15*w+42}];
  TD._dbg.fitHeightMap(w,h,w,h,1,mask,z,rain,hollow,sites);
  assert.deepEqual(sites.map(s=>[s.x,s.y]),[[27,29],[90,38]]);
  assert.equal(z[sites[0].site],8);
  assert.equal(hollow[sites[0].site],1);
  assert.equal(rain[sites[1].site],15/32);
  assert.equal(mask[38*w+75],0);
  assert.equal(mask[38*w+94],1);
  assert.equal(mask[38*w+95],0);
  assert.equal(mask[21*w+24],0);
  assert.equal(mask[22*w+24],1);
  assert.equal(mask[57*w+24],1);
  assert.equal(mask[58*w+24],0);
});

test('island size, neighbours, a short crossing and isolation all affect region odds', () => {
  const chance=TD._dbg.islandRegionChance;
  const mid=chance(18,12,1,1);
  for (const p of [chance(18,1,1,1),chance(18,12,3,1),chance(400,12,1,1),chance(18,70,1,1)]) {
    assert.ok(p>mid && p>0.5 && p<1);
  }
  assert.ok(mid>0 && mid>chance(18,12,1,2));
  const {surface,cols,owner}=TD.generateGeography(7,2).map.grid;
  const visited=new Set(), islands=[];
  for (let i=0;i<surface.length;i++) if (surface[i] && !visited.has(i)) {
    const part=[i], ids=new Set();
    visited.add(i);
    for(const j of part) {
      if(owner[j]>=0) ids.add(owner[j]);
      for(const v of [j-1,j+1,j-cols,j+cols]) if(surface[v] && !visited.has(v)) {
        part.push(v); visited.add(v);
      }
    }
    if(ids.size) islands.push({area:part.length,ids});
  }
  islands.sort((a,b)=>b.area-a.area);
  const mainland=islands.shift().ids, offshore=new Set();
  let shared=false, attached=false;
  for (const {ids} of islands) for (const id of ids) {
    if (mainland.has(id)) attached=true;
    else if (offshore.has(id)) shared=true;
    else offshore.add(id);
  }
  assert.ok(shared && attached);
});

test('all islands fit together in the centre without changing their proportions', () => {
  for (const [width,height] of [[320,96],[96,320],[220,220],[320,240],[1443,330]]) {
    for (const seed of [1,3]) {
      const {map}=TD.generateMap(seed,width,height);
      const {cols,rows,pitch}=map.grid;
      const m=map.grid.surface;
      let minX=cols, minY=rows, maxX=-1, maxY=-1;
      for (let i=0; i<cols*rows; i++) {
        if (!m[i]) continue;
        const x=i%cols, y=Math.floor(i/cols);
        minX=Math.min(minX,x); maxX=Math.max(maxX,x);
        minY=Math.min(minY,y); maxY=Math.max(maxY,y);
      }
      assert.ok(maxX>=0 && minX>=2 && minY>=2 && maxX<cols-2 && maxY<rows-2);
      const dx=width-(maxX-minX+1)*pitch, dy=height-(maxY-minY+1)*pitch;
      assert.ok(minX*pitch>=width*0.05 && (maxX+1)*pitch<=width*0.95);
      assert.ok(minY*pitch>=height*0.05 && (maxY+1)*pitch<=height*0.95);
      assert.ok(Math.min(dx-width*0.1,dy-height*0.1)<=3*pitch);
      assert.ok(Math.abs((minX+maxX+1)*pitch-width)<=3*pitch);
      assert.ok(Math.abs((minY+maxY+1)*pitch-height)<=3*pitch);
      for (const r of map.regions) assert.equal(map.grid.owner[r.site],r.id);
      for (const s of map.subs) assert.equal(map.grid.sub[s.site],s.id);
    }
  }
});

test('detached land keeps territory even with a legacy discard setting', () => {
  const build=options=>TD.generateGeography(3,2,options).map;
  const kept=build(), legacy=build({discardIslands:true});
  assert.ok(require('node:util').isDeepStrictEqual(legacy.grid,kept.grid));
  const {surface,cols,regionTriangles,subTriangles}=kept.grid;
  const middle=Math.floor(kept.grid.rows/2)*cols+Math.floor(cols/2);
  const mainland=new Set([middle]);
  for (const i of mainland) for (const n of [i-1,i+1,i-cols,i+cols]) {
    if (surface[n]) mainland.add(n);
  }
  let offshore=0;
  for (let i=0; i<surface.length; i++) {
    for (let j=i*4; j<i*4+4; j++) {
      if (!kept.shapes.material[j]) {
        assert.equal(regionTriangles[j],-1);
        assert.equal(subTriangles[j],-1);
      } else if (surface[i] && !mainland.has(i)) {
        offshore++;
        assert.ok(regionTriangles[j]>=0 && subTriangles[j]>=0);
        assert.equal(kept.subs[subTriangles[j]].region,regionTriangles[j]);
      }
    }
  }
  assert.ok(offshore>0);
});

test('climate areas follow fitted land, precede regional influence and vary along the same latitude', () => {
  const {grid}=TD.generateGeography(3,2).map;
  const kept=TD.generateGeography(3,2,{regionInfluence:100,regionSize:2}).map;
  const other=TD.generateGeography(7,2).map;
  const {cols,rows,baseClimate,temperature,surface}=grid;
  assert.equal(baseClimate.length,cols*rows);
  assert.ok(baseClimate.every((v,i)=>v===kept.grid.baseClimate[i]));
  assert.ok(baseClimate.some((v,i)=>v!==other.grid.baseClimate[i]));
  let varied=0;
  for (let y=0;y<rows;y++) {
    const row=baseClimate.subarray(y*cols,(y+1)*cols);
    if (Math.max(...row)-Math.min(...row)>50) varied++;
  }
  assert.ok(varied>rows/2);
  const mean = predicate => {
    let sum=0, n=0;
    for(let i=0;i<surface.length;i++) if(surface[i]===2 && predicate(baseClimate[i])) {
      sum+=temperature[i]; n++;
    }
    return sum/n;
  };
  assert.ok(mean(v=>v>160)>mean(v=>v<95)+45);
  assert.ok(kept.shapes.material.every((m,j)=>!m || kept.grid.regionTriangles[j]>=0));
  assert.ok(kept.shapes.faces.every(q=>q.x0>0 && q.y0>0 && q.x1<kept.width && q.y1<kept.height));
});

test('both kinds of territory own fractional tiles across a diagonal', () => {
  const {map} = TD.generateMap(3, 213, 147);
  assert.equal(map.grid.pitch, 1);
  const hits = {region:0, sub:0};
  for (let y = 1; y < map.height - 1; y++)
    for (let x = 1; x < map.width - 1; x++) {
      const sample = (u,v) => map.survey(x+u, y+v);
      // Sample parallel to the tile's northwest diagonal on each side.
      const a = sample(0.3,0.18), b = sample(0.4,0.28);
      const c = sample(0.18,0.3), d = sample(0.28,0.4);
      if ([a,b,c,d].some(p => p.kind === TD.TK.SEA)) continue;
      for (const p of [a,b,c,d]) if (p.sub >= 0) assert.equal(map.subs[p.sub].region, p.region);
      for (const key of Object.keys(hits))
        if (a[key] >= 0 && c[key] >= 0 && a[key] === b[key] && c[key] === d[key] && a[key] !== c[key] &&
            (key === 'region' || a.region === c.region)) hits[key]++;
    }
  assert.ok(hits.region > 0);
  assert.ok(hits.sub > 0);
});

test('all dimensions use the same generator, including small and maximum worlds', () => {
  for (const [w,h] of [[1,1],[1,301],[183,1],[160,120],[307,183],[8000,6000]]) {
    const {map} = TD.generateMap(11,w,h), {grid} = map;
    assert.equal(map.width, w); assert.equal(map.height, h);
    assert.equal(grid.cols, Math.ceil(w / grid.pitch));
    assert.equal(grid.rows, Math.ceil(h / grid.pitch));
    for (const [x,y] of [[0,0],[w-0.1,h-0.1],[w/2,h/2]]) {
      const p = map.survey(x,y);
      assert.ok(Number.isInteger(p.tier));
      assert.ok(p.tier >= 0 && p.tier <= TD.MAXT);
      if (p.sub >= 0) assert.equal(map.subs[p.sub].region, p.region);
    }
    if (w === 1 && h === 1) {
      assert.equal(map.regions.length,0);
      assert.equal(map.subs.length,0);
      assert.equal(map.features.length,0);
    }
  }
  const m = TD.generateGeography(3, 2).map, n = TD.generateMap(3,320,240).map;
  assert.deepEqual(m.grid,n.grid);
  assert.deepEqual(m.features,n.features);
  for (const size of [[0,10],[4,-1],[8001,50],[11,6001],[3.2,9]])
    assert.throws(() => TD.generateMap(7,...size), RangeError);
  for (const scale of [0,1.5,51]) assert.throws(() => TD.generateGeography(7,scale), RangeError);
});

test('native cliff depths and corner mitres hold as survey spacing changes', () => {
  for (const [w,h,straightness] of [[160,120,0],[725,419,0],[1507,247,0],[160,120,100],[1507,247,65]]) {
    const m=TD.generateMap(11,w,h,{straightness}).map, geometry=m.shelves();
    assert.ok(geometry.faces.length>0);
    const directions=new Set();
    for (const face of geometry.faces) {
      const [a,b,c,d]=face.poly, dx=b[0]-a[0], dy=b[1]-a[1];
      assert.ok(face.poly.every(([x,y])=>x>0 && x<w && y>0 && y<h), 'cliff touches the map frame');
      const shift=dx===0 ? d[0]-a[0] : d[1]-a[1]-(d[0]-a[0])*dy/dx;
      const expected=face.f===0 ? -1 : face.f===4 ? 1 : face.f>=1 && face.f<=3 ? -2 : 1;
      assert.equal(shift,expected);
      assert.equal(dx*(c[1]-d[1])-dy*(c[0]-d[0]),0,'toe and crest edges must be parallel');
      for (const [p,q] of [[a,d],[b,c]]) {
        const mx=Math.abs(q[0]-p[0]), my=q[1]-p[1];
        assert.ok(mx<=1 && (mx===0 ? Math.abs(my)<=2 : Math.abs(my)<=1),'invalid corner mitre');
      }
      const x=(a[0]+b[0]+c[0]+d[0])/4, y=(a[1]+b[1]+c[1]+d[1])/4;
      const sample=m.survey(x,y);
      assert.equal(sample.facing,face.f);
      assert.ok(sample.kind===TD.TK.WALL || sample.kind===TD.TK.FALL);
      directions.add(face.f);
    }
    assert.equal(directions.size,8);
  }
});

test('steep outcrops can carry touching double and triple walls or leave flat ground', () => {
  const cols=36, rows=36;
  const surface=Uint8Array.from({length:cols*rows},(_,i)=>{
    const x=i%cols, y=Math.floor(i/cols);
    const edge=Math.min(x,cols-1-x,y,rows-1-y);
    return edge<2 ? 0 : edge<7 ? 2 : 6;
  });
  for (const pitch of [1,3]) {
    const grid={cols,rows,surface,pitch}, runs=new Set();
    for (let seed=0; seed<48; seed++) {
      const shelves=TD.indexAtlasShelves(TD.atlasShelves(grid,0,seed),grid);
      // West-facing walls are one tile deep. Each consecutive wall
      // must be a new tier with its own face at that exact position.
      for (let y=10*pitch; y<26*pitch; y++) {
        let run=0, previous=0;
        for (let x=6*pitch; x<18*pitch; x++) {
          const wall=shelves.wallAt(x+0.5,y+0.5);
          if (!wall || wall.f!==4) {
            if (run) runs.add(run);
            run=0;
            continue;
          }
          if (run) assert.equal(wall.tier,previous+1);
          previous=wall.tier;
          run++;
        }
      }
    }
    for (const n of [1,2,3]) assert.ok(runs.has(n),'missing '+n+'-wall run at pitch '+pitch);
  }
});

test('a region can follow a ledge around a small corner without losing a site or crossing water', () => {
  const cols=10, count=cols*cols*4, sites=[{kind:'forest'},{kind:'meadow'}];
  const anchor=(5*cols+5)*4;
  for (const protect of ['none','site','water','parent','shore']) {
    const ids=new Int32Array(count), material=new Uint8Array(count), dist=new Int32Array(count).fill(1);
    for (let j=0;j<count;j++) {
      const high=(j>>2)%cols<5;
      ids[j]=high ? 0 : 1;
      material[j]=high ? 3 : 2;
    }
    ids.fill(0,anchor,anchor+4);
    if (protect==='site') dist[anchor]=0;
    if (protect==='water') material[anchor]+=TD.MAXT+1;
    const target=protect==='parent' ? {region:1} : protect==='shore' ? {kind:'shore'} : sites[1];
    TD._dbg.settleLedgePockets(ids,[sites[0],target],material,dist,cols,1,()=>false);
    assert.ok(ids.subarray(anchor,anchor+4).every(id=>id===Number(protect==='none')),protect);
  }
});

test('long thin strips tend to follow a cliff while broad open plains can keep a border', () => {
  const cols=44, rows=28, size=cols*rows*4, sites=[{kind:'forest'},{kind:'hills'}];
  const at=(x,y)=>4*(y*cols+x);
  function trial(seed,width,protect='') {
    const ids=new Int32Array(size).fill(-1), material=new Uint8Array(size);
    const dist=new Int32Array(size).fill(1);
    // The ledge ends on both sides, leaving the strip connected to
    // the rest of the region along the flat as well as over the wall.
    for (let y=1; y<rows-1; y++) for (let x=1; x<cols-1; x++) {
      const j=at(x,y);
      const high=y<9 && x>=6 && x<38;
      const river=x===16 && y>=9;
      material.fill(high ? 3 : river ? TD.MAXT+3 : 2,j,j+4);
      ids.fill(Number(y>=9+width),j,j+4);
    }
    const centre=at(21,9);
    if (protect==='site') dist[centre]=0;
    const target=protect==='parent' ? {region:1} : protect==='lake' ? {kind:'lake'} : sites[1];
    const original=material.slice();
    TD._dbg.fitLedgeBorders(ids,[sites[0],target],material,dist,cols,1,()=>false,seed);
    assert.deepEqual(material,original);
    assert.equal(ids[at(21,8)],0);
    assert.equal(ids[at(2,9)],0);
    if (ids[centre]===1) assert.equal(ids[at(16,9)],1);
    return ids[centre];
  }
  let narrow=0, broad=0;
  for (let seed=1; seed<=32; seed++) {
    narrow+=trial(seed,3);
    broad+=trial(seed,9);
    for (const protect of ['site','parent','lake']) assert.equal(trial(seed,3,protect),0);
  }
  assert.ok(narrow>20 && narrow<32 && broad<narrow/3,[narrow,broad].join(', '));
});

test('a wedge between two ledges can recede without severing a connecting strip', () => {
  const cols=24, rows=18, size=cols*rows*4, sites=[{},{},{}];
  const at=(x,y)=>4*(y*cols+x);
  for (const bridge of [false,true]) {
    const ids=new Int32Array(size).fill(-1), material=new Uint8Array(size);
    const dist=new Int32Array(size).fill(1);
    for (let y=1; y<rows-1; y++) for (let x=1; x<cols-1; x++) {
      const j=at(x,y);
      const wedge=y<=9 && x>=9 && x<=15-(y-6);
      const id=y<6 || (y<11 && wedge) || (bridge && (x===10 || y>=11)) ? 0 : x<11 ? 1 : 2;
      if (y===8 && (x===4 || x===19)) dist[j]=0;
      ids.fill(id,j,j+4);
      material.fill(y<6 ? 4 : y<11 ? 3 : 2,j,j+4);
    }
    TD._dbg.fitLedgeBorders(ids,sites,material,dist,cols,1,()=>false,13);
    for (let y=6; y<10; y++) assert.equal(ids[at(10,y)]===0,bridge);
  }
});

test('the coast and the cliff toes stay inside the complete image', () => {
  for (const [w,h] of [[1,301],[160,120],[631,287]]) {
    for (const seed of [1,3,7,23]) {
      const m=TD.generateMap(seed,w,h).map, g=m.shelves(), {cols,rows}=m.grid;
      for (let y=0;y<rows;y++) for (let x=0;x<cols;x++) {
        if (x!==0 && x!==cols-1 && y!==0 && y!==rows-1) continue;
        const j=(y*cols+x)*4;
        assert.ok(g.material.subarray(j,j+4).every(v=>v===0));
      }
      assert.ok(g.faces.every(q=>q.x0>0 && q.y0>0 && q.x1<w && q.y1<h));
    }
  }
});

test('every inland drop in the exported triangles has a wall face', () => {
  const centre = [[0.5, 0.2], [0.8, 0.5], [0.5, 0.8], [0.2, 0.5]];
  for (let seed = 1; seed <= 26; seed++) {
    const m = TD.generateGeography(seed, 1, {straightness: seed > 20 ? 100 : 0}).map, {cols, rows} = m.grid;
    const g = m.shelves(), material = g.material;
    let wallTriangles = 0;
    for (let y = 1; y < rows - 1; y++) for (let x = 1; x < cols - 1; x++) {
      const i = 4 * (y*cols + x);
      const across = [-4*cols+2, 7, 4*cols, -3];
      for (let k = 0; k < 4; k++) {
        const height = (material[i+k]-1) % (TD.MAXT+1);
        if (height <= 0) continue;
        const lower = [across[k], (k+1)%4, (k+3)%4].some(offset => {
          const m = material[i+offset];
          return m && (m-1) % (TD.MAXT+1) < height;
        });
        if (!lower) continue;
        const [u,v] = centre[k];
        assert.ok(g.wallAt(x+u,y+v), 'missing wall in seed '+seed+' at '+x+', '+y);
        wallTriangles++;
      }
    }
    assert.ok(wallTriangles);
  }
});

test('region borders preferentially follow settled cliff toes and can cross them', () => {
  const edges = { cliff: 0, cliffBorder: 0, flat: 0, flatBorder: 0 };
  for (let seed = 1; seed <= 12; seed++) {
    const m = TD.generateGeography(seed).map;
    const { cols, rows, regionTriangles, subTriangles } = m.grid;
    const { material } = m.shelves();
    for (let i = 0; i < cols * rows; i++) {
      const first = 4 * i;
      for (let k = 0; k < 4; k++) {
        const j = first + k;
        if (subTriangles[j] >= 0) assert.equal(m.subs[subTriangles[j]].region, regionTriangles[j]);
        const neighbours = [first + ((k + 1) & 3)];
        if (k === 1 && (i % cols) + 1 < cols) neighbours.push(j + 6);
        if (k === 2 && i + cols < cols * rows) neighbours.push(j + 4 * cols - 2);
        for (const v of neighbours) {
          if (!material[j] || !material[v] || regionTriangles[j] < 0 || regionTriangles[v] < 0) continue;
          const sameTier = (material[j] - 1) % (TD.MAXT + 1) === (material[v] - 1) % (TD.MAXT + 1);
          if (sameTier && material[j] !== material[v]) continue; // Freshwater bank.
          const type = sameTier ? 'flat' : 'cliff';
          edges[type]++;
          if (regionTriangles[j] !== regionTriangles[v]) edges[type + 'Border']++;
        }
      }
    }
  }
  assert.ok(edges.cliffBorder / edges.cliff > (4 * edges.flatBorder) / edges.flat);
  assert.ok(edges.cliff > edges.cliffBorder);
  assert.ok(edges.flatBorder > 0);
});

test('a shared water corner loses a sharp tip while crossings and protected sites stay put', () => {
  const cols=6, b=4*(cols*2+2);
  for (const keep of ['none','crossing','site','parent','lake','cliff','shore']) {
    const ids=new Int32Array(cols*cols*4);
    const material=new Uint8Array(ids.length).fill(TD.MAXT+3);
    const sites=[{kind:'forest'}, {kind:'hills'}];
    // The southwest half enters the water from the south and doubles
    // back at the west edge. A crossing continues through that edge.
    ids[b+2]=ids[b+3]=1;
    ids.fill(1,b+4*cols,b+4*cols+4);
    if (keep==='crossing') ids.fill(1,b-4,b);
    if (keep==='cliff') material[b+2]=material[b+3]=TD.MAXT+4;
    if (keep==='parent') sites[0].region=2;
    if (keep==='lake') sites[1].kind='lake';
    if (keep==='shore') sites[0].kind='shore';
    const before=material.slice();
    TD._dbg.trimWaterCorners(ids,sites,material,cols,j=>keep==='site' && j===b+2,()=>false);
    assert.deepEqual([...ids.slice(b,b+4)],keep==='none' ? [0,0,0,0] : [0,0,1,1],keep);
    assert.deepEqual(material,before);
  }
});

test('a border can cross shared water directly instead of tracing an inset bank', () => {
  const cols=12, rows=12, sites=[{kind:'forest'}, {kind:'hills'}];
  const ids=new Int32Array(cols*rows*4), material=new Uint8Array(ids.length).fill(2);
  const locked=new Uint8Array(ids.length);
  for (let y=0; y<rows; y++) for (let x=0; x<cols; x++) {
    const j=4*(y*cols+x);
    const lake=y>=2 && y<10 && x>=3 && x<9;
    if (lake) material.fill(2+TD.MAXT+1,j,j+4);
    ids.fill(Number(x>=6 && !lake),j,j+4);
  }
  const bank=material.slice();
  TD._dbg.settleTerritories(ids,cols,rows,locked,sites,undefined,material);
  for (let j=0; j<ids.length; j++) assert.equal(ids[j],Number((j>>2)%cols>=6));
  assert.deepEqual(material,bank);
});

test('small enclosed terraces usually stay whole while broad plains can split', () => {
  const small={total:0,split:0}, broad={total:0,split:0};
  for (const seed of [1,2,3,4,5,6,7,8]) {
    const {map}=TD.generateGeography(seed,3);
    const {cols,regionTriangles:ids,pitch}=map.grid, {material}=map.shapes;
    const seen=new Uint8Array(ids.length), across=[2-4*cols,6,4*cols-2,-6];
    const tier=j=>(material[j]-1)%(TD.MAXT+1);
    for (let j=0; j<ids.length; j++) {
      if (!material[j] || seen[j]) continue;
      const queue=[j];
      seen[j]=1;
      let coast=false, split=false, dry=0;
      for (let h=0; h<queue.length; h++) {
        const v=queue[h], b=v&~3;
        if (ids[v]!==ids[j]) split=true;
        if (material[v]<=TD.MAXT+1) dry++;
        for (const n of [v+across[v&3],b+((v+1)&3),b+((v+3)&3)]) {
          if (!material[n]) coast=true;
          else if (!seen[n] && tier(n)===tier(j)) { seen[n]=1; queue.push(n); }
        }
      }
      if (coast || 2*dry<queue.length) continue;
      const group=queue.length*pitch*pitch/4<=200 ? small : broad;
      group.total++;
      if (split) group.split++;
    }
  }
  assert.ok(small.split>0 && small.split/small.total<0.12);
  assert.ok(broad.split/broad.total>0.4);
});

test('outcrops between branches or ledges usually stay whole without moving sites or water', () => {
  const cols=16, size=cols*cols*4;
  const sites=[{kind:'forest'},{kind:'meadow'}];
  const original=Int32Array.from({length:size},(_,j)=>(j>>2)%cols<6 ? 0 : 1);
  for (const outside of [TD.MAXT+3,3]) {
    const material=new Uint16Array(size).fill(outside);
    for (let y=5;y<=10;y++) material.fill(2,4*(y*cols+4),4*(y*cols+12));
    const dist=new Float32Array(size).fill(1);
    // Both regions have their sites on the surrounding terrace.
    if (outside===3) dist[4*(7*cols+2)]=dist[4*(7*cols+13)]=0;
    const merged=original.map((id,j)=>material[j]===2 ? 1 : id);
    let whole=0;
    for (let seed=1;seed<=50;seed++) {
      const ids=original.slice();
      TD._dbg.fitOutcrops(ids,sites,material,dist,cols,1,()=>true,seed);
      const joined=ids[4*(5*cols+4)]===1;
      assert.deepEqual(ids,joined ? merged : original);
      if (joined) whole++;
    }
    assert.ok(whole>35 && whole<50);
    dist[4*(6*cols+5)]=dist[4*(6*cols+9)]=0;
    const ids=original.slice();
    for (let seed=1;seed<=10;seed++)
      TD._dbg.fitOutcrops(ids,sites,material,dist,cols,1,()=>true,seed);
    assert.deepEqual(ids,original);
  }
});

test('a small rise follows the surrounding outcrop unless it has its own site', () => {
  const cols=18, size=cols*cols*4;
  const sites=[{kind:'forest'},{kind:'meadow'}];
  const material=new Uint16Array(size).fill(TD.MAXT+3);
  const index=(x,y)=>(y*cols+x)*4;
  for (let y=5;y<12;y++) material.fill(2,index(3,y),index(13,y));
  for (let y=7;y<9;y++) material.fill(3,index(5,y),index(7,y));
  const original=Int32Array.from({length:size},(_,j)=>(j>>2)%cols<7 ? 0 : 1);
  const dist=new Float32Array(size).fill(1);
  dist[index(10,8)]=0;
  for (const protectedRise of [false,true]) {
    if (protectedRise) dist[index(5,7)]=0;
    let joined=0;
    for (let seed=1;seed<=40;seed++) {
      const ids=original.slice();
      TD._dbg.fitOutcrops(ids,sites,material,dist,cols,1,()=>true,seed);
      if (ids[index(3,8)]) {
        joined++;
        assert.ok(ids.every((id,j)=>material[j]>TD.MAXT+1 ? id===original[j] : id===1));
      } else assert.deepEqual(ids,original);
    }
    assert.ok(protectedRise ? joined===0 : joined>20);
  }
});

test('a shared lake border straightens between fixed shore crossings', () => {
  const cols = 14, rows = 12;
  const ids = new Int32Array(cols * rows * 4), locked = new Uint8Array(ids.length);
  for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
    // Two opposite shore crossings line up. The provisional boundary jogs
    // twice inside the water, where either region can grow.
    const j = (y * cols + x) * 4, cut = 7 + Number(y === 4 || y === 7);
    ids.fill(Number(x >= cut), j, j + 4);
    if (y <= 1 || y >= rows - 2) locked.fill(1, j, j + 4);
  }
  TD._dbg.settleTerritories(ids, cols, rows, locked, [{kind:'forest'}, {kind:'hills'}]);
  for (let j = 0; j < ids.length; j++) assert.equal(ids[j], Number((j >> 2) % cols >= 7));
});

test('same-biome regions share no sides or diagonals and locality sites keep their parent', () => {
  for (const seed of [1, 3, 5, 11]) {
    const {map} = TD.generateGeography(seed, 2);
    const {cols, rows, regionTriangles: ids} = map.grid;
    function edge(j, k) {
      if (ids[j] >= 0 && ids[k] >= 0 && ids[j] !== ids[k])
        assert.notEqual(map.regions[ids[j]].kind, map.regions[ids[k]].kind);
    }
    for (let i = 0; i < cols * rows; i++) {
      const j = 4*i;
      for (let k = 0; k < 4; k++) edge(j+k,j+((k+1)%4));
      if (i%cols + 1 < cols) edge(j+1,j+7);
      if (i+cols < cols*rows) edge(j+2,j+4*cols);
    }
    for (const sub of map.subs) {
      assert.equal(map.grid.owner[sub.site], sub.region);
      assert.equal(map.grid.sub[sub.site], sub.id);
    }
  }
});

test('northern ground is colder and sea and freshwater banks are damper on average', () => {
  for (const seed of [1, 3, 7]) {
    const {map} = TD.generateGeography(seed, 2);
    const {surface, cols, rows, temperature, dampness} = map.grid;
    const groups = Array.from({length:5}, () => ({sum:0,count:0}));
    function record(group, v) { groups[group].sum += v; groups[group].count++; }
    for (let i = 0; i < surface.length; i++) {
      if (!surface[i] || surface[i] > TD.MAXT+1) continue;
      const latitude = Math.floor(i / cols) / rows;
      if (latitude < 0.4) record(0,temperature[i]);
      if (latitude > 0.6) record(1,temperature[i]);
      const near = [i-1,i+1,i-cols,i+cols].map(j=>surface[j]);
      if (near.includes(0)) record(2,dampness[i]);
      else if (near.some(v=>v>TD.MAXT+1)) record(3,dampness[i]);
      else record(4,dampness[i]);
    }
    const [north,south,sea,fresh,inland] = groups.map(g=>g.sum/g.count);
    assert.ok(south > north + 45);
    assert.ok(sea > inland + 10);
    assert.ok(fresh > inland + 10);
  }
});

test('larger mainlands usually have more coastline relative to their area', () => {
  function coastComplexity(map) {
    const {cols,surface} = map.grid;
    let sides = 0, area = 0;
    for (let i=0; i<surface.length; i++) {
      if (!surface[i]) continue;
      area++;
      for (const j of [i-1,i+1,i-cols,i+cols]) if (!surface[j]) sides++;
    }
    return sides / Math.sqrt(area);
  }
  let moreCoast = 0;
  for (const seed of [1,3,7,23]) {
    const small = TD.generateGeography(seed,1).map, large = TD.generateGeography(seed,5).map;
    if (coastComplexity(large) > 1.4 * coastComplexity(small)) moreCoast++;
  }
  assert.ok(moreCoast >= 3);
});

test('waterfalls cross one settled facing, with upper and lower water across their width', () => {
  const facing = new Set();
  let broad = 0, nearFullWidth = 0;
  const widths = new Set();
  for (const seed of [1,3,7,23]) {
    const {map} = TD.generateGeography(seed,5);
    for (const edge of map.rivers.edges) if (edge.spill >= 0 && edge.width >= 2) {
      const [a,b] = map.shapes.crossings[edge.spill].drop;
      broad++;
      if (Math.hypot(a[0]-b[0], a[1]-b[1]) >= 0.9*edge.width) nearFullWidth++;
    }
    for (const spill of map.shapes.crossings) {
      const [a,b,,d] = spill.drop;
      assert.ok(spill.poly.flat().every(Number.isInteger));
      assert.ok(Number.isInteger(spill.width) && spill.width >= 1);
      assert.equal(Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1])),spill.width);
      widths.add(spill.width);
      const [nx,ny] = TD.DIRS[spill.f];
      assert.ok(Math.abs((a[0]-d[0])*ny - (a[1]-d[1])*nx) < 1e-10);
      assert.ok((a[0]-d[0])*nx + (a[1]-d[1])*ny > 0);
      for (const u of [0.05,0.25,0.5,0.75,0.95]) {
        for (const v of [-0.3,-0.05,0.05,0.5,0.95,1.05,1.3]) {
          const x = a[0]+u*(b[0]-a[0])+v*(d[0]-a[0]);
          const y = a[1]+u*(b[1]-a[1])+v*(d[1]-a[1]);
          const p = map.survey(x,y);
          const onFace = v>0 && v<1;
          assert.equal(p.kind, onFace ? TD.TK.FALL : TD.TK.WATER);
          assert.equal(p.facing, onFace ? spill.f : -1);
          assert.equal(p.tier, v < 0 ? spill.tier-1 : spill.tier);
        }
      }
      facing.add(spill.f);
    }
    let dryContacts = 0;
    for (const {poly:[a,b,c,d]} of map.shapes.faces) {
      const x = (a[0]+b[0]+c[0]+d[0])/4, y = (a[1]+b[1]+c[1]+d[1])/4;
      if (map.shelves().bankAt(x,y) && !map.shelves().fallAt(x,y)) {
        assert.equal(map.survey(x,y).kind, TD.TK.WALL);
        dryContacts++;
      }
    }
    assert.ok(dryContacts);
  }
  assert.ok(nearFullWidth > broad * 0.75);
  for (const width of [1,2,3]) assert.ok(widths.has(width));
  assert.ok([...facing].some(f=>f%2===0) && [...facing].some(f=>f%2===1));
});

test('labels center on the final territory and fit on its named surface', () => {
  const {atlasLabelLayout} = require('./geography.js');
  const cols = 5, rows = 4, unit = 8, w = cols*unit, h = rows*unit;
  const triangles = new Int32Array(4*cols*rows);
  const label = {halfWidth:4, halfHeight:2};
  function locate(allowed) {
    const scan = atlasLabelLayout([label], triangles, cols, unit, w);
    for (let y=0; y<h; y++) scan(y, Int32Array.from({length:w}, (_,x)=>allowed(x,y) ? 0 : -1));
  }
  locate(() => true);
  assert.deepEqual([label.x,label.y],[20,16]);
  const island = (x,y) => y < 13 || x < 8 || x >= 32;
  locate(island);
  assert.deepEqual([label.x,label.y],[20,11]);
  for (let y=label.y-2; y<label.y+2; y++) for (let x=label.x-4; x<label.x+4; x++) assert.ok(island(x,y));
  locate((x,y)=>x===20 || y===16);
  assert.equal(label.distance, Infinity);
});

test('lake events can own a lake, surrounding regions can share one, and dry region sites are on land', () => {
  // A lake is a sampled region event. Exercise both outcomes across
  // several worlds, while checking the sites of every individual map.
  let exclusive = 0, shared = 0;
  for (const seed of [3,7,11]) {
    const {map} = TD.generateGeography(seed,5);
    const {cols, regionTriangles: ids} = map.grid, mat = map.shapes.material, band = TD.MAXT+1;
    const seen = new Uint8Array(mat.length);
    for (let j=0; j<mat.length; j++) {
      if (seen[j] || !(map.shapes.lakeBits[j>>2] & (1<<(j&3)))) continue;
      const queue=[j], owners=new Set();
      seen[j]=1;
      for (let i=0; i<queue.length; i++) {
        const v=queue[i], k=v&3, cell=v-k;
        owners.add(ids[v]);
        for (const n of [cell+((k+1)%4),cell+((k+3)%4),v+[2-4*cols,6,4*cols-2,-6][k]]) {
          if ((map.shapes.lakeBits[n>>2] & (1<<(n&3))) && !seen[n]) { seen[n]=1; queue.push(n); }
        }
      }
      const kinds=[...owners].map(id=>map.regions[id]?.kind);
      if (kinds.length===1 && kinds[0]==='lake') exclusive++;
      if (kinds.length>1 && !kinds.includes('lake') && !kinds.includes(undefined)) shared++;
    }
    for (const r of map.regions) {
      const first = 4*r.site;
      const m = [2,3,0,1].map(k=>mat[first+k]).find(Boolean);
      assert.equal(r.kind==='lake', m>band);
    }
    assert.ok(ids.every((id,j)=>!mat[j] || id>=0), 'the lake must keep its enclosed islands on the map');
  }
  assert.ok(exclusive && shared);
});

test('subregion names vary within a terrain type and are unique within each final parent', () => {
  const {map} = TD.generateGeography(7,3);
  const byRegion=map.regions.map(()=>new Set()), byKind=new Map();
  for (const sub of map.subs) {
    assert.ok(typeof sub.name==='string' && sub.name.trim());
    assert.ok(!byRegion[sub.region].has(sub.name));
    byRegion[sub.region].add(sub.name);
    if (!byKind.has(sub.kind)) byKind.set(sub.kind,new Set());
    byKind.get(sub.kind).add(sub.name);
  }
  assert.ok([...byKind.values()].some(names=>names.size>4));
});

test('meadow favors lower ground and hills favor repeated rises across the territory', () => {
  // The mesa and rolling profiles have identical terrace areas at both heights.
  // Only the arrangement of the higher ground differs.
  function weights(profile, pitch = 1) {
    const cols = profile.length + 2, rows = 10;
    const owners = new Int32Array(4 * cols * rows).fill(-1);
    const material = new Uint8Array(owners.length);
    for (let y = 1; y < rows - 1; y++) for (let x = 1; x < cols - 1; x++) {
      const j = 4 * (y * cols + x);
      owners.fill(0, j, j + 4);
      material.fill(1 + profile[x - 1], j, j + 4);
    }
    return TD._dbg.reliefBiomeWeights(owners, material, 1, cols, pitch)[0];
  }
  for (const pitch of [1, 3, 6]) {
    const plain = weights(Array(12).fill(1), pitch);
    const plateau = weights(Array(12).fill(3), pitch);
    const mesa = weights([1,1,1,2,2,2,2,2,2,1,1,1], pitch);
    const rolling = weights([1,2,2,1,1,2,2,1,1,2,2,1], pitch);
    assert.ok(plateau.meadow > 0 && plateau.meadow < plain.meadow / 10);
    assert.equal(plain.hills, plateau.hills);
    assert.ok(plateau.hills > 0 && plateau.hills < mesa.hills);
    assert.ok(rolling.hills > 4 * mesa.hills);
  }
});

test('territory size changes sampling density independently of terrain and parent boundaries', () => {
  const regions = [0, 0], subs = [0, 0], counts = new Set();
  for (const seed of [1, 3, 5, 7, 11]) {
    const small = TD.generateGeography(seed, 2, {regionSize: 0.5, subregionSize: 0.5}).map;
    const largeRegions = TD.generateGeography(seed, 2, {regionSize: 2, subregionSize: 0.5}).map;
    const largeSubs = TD.generateGeography(seed, 2, {regionSize: 0.5, subregionSize: 2}).map;
    assert.deepEqual(small.grid.surface, largeRegions.grid.surface);
    assert.deepEqual(small.grid.regionTriangles, largeSubs.grid.regionTriangles);
    assert.deepEqual(small.regions, largeSubs.regions);
    counts.add(small.regions.length);
    regions[0] += small.regions.length;
    regions[1] += largeRegions.regions.length;
    subs[0] += small.subs.length;
    subs[1] += largeSubs.subs.length;
  }
  assert.ok(counts.size > 1);
  assert.ok(regions[0] > 2 * regions[1]);
  assert.ok(subs[0] > 2 * subs[1]);
  for (const invalid of [0, -1, Infinity, NaN]) {
    for (const id of ['regionSize', 'subregionSize'])
      assert.throws(() => TD.generateGeography(3, 1, {[id]:invalid}), RangeError);
  }
});

test('incremental builder reuses only valid stages and agrees with fresh generation', () => {
  const build=TD.createAtlasBuilder();
  let geometry, borders, subs;
  for (const [regionSize,subregionSize,regionInfluence,stage,straightness=0,seed=3,width=160] of [
    [1,1,0,'terrain'], [1,2,0,'subregions'], [1,2,0,'none'], [2,1,0,'regions'],
    [2,1,60,'terrain'], [2,1,100,'terrain'], [2,2,100,'subregions'], [1,1,100,'terrain'],
    [1,1,0,'terrain'], [1,1,0,'terrain',80], [1,1,0,'terrain',80,9], [1,1,0,'terrain',80,9,175]
  ]) {
    const options={regionSize,subregionSize,regionInfluence,straightness};
    const {map,changed}=build(seed,width,120,options);
    assert.equal(changed,stage);
    assert.equal(map.shapes===geometry,stage!=='terrain');
    assert.equal(map.grid.regionTriangles===borders,stage==='none' || stage==='subregions');
    assert.equal(map.grid.subTriangles===subs,stage==='none');
    geometry=map.shapes;
    borders=map.grid.regionTriangles;
    subs=map.grid.subTriangles;
    const fresh=TD.generateMap(seed,width,120,options).map;
    for (const key of ['grid','regions','subs','shapes','features'])
      assert.deepEqual(map[key],fresh[key],key+' after '+stage);
  }
});

test('region influence is optional, reproducible and independent of subregion density', () => {
  const build = options => TD.generateGeography(3,1,options).map;
  for (const regionInfluence of [-1,101,NaN,Infinity])
    assert.throws(() => build({regionInfluence}),RangeError);
  const original = build(), zero = build({regionInfluence:0});
  assert.deepEqual(original.grid,zero.grid);
  assert.deepEqual(original.shapes,zero.shapes);
  const options = {regionInfluence:70,straightness:60};
  const active = build(options), other = build({...options,subregionSize:2});
  assert.deepEqual(active.shapes,other.shapes);
  assert.deepEqual(active.grid.regionTriangles,other.grid.regionTriangles);
  assert.deepEqual(active.regions,other.regions);
  assert.deepEqual(active.grid,build(options).grid);
});

test('region influence changes relief and climate without changing the island outline', () => {
  function samples(regionInfluence) {
    const data = {};
    let edges=0, heatJump=0, rainJump=0, highest=0;
    // Mountain slopes can extend into nearby hills. Sample enough
    // worlds that those neighbours don't dominate the hill statistics.
    for (let seed=1; seed<=16; seed++) {
      const m = TD.generateGeography(seed,2,{regionInfluence}).map;
      const {cols,surface,owner,dampness,temperature} = m.grid;
      for (let i=0; i<owner.length; i++) {
        if (owner[i]<0 || !surface[i]) continue;
        const kind = m.regions[owner[i]].kind;
        const p = data[kind] ||= {area:0,height:0,upper:0,summits:0,steps:0,rain:0,heat:0};
        const z = (surface[i]-1) % (TD.MAXT+1);
        const material = m.shapes.material[4*i+2];
        if (material) assert.equal(z,(material-1) % (TD.MAXT+1),'survey must reflect the fitted terraces');
        p.area++;
        p.height += z;
        if (z > 5) p.upper++;
        if (z >= 10) p.summits++;
        highest=Math.max(highest,z);
        p.rain += dampness[i];
        p.heat += temperature[i];
        for (const j of [i+1,i+cols]) {
          if (owner[i] === owner[j] && (surface[j]-1) % (TD.MAXT+1) !== z) p.steps++;
          if (owner[j]<0 || owner[j]===owner[i] || !surface[j]) continue;
          edges++;
          heatJump+=Math.abs(temperature[j]-temperature[i]);
          rainJump+=Math.abs(dampness[j]-dampness[i]);
        }
      }
      if (regionInfluence && seed===3) {
        const baseline = TD.generateGeography(seed,2).map;
        assert.deepEqual(surface.map(Boolean),baseline.grid.surface.map(Boolean));
        assert.notDeepEqual(m.shapes.faces,baseline.shapes.faces);
        assert.notDeepEqual(m.rivers.edges,baseline.rivers.edges);
      }
    }
    if (regionInfluence===100) {
      assert.ok(highest>10, 'the old tier 10 ceiling must not flatten the highest peaks');
      // Mean single-tile changes on a 0–255 scale. Individual cliffs
      // can still have sharp changes in climate.
      assert.ok(heatJump/edges<5 && rainJump/edges<6);
    }
    return (kind,field) => data[kind][field]/data[kind].area;
  }
  const low = samples(0), mid = samples(50), high = samples(100);
  // Measure separation across the sample, without requiring any one
  // region to contain a particular number of crests or high tiles.
  assert.ok(mid('peak','summits') > 2 * low('peak','summits'));
  assert.ok(high('peak','summits') > 1.15 * mid('peak','summits'),
    'the upper half of the slider should still substantially increase summit coverage');
  // The new upper tiers should be usable without flattening mountains at 10.
  assert.ok(high('peak','upper') > 0.45, 'strong influence creates prominent mountain ranges');
  assert.ok(high('hills','upper') > low('hills','upper'));
  assert.ok(high('peak','upper') > high('hills','upper'));
  assert.ok(high('hills','height') > mid('hills','height'));
  assert.ok(high('peak','summits') > high('highland','summits'));
  assert.ok(high('peak','summits') < 0.75, 'mountains still have slopes and valleys');
  assert.ok(high('hills','steps') > mid('hills','steps'));
  assert.ok(high('marsh','rain') > mid('marsh','rain'));
  for (const [kind,field,sign] of [
    ['peak','height',1],['highland','height',1],['hills','steps',1],['meadow','height',-1],
    ['marsh','rain',1],['forest','rain',1],['desert','rain',-1],['taiga','heat',-1],['tundra','heat',-1]
  ]) assert.ok(sign*(high(kind,field)-low(kind,field))>0,kind+' '+field);
});

test('spring pools vary in shape and stay connected on their own terrace', () => {
  const cols=18, rows=18, grid={cols,rows,pitch:1};
  const level=Uint8Array.from({length:cols*rows},(_,i)=>i%cols<9 ? 2 : 3);
  const shapes=new Set();
  for (let seed=1;seed<=32;seed++) {
    const river=TD._dbg.atlasRiverTiles(grid,level,[],{});
    river.spring([8.5,8.5],2,seed);
    const tiles=river.tiles, connected=new Set([8*cols+8]);
    for (const i of connected) {
      assert.equal(level[i],2);
      assert.ok([3,6,9,12,15].includes(tiles[i]));
      for (const [k,d] of [-cols,1,cols,-1].entries())
        if ((tiles[i] & (1<<k)) && (tiles[i+d] & (1<<((k+2)%4)))) connected.add(i+d);
    }
    assert.equal(connected.size,tiles.filter(Boolean).length);
    shapes.add(tiles.join(','));
  }
  assert.ok(shapes.size>8);
});

test('headwaters favour slopes, occasional pools and sustained but varied headings', () => {
  let springs=0, pools=0, nearSlope=0, narrow=0, flat=0, long=0, bends=0, zigzags=0;
  let approaches=0, sharp=0;
  for (const seed of [1,3,7]) {
    const {map}=TD.generateGeography(seed,3);
    const {cols,surface}=map.grid;
    const tier=i=>(surface[i]-1)%(TD.MAXT+1);
    const incoming=new Set(map.rivers.edges.map(e=>e.to));
    const next=new Map(map.rivers.edges.map(e=>[e.from,e]));
    const main=new Map();
    for (const e of map.rivers.edges)
      if (!e.reservoir && (!main.has(e.to) || main.get(e.to).flow<e.flow)) main.set(e.to,e);
    const heading=e=>e.spill>=0 ? TD.DIRS[map.shapes.crossings[e.spill].f] :
      [Math.sign(e.to%cols-e.from%cols),Math.sign(Math.floor(e.to/cols)-Math.floor(e.from/cols))];
    for (const e of map.rivers.edges) {
      const prev=main.get(e.from);
      if (!prev || e.reservoir || (prev.spill<0 && e.spill<0)) continue;
      const [x,y]=heading(prev), [u,v]=heading(e);
      approaches++;
      if (x*u+y*v<=0) sharp++;
    }
    for (const {kind,cell,pool} of map.rivers.sources) {
      if (kind!=='spring' || incoming.has(cell)) continue;
      springs++;
      if (pool) pools++;
      if (next.get(cell).width===1) narrow++;
      if ([1,-1,cols,-cols].some(d=>[1,2,3].some(n=>tier(cell+n*d)>tier(cell)))) nearSlope++;
    }
    function direction(i) {
      const e=next.get(i);
      return e && e.spill<0 && !e.reservoir ? e.to-i : 0;
    }
    for (const i of next.keys()) {
      const d=direction(i);
      if (!d) continue;
      flat++;
      const turn=direction(i+d);
      if (turn && turn!==d) {
        bends++;
        if (direction(i+d+turn)===d) zigzags++;
      }
      let n=1;
      while (n<12 && direction(i+n*d)===d) n++;
      if (n===12) long++;
    }
  }
  assert.ok(pools>0 && pools<springs/3);
  assert.ok(narrow>springs/2 && narrow<springs);
  assert.ok(nearSlope>springs/3);
  assert.ok(long<flat/10 && zigzags<bends/5);
  assert.ok(approaches>0 && sharp<approaches/4);
});

test('directed channels descend or stay level, conserve source discharge and reach outlets', () => {
  let forks = 0, merges = 0, lakeSources = 0, faster = 0, oceanOutlets = 0, inlandOutlets = 0;
  // Sample larger catchments too. Short, steep channels can drain without
  // ever finding room for a fork, even across several smaller worlds.
  for (const scale of [3,5]) for (const seed of [1, 3, 7]) {
    const {map} = TD.generateGeography(seed, scale);
    const {cols,pitch} = map.grid;
    const center = i => [(i % cols + 0.5) * pitch, (Math.floor(i / cols) + 0.5) * pitch];
    const mouths = new Map(map.rivers.mouths.map(m => [m.from,m]));
    const nodes = new Map();
    function node(cell) {
      if (!nodes.has(cell)) nodes.set(cell, {flow:0, out:[], parents:0});
      return nodes.get(cell);
    }
    for (const source of map.rivers.sources) {
      assert.ok(source.strength > 0);
      if (source.kind === 'lake') { assert.ok(source.lakeArea > 0); lakeSources++; }
      node(source.cell).flow += source.strength;
    }
    for (const edge of map.rivers.edges) {
      const a = center(edge.from), b = center(edge.to);
      const drop = map.survey(...a).tier - map.survey(...b).tier;
      assert.equal(drop, edge.spill < 0 ? 0 : 1);
      assert.ok(edge.flow > 0 && edge.speed >= 1);
      assert.equal(edge.strength, edge.flow * edge.speed);
      assert.equal(edge.width, Math.max(1, Math.round(1.2 * Math.sqrt(edge.strength))));
      if (drop) { assert.ok(edge.speed > 1); faster++; }
      if (edge.spill < 0 && !edge.reservoir) {
        for (const t of [0.05, 0.25, 0.5, 0.75, 0.95]) {
          const tile = map.survey(a[0] + (b[0]-a[0])*t, a[1] + (b[1]-a[1])*t);
          assert.equal(tile.kind, TD.TK.WATER);
        }
      }
      node(edge.from).out.push(edge);
      node(edge.to).parents++;
    }
    const queue = [...nodes.keys()].filter(i => !node(i).parents);
    for (const n of nodes.values()) if (n.parents > 1) merges++;
    for (let head = 0; head < queue.length; head++) {
      const i = queue[head], n = node(i);
      if (n.out.length > 1) forks++;
      if (n.out.length) {
        assert.ok(Math.abs(n.flow - n.out.reduce((sum,e) => sum + e.flow, 0)) < 1e-8);
      } else {
        const mouth=mouths.get(i);
        if (mouth) {
          oceanOutlets++;
          const [x,y]=center(i), [sx,sy]=center(mouth.seaCell);
          assert.ok(Math.abs(mouth.flow-n.flow)<1e-8);
          assert.equal(map.survey(sx,sy).kind, TD.TK.SEA);
          let atSea=false;
          for (let j=0; j<=32; j++) {
            const t=j/32, kind=map.survey(x+(sx-x)*t, y+(sy-y)*t).kind;
            if (kind===TD.TK.SEA) atSea=true;
            else assert.ok(!atSea && kind===TD.TK.WATER, 'the channel must remain wet up to open sea');
          }
        } else {
          inlandOutlets++;
          assert.ok(map.shapes.lakeBits[i], 'inland terminal must enter a lake');
        }
      }
      for (const e of n.out) {
        const next = node(e.to);
        next.flow += e.flow;
        if (--next.parents === 0) queue.push(e.to);
      }
    }
    assert.equal(queue.length, nodes.size, 'downstream links form an acyclic network');
  }
  assert.ok(forks && merges && lakeSources && faster && oceanOutlets && inlandOutlets);
});

test('ocean mouths drain to boundary-connected sea across straight and diagonal shores', () => {
  const {map} = TD.generateGeography(3, 3);
  const {cols, rows} = map.grid, mat = map.shapes.material;
  const receivers = new Set(map.rivers.mouths.map(m => m.seaCell));
  assert.ok(receivers.size > 0);
  // Walk seawards from the receivers to certify that these are ocean
  // connections, even on maps with sea-coloured pockets inside the island.
  for (const start of receivers) {
    const seen = new Set([start]), queue = [start];
    let reachesEdge = false;
    for (let h=0; h<queue.length && !reachesEdge; h++) {
      const i=queue[h], x=i%cols, y=Math.floor(i/cols);
      if (x===0 || y===0 || x===cols-1 || y===rows-1) { reachesEdge=true; break; }
      for (const v of [i-1,i+1,i-cols,i+cols]) {
        if (seen.has(v) || mat.subarray(4*v,4*v+4).some(Boolean)) continue;
        seen.add(v);
        queue.push(v);
      }
    }
    assert.ok(reachesEdge);
  }
  assert.ok(map.rivers.mouths.some(({from,seaCell}) =>
    from%cols !== seaCell%cols && Math.floor(from/cols) !== Math.floor(seaCell/cols)));
});

test('mouths open with diagonal tiles while the upstream lanes and ocean stay intact', () => {
  const cols=24, rows=24;
  for (const [dx,dy] of [[1,0],[-1,0],[0,1],[0,-1]]) for (const width of [1,2,3,4]) {
    const level=Uint8Array.from({length:cols*rows},(_,i)=>
      (i%cols-12)*dx+(Math.floor(i/cols)-12)*dy>0 ? 0 : 2);
    const material=Uint8Array.from({length:level.length*4},(_,j)=>level[j>>2]);
    const river=TD._dbg.atlasRiverTiles({cols,rows,pitch:1},level,material,{at:()=>false});
    const point=d=>[12.5+d*dx,12.5+d*dy];
    river.line(point(-9),point(0),width);
    river.outlet(point(0),point(1),width);
    const tiles=river.finish();
    const section=d=>Array.from({length:21},(_,j)=>
      tiles[(12+d*dy+(j-10)*dx)*cols+12+d*dx-(j-10)*dy]).filter(Boolean);
    assert.deepEqual(section(-6),Array(width).fill(15));
    const mouth=section(0);
    assert.ok(mouth.length>width);
    assert.ok([3,6,9,12].includes(mouth[0]) && [3,6,9,12].includes(mouth.at(-1)));
    assert.ok(mouth.slice(1,-1).every(mask=>mask===15));
    assert.ok(tiles.every((mask,i)=>!mask || level[i]));
  }
});

test('a cliff at one side of an outlet cannot push a spur up the opposite shore',()=>{
  const cols=48, grid={cols,rows:cols,pitch:1};
  const level=Uint8Array.from({length:cols*cols},(_,i)=>i%cols>23?0:2);
  const material=Uint8Array.from({length:level.length*4},(_,j)=>level[j>>2]);
  const wall=(x,y)=>x>=19 && x<24 && y>=25;
  for (let i=0;i<level.length;i++) if (wall(i%cols,Math.floor(i/cols))) level[i]=0;
  const river=TD._dbg.atlasRiverTiles(grid,level,material,{at:wall});
  river.line([6.5,24.5],[23.5,24.5],5);
  river.outlet([23.5,24.5],[24.5,24.5],5);
  const tiles=river.finish();
  assert.ok(tiles[24*cols+23]);
  for (let i=0;i<tiles.length;i++) if (tiles[i]) {
    assert.ok(level[i]);
    assert.ok(Math.floor(i/cols)>=19,'only the bank touching the shore may open beyond the five lanes');
  }
});

test('short bites in a wide bank close and its free corners use diagonal halves', () => {
  const grid={cols:24,rows:24,pitch:1};
  const river=TD._dbg.atlasRiverTiles(grid,new Uint8Array(24*24).fill(2),[],{});
  for (let y=8;y<=11;y++) river.tiles.fill(15,y*24+4,y*24+20);
  river.tiles.fill(0,8*24+9,8*24+11);
  const tiles=river.finish();
  assert.deepEqual([...tiles.slice(8*24+4,8*24+20)],[6,...Array(14).fill(15),12]);
  assert.ok(tiles.slice(7*24,8*24).every(mask=>!mask));
});

test('river channels use whole lanes and diagonal halves at native tile resolution', () => {
  function surface(pitch, wall = false) {
    const n = 48/pitch, grid = {cols:n, rows:n, pitch};
    const level = new Uint8Array(n*n).fill(2);
    if (wall) for (let y=0; y<n; y++) level[y*n+20]=0;
    return TD._dbg.atlasRiverTiles(grid, level, new Uint8Array(n*n*4).fill(2),
      {at: (x,y) => wall && Math.floor(x) === 20});
  }
  for (const width of [1,2,3,4,5]) for (const pitch of [1,2,3,6]) {
    const river = surface(pitch);
    river.line([12.5,6.5],[12.5,38.5],width);
    for (let y=6; y<=38; y++) {
      const row = river.tiles.slice(48*y,48*y+48);
      assert.equal(row.filter(v=>v === 15).length,width);
      assert.ok(row.every(v=>v === 0 || v === 15));
    }
    const diagonal = surface(pitch);
    diagonal.line([8.5,8.5],[38.5,38.5],width);
    const across = Array.from({length:25}, (_,i) => diagonal.tiles[(12+i)*48+36-i]);
    assert.equal(across.filter(v=>v===15).length,width);
    assert.ok(diagonal.tiles.includes(3) && diagonal.tiles.includes(12));
    diagonal.line([8.5,38.5],[38.5,8.5],width);
    diagonal.line([23.5,23.5],[40.5,23.5],width);
    assert.ok(diagonal.tiles.includes(6) && diagonal.tiles.includes(9));
    assert.ok(diagonal.tiles.every(v=>[0,3,6,9,12,15].includes(v)));
  }
  const cliff = surface(1,true);
  cliff.line([19.5,5.5],[19.5,24.5],4);
  for (let y=5; y<=24; y++)
    assert.deepEqual([...cliff.tiles.slice(48*y+15,48*y+22)], [0,15,15,15,15,0,0]);
});

test('a broad reach shifts both banks ahead of a cliff without changing width',()=>{
  const cols=36, grid={cols,rows:cols,pitch:1};
  for (const [dx,dy] of [[1,0],[0,1],[-1,0],[0,-1]]) {
    const point=(u,v)=>[17.5+u*dx-v*dy,17.5+u*dy+v*dx];
    const index=(u,v)=>{const [x,y]=point(u,v);return Math.floor(y)*cols+Math.floor(x);};
    const level=new Uint8Array(cols*cols).fill(2);
    for (let u=-2;u<=2;u++) for(let v=-7;v<0;v++) level[index(u,v)]=0;
    function build(stations) {
      const river=TD._dbg.atlasRiverTiles(grid,level,[],{});
      for (let k=1;k<stations.length;k++) river.line(point(stations[k-1],0),point(stations[k],0),7);
      return river.finish();
    }
    const tiles=build([-14,14]);
    assert.deepEqual(build([-14,-9,-3,0,2,11,14]),tiles);
    let last;
    for (let u=-12;u<=12;u++) {
      let area=0,bank;
      for (let v=-9;v<=9;v++) {
        const i=index(u,v);
        if (!tiles[i]) continue;
        assert.ok(level[i]);
        area+=tiles[i]===15?1:0.5;
        bank??=v;
      }
      assert.equal(area,7);
      if (last!=null) assert.ok(Math.abs(last-bank)<=1);
      last=bank;
    }
  }
});

test('junction geometry is independent of branch discovery order',()=>{
  const grid={cols:40,rows:40,pitch:1};
  const edges=[[4,20,20,20,2],[9,9,20,20,3],[20,20,26,20,4],
    [26,20,35,20,3],[26,20,35,29,2]];
  const build=list=>{
    const river=TD._dbg.atlasRiverTiles(grid,new Uint8Array(1600).fill(2),[],{});
    for (const [x,y,u,v,w] of list) river.line([x+.5,y+.5],[u+.5,v+.5],w);
    return river.finish();
  };
  const expected=build(edges);
  assert.deepEqual(build(edges.slice().reverse()),expected);
  assert.deepEqual(build([edges[2],edges[1],edges[4],edges[0],edges[3]]),expected);
  assert.equal(expected[20*40+20],15);
  assert.equal(expected[20*40+26],15);
});

test('a stagger between diagonal cliffs fits both banks into the free halves', () => {
  const grid={cols:16,rows:16,pitch:1};
  for (const dx of [-1,1]) for (const dy of [-1,1]) for (const swap of [false,true]) {
    const level=new Uint8Array(256).fill(2), material=new Uint8Array(1024).fill(2);
    const point=(u,v)=>[7.5+dx*(swap?v:u),7.5+dy*(swap?u:v)];
    const index=(u,v)=>{
      const [x,y]=point(u,v);
      return Math.floor(y)*16+Math.floor(x);
    };
    const a=index(0,0), b=index(1,2);
    const shape=(dx>0?2:8)|(dy>0?4:1);
    level[a]=level[b]=0;
    for (let k=0;k<4;k++) material[4*(shape&(1<<k)?b:a)+k]=3;
    const river=TD._dbg.atlasRiverTiles(grid,level,material,{at:()=>false});
    river.line(point(1,-2),point(1,1),1);
    river.line(point(1,1),point(0,1),1);
    river.line(point(0,1),point(0,4),1);
    // Flow beyond the wall must not turn a legal half into a square.
    river.tiles[index(0,-1)]=15;
    const tiles=river.finish();
    assert.equal(tiles[a],shape);
    assert.equal(tiles[b],15^shape);
    for (const i of [index(1,0),index(1,1),index(0,1),index(0,2)]) assert.equal(tiles[i],15);
  }
});

test('a spare diagonal lane cannot jump a blocked flank or paint a mismatched half', () => {
  const grid={cols:16,rows:16,pitch:1};
  const level=new Uint8Array(256).fill(2), material=new Uint8Array(1024).fill(2);
  const flank=7*16+8;
  level[flank]=0;
  material[4*flank]=material[4*flank+1]=3;
  const river=TD._dbg.atlasRiverTiles(grid,level,material,{at:()=>false});
  river.line([7.5,7.5],[8.5,8.5],2);
  assert.equal(river.tiles[flank],12);
  assert.equal(river.tiles[6*16+8],0);
  assert.equal(river.tiles[8*16+6],15);
  assert.equal(river.tiles[9*16+7],15);
  material[4*flank]=2;
  material[4*flank+2]=3;
  const other=TD._dbg.atlasRiverTiles(grid,level,material,{at:()=>false});
  other.line([7.5,7.5],[8.5,8.5],1);
  assert.equal(other.tiles[flank],0);
});

test('a channel covers a submerged pond remnant but stops at open lake water', () => {
  const grid={cols:16,rows:16,pitch:1}, i=8*16+8;
  for (const open of [false,true]) {
    const lake=new Uint8Array(256);
    lake[i]=lake[i+1]=15;
    if (open) lake[i+2]=15;
    const before=lake.slice();
    const river=TD._dbg.atlasRiverTiles(grid,new Uint8Array(256).fill(2),[],{});
    river.line([4.5,8.5],[8.5,8.5],1);
    const t=river.finish(lake);
    assert.equal(t[i],15);
    assert.equal(t[i+1],open?0:15);
    assert.equal(t[i+2],0);
    assert.deepEqual(lake,before);
  }
});

test('turns on even survey pitches do not leave a projecting diagonal cap', () => {
  for (const width of [1,2,3]) for (const reverse of [false,true]) {
    const grid = {cols:24,rows:24,pitch:2};
    const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(24*24).fill(2),[],{});
    const path = [[6,24],[16,14],[30,14],[40,24]];
    if (reverse) path.reverse();
    for (let i=1;i<path.length;i++) river.line(path[i-1],path[i],width);
    const tiles = river.finish();
    const top = 14-Math.floor(width/2);
    assert.ok(!tiles.slice(0,top*48).some(Boolean));
    for (let x=16; x<30; x++) {
      for (let y=top; y<top+width; y++) assert.equal(tiles[y*48+x],15);
    }
  }
});

test('a diagonal channel can pass between distant walls in the same survey cells', () => {
  for (const [dx,dy] of [[1,1],[1,-1],[-1,1],[-1,-1]]) {
    const grid = {cols:5,rows:5,pitch:2};
    const level = new Uint8Array(25).fill(2);
    level[12+dx] = level[12+5*dy] = 0;
    const material = new Uint8Array(100).fill(2);
    const x = 5+dx, y = 5+dy;
    let setback = 1;
    const river = TD._dbg.atlasRiverTiles(grid,level,material,{
      at:(u,v) => Math.max(Math.abs(u-x), Math.abs(v-y)) > setback
    });
    assert.ok(river.clearCorner(12,dx,dy));
    setback = 0.5;
    assert.ok(!river.clearCorner(12,dx,dy));
    setback = 1;
    material.fill(3,4*(12+dx),4*(13+dx));
    assert.ok(!river.clearCorner(12,dx,dy));
  }
});

test('short axial reaches in a wide diagonal channel keep both banks angled', () => {
  const grid = {cols:32,rows:24,pitch:2};
  const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(32*24).fill(2),[],{});
  const path = [[16,22],[18,20],[22,20],[26,16],[28,16],[32,12],[34,12],[40,6]];
  for (let k=1; k<path.length; k++) river.line(path[k-1],path[k],3);
  const t = river.finish();
  for (let y=10; y<=19; y++) {
    const row = t.slice(64*y,64*(y+1));
    assert.equal(row[row.findIndex(Boolean)],6);
    assert.equal(row[row.findLastIndex(Boolean)],9);
  }
});

test('a tributary does not leave a V in the straight opposite bank', () => {
  const grid = {cols:20,rows:20,pitch:1};
  for (const step of [1,20]) for (const side of [-1,1]) {
    const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(400).fill(2),[],{});
    const inward = side*(step===1 ? 20 : 1);
    const base = step===1 ? (side>0 ? 4 : 1) : (side>0 ? 2 : 8);
    const i=210, t=river.tiles;
    for (let x=-4; x<5; x++) t[i+x*step]=t[i+inward+x*step]=15;
    t[i] = base | (step===1 ? 8 : 1);
    t[i+step] = base | (step===1 ? 2 : 4);
    t[i+2*inward]=t[i+3*inward]=15;
    river.finish();
    assert.equal(t[i],15);
    assert.equal(t[i+step],15);
    assert.equal(t[i-inward],0);
    assert.equal(t[i+3*inward],15);
  }
});

test('bank repairs close dry pockets without filling a wider island', () => {
  const grid = {cols:20,rows:20,pitch:1};
  const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(400).fill(2),[],{});
  const t = river.tiles;
  for (const [j,mask] of [0,3,6,9,12].entries()) {
    const i = 42 + j*3;
    for (const v of [i-20,i+1,i+20,i-1]) t[v]=15;
    t[i]=mask;
  }
  const path = [[5,8],[12,8],[12,15],[5,15],[5,8]];
  for (let i=1; i<path.length; i++) river.line(path[i-1],path[i],1);
  river.finish();
  for (let j=0; j<5; j++) assert.equal(t[42+j*3],15);
  for (let y=9; y<15; y++) for (let x=6; x<12; x++) assert.equal(t[y*20+x],0);
});

test('an off-centre waterfall uses its fitted banks without a second diagonal channel',()=>{
  const cols=40, grid={cols,rows:cols,pitch:1};
  const river=TD._dbg.atlasRiverTiles(grid,new Uint8Array(cols*cols).fill(2),[],{});
  river.line([3.5,19.5],[14.5,19.5],7);
  river.line([14.5,19.5],[18.5,15.5],7);
  river.waterfall({
    width:10,poly:[[22,9],[22,19],[19,19],[19,9]],
    drop:[[21,9],[21,19],[20,19],[20,9]]
  },[18.5,15.5],[22.5,15.5]);
  const tiles=river.finish();
  assert.ok(!tiles.subarray(0,9*cols).some(Boolean));
  for (let y=9;y<19;y++) {
    assert.equal(tiles[y*cols+19],15);
    assert.equal(tiles[y*cols+21],15);
  }
  assert.equal(tiles[15*cols+18],15);
});

test('a diagonal waterfall turning into a two-tile channel leaves no tip or pinched bank', () => {
  const grid = {cols:18,rows:18,pitch:2};
  const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(324).fill(2),[],{});
  const crossing = {
    width:2,
    poly:[[10,20],[12,18],[15,21],[13,23]],
    drop:[[11,21],[13,19],[13.5,19.5],[11.5,21.5]]
  };
  river.waterfall(crossing,[15,21],[11,19]);
  river.line([11,19],[3,19],2);
  river.line([23,21],[15,21],2);
  const t = river.finish();
  for (let x=12; x<23; x++) {
    assert.equal(t[20*36+x],15);
    assert.equal(t[21*36+x],15);
    assert.equal(t[22*36+x],0);
  }
});

test('a lake can close the last side of a dry pocket at a river mouth', () => {
  const grid = {cols:12,rows:12,pitch:2};
  for (const mask of [15,9]) {
    const river = TD._dbg.atlasRiverTiles(grid,new Uint8Array(144).fill(2),[],{});
    const lake = new Uint8Array(144);
    lake[4*12+4]=mask;
    const i=8*24+5;
    river.tiles.fill(15,i-24,i-21);
    river.tiles.fill(15,i+24,i+27);
    river.tiles[i]=9;
    const t=river.finish(lake);
    assert.deepEqual([...t.slice(i,i+4)],[15,15,15,0]);
    assert.equal(lake[4*12+4],mask);
  }
});

test('native channels stay connected at tile corners and across coarse survey cells', () => {
  for (const [seed,w,h] of [[3,800,600],[7,1601,384]]) {
    const {map} = TD.generateMap(seed,w,h);
    const {pitch,cols,rows} = map.grid;
    const {riverTiles} = map.shapes;
    assert.equal(riverTiles.length,cols*rows*pitch*pitch);
    assert.ok(riverTiles.every(v=>[0,3,6,9,12,15].includes(v)));
    for (const edge of [...map.rivers.edges,...map.rivers.mouths]) {
      if (edge.reservoir || edge.spill>=0) continue;
      const to = edge.to ?? edge.seaCell;
      const x = edge.from%cols, y = Math.floor(edge.from/cols);
      for (let j=1; j<16; j++) {
        const u = x + 0.5 + (to%cols-x)*j/16;
        const v = y + 0.5 + (Math.floor(to/cols)-y)*j/16;
        const kind = map.survey(u*pitch,v*pitch).kind;
        assert.ok(kind === TD.TK.WATER || (edge.seaCell !== undefined && kind === TD.TK.SEA),
          'dry step on the directed route at '+u*pitch+', '+v*pitch);
      }
    }
  }
});

test('border teeth are removed on both axes without shifting water, sites or diagonal halves', () => {
  const cols=12, n=cols*cols;
  for (const k of [0,1,2,3]) for (const river of [false,true]) {
    const ids = new Int32Array(n*4), material = new Uint8Array(n*4).fill(2);
    const dist = new Int32Array(n*4).fill(1);
    const teeth = Array.from({length:8}, (_,j) => 4*(2*cols+2+j*(k%2?cols:1))+k);
    for (const v of teeth) {
      ids[v]=1;
      if (river) material[v] += TD.MAXT+1;
    }
    dist[teeth[4]]=0;
    const diagonal = [0,1,1,0];
    ids.set(diagonal);
    const single = 4*(10*cols+10)+k;
    ids[single]=1;
    material[single]=material[(single&~3)+((k+1)&3)]=3;
    const original = material.slice();
    TD._dbg.removeBorderTeeth(ids,[{},{}],material,new Uint8Array(n),dist);
    assert.equal(ids[single],0);
    for (const v of teeth) assert.equal(ids[v], +(v===teeth[4]));
    assert.deepEqual([...ids.slice(0,4)],diagonal);
    assert.deepEqual(material, original);
  }
});

test('straight riverbanks have no repeated triangular teeth in either territory layer', () => {
  const {map} = TD.generateGeography(3, 5);
  const {cols, regionTriangles, subTriangles} = map.grid;
  const {material, lakeBits} = map.shapes;
  for (const ids of [regionTriangles, subTriangles]) {
    const tips = new Map();
    let bankTiles = 0;
    for (let i = 0; i < lakeBits.length; i++) {
      if (lakeBits[i]) continue;
      const base = 4*i;
      let wet = 0;
      for (let k=0; k<4; k++) if (material[base+k] > TD.MAXT+1) wet++;
      if (!wet || wet === 4) continue;
      bankTiles++;
      for (let k=0; k<4; k++) {
        const a = ids[base+k], b = ids[base+((k+1)&3)];
        if (a < 0 || b < 0 || a === b) continue;
        if (ids[base+((k+2)&3)] !== b || ids[base+((k+3)&3)] !== b) continue;
        const step = k%2 ? cols : 1;
        const key = base+k, owners = a + '/' + b;
        assert.ok(tips.get(key-4*step) !== owners || tips.get(key-8*step) !== owners,
          'repeated triangular border at ' + (i%cols) + ',' + Math.floor(i/cols));
        tips.set(key, owners);
      }
    }
    assert.ok(bankTiles > 0);
  }
});

test('coarse territory edges use diagonals and most forks have space to diverge', () => {
  const {map} = TD.generateGeography(3,10,{straightness:75});
  const {cols,pitch,regionTriangles,subTriangles} = map.grid;
  for (const ids of [regionTriangles,subTriangles]) {
    // At a staircase each solid cell has two adjacent sides touching
    // the same neighbour, and the pattern repeats one row further on.
    for (let b=4*cols; b<ids.length-4*cols; b+=4) {
      const a = ids[b], c = ids[b+2-4*cols];
      if (a<0 || c<0 || a===c) continue;
      for (const d of [-1,1]) {
        let run = 0;
        for (let v=b; ids[v]===a && ids[v+1]===a && ids[v+2]===a && ids[v+3]===a &&
            ids[v+2-4*cols]===c && ids[v+(d===1?7:-3)]===c; v+=4*(cols+d)) run++;
        assert.ok(run < 4,'staircase at cell '+(b>>2));
      }
    }
  }
  const next = new Map();
  for (const e of map.rivers.edges) {
    if (!next.has(e.from)) next.set(e.from,[]);
    next.get(e.from).push(e.to);
  }
  function reach(i) {
    const cells = new Set();
    for (let d=0; d<12 && i!==undefined; d+=pitch) {
      cells.add(i);
      i = next.get(i)?.at(-1);
    }
    return cells;
  }
  let forks=0, quick=0;
  for (const links of next.values()) if (links.length>1) {
    forks++;
    const main = reach(links[0]);
    if ([...reach(links[1])].some(i=>main.has(i))) quick++;
  }
  assert.ok(forks>0 && quick/forks<0.5);
});

test('straightness preserves the default and gradually lengthens terrain edges', () => {
  const ordinary = TD.generateGeography(3).map;
  const zero = TD.generateGeography(3, 1, {straightness: 0}).map;
  assert.deepEqual(zero.grid, ordinary.grid);
  assert.deepEqual(zero.shapes, ordinary.shapes);
  for (const bad of [-1, 101, Infinity, NaN])
    assert.throws(() => TD.generateGeography(3, 1, {straightness: bad}), RangeError);

  function meanRun(map) {
    const {faces} = map.shapes;
    return faces.reduce((sum, {poly:[a,b]}) =>
      sum + Math.hypot(a[0]-b[0], a[1]-b[1]), 0) / faces.length;
  }
  for (const seed of [1, 3, 7, 11]) {
    const [original, mid, full] = [0,50,100].map(straightness =>
      TD.generateGeography(seed, 1, {straightness}).map);
    assert.ok(meanRun(original) < meanRun(mid));
    assert.ok(meanRun(mid) < meanRun(full));
    assert.equal(new Set(full.shapes.faces.map(face => face.f)).size, 8);
    assert.deepEqual(TD.generateGeography(seed, 1, {straightness: 100}).map.shapes, full.shapes);
    // Straightening may shift a bay, but the original mainland should remain recognizable.
    let overlap = 0, union = 0;
    for (let i=0; i<original.grid.surface.length; i++) {
      const a = original.grid.surface[i], b = full.grid.surface[i];
      if (a && b) overlap++;
      if (a || b) union++;
    }
    assert.ok(overlap/union > 0.85);
  }
});

test('straightening broadens the tips of a ridge without losing its long slopes', () => {
  const cols = 96, rows = 96;
  const surface = Uint8Array.from({length: cols*rows}, (_,i) => {
    const radius = Math.abs(i%cols - 48) + Math.abs(Math.floor(i/cols) - 48);
    return radius < 27 ? 3 : radius < 42 ? 2 : 0;
  });
  const grid = {cols, rows, pitch: 1, surface};
  const widths = tolerance => TD.atlasShelves(grid, tolerance).faces.map(({f, poly:[a,b]}) =>
    ({f, length: Math.max(Math.abs(b[0]-a[0]), Math.abs(b[1]-a[1]))}));
  const natural = widths(0), mid = widths(4), strong = widths(8);
  assert.deepEqual(widths(), natural);
  for (const dir of [0,2,4,6]) {
    const cap = faces => faces.find(({f}) => f === dir).length;
    assert.ok(cap(natural) < cap(mid) && cap(mid) < cap(strong));
    assert.ok(strong.find(({f}) => f === dir+1).length >= 10);
  }
});

test('a basin beside a straightened shore has room for its outer wall', () => {
  const cols = 64, rows = 64;
  const surface = Uint8Array.from({length: cols*rows}, (_,i) => {
    const x = i%cols, y = Math.floor(i/cols);
    if (y < 10 || x < 6 || x > 56 || y > 52) return 0;
    return y >= 11 && y < 28 && x > 20 && x < 42 ? 1 : 2;
  });
  const {faces} = TD.atlasShelves({cols, rows, pitch: 1, surface}, 8);
  assert.ok(faces.length > 0);
  assert.ok(faces.every(face => face.poly.every(([,y]) => y > 10)));
});

test('both diagonal border directions keep the same pixel ownership through tile centres', () => {
  const {borderTriangle} = require('./geography.js');
  for (const unit of [1, 3, 5, 6, 8, 12]) {
    for (let y = 0; y < unit; y++) for (let x = 0; x < unit; x++) {
      const k = borderTriangle(2*x+1-unit, 2*y+1-unit);
      assert.equal(k===0 || k===1, x>=y);
      assert.equal(k===1 || k===2, x+y>=unit-1);
    }
  }
});

function atlasComponents(mask, cols) {
  const remaining=mask.slice(), areas=[];
  for (let i=0; i<remaining.length; i++) if (remaining[i]) {
    const cells=[i];
    remaining[i]=0;
    for (const j of cells) for (const n of [j-1,j+1,j-cols,j+cols]) {
      if (!remaining[n]) continue;
      remaining[n]=0;
      cells.push(n);
    }
    areas.push(cells.length);
  }
  return areas;
}

test('islandiness favors separated land and keeps small islands and diagonal fragments assigned', () => {
  const totals=[0,0];
  for (const seed of [1,3,7,12,39,62,136]) for (const i of [0,1]) {
    const {map}=TD.generateGeography(seed,1,{islandiness:100*i});
    const {cols,surface,regionTriangles:r,subTriangles:s}=map.grid;
    totals[i]+=atlasComponents(surface,cols).filter(n=>n>20).length;
    if (i) for (let j=0;j<r.length;j++) if (map.shapes.material[j] && surface[j>>2]) {
      assert.ok(r[j]>=0 && s[j]>=0);
      assert.equal(map.subs[s[j]].region,r[j]);
    }
  }
  assert.ok(totals[1]>totals[0]);
});

test('world controls adjust relief, standing water and river flow independently', () => {
  const build=o=>TD.generateGeography(3,2,o).map;
  const dry=build({waterBodies:0,rivers:0}), flat=build({hilliness:0});
  assert.ok(!dry.shapes.lakeBits.some(Boolean));
  assert.equal(dry.shapes.rivers.sources.length,0);
  assert.ok(flat.grid.surface.every((v,i)=>!!v===!!dry.grid.surface[i] && (!v || (v-1)%(TD.MAXT+1)<=1)));
  const small=build({waterBodySize:0.25,riverSize:0.25});
  const large=build({waterBodySize:2,riverSize:2});
  assert.ok(large.shapes.lakeBits.filter(Boolean).length>small.shapes.lakeBits.filter(Boolean).length);
  assert.ok(large.shapes.rivers.edges.every(e=>Number.isInteger(e.width) && e.width>=1));
  assert.ok(Math.max(...large.shapes.rivers.edges.map(e=>e.width))>Math.max(...small.shapes.rivers.edges.map(e=>e.width)));
  assert.ok(build({rivers:3}).shapes.rivers.sources.length>build({rivers:0.5}).shapes.rivers.sources.length);
});

test('variability controls widen sampled size distributions within the same world', () => {
  function spread(a) {
    const mean=a.reduce((s,n)=>s+n,0)/a.length;
    return a.reduce((s,n)=>s+(n/mean-1)**2,0)/a.length;
  }
  function territories(ids,count) {
    const area=Array(count).fill(0);
    for (const id of ids) if (id>=0) area[id]++;
    return area;
  }
  const results=[0,2].map(v=>{
    const {map:m}=TD.generateGeography(2,2,{
      waterBodySizeVariability:v,riverSizeVariability:v,regionSizeVariability:v,subregionSizeVariability:v
    });
    return [
      atlasComponents(m.shapes.lakeBits,m.grid.cols),
      m.shapes.rivers.sources.map(q=>q.strength),
      territories(m.grid.regionTriangles,m.regions.length),
      territories(m.grid.subTriangles,m.subs.length)
    ].map(spread);
  });
  assert.ok(results[0].every((v,i)=>v<results[1][i]));
});

test('region and subregion profiles multiply world settings and inherit defaults', () => {
  const types=require('./regions.json');
  for (const type of Object.values(types)) {
    assert.ok(type.subregions[type.defaultSubregion]);
    for (const child of Object.values(type.subregions)) assert.ok(child.names.length>0);
  }
  const build=TD.createAtlasBuilder();
  const options={riverSize:1.5,riverSizeVariability:0};
  const {map}=build(3,320,240,options);
  const regionSettings={forest:{settings:{},subregions:{woods:{settings:{}}}}};
  assert.equal(build(3,320,240,{...options,regionSettings}).changed,'none');
  regionSettings.forest.settings.riverSize=2;
  regionSettings.forest.subregions.woods.settings.riverSize=0.25;
  const edited=build(3,320,240,{...options,regionSettings});
  assert.equal(edited.changed,'terrain');
  const observed=new Set();
  for (const {cell,strength,kind} of edited.map.shapes.rivers.sources) {
    if (kind!=='spring') continue;
    const forest=map.regions[map.grid.owner[cell]]?.kind==='forest';
    const woods=map.subs[map.grid.sub[cell]]?.kind==='woods';
    const multiplier=forest ? (woods ? 0.5 : 2) : 1;
    assert.equal(strength,(1.5*multiplier)**2);
    observed.add(multiplier);
  }
  assert.equal(observed.size,3);
  function localities(subregionSize) {
    const settings=Object.fromEntries(Object.keys(types).map(k=>[k,{settings:{subregionSize}}]));
    return build(3,320,240,{regionSettings:settings}).map.subs.length;
  }
  assert.ok(localities(0.5)>localities(2));
});

test('chunked terrain shading and region tint match a single pass through the whole map', () => {
  const {bandShading,blendRadius}=require('./geography.js');
  const cols=17, rows=41, count=cols*rows;
  const job={
    cols, seed:23, row0:0, ownerOffset:0,
    colours:[[22,31,42],[125,141,100],[209,158,130]],
    biomeIndex:Uint8Array.of(1,2,0),
    owner:Int32Array.from({length:count},(_,i)=>i%11===0 ? -1 : (i%cols+Math.floor(i/cols))%3),
    regionTriangles:Int32Array.from({length:count*4},(_,j)=>j%3),
    surface:Uint8Array.from({length:count},(_,i)=>+(i%11!==0))
  };
  for (const pitch of [1,2,6]) {
    const whole=bandShading({...job,pitch},TD.fbm);
    const radius=blendRadius(4.5,pitch);
    for (let row0=0;row0<rows;row0+=9) {
      const row1=Math.min(row0+9,rows), from=Math.max(row0-radius,0);
      const chunk=bandShading({...job,pitch,row0,ownerOffset:(row0-from)*cols,
        owner:job.owner.slice(from*cols,(row1+radius)*cols),
        surface:job.surface.slice(row0*cols,row1*cols),
        regionTriangles:job.regionTriangles.slice(4*row0*cols,4*row1*cols)
      },TD.fbm);
      assert.deepEqual(chunk.grain,whole.grain.slice(row0*cols,row1*cols));
      assert.deepEqual(chunk.pigment,whole.pigment.slice(4*row0*cols,4*row1*cols));
    }
  }
});

test('coastal cliffs and beaches meet unclaimed ocean', () => {
  let cliffs=0,beaches=0;
  for (const seed of [1,2,3]) {
    const {map,plan}=TD.generateGeography(seed,2,{islandiness:90});
    const {cols,regionTriangles,subTriangles}=map.grid;
    const {material}=map.shapes;
    const across=[2-4*cols,6,4*cols-2,-6];
    const points=[[0.5,0.2],[0.8,0.5],[0.5,0.8],[0.2,0.5]];
    assert.equal(plan.n,map.regions.length);
    for (let j=0;j<material.length;j++) {
      if (!material[j]) {
        assert.equal(regionTriangles[j],-1);
        assert.equal(subTriangles[j],-1);
        continue;
      }
      const k=j%4,b=j-k,i=j>>2;
      for (const n of [b+(k+1)%4,b+(k+3)%4,j+across[k]]) if (!material[n]) {
        const [u,v]=points[k];
        if (map.shelves().wallAt(i%cols+u,Math.floor(i/cols)+v)) cliffs++;
        else beaches++;
      }
    }
  }
  assert.ok(cliffs && beaches>cliffs);
});

test('lake beds and the seabed have consecutive integer contours, including diagonal halves', () => {
  const {map}=TD.generateGeography(3,1);
  const {cols,rows,depthCorners}=map.grid;
  const {material,lakeBits}=map.shapes;
  const points=[[0.5,0.2],[0.8,0.5],[0.5,0.8],[0.2,0.5]];
  const depths=new Uint8Array(material.length);
  const lakes=new Set(), sea=new Set();
  for (let i=0;i<rows*cols;i++) {
    for (let k=0;k<4;k++) {
      const j=4*i+k, [u,v]=points[k];
      const p=map.survey(i%cols+u,Math.floor(i/cols)+v);
      if (p.kind===TD.TK.GROUND || p.kind===TD.TK.WALL) assert.equal(p.depth,0);
      if (p.kind!==TD.TK.SEA && p.kind!==TD.TK.WATER) continue;
      assert.ok(Number.isInteger(p.depth) && p.depth>0);
      if (material[j] && !(lakeBits[i] & (1<<k))) continue;
      assert.equal(p.depth,TD.waterBlocks(depthCorners,cols+1,1,i%cols,Math.floor(i/cols),k));
      depths[j]=p.depth;
      (material[j] ? lakes : sea).add(p.depth);
    }
  }
  for (const levels of [lakes,sea]) {
    assert.ok(levels.size>1);
    assert.equal(levels.size,Math.max(...levels));
  }
  for (let i=0;i<rows*cols;i++) for (let k=0;k<4;k++) {
    const j=i*4+k;
    if (!depths[j]) continue;
    const adjacent=[i*4+(k+1)%4];
    if (k===1 && i%cols<cols-1) adjacent.push(j+6);
    if (k===2 && i+cols<cols*rows) adjacent.push(j+4*cols-2);
    for (const v of adjacent) if (depths[v]) assert.ok(Math.abs(depths[v]-depths[j])<=1);
  }
  for (let pitch=1;pitch<=6;pitch++) {
    const field=Float32Array.of(1,1+pitch,1,1+pitch);
    for (let x=0;x<pitch;x++) assert.equal(TD.waterBlocks(field,2,pitch,x,0,0),x+1);
    const diagonal=Float32Array.of(1,1+pitch,1+pitch,1+pitch);
    const tile=[0,1,2,3].map(k=>TD.waterBlocks(diagonal,2,pitch,0,0,k));
    assert.deepEqual(tile,[1,2,2,1]);
  }
});

test('depth controls follow the final region and subregion without reshaping land or rivers', () => {
  const build=TD.createAtlasBuilder();
  const sample=(options={})=>build(7,320,240,{islandiness:90,...options});
  const base=sample().map, original=base.grid.depthCorners;
  const {shapes,grid:{regionTriangles,subTriangles}}=base;
  const deeper=(after,before)=>{
    assert.ok(after.every((d,i)=>d>=before[i]));
    assert.ok(after.some((d,i)=>d>before[i]));
  };
  const change=opts=>{
    const {map,changed}=sample(opts);
    assert.equal(changed,'depth');
    assert.equal(map.shapes,shapes);
    assert.equal(map.grid.regionTriangles,regionTriangles);
    assert.equal(map.grid.subTriangles,subTriangles);
    return map.grid.depthCorners;
  };
  const coast=change({regionSettings:{coast:{settings:{waterDepth:1.75}}}});
  deeper(coast,original);
  const local={regionSettings:{forest:{subregions:{shore:{settings:{waterDepth:1.8}}}}}};
  const shore=change(local);
  deeper(shore,original);
  assert.deepEqual(shore,TD.generateGeography(7,2,{islandiness:90,...local}).map.grid.depthCorners);
  assert.equal(sample(local).changed,'none');
  deeper(change({waterDepth:2}),original);
  assert.deepEqual(change({}),original);
  for (const waterDepth of [0,-1,NaN,Infinity,3.01]) {
    assert.throws(()=>sample({waterDepth}),RangeError);
    assert.throws(()=>sample({regionSettings:{peak:{settings:{waterDepth}}}}),RangeError);
  }
});

test('only incoming channels deliver sediment to a lake', () => {
  const {map}=TD.generateGeography(3,2);
  const {edges,lakeInlets,mouths}=map.rivers;
  assert.ok(lakeInlets.length && mouths.length);
  for (const {from,to,flow} of lakeInlets) {
    assert.ok(map.shapes.lakeBits[to]);
    assert.ok(edges.some(e=>!e.reservoir && e.from===from && e.to===to && e.flow===flow));
  }
  for (const e of edges) {
    if (!map.shapes.lakeBits[e.from] && map.shapes.lakeBits[e.to]===15)
      assert.ok(lakeInlets.some(a=>a.from===e.from && a.to===e.to));
  }
});

test('sediment shallows downstream sea and lake tiles with flow and stops at dry ground', () => {
  const cols=48,rows=36,n=cols*rows,bank=6,mid=18;
  const regionTriangles=new Int32Array(4*n),subTriangles=new Int32Array(4*n).fill(-1);
  const grid={cols,rows,pitch:1,regionTriangles,subTriangles};
  const to=mid*cols+bank,from=to-1;
  for (const lake of [false,true]) {
    const material=new Uint8Array(4*n),lakeBits=new Uint8Array(n);
    const elevation=new Float32Array(n),fill=new Float32Array(n);
    for (let i=0;i<n;i++) {
      const x=i%cols,y=Math.floor(i/cols);
      const dry=x<bank || (y===mid+2 && x<bank+22);
      material.fill(dry ? 5 : lake ? 2 : 0,4*i,4*i+4);
      if (lake && !dry) lakeBits[i]=15;
      elevation[i]=dry ? 4 : 0;
      fill[i]=1;
    }
    const measure=flow=>{
      const rivers=lake ? {lakeInlets:[{from,to,flow}]} : {mouths:[{from,seaCell:to,flow}]};
      return TD._dbg.bathymetry(grid,{material,lakeBits,rivers},[{kind:'plain'}],[],
        {profiles:{plain:{base:1}},scale:1},elevation,fill,3);
    };
    const original=measure(0),small=measure(0.25),big=measure(6);
    assert.deepEqual(measure(6),big);
    const volume=field=>original.reduce((sum,z,i)=>sum+z-field[i],0);
    assert.ok(volume(big)>volume(small) && volume(small)>0);
    const blocks=field=>TD.waterBlocks(field,cols+1,1,bank+3,mid,0);
    assert.ok(blocks(big)>=1 && blocks(big)<blocks(original));
    assert.deepEqual(big.slice((mid+3)*(cols+1)),original.slice((mid+3)*(cols+1)));
  }
});

test('sea and lake depth accumulate from banks independently of submerged elevation', () => {
  const cols=80, rows=40, count=cols*rows, bank=9;
  const regionTriangles=new Int32Array(4*count).fill(-1);
  const grid={cols,rows,pitch:1,regionTriangles,subTriangles:regionTriangles.slice()};
  const material=new Uint8Array(4*count),lakeBits=new Uint8Array(count);
  const elevation=new Float32Array(count),fill=new Float32Array(count);
  const profiles={plain:{base:1}};
  const measure=seed=>TD._dbg.bathymetry(grid,{material,lakeBits},[{kind:'plain'}],[],
    {profiles,scale:1},elevation,fill,seed);
  function slope(lake,width) {
    for (let i=0;i<count;i++) {
      const x=i%cols,dry=x<bank || x>=bank+width;
      material.fill(dry ? 10 : lake ? 6 : 0,4*i,4*i+4);
      regionTriangles.fill(dry || lake ? 0 : -1,4*i,4*i+4);
      lakeBits[i]=!dry && lake ? 15 : 0;
      elevation[i]=dry ? 9 : lake ? 4.9 : -0.1;
      fill[i]=lake ? 5 : 0;
    }
  }
  function mean(corners,d) {
    let z=0;
    for (let y=0;y<rows;y++) z+=corners[y*(cols+1)+bank+d];
    return z/rows;
  }
  for (const lake of [false,true]) {
    slope(lake,cols-bank);
    const open=measure(1);
    // A cliff must not cut a trench which resets to the old shallow
    // bottom when its local influence on the slope dies away.
    assert.ok(mean(open,8)>mean(open,2));
    assert.ok(mean(open,22)>mean(open,8));
    assert.ok(mean(open,48)>mean(open,22));
    for (let i=0;i<count;i++) if (i%cols>=bank) elevation[i]=-30+20*Math.sin(i/15);
    assert.deepEqual(measure(1),open);
    assert.notDeepEqual(measure(2),open);

    // In a strait or lake, both banks seed the descent. Wider basins
    // have more room to deepen before the opposing fronts meet.
    slope(lake,36);
    const wide=measure(1);
    assert.ok(mean(wide,18)>mean(wide,2));
    assert.ok(mean(wide,18)>mean(wide,34));
    slope(lake,8);
    assert.ok(mean(wide,18)>mean(measure(1),4));
  }
});

test('actual slope and the shore profile bias the width of one-block shallows', () => {
  const cols=48,rows=40,count=cols*rows,bank=12;
  const regionTriangles=new Int32Array(4*count).fill(-1);
  const grid={cols,rows,pitch:1,regionTriangles,subTriangles:regionTriangles.slice()};
  const material=new Uint8Array(4*count),lakeBits=new Uint8Array(count);
  const elevation=new Float32Array(count),fill=new Float32Array(count);
  function sample(lake,rise,base,seed) {
    const level=lake ? 8 : 1;
    for (let i=0;i<count;i++) {
      const dry=i%cols<bank;
      // Both shores start at exactly the same height and have identical
      // underwater relief. Only the uphill grade and the profile vary.
      const z=level+rise*Math.max(0,bank-1-i%cols);
      material.fill(dry || lake ? 1+Math.floor(z) : 0,4*i,4*i+4);
      regionTriangles.fill(dry || lake ? 0 : -1,4*i,4*i+4);
      lakeBits[i]=!dry && lake ? 15 : 0;
      elevation[i]=dry ? z : lake ? level-0.42 : -3;
      fill[i]=lake ? level : 0;
    }
    const corners=TD._dbg.bathymetry(grid,{material,lakeBits},[{kind:'plain'}],[],
      {profiles:{plain:{base}},scale:1},elevation,fill,seed);
    let shallow=0;
    for (let y=0;y<rows;y++) for (let x=bank;x<bank+(lake ? 2 : 6);x++)
      if (TD.waterBlocks(corners,cols+1,1,x,y,0)===1) shallow++;
    return shallow;
  }
  for (const lake of [false,true]) {
    const widths=Array.from({length:16},(_,i)=>sample(lake,0,1,i));
    const sum=(rise,base)=>widths.reduce((n,_,i)=>n+sample(lake,rise,base,i),0);
    const plain=widths.reduce((a,b)=>a+b,0);
    assert.ok(new Set(widths).size>1);
    assert.equal(sample(lake,0,1,7),widths[7]);
    assert.ok(sum(0,0.65)>plain);
    assert.ok(plain>sum(0.35,1));
    assert.ok(sum(0.35,1)>sum(1,1));
  }
});

test('open-water contours reject detached one-tile strips but keep broad relief and banks', () => {
  const stride=36, corners=new Float32Array(stride*stride);
  for (const sign of [-1,1]) {
    corners.fill(4);
    for (let y=0;y<stride;y++) {
      const row=y*stride;
      corners[row+1]=0;
      corners[row+2]=4+sign;
      if (y<8 || y>23) continue;
      // Two adjacent corner columns make just one full tile.
      corners[row+10]=corners[row+11]=4+sign;
      corners.fill(4+sign,row+20,row+29);
    }
    TD._dbg.trimDepthSlivers(corners,stride,1);
    for (let y=8;y<=23;y++) {
      const row=y*stride;
      assert.equal(corners[row+1],0);
      assert.equal(corners[row+2],4+sign);
      assert.equal(corners[row+10],4);
      assert.equal(corners[row+11],4);
      assert.equal(corners[row+24],4+sign);
    }
  }
});

test('depth varies along a straight cliff even at a fixed distance from shore', () => {
  const cols=68,rows=96,bank=4,count=cols*rows;
  const regionTriangles=new Int32Array(4*count).fill(-1);
  const grid={cols,rows,pitch:1,regionTriangles,subTriangles:regionTriangles.slice()};
  const material=new Uint8Array(4*count),lakeBits=new Uint8Array(count);
  const elevation=new Float32Array(count),fill=new Float32Array(count);
  for (let i=0;i<count;i++) if (i%cols<bank) {
    material.fill(7,4*i,4*i+4);
    elevation[i]=6;
    regionTriangles.fill(0,4*i,4*i+4);
  }
  let spread=0;
  for (let seed=0;seed<12;seed++) {
    const corners=TD._dbg.bathymetry(grid,{material,lakeBits},[{kind:'plain'}],[],
      {profiles:{plain:{base:1}},scale:1},elevation,fill,seed);
    const levels=Array.from({length:rows},(_,y)=>corners[y*(cols+1)+bank+8]);
    spread+=Math.max(...levels)-Math.min(...levels);
  }
  // Assess variation over many worlds, allowing locally even stretches.
  assert.ok(spread/12>3);
});
