import {hashStr,Rng} from '../core/rng.ts';

// Numeric controls use the same calibration as previously shared seed links.
export const defaults={seed:'1pk9tes',relief:1,north:2.4,levels:6,shelves:2,ridges:0,ridgeWidth:15,
  variation:.10,detail:2,cliffRuns:'jogged',terraces:'local',placement:'attached',size:'standard',
  riverWeight:1,seaWeight:1,regions:18,beachWeight:2,marshWeight:.5};
const old={relief:{gentle:.58,varied:1,rugged:1.55},north:{off:0,usual:1.35,strong:2.4},
  shelves:{off:0,varied:1,frequent:2},ridges:{off:0,one:1},ridgeWidth:{narrow:10,medium:15,broad:23},
  variation:{regular:0,natural:.10,broken:.21},detail:{broad:0,mixed:1,dense:2}};

export function numericSetting(key,value,seed){
  if(key==='ridges' && value==='ranges') return 2+new Rng(hashStr('ridges',hashStr(String(seed)))).int(2);
  return old[key]?.[value]??Number(value);
}
