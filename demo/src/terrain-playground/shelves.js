// Inspection uses the assigned tiles. Keep full, level squares near both a
// rise and a drop, then require a side-connected path spanning six tiles.
export function walkableShelves({w,h},tiles){
  const floor=Int16Array.from(tiles,tile=>tile.sectors.every(s=>
    s.kind!=='wall' && s.level===tile.sectors[0].level)?tile.sectors[0].level:-1);
  const heights=Float64Array.from(tiles,tile=>{
    const s=tile.sectors[0];
    return s.kind==='wall'?s.level-1+(s.offset+.5*s.nx+.5*s.ny)/s.depth:s.level;
  });
  const marked=new Uint8Array(w*h),shelves=new Uint8Array(w*h);
  const directions=[[1,0],[0,1],[1,1],[1,-1]];
  for(let i=0;i<tiles.length;i++){
    const z=floor[i];
    if(z<=0) continue;
    const x=i%w,y=Math.floor(i/w);
    for(const [vx,vy] of directions){
      let left=0,right=0;
      for(let d=1;d<=Math.round(5/Math.hypot(vx,vy));d++){
        const dx=vx*d,dy=vy*d;
        if(x<dx || x+dx>=w || y<Math.abs(dy) || y+Math.abs(dy)>=h) break;
        const side=dy*w+dx;
        if(!left && Math.abs(heights[i-side]-z)>=.5) left=Math.sign(heights[i-side]-z);
        if(!right && Math.abs(heights[i+side]-z)>=.5) right=Math.sign(heights[i+side]-z);
      }
      if(left*right<0){marked[i]=1;break;}
    }
  }
  for(let i=0;i<tiles.length;i++){
    if(!marked[i]) continue;
    const queue=[i];marked[i]=0;
    let x1=w,y1=h,x2=0,y2=0;
    for(let k=0;k<queue.length;k++){
      const j=queue[k],x=j%w,y=Math.floor(j/w);
      x1=Math.min(x,x1);x2=Math.max(x,x2);y1=Math.min(y,y1);y2=Math.max(y,y2);
      for(const to of [x>0?j-1:-1,x+1<w?j+1:-1,j-w,j+w]){
        if(marked[to] && floor[to]===floor[i]){marked[to]=0;queue.push(to);}
      }
    }
    if(Math.max(x2-x1,y2-y1)>=5) for(const j of queue) shelves[j]=1;
  }
  return shelves;
}
