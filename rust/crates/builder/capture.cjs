'use strict';
// Export one real JS walking survey, including the independent reference
// labels and actual visit order. Stream fields in little-endian order.
process.env.WORLD_BUILDER_JS='1';
const fs=require('node:fs');
const {endianness}=require('node:os');
const World=require('../../../world-builder/objects.js');
const C=require('../../../world-builder/connectivity.js');

const [file,seed='2',width='160',height='120',settings='{}']=process.argv.slice(2);
if(!file) throw new Error('Usage: node capture.cjs FILE [SEED WIDTH HEIGHT OPTIONS_JSON]');
const {map,objects,actual,progression}=World.createBuilder()(Number(seed),Number(width),Number(height),JSON.parse(settings));
const {levels,masks}=C.floors({...World.context(map),objects:objects.filter(o=>o.buildings||o.door)});
const {areas,cells}=C.partition(map.width,map.height,levels,masks);
const output=fs.createWriteStream(file);
const words=values=>{
  const data=Buffer.from(Uint32Array.from(values).buffer);
  output.write(endianness()==='LE'?data:data.swap32());
};
output.write('WB01');
words([map.width,map.height,progression.start?.area??0,areas.length,actual.edges.length,actual.visits.length]);
output.write(levels);
output.write(masks);
words(cells);
words(actual.edges.flatMap(e=>[e.from,e.to,e.oneWay?1:0,e.requires??-1]));
words(actual.visits);
output.end();
