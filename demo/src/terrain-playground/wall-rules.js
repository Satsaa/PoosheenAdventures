// North, east, south, west triangular sectors from assignTiles. Coordinates
// are doubled so the tile centre, diagonal joins and tile corners are exact.
const corners=[[0,0],[2,0],[2,2],[0,2]];
const centre=[1,1];
const dx=[0,1,0,-1],dy=[-1,0,1,0];

function height(s,[x,y]){
  return s.kind==='wall' ? s.level-1+(s.offset+(x*s.nx+y*s.ny)/2)/s.depth : s.level;
}

function sectorError(s,k){
  if(!s || !Number.isSafeInteger(s.level)) return 'level';
  if(s.kind!=='wall') return ['upper','lower'].includes(s.kind)?null:'sector';
  const {nx,ny,depth,offset}=s;
  if(![-1,0,1].includes(nx) || ![-1,0,1].includes(ny) || !(nx||ny)) return 'facing';
  const facing=(ny>0?'N':ny<0?'S':'')+(nx>0?'W':nx<0?'E':'');
  if(facing!==s.facing) return 'facing';
  if(depth!==(ny<0?2:1)) return 'wall-depth';
  if(!Number.isSafeInteger(offset)) return 'grid-alignment';
  for(const p of [corners[k],corners[(k+1)%4],centre]){
    const h=height(s,p);
    if(h<s.level-1 || h>s.level) return 'storey-range';
  }
  return null;
}

function sameSurface(a,b){
  if(a.level!==b.level) return false;
  if(a.kind!=='wall' || b.kind!=='wall') return a.kind!=='wall' && b.kind!=='wall';
  return a.nx===b.nx && a.ny===b.ny && a.depth===b.depth && a.offset===b.offset;
}

// A finite map is a crop. Stencils compare the edges that exist inside it.
// They never manufacture a flat neighbour beyond its boundary.
export function checkWalls(width,heightInTiles,tiles){
  const issues=[];
  if(!Number.isSafeInteger(width) || !Number.isSafeInteger(heightInTiles) ||
     width<1 || heightInTiles<1 || tiles?.length!==width*heightInTiles){
    return [{rule:'dimensions'}];
  }
  const valid=new Uint8Array(tiles.length);
  const issue=(rule,i,extra={})=>issues.push({rule,x:i%width,y:Math.floor(i/width),...extra});
  for(let i=0;i<tiles.length;i++){
    const sectors=tiles[i]?.sectors;
    if(sectors?.length!==4){issue('sector',i);continue;}
    const before=issues.length;
    for(let k=0;k<4;k++){
      const error=sectorError(sectors[k],k);
      if(error) issue(error,i,{sector:k});
    }
    if(issues.length!==before) continue;
    valid[i]=1;
    const [n,e,s,w]=sectors;
    if(!(sameSurface(n,e)&&sameSurface(s,w)) && !(sameSurface(n,w)&&sameSurface(s,e))) issue('diagonal-run',i);
  }

  function seam(i,k,j,l,p,q,otherP,otherQ){
    if(!valid[i] || !valid[j]) return;
    const a=tiles[i].sectors[k],b=tiles[j].sectors[l];
    const start=height(a,p),end=height(a,q);
    const where={sector:k,other:[j%width,Math.floor(j/width),l]};
    // Both sides are affine. Equality at both ends proves equality for every
    // point along the edge, including the halves of a diagonal inside a tile.
    if(start!==height(b,otherP) || end!==height(b,otherQ)){
      issue(a.kind!=='wall' && b.kind!=='wall'?'flat-step':'edge-profile',i,where);
    }else if(a.kind==='wall' && b.kind==='wall'){
      // On the eight compass directions a positive dot product means the
      // contour continues straight or turns exactly one 45-degree step.
      if(a.nx===-b.nx && a.ny===-b.ny) issue('opposed-faces',i,where);
      else if(a.nx*b.nx+a.ny*b.ny<=0) issue('sharp-turn',i,where);
      if(a.level!==b.level && !(a.joined && b.joined)) issue('stack-join',i,where);
    }
  }

  for(let i=0;i<tiles.length;i++){
    for(let k=0;k<4;k++) seam(i,k,i,(k+3)%4,centre,corners[k],centre,corners[k]);
    if(i%width+1<width) seam(i,1,i+1,3,corners[1],corners[2],corners[0],corners[3]);
    if(i+width<tiles.length) seam(i,2,i+width,0,corners[3],corners[2],corners[0],corners[1]);
  }

  // Inspect the eight triangles meeting at each interior tile corner. Sample
  // a ray along every incident edge; a plane between rays cannot hide a turn.
  for(let y=1;y<heightInTiles;y++) for(let x=1;x<width;x++){
    const se=y*width+x,sw=se-1,ne=se-width,nw=ne-1;
    if(![se,sw,ne,nw].every(i=>valid[i])) continue;
    const ray=(i,k,p)=>height(tiles[i].sectors[k],p);
    const pivot=ray(se,0,corners[0]);
    const ring=[ray(ne,3,corners[0]),ray(ne,3,centre),ray(se,0,corners[1]),ray(se,0,centre),
                ray(sw,1,corners[2]),ray(sw,1,centre),ray(nw,2,corners[3]),ray(nw,2,centre)]
      .map(h=>Math.sign(h-pivot));
    const groups=sign=>ring.filter((s,k)=>s===sign && ring[(k+7)%8]!==sign).length;
    if(groups(1)>1 || groups(-1)>1) issue('pinched-corner',se);
    else if(ring.every(s=>s>=0) || ring.every(s=>s<=0)){
      const flatWedge=ring.some((s,k)=>s===0 && ring[(k+1)%8]===0);
      if(!flatWedge) issue('point-extremum',se);
    }
  }

  // Both ends of the height range need a landing. A bench with higher and
  // lower neighbours can still taper or meet another wall directly.
  const seen=new Uint8Array(tiles.length*4);
  for(let t=0;t<seen.length;t++){
    const start=Math.floor(t/4);
    if(seen[t] || !valid[start] || tiles[start].sectors[t%4].kind==='wall') continue;
    const level=tiles[start].sectors[t%4].level, queue=[t];
    let whole=false,cropped=false,uphill=false,downhill=false;
    seen[t]=1;
    function visit(i,k){
      if(!valid[i]) return;
      const s=tiles[i].sectors[k];
      if(s.kind==='wall'){
        uphill ||= s.level>level;
        downhill ||= s.level===level;
      }else if(s.level===level && !seen[4*i+k]){
        seen[4*i+k]=1;queue.push(4*i+k);
      }
    }
    while(queue.length){
      const id=queue.pop(),i=Math.floor(id/4),k=id%4;
      whole ||= tiles[i].sectors.every(s=>s.kind!=='wall' && s.level===level);
      visit(i,(k+1)%4);visit(i,(k+3)%4);
      const x=i%width+dx[k],y=Math.floor(i/width)+dy[k];
      if(x<0 || y<0 || x>=width || y>=heightInTiles) cropped=true;
      else visit(y*width+x,(k+2)%4);
    }
    if(!whole && !cropped && uphill!==downhill){
      issue(downhill?'summit-footprint':'basin-footprint',start);
    }
  }
  return issues;
}
