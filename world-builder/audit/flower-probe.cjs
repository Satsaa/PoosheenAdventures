// Reproduce exact-bearing discrepancies on a small map using the public API.
const A=require('../actions');
const m={width:25,height:25,mask:new Uint8Array(625).fill(15),levels:new Uint8Array(625).fill(1),
  cells:new Uint8Array(625).fill(1),anchors:[{x:12,y:12,kind:'flower'}]};
const fire=t=>A.fire(m,'launch',[12,12],t);
for(const [x,y] of [[13,12],[12,13]]) {
  m.blocked=new Set([25*y+x]);
  console.log('45 degrees with block at',x,y,'launch accepted',!!fire(Math.PI/4));
}
m.blocked.clear();
m.cliff=new Uint8Array(625);
for(let y=0;y<25;y++){
  const i=25*y+13;
  m.mask[i]=m.cells[i]=0;
  m.cliff[i]=2;
  m.levels.fill(2,i+1,25*(y+1));
  m.cells.fill(2,i+1,25*(y+1));
}
const h=fire(0);
console.log('east ascent',h?.impact,'checked tile',h?.path.at(-1),'floor of impact',h?.impact.map(Math.floor));
