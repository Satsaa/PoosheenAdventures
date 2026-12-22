// A low-resolution arcade behind the sprites. Never composited into the PNGs.
function arcade(canvas){
 const c=canvas.getContext('2d');
 canvas.width=240; canvas.height=60;
 let state=4587;
 const random=()=>((state=Math.imul(state,1664525)+1013904223>>>0)/4294967296);
 function rect(x,y,w,h,fill){c.fillStyle=fill;c.fillRect(x,y,w,h)}
 const mist=c.createLinearGradient(0,0,0,56);
 mist.addColorStop(0,'#1c1c37');mist.addColorStop(.67,'#285267');mist.addColorStop(1,'#318586');
 rect(0,0,240,60,mist);
 for(let i=0;i<60;i++){
   let x=Math.floor(random()*240),y=29+Math.floor(random()*20);
   rect(x,y,3+Math.floor(random()*8),58-y,'#271d4526');
 }
 for(let x=0;x<=240;x+=60){
   for(let j=0;j<20;j++){
     let reach=27-Math.round(Math.sqrt(400-(j-20)**2));
     rect(x-reach,j,2*reach,1,'#18162e');
   }
   rect(x-7,18,14,39,'#18162e');
   rect(x-6,16,2,37,'#29203d');
   rect(x-9,15,18,4,'#15142a');rect(x-9,15,18,1,'#483052');
   rect(x-9,49,18,5,'#17152a');
   for(let j=0;j<6;j++){
     let col=x+Math.floor(random()*32)-16;
     rect(col,0,1,Math.floor(random()*18),'#18162ea0');
   }
 }
 for(let i=0;i<43;i++)rect(Math.floor(random()*240),Math.floor(random()*53),1,1,random()>.4?'#a1f5d960':'#ffa07693');
 rect(0,53,240,7,'#19152e');
 for(let i=0;i<240;){
   const w=Math.floor(random()*14)+5;
   rect(i,53,w-1,4,'#32314f');rect(i,53,w-1,1,random()>.3?'#5c5872':'#4a455f');rect(i,54,1,3,'#45405c');i+=w;
 }
 for(let x=30;x<240;x+=60)rect(x-16,52,32,2,'#14112899');
}
