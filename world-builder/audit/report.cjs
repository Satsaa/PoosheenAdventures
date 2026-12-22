'use strict';
const fs=require('node:fs'),path=require('node:path');
const {groups,types,missing}=require('./findings.cjs');
const json=name=>require('../'+name+'.json');
const catalog=json('items');
const tools=Object.values(catalog.items),gates=Object.values(catalog.interactions);
module.exports=rows=>{
  const inventory=new Map();
  function add(g,t,k,row){
    const id=[g,t,k].join('/');
    if(!inventory.has(id))inventory.set(id,{g,t,k,n:0,worlds:new Set(),r:[]});
    const v=inventory.get(id);
    if(row){v.n++;v.worlds.add(row[0]);v.r.push(row);}
  }
  for(const row of rows)add(...row.slice(1,4),row);
  for(const [k,v] of Object.entries(json('regions'))){
    add(1,'Region',k);
    for(const sub of Object.keys(v.subregions))add(1,'Subregion',sub);
  }
  for(const k of Object.keys(json('towns').uses))add(3,'Building',k);
  for(const k of Object.keys(json('towns').wards))add(3,'District',k);
  for(const v of tools)add(5,'Pickup',v.name);
  for(const v of gates)add(5,'Gate',v.name);
  for(const [g,k] of missing)add(g,'Absent',k);
  const list=[];
  for(const {g,t,k,n,worlds,r} of inventory.values()){
    const data=types[t];
    const m=missing.find(v=>v[1]===k);
    let [now,importance,note]=t==='Absent'?[0,m[2],m[3]]:data.items[k]??[data.current,data.importance,data.problem];
    if(!n&&t!=='Absent')note='Configured, absent from this sample. '+note;
    if(t==='Building')note=r.filter(z=>!z[8].includes('no door')).length+' with doors. '+note;
    if(t==='Gate'){
      const rule=gates.find(v=>v.name===k);
      note='Needs '+rule.needs.map(v=>v.join(' + ')).join(' or ')+'. '+r.filter(z=>z[8]==='cut 0').length+' bypassable with full gear.';
    }
    if(t==='Pickup')note='Grants '+tools.find(v=>v.name===k).grants.join(' + ')+'. '+r.filter(z=>z[8]==='wave 1').length+' available at the start. No chest.';
    list.push([g,t,k,n,worlds.size,now,importance,note]);
  }
  list.sort((a,b)=>a[0]-b[0]||b[6]-a[6]||a[1].localeCompare(b[1])||a[2].localeCompare(b[2]));
  const doc=['# Poosheen Adventures · Graph audit',
    'Default JS World Builder, seeds 1–20 at 320 × 240. [Interactive tables](index.html) · [Instance census](points.csv) · [Per-world statistics](stats.json)',
    'Scores use 0–10. Current viability measures support for meaningful play. Proposed viability measures feasibility of the approach. Severity measures harm and importance measures impact on exploration. All scores are judgments.',
    '## Findings'];
  for(const [i,v] of groups.entries())doc.push('### '+(i+1)+' · '+v.name,
    '**Current viability '+v.now+' · Proposed viability '+v.fit+' · Severity '+v.risk+' · Importance '+v.importance+'**',
    v.seen,v.plan,'**Failure modes** — '+v.cost,'**Verification** — '+v.test,v.refs);
  doc.push('## Point inventory',
    'Each type has one row. A location can contain many records, including a door, room, check and connector. Counts exclude rejected candidates and individual terrain tiles. Move counts are example paths retained for reachability. Zero can mean unobserved. Rows marked absent identify missing interactions.');
  for(const [i,v] of groups.entries()){
    doc.push('### '+(i+1)+' · '+v.name,['| Class | Type | Count | Worlds | Viability | Importance | Finding |',
      '|---|---|---:|---:|---:|---:|---|',...list.filter(r=>r[0]===i+1).map(r=>'| '+r.slice(1).join(' | ')+' |')].join('\n'));
  }
  doc.push(fs.readFileSync(path.join(__dirname,'reference.md'),'utf8'));
  fs.writeFileSync(path.join(__dirname,'README.md'),doc.join('\n\n'));
  const html=fs.readFileSync(path.join(__dirname,'template.html'),'utf8');
  const data=JSON.stringify({groups,list,rows}).replaceAll('<','\\u003c');
  fs.writeFileSync(path.join(__dirname,'index.html'),html.replace('/*report*/',()=>data));
  console.log(list.length+' types, '+list.filter(v=>v[3]).length+' observed');
};
