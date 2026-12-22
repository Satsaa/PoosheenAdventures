'use strict';
const fs = require('node:fs');
process.chdir(__dirname);

const shots = {};
for (const pitch of [16, 32]) {
  for (const pose of ['ready', 'cat', 'chest', 'open']) {
    const variants = shots[pitch + pose] = {};
    for (const key of ['left', 'right']) {
      for (const layer of ['sprite', 'flat', 'light', 'rim']) {
        const name = `rim/${key}/${pitch}/${pose}${layer === 'sprite' ? '' : '-' + layer}.png`;
        const png = fs.readFileSync(name);
        if (png.readUInt32BE(16) !== pitch * 1.5 || png.readUInt32BE(20) !== pitch * 1.5) throw Error(name);
        variants[key + layer] = 'data:image/png;base64,' + png.toString('base64');
      }
    }
  }
}
fs.writeFileSync('rim.html', fs.readFileSync('rim.html.in', 'utf8').replace('/*arcade*/',fs.readFileSync('arcade.js', 'utf8')).replace('/*assets*/', JSON.stringify(shots)));

// Relighting uses the unlit maps exclusively. Embed everything for offline use.
const inputs = JSON.parse(fs.readFileSync('rim/maps/palette.json','utf8'));
inputs.maps = {};
for (const pitch of [16,32]) {
  inputs.maps[pitch] = {};
  for (const pose of ['ready','cat','chest','open']) {
    inputs.maps[pitch][pose] = ['normal','height','surface'].map(layer => {
      const file = `rim/maps/${pitch}/${pose}-${layer}.png`;
      const png = fs.readFileSync(file);
      if (png.readUInt32BE(16) !== pitch*1.5 || png.readUInt32BE(20) !== pitch*1.5) throw Error(file);
      return 'data:image/png;base64,' + png.toString('base64');
    });
  }
}
fs.writeFileSync('lighting.html', fs.readFileSync('lighting.html.in','utf8')
  .replace('/*arcade*/',fs.readFileSync('arcade.js','utf8'))
  .replace('/*shader*/',fs.readFileSync('relight.js','utf8'))
  .replace('/*inputs*/',JSON.stringify(inputs)));
