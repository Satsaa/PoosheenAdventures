const TD=require('./gen.js');
const n=+process.argv[2]||10, s0=+process.argv[3]||1, deep=process.argv[4]==='deep';
const fails={};let ok=0;
for(let s=s0;s<s0+n;s++){
  let w; try{w=TD.generate(s);}catch(e){console.log('seed',s,'CRASH',e.stack.split('\n').slice(0,3).join(' | '));continue;}
  let ch=w.checks; if(deep) ch=ch.concat(TD.deepChecks(w));
  const bad=ch.filter(c=>!c.ok);
  if(!bad.length) ok++;
  for(const b of bad){(fails[b.name]=fails[b.name]||[]).push(s+(b.detail?' ('+b.detail.slice(0,60)+')':''));}
  if(n<=12) console.log('seed',s,w.ms+'ms',bad.map(b=>b.name+': '+b.detail).join(' | ')||'all OK');
}
console.log('all OK:',ok,'/',n);
for(const k in fails) console.log(k, fails[k].length, fails[k].slice(0,6).join('; '));
