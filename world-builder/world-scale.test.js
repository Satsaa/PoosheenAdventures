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
  for (const [w,h] of [[160,120],[725,419],[1507,247]]) {
    const m=TD.generateMap(11,w,h).map, geometry=m.shelves();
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
  for (let seed = 1; seed <= 20; seed++) {
    const m = TD.generateGeography(seed).map, {cols, rows} = m.grid;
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
  for (const seed of [1,3,7,23]) {
    const {map} = TD.generateGeography(seed,5);
    for (const edge of map.rivers.edges) if (edge.spill >= 0 && edge.width >= 2) {
      const [a,b] = map.shapes.crossings[edge.spill].drop;
      broad++;
      if (Math.hypot(a[0]-b[0], a[1]-b[1]) >= 0.9*edge.width) nearFullWidth++;
    }
    for (const spill of map.shapes.crossings) {
      const [a,b,,d] = spill.drop;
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
  const {map} = TD.generateGeography(3,5);
  const {cols, regionTriangles: ids} = map.grid, mat = map.shapes.material, band = TD.MAXT+1;
  const seen = new Uint8Array(mat.length);
  let exclusive = 0, shared = 0;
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
  assert.ok(exclusive && shared);
  for (const r of map.regions) {
    const first = 4*r.site;
    const m = [2,3,0,1].map(k=>mat[first+k]).find(Boolean);
    assert.equal(r.kind==='lake', m>band);
  }
  assert.ok(ids.every((id,j)=>!mat[j] || id>=0), 'the lake must keep its enclosed islands on the map');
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

test('directed channels descend or stay level, conserve source discharge and reach outlets', () => {
  let forks = 0, merges = 0, lakeSources = 0, faster = 0, oceanOutlets = 0, inlandOutlets = 0;
  for (const seed of [1, 3, 7]) {
    const {map} = TD.generateGeography(seed, 3);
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
      assert.ok(Math.abs((edge.width / 1.2) ** 2 - edge.strength) < 1e-8);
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

test('alternating river steps share smooth banks and borrow width from the open side of a cliff', () => {
  function stroke(points, radius, room) {
    const nodes = points.map(p => ({p}));
    const edges = nodes.slice(1).map((b, i) => ({a:nodes[i], b, ra:radius, rb:radius}));
    const channels = TD._dbg.atlasRiverBanks(edges, 1, room);
    return TD.indexAtlasShelves({faces:[],channels}, {cols:40,rows:40,pitch:1});
  }
  const bends = Array.from({length:13}, (_,j) => [6+Math.floor(j/2), 5+j]);
  const curved = stroke(bends, 2, (n,dx,dy,wanted) => wanted);
  // A diagonal run represented by alternating south and southeast steps
  // has a constant-width interior, with no teeth pointing back uphill.
  let previous = -Infinity;
  for (let y=8; y<=14; y+=.125) {
    const wet = [];
    for (let x=2;x<18;x+=.0625) if (curved.spillAt(x,y)) wet.push(x);
    assert.ok(wet[0]>=previous);
    assert.ok(Math.abs((wet.at(-1)-wet[0])-4*Math.hypot(1,.5)) < .1);
    previous=wet[0];
  }
  const cliff = stroke([[12,5],[12,6],[12,7],[12,8]], 2,
    (n,dx,dy,wanted) => dx>0 ? Math.min(wanted,0.5/dx) : wanted);
  for (const y of [5.1,6.2,7.9]) {
    assert.ok(cliff.spillAt(8.51,y) && cliff.spillAt(12.49,y));
    assert.ok(!cliff.spillAt(8.49,y) && !cliff.spillAt(12.51,y));
  }
});
