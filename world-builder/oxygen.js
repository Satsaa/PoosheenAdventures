'use strict';

const Oxygen=(()=>{
  // An air pocket refills the supply on arrival. Movement is in native
  // floor steps. Walls and closed partitions cannot be crossed for air.
  // The strongest remaining supply at a tile dominates all weaker
  // arrivals. A refill can reopen branches explored on an earlier dive.
  function reach(map,mask,start,refill=true) {
    const {w,diving}=map,dirs=[-w,1,w,-1];
    const left=new Int32Array(mask.length).fill(-1);
    const air=new Set(refill?diving.pockets.map(p=>p.y*w+p.x):[]);
    const root=start.y*w+start.x,queue=[root];
    if(!mask[root]) return left;
    left[root]=diving.capacity;
    for(const i of queue) if(left[i]>0) for(let d=0;d<4;d++) {
      const j=i+dirs[d];
      if(!(mask[i]&(1<<d)) || !(mask[j]&(1<<(d^2)))) continue;
      const oxygen=air.has(j)?diving.capacity:left[i]-1;
      if(oxygen>left[j]) {left[j]=oxygen;queue.push(j);}
    }
    return left;
  }
  function fit(map,{cells,mask,links,pieces},rule,steps) {
    const {w,seed}=map,{capacity}=rule;
    const offsets=[-w,1,w,-1],distance=new Int32Array(cells.length).fill(2147483647);
    const target=Math.floor((capacity-1)/2),pockets=[],queue=[];
    const occupied=new Set(map.exits.map(e=>e.y*w+e.x));
    for(const l of links) for(const [x,y] of l.ports) occupied.add(y*w+x);
    // Incremental multi-source shortest paths. Keep each sector safe
    // even if a closed gate blocks all its neighboring sectors.
    function air(i) {
      distance[i]=0;queue.length=0;queue.push(i);
      for(const k of queue) for(let d=0;d<4;d++) {
        const j=k+offsets[d];
        if(!(mask[k]&(1<<d)) || !(mask[j]&(1<<(d^2))) || cells[k]!==cells[j] ||
            distance[j]<=distance[k]+1) continue;
        distance[j]=distance[k]+1;
        queue.push(j);
      }
    }
    const sets=pieces.map(()=>[]);
    for(let i=0;i<cells.length;i++) if(cells[i]) sets[cells[i]-1].push(i);
    const core=typeof module!=='undefined'?require('./gen.js'):TD;
    let worst=0;
    for(const tiles of sets) {
      let first=true;
      while(true) {
        let best,score=-1,far=0;
        for(const i of tiles) {
          far=Math.max(far,distance[i]);
          if(!distance[i] || mask[i]!==15 || occupied.has(i)) continue;
          const weight=distance[i]*(.82+.18*core.hash2(i%w,Math.floor(i/w),seed+3219));
          if(weight>score) {score=weight;best=i;}
        }
        if(!first && far<=target) {worst=Math.max(worst,far);break;}
        if(best==null) throw new Error('No safe air pocket in '+map.title);
        air(best);first=false;
        pockets.push({x:best%w,y:Math.floor(best/w),piece:cells[best]});
      }
    }
    const costs=links.map(l=>1+l.ports.reduce((n,[x,y])=>n+distance[y*w+x],0));
    if(costs.some(c=>c>capacity)) throw new Error('Insufficient oxygen between air pockets');
    const diving={...rule,pockets,worst,costs};
    for(const exit of map.exits) {
      const left=reach({...map,diving},mask,exit);
      if(mask.some((m,i)=>m && left[i]<=0)) throw new Error('Unreachable flooded tile in '+map.title);
    }
    steps.indicator('maxToAir',worst);
    steps.indicator('pockets',pockets.length);
    return diving;
  }
  return {fit,reach};
})();
if(typeof module!=='undefined') module.exports=Oxygen;
