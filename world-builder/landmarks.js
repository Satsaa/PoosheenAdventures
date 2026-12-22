// Surface sites only. An entrance identifies a possible interior, without
// choosing its contents or connecting it to any other entrance.
function placeLandmarks(ctx) {
  const {TD,map,width,height,seed,tile,buildable:free,options={}}=ctx;
  const {caves=1,temples=1,dungeons=1}=options;
  const sites=ctx.entrances=[];
  const {steps}=ctx;

  const tags={cave:8101,temple:8111,dungeon:8123};
  const draw=(x,y,n)=>TD.hash2(x,y,seed+n);
  const local=(kind,x,y)=>TD.Rng(Math.floor(draw(x,y,tags[kind])*4294967296));

  // The graph selects a use for the site, including leaving it vacant.
  // Nearby entrances compete. Dungeon opportunities are surveyed separately.
  function offer(x,y,form,roll) {
    const landing=tile(x,y+1);
    if (landing.kind!=='ground') return;
    const {tier,region,sub}=landing.region<0 || landing.sub<0 ? map.survey(x+0.5,y+1.5) : landing;
    if (region<0) return;
    ctx.world.offer({type:form,x,y,region,sub,roll,traits:{tier},
      weights(n,host,nearby) {
        const cave=form==='cave-mouth';
        let spacing=1,settled=0;
        for (const {site,distance} of nearby) {
          if (site.type==='city'||site.type==='village') settled=Math.max(settled,1-distance/32);
          else {
            const radius=(site.type==='cave'?5:12)+(cave?5:12);
            spacing=Math.min(spacing,(distance/radius)**4);
          }
        }
        if (cave) return {cave:spacing,Leave:1-spacing};
        const temple=spacing*(form==='clearing' ? (host.kind==='marsh' ? .41 : .85) : 1);
        const preference=form==='clearing'?(ctx.bias?.(x,y,'temples')??1):1;
        return {temple:temple*(1+.65*settled)*preference,Leave:1-temple};
      },
      fit:kind=>form==='clearing' ? freestanding(x,y) : facade(x,y,kind,form==='cave-mouth')
    });
  }
  function ground(x,y,tier) {
    if (!free(x,y)) return false;
    const t=tile(x,y);
    return t.kind==='ground' && t.tier===tier;
  }

  function footprint(kind,x,y,parts,clearance,wallTiers,variant) {
    const tiles=[];
    let left=x, right=x, top=y;
    for (const part of parts) {
      left=Math.min(left,part.x);
      right=Math.max(right,part.x+part.w-1);
      top=Math.min(top,part.y);
      for (let v=part.y;v<part.y+part.h;v++)
        for (let u=part.x;u<part.x+part.w;u++) tiles.push([u,v]);
    }
    // A solid landing can straddle two territories. Use its centre
    // triangle for ownership when the four samples disagree.
    const landing=tile(x,y+1);
    const {tier,region,sub}=landing.region<0 || landing.sub<0
      ? map.survey(x+0.5,y+1.5) : landing;
    const obj={kind,embedded:wallTiers>0,wallTiers,variant,parts,tiles,clearance,
      x:left,y:top,w:right-left+1,h:y-top+1,door:[x,y],ports:[[x,y+1]],facing:2,
      tier,region,sub,interiorSeed:Math.floor(draw(x,y,648)*4294967296)};
    return obj;
  }

  // At a south-facing toe, a full tier occupies two native rows. Test
  // every column of each storey independently of the survey cell pitch.
  function supported(x,y,tier,tiers) {
    for (let d=0;d<2*tiers;d++) {
      if (!free(x,y-d)) return false;
      const t=tile(x,y-d);
      if (t.kind!=='wall' || t.f!==2 || t.tier!==tier+1+(d>>1)) return false;
    }
    return true;
  }
  function facade(x,y,kind,cave) {
    const tier=tile(x,y+1).tier;
    const rng=local(kind,x,y);
    const half=cave ? 1 : 2;
    const tiers=cave ? 1 : 2;
    const clearance=[];
    for (let u=x-half;u<=x+half;u++) {
      if (!supported(u,y,tier,tiers) || !ground(u,y+1,tier)) return;
      clearance.push([u,y+1]);
      if (Math.abs(u-x)<half) {
        if (!ground(u,y+2,tier)) return;
        clearance.push([u,y+2]);
      }
    }
    if (cave || kind==='dungeon') {
      // The surrounding rock supports the opening but is still wall.
      for (const u of [x-1,x+1]) clearance.push([u,y],[u,y-1]);
      clearance.push([x,y-1]);
      return footprint(kind,x,y,[{kind:'entrance',x,y,w:1,h:1}],clearance,tiers,'fissure');
    }
    // Fit paired bays and a higher crown only where the rock continues.
    let radius=half,storeys=tiers;
    const desired=rng.int(half,half+2);
    while (radius<desired) {
      const pair=[x-radius-1,x+radius+1];
      if (!pair.every(u=>supported(u,y,tier,tiers) && ground(u,y+1,tier))) break;
      for (const u of pair) clearance.push([u,y+1]);
      radius++;
    }
    if (rng.chance(0.8)) {
      let fits=true;
      for (let u=x-radius;u<=x+radius;u++)
        if (!supported(u,y,tier,tiers+1)) { fits=false; break; }
      if (fits) storeys++;
    }
    const h=storeys*2, flank=radius-1;
    const parts=[{kind:'facade',x:x-1,y:y-h+1,w:3,h}];
    for (const u of [x-radius,x+2]) parts.push({
      kind:'columns',x:u,y:y-h+1,w:flank,h});
    return footprint(kind,x,y,parts,clearance,storeys,'rock sanctuary');
  }

  // Limited tall frontages compete first. Small mouths then use free
  // stretches of ordinary cliffs. Site trials scale with usable length.
  const walls=map.shapes.faces.filter(f=>f.f===2 && f.x1-f.x0>=3);
  for (const tall of [true,false]) {
    const rate=tall ? temples : caves;
    const id=tall?'embedded':'mouths';
    if (!rate) { steps.skip(id,'Disabled'); continue; }
    steps.run(id,()=>{
      const start=ctx.objects.length;
      const chance=-Math.expm1(-rate*(tall ? 0.62 : 0.034));
      const margin=tall ? 2 : 1;
      for (const face of walls) {
        const y=face.y1-1;
        if (y+2>=height || y<1) continue;
        for (let x=face.x0+margin;x<face.x1-margin;x++) {
          const local=ctx.bias?.(x,y+1,tall?'temples':'caves')??1;
          if (draw(x,y,tall?8131:8137)>=chance*local) continue;
          if (!ground(x,y+1,face.tier-1)) continue;
          // Reject unstacked faces before testing a whole frontage.
          if (tall && !supported(x,y,face.tier-1,2)) continue;
          offer(x,y,tall?'cliff-site':'cave-mouth',draw(x,y,tall?8143:8102));
        }
      }
      steps.indicator('faces',walls.length);
      steps.indicator('chance',chance);
      steps.indicator('placed',ctx.objects.length-start);
      steps.snapshot('placements',()=>ctx.objects.slice(start));
    });
  }

  function shaft(x,y) {
    const tier=tile(x,y+1).tier,clearance=[];
    // The rim stays walkable and separate from the single pit tile.
    for (let v=y-1;v<=y+1;v++) for (let u=x-1;u<=x+1;u++) {
      if (!ground(u,v,tier)) return;
      if (u!==x || v!==y) clearance.push([u,v]);
    }
    return footprint('dungeon',x,y,[{kind:'shaft',x,y,w:1,h:1}],clearance,0,'shaft');
  }

  // Wings and towers attach independently where the temple pad allows.
  function freestanding(x,y) {
    const kind='temple';
    const landing=tile(x,y+1);
    const tier=landing.tier, rng=local(kind,x,y);
    const clearance=[],parts=[];
    for (let v=y+1;v<=y+2;v++) for (let u=x-1;u<=x+1;u++) {
      if (!ground(u,v,tier)) return;
      clearance.push([u,v]);
    }
    function part(name,left,top,w,h) {
      for (let v=top;v<top+h;v++) for (let u=left;u<left+w;u++)
        if (!ground(u,v,tier)) return false;
      parts.push({kind:name,x:left,y:top,w,h});
      return true;
    }
    const r=rng.int(1,3), h=rng.int(3,6);
    if (!part('hall',x-r,y-h,2*r+1,h)) return;
    const porch=rng.int(0,r-1);
    if (!part('entrance',x-porch,y,porch*2+1,1)) return;
    const symmetry=rng.chance(0.78);
    const bay=()=>({w:rng.int(1,3),h:rng.int(2,h+1),tower:rng.chance(0.25)});
    const first=bay();
    for (const side of [-1,1]) {
      if (!symmetry && rng.chance(0.38)) continue;
      const b=symmetry ? first : bay();
      const left=side<0 ? x-r-b.w : x+r+1;
      part(b.tower?'tower':'wing',left,y-b.h+Number(b.tower),b.w,b.h);
    }
    if (rng.chance(0.65)) {
      const n=rng.int(1,3), rear=rng.int(1,r);
      part('sanctum',x-rear,y-h-n,2*rear+1,n);
    }
    const variant=parts.some(p=>p.kind==='tower')?'fortified':
      parts.some(p=>p.kind==='wing')?'winged':'hall';
    return footprint(kind,x,y,parts,clearance,0,variant);
  }

  // Independent spatial streams. The dungeon setting cannot consume a
  // temple draw, compete for a cave face or change their spacing.
  function scatter(kind,area,rate,visit) {
    const rng=local(kind,width,height);
    const step=()=>-Math.log1p(-rng.f())*area;
    for (let wave=0;wave<rate;wave++) for (let p=step();p<width*height;p+=step()) {
      const x=Math.floor(p)%width, y=Math.floor(p/width);
      if (free(x,y) && draw(x,y,tags[kind]+3)<rate-wave) visit(x,y);
    }
  }
  if (temples) steps.run('temple-sites',()=>{
    const start=ctx.objects.length;
    scatter('temple',1450,temples,(x,y)=>offer(x,y,'clearing',draw(x,y,tags.temple+4)));
    steps.snapshot('placements',()=>ctx.objects.slice(start));
  });
  if (dungeons) steps.run('entrance-opportunities',()=>{
    function candidate(o) {
      if (o && o.region>=0) sites.push({o,front:o.ports[0],form:o.embedded?'wall':'shaft'});
    }
    scatter('dungeon',260,1,(x,y)=>candidate(shaft(x,y)));
    for (const face of walls) for (let x=face.x0+1;x<face.x1-1;x++) {
      const y=face.y1-1;
      if (draw(x,y,8119)<.09 && ground(x,y+1,face.tier-1)) candidate(facade(x,y,'dungeon',true));
    }
    // A submerged mouth faces a real dry landing. It competes for the
    // same water and approaches as docks, crossing decks and other gates.
    if(ctx.diving && options.waterDungeons) for(let y=1;y<height-2;y++) for(let x=1;x<width-1;x++) {
      if(draw(x,y,8159)>=.012*options.waterDungeons || !free(x,y) || !free(x,y+1)) continue;
      const t=tile(x,y),bank=tile(x,y+1);
      if(t.river || !['sea','water'].includes(t.kind) || bank.kind!=='ground' || bank.tier!==(t.kind==='sea'?1:t.tier)) continue;
      const o=footprint('dungeon',x,y,[{kind:'dive',x,y,w:1,h:1}],[[x,y+1]],0,'dive');
      if(o.region>=0) sites.push({o,front:o.ports[0],form:'dive'});
    }
    for (const o of ctx.objects) for (const [building,b] of (o.buildings||[]).entries())
      if (b.kind==='house' && b.door) sites.push({o,building,front:b.front,form:'house'});
    steps.indicator('candidates',sites.length);
    steps.output('sites',sites.map(({front,form})=>({front,form})));
  });
}

if (typeof module !== 'undefined') module.exports = placeLandmarks;
