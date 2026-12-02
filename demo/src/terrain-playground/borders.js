// Exposed wall-to-ground contacts. A toe and a crest at the same elevation
// and on the same grid edge form a stacked wall, with no ground between them.
import {edgeVariation,jointWeight,texel} from './geometry.js';
import {surfaceOf} from './tileset.js';

function exposedEdges(model){
  const edges=new Map();
  for(const layer of model.layers){
    for(const side of ['bottom','top']){
      const path=side==='bottom'?layer.toe:layer.crest;
      const floor=side==='bottom'?layer.level-1:layer.level;
      const material=floor===0?model.scene.low:'sand';
      const count=path.length-(layer.closed?0:1);
      for(let i=0;i<count;i++){
        const [ax,ay]=path[i], [bx,by]=path[(i+1)%path.length];
        const steps=Math.max(Math.abs(bx-ax),Math.abs(by-ay));
        const dx=Math.sign(bx-ax),dy=Math.sign(by-ay);
        for(let n=0;n<steps;n++){
          const a=[ax+n*dx,ay+n*dy],b=[a[0]+dx,a[1]+dy];
          const forward=a[0]<b[0] || (a[0]===b[0] && a[1]<b[1]);
          const [p,q]=forward?[a,b]:[b,a];
          const key=[floor,...p,...q].join(',');
          if(edges.has(key)) edges.delete(key);
          else edges.set(key,{a:p,b:q,side,level:layer.level,material});
        }
      }
    }
  }
  return edges.values();
}

export function assignBorders(model,tiles,catalog){
  const {w,h}=model.scene;
  const cells=Array.from(tiles,()=>[]);
  for(const {a,b,side,level,material} of exposedEdges(model)){
    // Include both cells at a line, and the corner cells around a diagonal tip.
    for(let y=Math.max(0,Math.min(a[1],b[1])-1);y<Math.min(h,Math.max(a[1],b[1])+1);y++){
      for(let x=Math.max(0,Math.min(a[0],b[0])-1);x<Math.min(w,Math.max(a[0],b[0])+1);x++){
        const i=y*w+x;
        if(!tiles[i].sectors.some(s=>s.kind==='wall' && s.level===level)) continue;
        cells[i].push({ax:a[0]-x,ay:a[1]-y,dx:b[0]-a[0],dy:b[1]-a[1],side,level,material});
      }
    }
  }
  return cells.map(edges=>{
    if(!edges.length) return null;
    edges.sort((a,b)=>a.level-b.level || a.side.localeCompare(b.side) || a.ax-b.ax || a.ay-b.ay || a.dx-b.dx || a.dy-b.dy);
    const key=JSON.stringify(edges);
    if(!catalog.has(key)) catalog.set(key,{id:catalog.size+1,edges});
    return catalog.get(key);
  });
}

function distance(edge,u,v){
  const x=u-edge.ax, y=v-edge.ay;
  const dot=(x*edge.dx+y*edge.dy)/(edge.dx*edge.dx+edge.dy*edge.dy);
  const t=Math.max(0,Math.min(1,dot));
  return Math.hypot(x-t*edge.dx,y-t*edge.dy);
}

// A tile-periodic material height mask. Cutting it at the distance from the
// physical lip produces tufts and grit with the same profile at every bake size.
function reach(u,v,grass){
  const turn=2*Math.PI;
  const ridge=Math.sin(turn*(2*u+v)+.8*Math.sin(turn*v));
  const grain=Math.cos(turn*(3*v-2*u))+.6*Math.sin(turn*(5*u+3*v));
  return grass ? .145+.046*ridge+.025*grain : .102+.039*ridge+.019*grain;
}
const floorPoint={kind:'lower',level:0};
const floors={grass:{low:'grass',variant:0},sand:{low:'sand',variant:0}};

export function bakeBorder(tile,border,size,mode){
  const pixels=new Uint8ClampedArray(size*size*4);
  if(!border || mode==='off') return pixels;
  const edges=border.edges.filter(e=>mode==='both' || mode===e.side);
  // A diagonal through the centre splits the sprite into wall and landing.
  // Match the projected wall plane to this exact exposed toe or crest so
  // a nearby diagonal from another face cannot paint the landing.
  const northFaces=edges.map(e=>e.dx && e.dy && tile.sectors.find(s=>
    s.kind==='wall' && s.ny===1 && s.level===e.level && s.nx*e.dx+s.ny*e.dy===0 &&
    s.offset+s.nx*e.ax+s.ny*e.ay===(e.side==='top'?s.depth:0) &&
    !(e.side==='top'?s.joinedTop:s.joinedBottom)));
  for(let y=0;y<size;y++) for(let x=0;x<size;x++){
    const u=(x+.5)/size,v=(y+.5)/size,point=surfaceOf(tile,u,v);
    const onWall=point.kind==='wall';
    let index=-1,dist=.28;
    for(let k=0;k<edges.length;k++){
      const e=edges[k];
      if(onWall){
        if(e.level!==point.level || (e.side==='top'?point.joinedTop:point.joinedBottom)) continue;
      }else if(!northFaces[k] || point.level!==e.level-(e.side==='bottom'?1:0)) continue;
      const d=distance(e,u,v);
      if(d<dist){dist=d;index=k;}
    }
    if(index<0) continue;
    const nearest=edges[index],face=northFaces[index],grass=nearest.material==='grass';
    const floorLevel=nearest.level-(nearest.side==='bottom'?1:0);
    const taper=1-jointWeight(tile,u,v,floorLevel);
    const grain=reach(u,v,grass)+.035*edgeVariation(tile,u,v);
    let width=grain*taper;
    if(face && (!onWall || point.facing===face.facing)){
      // Preserve the straight sprite's edge width at a turn, then centre
      // the material variation on the geometric diagonal over half a tile.
      let blend=1;
      for(const e of edges){
        if(e.side!==nearest.side || e.level!==nearest.level || (e.dx && e.dy)) continue;
        blend=Math.min(blend,Math.max(0,(distance(e,u,v)-dist)*3));
      }
      const along=((u-nearest.ax)*nearest.dx+(v-nearest.ay)*nearest.dy)/2;
      const ripple=Math.sin(2*Math.PI*Math.max(0,Math.min(1,along)));
      const centred=.34*grain*ripple;
      width=((1-blend)*grain+blend*centred)*taper;
    }
    const i=4*(y*size+x);
    if(!onWall){
      if(-dist<width || width>=0) continue;
      const rock=texel(tile,face,u,v,x,y,false);
      pixels.set([...rock,255],i);
      continue;
    }
    if(dist>=width) continue;
    const ground=texel(floors[nearest.material],floorPoint,u,v,x,y,false);
    const shade=dist>width-.04 ? (grass?.80:.86) : 1;
    pixels[i]=ground[0]*shade;pixels[i+1]=ground[1]*shade;pixels[i+2]=ground[2]*shade;pixels[i+3]=255;
  }
  return pixels;
}
