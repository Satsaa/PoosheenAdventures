'use strict';
const fs = require('node:fs');
process.chdir(__dirname);

const modes = [
  ["selective", "Selective ink", "Protect thin features and tint seams. Align plank lines and preserve tiny facial markings."],
  ["strokes", "Connected strokes", "Trace long runs in both directions. Bridge single-pixel gaps across the same material."],
  ["bevels", "Light and shadow", "Highlight raised edges facing the light. Darken recesses and the far side of overlaps."],
  ["subpixel", "Fine contours", "Trace edges at 4× resolution. Use coverage to place one pixel of ink inside or outside the shape."]
];
const pitches = [16, 32];

function strip(root, dir, name, pitch) {
  const title = root === 'ink' ? 'Revamped' : 'Previous';
  const images = ['cat', 'chest', 'open'].map(id => {
    const [sprite, line, why] = ['', '-lines', '-origins'].map(suffix => {
      const file = `${root}/${dir}/${pitch}/${id}${suffix}.png`;
      const bytes = fs.readFileSync(file);
      if (bytes.readUInt32BE(16) !== pitch * 1.5 || bytes.readUInt32BE(20) !== pitch * 1.5) throw new Error(file);
      return 'data:image/png;base64,' + bytes.toString('base64');
    });
    return `<img alt="${title} · ${name} · ${id} · ${pitch} px per tile" src="${sprite}" data-line="${line}" data-why="${why}">`;
  }).join('');
  return `<section class="${root}"><strong>${title}</strong><div class="zoom">${images}</div><div class="native">${images}</div></section>`;
}

const header = pitches.map(n => `<strong>${n} px per tile</strong>`).join('');
const rows = modes.map(([dir, name, description], k) => {
  const groups = pitches.map(n => {
    const strips = ['ink', 'previous'].map(root => strip(root, dir, name, n)).join('');
    return `<div class="group" data-pitch="${n}"><strong>${n} px per tile</strong>${strips}</div>`;
  }).join('');
  return `<article><div class="desc"><small>0${k + 3}</small><h2>${name}</h2><p>${description}</p></div>${groups}</article>`;
}).join('');
const html = fs.readFileSync('gallery.html.in', 'utf8').replace('<!--labels-->', header).replace('<!--rows-->', rows);
fs.writeFileSync('index.html', html);
