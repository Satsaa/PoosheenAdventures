'use strict';

// Find the closest place to each territory's area centroid where the whole
// text box fits. Column heights let us check every pixel of the box in one
// scan of the image, including narrow necks, banks and holes.
function labelCentres(labels, triangles, cols, unit) {
  const offsetX = [0.5, 5/6, 0.5, 1/6], offsetY = [1/6, 0.5, 5/6, 0.5];
  for (const label of labels) {
    label.area = label.cx = label.cy = 0;
    label.distance = Infinity;
  }
  for (let j = 0; j < triangles.length; j++) {
    const id = triangles[j];
    if (id < 0) continue;
    const label = labels[id], i = j >> 2;
    label.area++;
    label.cx += (i % cols) + offsetX[j & 3];
    label.cy += Math.floor(i / cols) + offsetY[j & 3];
  }
  for (const label of labels) if (label.area) {
    label.cx = unit * label.cx / label.area;
    label.cy = unit * label.cy / label.area;
  }
}

function atlasLabelLayout(labels, triangles, cols, unit, width) {
  labelCentres(labels, triangles, cols, unit);
  return scanLabelRows(labels,width);
}

function scanLabelRows(labels,width) {
  const previous = new Int32Array(width).fill(-1), height = new Uint16Array(width);
  return function scan(y, owners) {
    let run = -1, start = 0;
    for (let x = 0; x <= width; x++) {
      let id = -1;
      if (x < width) {
        id = owners[x];
        height[x] = previous[x] === id ? height[x] + 1 : 1;
        previous[x] = id;
        if (id >= 0 && height[x] < 2 * labels[id].halfHeight) id = -1;
      }
      if (id === run) continue;
      if (run >= 0) {
        const label = labels[run];
        const left = start + label.halfWidth, right = x - label.halfWidth;
        if (left <= right) {
          const cx = Math.max(left, Math.min(right, label.cx)), cy = y + 1 - label.halfHeight;
          const distance = (cx - label.cx) ** 2 + (cy - label.cy) ** 2;
          if (distance < label.distance) Object.assign(label, {x:cx, y:cy, distance});
        }
      }
      run = id;
      start = x;
    }
  };
}

// Both layouts share the same PNG, gesture state and controls. Coordinates
// are relative to the map surface, including when the sidebar changes size.
function mapViewer(picture, inspect, activate) {
  const $ = id => document.getElementById(id);
  const dialog = $('geoDialog'), viewer = $('geoViewer'), surface = $('geoSurface');
  const sheet = $('geoSheet');
  const layers = $('geoSwitcher'), legend = $('legend');
  let imageWidth = 0, imageHeight = 0, coordinates;
  const pointers = new Map();
  let width = 0, height = 0, scale = 1, fit = 1, x = 0, y = 0;
  const site=$('geoSite');
  // Draw only the selected marker's witnesses. The overlay matches the
  // viewport, so inspecting an action never re-encodes the world image.
  const paths=document.createElement('canvas');
  paths.id='geoActionPaths';paths.hidden=true;
  surface.append(paths);
  function paintPaths(paint) {
    paths.hidden=!paint;
    if(!paint) return;
    const dpr=window.devicePixelRatio || 1;
    const w=Math.ceil(width*dpr),h=Math.ceil(height*dpr);
    if(paths.width!==w || paths.height!==h) {paths.width=w;paths.height=h;}
    const g=paths.getContext('2d');
    g.clearRect(0,0,w,h);
    g.save();
    g.scale(dpr,dpr);
    g.translate(x,y);
    paint(g,scale);
    g.restore();
  }
  let gesture,tap,pinned=false,aiming;
  function identify(point,pin=false) {
    if (pinned && !pin) {
      if(aiming) paintPaths((g,s)=>aiming(g,s,{x:point.x-x,y:point.y-y}));
      return;
    }
    const p=imagePoint(point);
    const info=inspect(p.x/picture.naturalWidth,p.y/picture.naturalHeight,point.radius);
    site.value=info?.text ?? info ?? '';
    paintPaths(info?.paint);
    if(pin && $('stepGraph').hidden) for (const {title,run} of info?.buttons||[]) {
      const button=document.createElement('button');
      button.type='button';
      button.textContent=title;
      button.onclick=run;
      site.append(button);
    }
    site.hidden=!site.value;
    pinned=pin && !site.hidden;
    aiming=pinned && info?.aiming?info.paint:null;
    site.style.bottom=point.y<height/2 && (pin || info?.paint)?'8px':'auto';
    site.style.top=site.style.bottom==='auto'?'10px':'auto';
    site.classList.toggle('pinned',pinned);
    site.scrollTop=0;
  }

  function draw() {
    pinned=false;
    site.hidden=true;
    paths.hidden=true;
    function bounded(offset, room) {
      return room >= 0 ? room / 2 : Math.max(room, Math.min(0, offset));
    }
    x = bounded(x, width - picture.naturalWidth * scale);
    y = bounded(y, height - picture.naturalHeight * scale);
    picture.style.transform = 'translate(' + x + 'px,' + y + 'px) scale(' + scale + ')';
  }
  function position(point, factor, anchor) {
    scale = Math.max(fit, Math.min(Math.max(16, fit * 8), factor));
    x = point.x - anchor.x * scale;
    y = point.y - anchor.y * scale;
    draw();
  }
  function imagePoint(point) {
    return {x: (point.x - x) / scale, y: (point.y - y) / scale};
  }
  function center() { return {x: width / 2, y: height / 2}; }
  function zoomBy(factor, point = center()) {
    position(point, scale * factor, imagePoint(point));
  }
  function layout() {
    if (!picture.naturalWidth || !surface.clientWidth || !surface.clientHeight) return;
    // Layers may use different pixels per tile. Preserve the same map
    // location and magnification when the underlying coordinates agree.
    const starting = !imageWidth || coordinates!==picture.dataset.coordinates;
    const ratio=starting ? 1 : picture.naturalWidth/imageWidth;
    coordinates=picture.dataset.coordinates;
    imageWidth = picture.naturalWidth;
    imageHeight = picture.naturalHeight;
    const anchor = starting ? {x:imageWidth/2,y:imageHeight/2} : imagePoint(center());
    anchor.x*=ratio;anchor.y*=ratio;
    const requested = starting || scale === fit ? 0 : scale/ratio;
    ({width,height} = surface.getBoundingClientRect());
    fit = Math.min(width / picture.naturalWidth, height / picture.naturalHeight);
    position(center(), requested || fit, anchor);
    startGesture();
  }
  function open() {
    if (dialog.open || (!picture.naturalWidth && $('stepGraph').hidden)) return;
    picture.removeAttribute('role');
    picture.removeAttribute('aria-haspopup');
    picture.tabIndex = -1;
    $('geoBar').prepend(layers);
    viewer.append(legend);
    dialog.append(viewer);
    dialog.showModal();
    layout();
    // The modal already fills the browser on devices without native fullscreen.
    if (viewer.requestFullscreen && document.fullscreenEnabled) {
      viewer.requestFullscreen().catch(() => {});
    }
  }
  function close() {
    if (!dialog.open) return;
    pointers.clear();
    gesture = null;
    if (document.fullscreenElement === viewer) document.exitFullscreen().catch(() => {});
    dialog.close();
    sheet.append(viewer);
    sheet.after(legend);
    $('steps').prepend(layers);
    picture.setAttribute('role','button');
    picture.setAttribute('aria-haspopup','dialog');
    picture.tabIndex = 0;
    layout();
    ($('stepGraph').hidden ? picture : $('geoDetail')).focus({preventScroll:true});
  }
  picture.addEventListener('locate',({detail:box})=>{
    if(!box) {position(center(),fit,{x:imageWidth/2,y:imageHeight/2});return;}
    const z=Math.min(width/(box.w*imageWidth),height/(box.h*imageHeight));
    position(center(),z,{x:box.x*imageWidth,y:box.y*imageHeight});
  });
  picture.onload = () => {
    layout();
    if (picture.dataset.arrival) {
      const [u,v]=picture.dataset.arrival.split(',').map(Number);
      position(center(),Math.max(fit,2),{x:u*imageWidth,y:v*imageHeight});
      picture.dataset.arrival='';
    }
  };
  // Pointer capture still generates a click at the end of a drag or pinch.
  let dragged = false;
  picture.onclick = event => {
    if (!dragged || !event.detail) open();
  };
  picture.onkeydown = event => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      open();
    }
  };
  $('geoClose').onclick = close;
  dialog.oncancel = event => { event.preventDefault(); close(); };
  document.addEventListener('fullscreenchange', () => {
    if (document.fullscreenElement !== viewer) close();
  });
  new ResizeObserver(layout).observe(surface);

  function localPoint(event) {
    const rect = surface.getBoundingClientRect();
    return {x: event.clientX - rect.left, y: event.clientY - rect.top};
  }
  function fingers() {
    const [a, b] = pointers.values();
    if (!b) return {...a, distance: 1};
    return {
      x: (a.x + b.x) / 2, y: (a.y + b.y) / 2,
      distance: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y))
    };
  }
  function startGesture() {
    if (!pointers.size) { gesture = null; return; }
    const point = fingers();
    gesture = {anchor: imagePoint(point), scale, distance: point.distance};
  }
  surface.onpointerdown = event => {
    if (event.button !== 0 || !width) return;
    dragged = pointers.size > 0;
    event.target.setPointerCapture(event.pointerId);
    pointers.set(event.pointerId, localPoint(event));
    tap=pointers.size===1 ? {...localPoint(event),radius:(event.pointerType==='touch'?12:4)/(scale*imageWidth)} : null;
    startGesture();
  };
  surface.onpointermove = event => {
    if (!pointers.has(event.pointerId)) {
      if (dialog.open && event.pointerType==='mouse' && !pointers.size) identify(localPoint(event));
      return;
    }
    const p=localPoint(event);
    if (tap && Math.hypot(p.x-tap.x,p.y-tap.y)>6) {
      tap=null;
      dragged=true;
    }
    pointers.set(event.pointerId, p);
    const point = fingers();
    position(point, gesture.scale * point.distance / gesture.distance, gesture.anchor);
  };
  function release(event) {
    if (dialog.open && event.type==='pointerup' && tap) {
      const p=imagePoint(tap);
      if (pinned && aiming && event.pointerType==='touch') {
        paintPaths((g,s)=>aiming(g,s,{x:tap.x-x,y:tap.y-y}));
        aiming=null;
      } else if (!activate(p.x/picture.naturalWidth,p.y/picture.naturalHeight,tap.radius)) identify(tap,true);
    }
    tap=null;
    if (pointers.delete(event.pointerId)) startGesture();
  }
  site.onclick = () => { pinned=false; site.hidden=true; paths.hidden=true; };
  surface.onpointerup = surface.onpointercancel = surface.onlostpointercapture = release;
  surface.addEventListener('wheel', event => {
    if (!width) return;
    event.preventDefault();
    const delta = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? height : 1);
    zoomBy(Math.exp(-delta * (event.ctrlKey ? 0.01 : 0.002)), localPoint(event));
  }, {passive: false});
  viewer.onkeydown = event => {
    if (surface.inert && event.key!=='Escape') return;
    if (event.defaultPrevented || event.ctrlKey || event.metaKey) return;
    switch (event.key) {
      case 'Escape': close(); break;
      case '+': case '=': zoomBy(1.5); break;
      case '-': zoomBy(1 / 1.5); break;
      case '0': position(center(), fit, imagePoint(center())); break;
      default: return;
    }
    event.preventDefault();
  };
  return open;
}

// Pixel centres on a diagonal belong consistently to the triangle on
// the right. Integer offsets keep the tie exact at every export resolution.
function borderTriangle(dx, dy) {
  if (dx >= Math.abs(dy)) return 1;
  if (-dx > Math.abs(dy)) return 3;
  return dy < 0 ? 0 : 2;
}

function paintSpan(poly, y, target, code, px, w, g) {
  // Intersect in doubled pixel coordinates so a diagonal always
  // uses the same tie rule as the tile halves beside the wall.
  const line = 2*y+1;
  let left = Infinity, right = -Infinity;
  for (let k=0; k<poly.length; k++) {
    const a = poly[k], b = poly[(k+1)%poly.length];
    const ay = a[1]*2*px, by = b[1]*2*px;
    if (ay > line === by > line) continue;
    const hit = a[0]*2*px + (line-ay)*(b[0]-a[0])/(b[1]-a[1]);
    left = Math.min(left, hit);
    right = Math.max(right, hit);
  }
  const start = Math.max(0, Math.floor(left/2)), end = Math.min(w, Math.floor(right/2));
  if (end <= start) return;
  if (target) target.fill(code,start,end);
  else g.fillRect(start,y,end-start,1);
}

function blendRadius(grain,pitch) {
  return Math.max(1,Math.round((4+grain*0.55)/pitch));
}

// Each chunk uses world coordinates for the noise and a margin of
// neighbouring owners for the colour blend, even across a chunk edge.
function bandShading(job,noise) {
  const {surface,cols,row0,pitch,seed,owner,ownerOffset,regionTriangles,biomeIndex,colours}=job;
  const grain=new Float32Array(surface.length);
  const pigment=owner ? new Int32Array(regionTriangles.length) : null;
  for (let i=0; i<surface.length; i++) {
    const x=i%cols;
    if (surface[i]) {
      const u=(x+0.5)*pitch, v=(row0+Math.floor(i/cols)+0.5)*pitch;
      grain[i]=(noise(u/14,v/14,seed,3)-0.5)*9;
    }
    if (!owner || owner[i+ownerOffset]<0) continue;
    const radius=blendRadius(grain[i],pitch);
    let red=0, green=0, blue=0, total=0;
    for (let dy=-radius; dy<=radius; dy++) {
      for (let dx=Math.max(-x,-radius); dx<=radius && x+dx<cols; dx++) {
        const j=i+ownerOffset+dy*cols+dx, colour=colours[biomeIndex[owner[j]]];
        if (!colour) continue;
        const weight=(1+radius-Math.abs(dx))*(1+radius-Math.abs(dy));
        red+=weight*colour[0]; green+=weight*colour[1]; blue+=weight*colour[2];
        total+=weight;
      }
    }
    const mix=0.65*Math.min(0.85,Math.max(0.2,0.65+0.12*grain[i]));
    for (let j=i*4; j<i*4+4; j++) {
      const colour=colours[biomeIndex[regionTriangles[j]]];
      if (!colour) continue;
      pigment[j]=Math.round(mix*(red/total-colour[0]))+
        256*Math.round(mix*(green/total-colour[1]))+
        65536*Math.round(mix*(blue/total-colour[2]));
    }
  }
  return {grain,pigment};
}

// Each band reads a little beyond its first row. The previous row
// determines border pixels, and a label can straddle the join.
function* rasterBand(job,noise,waterBlocks) {
  const {w,h,unit,px,cols,rows,pitch,labels,maxTier,first,last,readFrom,row0,tile0,
    faces,falls,material,riverTiles,lakeBits,channelShade,depthCorners,surface,flatColours,estuary,
    temperature,dampness,regionTriangles,subTriangles,
    walls,waterfall,seaShades,lakeShades,riverShades,border,innerBorder,palette,biomeIndex} = job;
  const {grain,pigment}=flatColours ? {} : bandShading(job,noise);
  const territories = !!regionTriangles;
  const annotated = territories && labels.length>0;
  const labelRow = new Int32Array(annotated ? w : 0);
  const scanLabels = annotated && scanLabelRows(labels,w);
  const col = new Int32Array(w),
    across = new Int8Array(w),
    ax = new Float32Array(w);
  for (let x = 0; x < w; x++) {
    const gx = (x + 0.5) / unit,
      c = Math.floor(gx),
      dx = gx - c - 0.5;
    col[x] = c;
    ax[x] = Math.abs(dx);
    across[x] = Math.max(0, Math.min(cols - 1, c + Math.sign(dx))) - c;
  }
  const ringSize = 2;
  const ring = Array.from({ length: ringSize }, () => ({
    y: -1,
    face: new Uint8Array(w),
    channel: new Uint8Array(w),
    height: new Int8Array(w),
    material: new Uint8Array(w),
    depth: new Uint8Array(w),
    basin: new Uint8Array(w),
    mix: new Uint8Array(w),
    grain: new Int8Array(w),
    tint: new Int32Array(w),
    region: new Int32Array(w),
    sub: new Int32Array(w)
  }));
  const facingCode = q => q.f + 1, fallCode = () => 9;
  function paintSpans(target, quads, y, value) {
    const line = (y+0.5)/px;
    for (const q of quads || [])
      if (line >= q.y0 && line < q.y1) paintSpan(q.poly,y,target,value(q),px,w);
  }
  function rowAt(y) {
    y = Math.max(0, Math.min(h - 1, y));
    const row = ring[y % ringSize];
    if (row.y === y) return row;
    row.y = y;
    const gy = (y + 0.5) / unit,
      cy = Math.floor(gy),
      dy = gy - cy - 0.5;
    const down = (Math.max(0, Math.min(rows - 1, cy + Math.sign(dy))) - cy) * cols;
    const start = (cy-row0) * cols,
      ay = Math.abs(dy);
    const pixelY = 2 * (y % unit) + 1 - unit;
    const tileY = 2 * (y % px) + 1 - px;
    const line = (y + 0.5) / px;
    row.face.fill(0);
    row.basin.fill(0);
    const riverRow = (Math.floor(y/px)-row0*pitch) * cols * pitch;
    if (!flatColours) {
      paintSpans(row.face, faces[Math.floor(line)-tile0], y, facingCode);
      paintSpans(row.face, falls[Math.floor(line)-tile0], y, fallCode);
    }
    for (let x = 0; x < w; x++) {
      const i = start + col[x],
        dx = across[x];
      // Use the same half-open diagonal for land, lakes and both overlays.
      // Comparing absolute distances flips the tie at every tile centre.
      const triangle = borderTriangle(2 * (x % unit) + 1 - unit, pixelY);
      const j = 4 * i + triangle;
      if (flatColours) {
        row.tint[x]=flatColours[j];
        row.height[x]=0;
        continue;
      }
      const m = material[j];
      const water = riverTiles?.[riverRow + Math.floor(x/px)] || 0;
      const tileSide = pitch === 1 ? triangle : borderTriangle(2 * (x % px) + 1 - px, tileY);
      row.channel[x] = water & (1 << tileSide);
      row.height[x] = m ? (m - 1) % (maxTier + 1) : -1;
      row.material[x] = (lakeBits ? lakeBits[i] & (1 << triangle) : surface[i]>maxTier+1) ? maxTier + 2 : 0;
      if (m && !row.material[x] && !row.channel[x]) {
        const b = i+dx, c = i+down, d = c+dx;
        const u = ax[x], v = ay;
        const wa = surface[i] ? (1-u)*(1-v) : 0, wb = surface[b] ? u*(1-v) : 0;
        const wc = surface[c] ? (1-u)*v : 0, wd = surface[d] ? u*v : 0;
        const total = wa+wb+wc+wd || 1;
        // Fade the climate tint on pale peaks so adding it to packed RGB
        // cannot carry a bright channel into the next one.
        const tintScale = Math.max(0,1 - 0.25*Math.max(0,row.height[x]-7));
        const warmth = tintScale*((wa*temperature[i]+wb*temperature[b]+wc*temperature[c]+wd*temperature[d])/(255*total)-0.5);
        const damp = tintScale*((wa*dampness[i]+wb*dampness[b]+wc*dampness[c]+wd*dampness[d])/(255*total)-0.5);
        row.tint[x] = Math.round(34 * warmth - 15 * damp) + 256 * Math.round(9 * damp)
          + 65536 * Math.round(14 * damp - 31 * warmth) + (territories ? pigment[j] : 0);
        row.grain[x] = Math.round((wa*grain[i]+wb*grain[b]+wc*grain[c]+wd*grain[d])/total);
      } else {
        if (!flatColours) {
          const left=estuary[i]*(1-ax[x])+estuary[i+dx]*ax[x];
          const right=estuary[i+down]*(1-ax[x])+estuary[i+down+dx]*ax[x];
          row.mix[x]=Math.round(32*(left*(1-ay)+right*ay));
        }
        // Lake cores supply flow even when a wider channel occupies
        // their entire footprint. Only standing water draws lake bands.
        if (!m || (row.material[x] && !row.channel[x])) {
          row.basin[x]=m ? 2 : 1;
          row.depth[x]=depthCorners ? waterBlocks(depthCorners,cols+1,pitch,Math.floor(x/px),
            Math.floor(y/px)-row0*pitch,tileSide) : 0;
        } else {
          // Preserve the channel shading independently of lake contours.
          if (!channelShade) { row.depth[x]=1; continue; }
          const north=channelShade[i]+ax[x]*(channelShade[i+dx]-channelShade[i]);
          const south=channelShade[i+down]+ax[x]*(channelShade[i+down+dx]-channelShade[i+down]);
          row.depth[x]=Math.min(20,Math.max(1,Math.round(north+ay*(south-north))));
        }
      }
      if (territories) {
        row.region[x] = regionTriangles[j];
        if (subTriangles) row.sub[x] = subTriangles[j];
      }
    }
    return row;
  }
  for (let start=readFrom; start<last; start+=64) {
    const end=Math.min(start+64,last);
    const output=new Uint32Array(w*(end-start));
    for (let y = start; y < end; y++) {
      const above = rowAt(y - 1),
        row = rowAt(y);
      if (annotated) labelRow.fill(-1);
      for (let x = 0, j = (y - start) * w; x < w; x++, j++) {
        const tier = row.height[x];
        if (row.face[x]) {
          output[j] = row.face[x] === 9 ? waterfall : walls[row.face[x] - 1];
          continue;
        }
        if (flatColours) {
          output[j]=row.tint[x];
          continue;
        }
        // Stroke a depth change exactly once, including across chunk joins.
        // Never carry a contour onto a beach, cliff, river or waterfall.
        const basin=row.basin[x];
        if (basin) {
          const depth=row.depth[x];
          const line=(x>0 && !row.face[x-1] && row.basin[x-1]===basin && row.depth[x-1]!==depth) ||
            (!above.face[x] && above.basin[x]===basin && above.depth[x]!==depth);
          const shades=basin===1 ? seaShades : lakeShades;
          output[j]=shades[row.mix[x]][depth*2+(line?1:0)];
          if (basin===1) continue;
        }
        const r = row.region[x],
          s = row.sub[x];
        const wet = row.channel[x] !== 0 || row.material[x] > maxTier + 1;
        if (wet) {
          if (!basin) output[j] = riverShades[row.mix[x]][row.depth[x]];
        }
        else if (job.areas) {
          const area=job.areas[(Math.floor(y/px)-tile0)*(w/px)+Math.floor(x/px)];
          output[j]=job.areaColors[area]+row.grain[x]*65793;
        }
        else {
          const variation = subTriangles && s >= 0 ? ((s * 11) % 19) - 9 : territories && r >= 0 ? ((r * 7) % 13) - 6 : 0;
          output[j] = palette[biomeIndex[r] ?? 0][tier][52 + variation + row.grain[x]] + row.tint[x];
        }
        if (annotated && r >= 0) {
          const id = subTriangles ? s : r;
          if (id >= 0 && wet === labels[id].wet) labelRow[x] = id;
          // The cliff already draws the boundary at its toe. Tracing
          // only its south and east sides adds an uneven second outline.
          const left = x && !row.face[x-1], up = !above.face[x];
          if ((left && row.region[x - 1] >= 0 && row.region[x - 1] !== r) || (up && above.region[x] >= 0 && above.region[x] !== r))
            output[j] = border;
          else if (
            subTriangles &&
            ((left && row.region[x - 1] === r && row.sub[x - 1] !== s) || (up && above.region[x] === r && above.sub[x] !== s))
          )
            output[j] = innerBorder;
        }
      }
      if (annotated) scanLabels(y, labelRow);
    }
    const y=Math.max(first,start);
    if (end>y) yield {y,pixels:new Uint8ClampedArray(output.buffer,(y-start)*w*4)};
  }
}

// Send palettes and label measurements once per worker per layer.
// Accumulate candidates locally so a chunk never returns every world label.
function paintWorker({data}) {
  if (data.setup) {
    const {metrics,settings}=data.setup;
    const labels=[];
    for (let i=0;i<metrics.length;i+=5) {
      labels.push({cx:metrics[i],cy:metrics[i+1],halfWidth:metrics[i+2],
        halfHeight:metrics[i+3],wet:!!metrics[i+4],distance:Infinity});
    }
    self.layerJob={...settings,labels};
    return;
  }
  if (data.finish) {
    const best=[];
    self.layerJob.labels.forEach(({x,y,distance},id)=>{
      if (distance<Infinity) best.push({id,x,y,distance});
    });
    self.layerJob=null;
    postMessage({best});
    return;
  }
  for (const strip of rasterBand({...self.layerJob,...data},fbm,waterBlocks))
    postMessage(strip,[strip.pixels.buffer]);
  postMessage({ready:true});
}

// Workers claim the next horizontal chunk as they finish. Only active
// chunks hold input copies. Idle workers keep their compiled code.
function paintPool() {
  const pool=[];
  let cancel;
  function grow(count) {
    if (pool.length>=count) return;
    const source=[TD.hash2,TD.vnoise,TD.fbm,TD.waterBlocks,borderTriangle,scanLabelRows,paintSpan,blendRadius,
      bandShading,rasterBand,paintWorker].join('\n')+'\nonmessage=paintWorker;';
    const url=URL.createObjectURL(new Blob([source],{type:'text/javascript'}));
    try {
      while (pool.length<count) pool.push(new Worker(url));
    } finally { URL.revokeObjectURL(url); }
  }
  function paint(count,settings,labels,makeBand,put) {
    const {h}=settings;
    const size=Math.max(64,Math.min(320,64*Math.ceil(h/(count*4*64))));
    count=Math.min(count,Math.ceil(h/size));
    const metrics=new Float64Array(labels.length*5);
    labels.forEach(({cx,cy,halfWidth,halfHeight,wet},i)=>{
      metrics.set([cx,cy,halfWidth,halfHeight,+wet],5*i);
    });
    return new Promise((resolve,reject)=>{
      let next=0, remaining=count;
      function stop(error) {
        if (cancel!==stop) return;
        cancel=null;
        for (const worker of pool) {
          worker.onmessage=worker.onerror=worker.onmessageerror=null;
          worker.terminate();
        }
        pool.length=0;
        if (error) reject(error);
        else resolve(false);
      }
      cancel=stop;
      function dispatch(worker) {
        if (next>=h) return worker.postMessage({finish:true});
        const first=next;
        next=Math.min(h,first+size);
        const {job,transfer}=makeBand(first,next,true);
        worker.postMessage(job,transfer);
      }
      try {
        grow(count);
        for (const worker of pool.slice(0,count)) {
          worker.onerror=worker.onmessageerror=stop;
          worker.onmessage=({data})=>{
            if (cancel!==stop) return;
            try {
              if (data.ready) return dispatch(worker);
              if (!data.best) return put(data);
              // Equal distances keep the earliest row, regardless of
              // which worker finished first.
              for (const {id,x,y,distance} of data.best) {
                const label=labels[id];
                if (distance<label.distance || (distance===label.distance && y<label.y))
                  Object.assign(label,{x,y,distance});
              }
              worker.onmessage=worker.onerror=worker.onmessageerror=null;
              if (!--remaining) { cancel=null; resolve(true); }
            } catch (error) { stop(error); }
          };
          worker.postMessage({setup:{settings,metrics}});
          dispatch(worker);
        }
      } catch (error) { stop(error); }
    });
  }
  return {paint,cancel:()=>cancel?.()};
}

function openGeography() {
  let builder, busy = false;
  let useWorker = typeof Worker !== 'undefined';
  const localBuilder = WorldObjects.createBuilder();
  // Cache compressed layers of this build only. A decoded 8000x6000
  // image alone is 192 MB, so keep just the current object URL live.
  const layerCache = new Map();
  const painters=paintPool();
  let parallel = useWorker;
  const $ = (id) => document.getElementById(id);
  const previews=TD.Steps.previews();
  // One-time migration of preferences from the original numbered tabs.
  const legacy=['terrain','regions','subregions','climate','objects','connectivity'];
  const climates = {
    Freezing: [177, 213, 233],
    Cool: [89, 157, 181],
    Temperate: [118, 168, 130],
    Warm: [219, 180, 103],
    Hot: [207, 106, 73]
  };
  const earth = Object.fromEntries(Object.entries(TD.regionTypes).map(([key,type])=>[key,type.color]));
  const lowTiers = [
    [81, 113, 91],
    [109, 143, 109],
    [146, 155, 116],
    [169, 159, 133],
    [188, 175, 154],
    [196, 184, 164],
    [196, 187, 176],
    [192, 190, 186],
    [196, 199, 201],
    [213, 218, 220],
    [231, 235, 235]
  ];
  function reliefPalette(material) {
    let top=0;
    for (const m of material) if (m) top=Math.max(top,(m-1)%(TD.MAXT+1));
    return Array.from({length:top+1},(_,i) => lowTiers[i] ||
      lowTiers.at(-1).map(c=>Math.round(c+(249-c)*(1-Math.exp(-(i-10)/5)))));
  }
  // Adjacent bands represent one block. Deeper water darkens gradually
  // so offshore ridges and trenches keep their contrast on large maps.
  function waterColour(depth,lake) {
    const t=Math.exp(-Math.max(0,depth-1)/(lake ? 4.8 : 6.4));
    const deep=lake ? [19,58,79] : [9,26,47];
    const light=lake ? [98,161,157] : [62,128,134];
    return deep.map((v,i)=>Math.round(v+(light[i]-v)*t));
  }
  let mode, map, inspect, activate, revision=0, imageURL;
  const variants={};
  document.documentElement.dataset.geography = '';
  document.title = 'Poosheen Adventures · World Builder';
  $('pageTitle').textContent = 'World Builder';
  const picture = $('worldImage'),
    status = $('geoSummary');
  const layers = document.createElement('div');
  layers.id = 'geoLayers';
  layers.className = 'steps';
  layers.setAttribute('role','group');
  layers.setAttribute('aria-label','Map layers');
  const switcher=document.createElement('div'),views=document.createElement('div');
  switcher.id='geoSwitcher';
  views.id='geoViews';
  views.className='steps';
  views.setAttribute('role','group');
  views.setAttribute('aria-label','Map view');
  views.hidden=true;
  const detail=document.createElement('button'),second=document.createElement('div');
  detail.id='geoDetail';
  detail.setAttribute('aria-controls','stepGraph');
  detail.setAttribute('aria-pressed','false');
  second.id='geoSecond';
  const expand=document.createElement('button');
  expand.id='geoExpand';
  expand.hidden=true;
  second.append(views,expand,detail);
  switcher.append(layers,status,second);
  $('steps').append(switcher);
  const diagram=stepDiagram($('stepGraph'));
  let detailed=false;
  detail.onclick=()=>{
    detailed=!detailed;
    expand.hidden=!detailed;
    detail.setAttribute('aria-pressed',String(detailed));
    if (map) render();
  };
  expand.onclick=mapViewer(picture,(u,v,r)=>inspect?.(u,v,r) || '',(u,v,r)=>!detailed && activate?.(u,v,r));
  const inside=document.createElement('div'),picker=document.createElement('select'),gates=document.createElement('div');
  inside.id='inside';inside.hidden=true;
  picker.setAttribute('aria-label','Choose interior');
  inside.append(picker,gates);
  second.insertBefore(inside,expand);
  const townFocus=document.createElement('select');
  townFocus.id='townFocus';townFocus.hidden=true;
  townFocus.setAttribute('aria-label','Find a settlement');
  second.insertBefore(townFocus,expand);
  function townList(objects,world) {
    const towns=objects.filter(o=>o.buildings);
    if(!towns.length) return;
    townFocus.replaceChildren(new Option('All settlements · '+towns.length,''));
    for(const o of towns) {
      const title=(o.abandoned?'Abandoned ':'')+o.name+' · '+o.kind+' · '+o.buildings.length;
      townFocus.append(new Option(title,o.id));
    }
    townFocus.onchange=()=>{
      const o=objects[townFocus.value];
      let box=null;
      if(o) {
        const xs=o.tiles.map(p=>p[0]),ys=o.tiles.map(p=>p[1]);
        const l=Math.min(...xs),r=Math.max(...xs)+1,t=Math.min(...ys),b=Math.max(...ys)+1;
        box={x:(l+r)/2/world.width,y:(t+b)/2/world.height,w:(r-l+6)/world.width,h:(b-t+6)/world.height};
      }
      picture.dispatchEvent(new CustomEvent('locate',{detail:box}));
    };
    townFocus.hidden=false;
  }
  const rounds=document.createElement('select');
  rounds.id='itemRound';rounds.hidden=true;
  rounds.setAttribute('aria-label','Discovery round');
  second.insertBefore(rounds,expand);
  let round=-1;
  rounds.onchange=()=>{round=Number(rounds.value);render();};
  function showRounds(plan) {
    if (!plan) return;
    rounds.replaceChildren(new Option('All discoveries','-1'));
    for (const [i,wave] of plan.waves.entries()) {
      const names=wave.found.map(id=>plan.pickups.find(p=>p.id===id).name);
      rounds.append(new Option(names.length ? (i+1)+' · '+names.join(', ') : i ? 'After collection' : 'No items required',String(i)));
    }
    rounds.value=String(round);
    rounds.hidden=false;
  }
  let currentRoom,returnPoint,roomList;
  function enter(id,point) {
    currentRoom=id;
    returnPoint=point;
    if (mode!=='items' && mode!=='final') mode='interiors';
    render();
  }
  picker.onchange=()=>enter(picker.value===''?undefined:Number(picker.value));
  function gateName(e) {
    if (e.form==='dive') return 'Surface';
    if (e.returnVia==='drop') return 'Arrival only';
    if (e.returnVia==='light') return 'Light pedestal';
    return ({'stairs-up':'Up','stairs-down':'Down',down:'Drop',shaft:'Arrival'})[e.form] || 'Exit';
  }
  function travel(e) {
    if (!Interiors.departure(e)) return;
    enter(e.target,e.target==null?(['shaft','dive'].includes(e.form)?e.front:e.door):undefined);
  }
  function navigation(maps) {
    if (roomList!==maps) {
      roomList=maps;
      const groups=new Map();
      picker.replaceChildren(new Option('Surface · '+maps.length+' interiors',''));
      const floors=new Map();
      for(const m of maps) {
        if (!floors.has(m.base)) floors.set(m.base,[]);
        floors.get(m.base).push(m);
      }
      for(const building of floors.values()) for(const m of building) {
        if (!groups.has(m.kind)) {
          const group=document.createElement('optgroup');
          group.label=({house:'Buildings',cave:'Caves',dungeon:'Dungeons',temple:'Temples'})[m.kind];
          groups.set(m.kind,group);
        }
        const {door}=m.exits[0];
        const extra=m.purpose?' · '+m.purpose+(m.requires?' · Visit area '+m.requires:''):m.exits.some(e=>e.form==='down') ? ' · Dungeon' :
          m.exits.length>1 ? ' · '+m.exits.length+' connections' : '';
        groups.get(m.kind).append(new Option(m.title+' · '+door.join(', ')+extra,m.id));
      }
      for(const kind of ['cave','dungeon','temple','house']) if (groups.has(kind)) picker.append(groups.get(kind));
    }
    const m=maps[currentRoom];
    picker.value=m ? String(m.id) : '';
    gates.replaceChildren();
    for(const [i,e] of (m?.exits||[]).entries()) {
      const btn=document.createElement('button');
      if (!Interiors.departure(e)) continue;
      btn.textContent=(i+1)+' · '+gateName(e);
      btn.title=gateName(e)+' · '+(maps[e.target]?.title || 'Surface at '+e.door.join(', '));
      btn.setAttribute('aria-label',btn.title);
      btn.onclick=()=>travel(e);
      gates.append(btn);
    }
    inside.hidden=false;
    return m;
  }
  const controls = {
    hilliness: ['Hilliness',0,2,'Scale elevation above the coastal plain.'],
    waterDepth: ['Water depth',0.25,3,'How quickly the seabed and lake beds descend from shore.'],
    waterBodies: ['Water bodies',0,3,'How often depressions become lakes or ponds.'],
    waterBodySize: ['Water body size',0.25,3,'Typical lake and pond area.'],
    waterBodySizeVariability: ['Water body size variability',0,2,'Spread between small and large bodies of water.'],
    rivers: ['Rivers',0,3,'How often springs and lake outlets feed new rivers.'],
    riverSize: ['River size',0.25,3,'Typical width before rivers join, split or accelerate.'],
    riverSizeVariability: ['River size variability',0,2,'How much flow varies between sources.'],
    regionSize: ['Region size',0.25,4,'Typical area of a region.'],
    regionSizeVariability: ['Region size variability',0,2,'Higher values favor a wider range of region areas.'],
    subregionSize: ['Subregion size',0.25,4,'Typical area of a subregion.'],
    subregionSizeVariability: ['Subregion size variability',0,2,'Higher values favor a wider range of subregion areas.']
  };
  const townControls={
    townSize:['Settlement size',.5,3,'Target building land per settlement.'],
    townDensity:['Building density',.25,2,'How much frontage gets developed.'],
    abandonedTowns:['Abandoned settlements',0,100,'Base chance for a whole settlement to be abandoned.'],
    abandonedBuildings:['Vacant buildings',0,100,'Base chance for a building in a living settlement to be abandoned.']
  };
  const percentage=key=>key.startsWith('abandoned');
  const itemControls={
    itemDensity:['Obstacle likelihood',0,3,'How often built crossings and entrances need equipment. Zero disables item requirements.'],
    itemComplexity:['Dependency depth',0,3,'Favour tools in newly opened areas and obstacles that require several abilities.']
  };
  const interiorControls={caveScale:['Cave scale',1,32,'Overworld distance covered by one cave tile.']};
  const sliders=['regionInfluence','straightness','islandiness'];
  const settingsKey='poosheen.geography.settings.v1';
  const fields=['seed','mapWidth','mapHeight','regionSize','subregionSize'];
  const sidebar=$('geoSettings'), toggle=$('settingsToggle');
  const sections=[...sidebar.querySelectorAll('details')];
  const typeChoice=$('typeChoice'), localChoice=$('localChoice');
  const preferences=loadSettings();
  // Forget saved overrides for region types removed from the configuration.
  const currentTypes=values=>Object.fromEntries(
    Object.entries(values || {}).filter(([kind])=>Object.hasOwn(TD.regionTypes,kind)));
  const regionSettings=currentTypes(preferences.regionSettings);
  const localChoices=currentTypes(preferences.localChoices);
  const terrainOptions=()=>({
    regionGrammar:$('regionGrammar').checked,
    ...Object.fromEntries(sliders.map(id=>[id,$(id).valueAsNumber])),
    regionSettings
  });
  const factor=n=>Number(n.toFixed(2))+'×';
  function addSlider(container,key,scope,settings,defaults) {
    const route=['bridges','docks','stairs','openings'].includes(key);
    const [label,min,max,hint]=controls[key] || townControls[key] || itemControls[key] || interiorControls[key] || [WorldObjects.settings[key],0,3,
      route ? 'Likelihood of a candidate for a city route' : 'Likelihood at a suitable site'];
    const editable=!scope && fields.includes(key);
    const id=scope ? scope+'-'+key : editable ? key+'Slider' : key;
    const field=document.createElement('label');
    field.className='seed geoSlider';
    field.htmlFor=id;
    field.title=hint;
    const caption=document.createElement('span');
    caption.textContent=label;
    const output=document.createElement(editable?'input':'output');
    const slider=document.createElement('input');
    slider.type='range';
    slider.min=min;
    slider.max=scope ? Math.min(2,max) : max;
    slider.step=interiorControls[key] || percentage(key)?'1':'0.05';
    slider.id=id;
    slider.setAttribute('aria-label',label);
    slider.value=settings?.[key] ?? defaults?.[key] ?? TownPlans.defaults[key] ?? 1;
    slider.defaultValue=slider.value;
    output.id=editable ? key : id+'Value';
    if (editable) {
      output.type='number';
      output.min='0';
      output.step='any';
      output.value=1;
      output.setAttribute('aria-label',label+' multiplier');
      output.oninput=()=>{ if (output.valueAsNumber>0) slider.value=output.value; };
    } else output.value=factor(slider.valueAsNumber);
    if (!scope && !editable) sliders.push(key);
    else slider.oninput=()=>{
      const n=slider.valueAsNumber;
      output.value=editable ? n : factor(n);
      if (settings) {
        if (n===(defaults[key] ?? 1)) delete settings[key];
        else settings[key]=n;
      }
      saveSettings();
    };
    caption.append(output);
    field.append(caption,slider);
    if (scope) {
      const total=document.createElement('small');
      total.id=id+'Total';
      field.append(total);
    }
    container.append(field);
  }
  $('worldSettings').querySelector('.settingsBody').prepend($('seed').parentElement);
  for (const key of Object.keys(controls)) {
    const group=key==='hilliness' ? 'terrain' : /region/i.test(key) ? 'region' : 'water';
    addSlider($(group+'Settings').querySelector('.settingsBody'),key);
  }
  for (const key of Object.keys(WorldObjects.settings))
    addSlider($(['cities','villages'].includes(key)?'townSettings':'objectSettings').querySelector('.settingsBody'),key);
  for(const key of Object.keys(townControls)) addSlider($('townSettings').querySelector('.settingsBody'),key);
  for (const key of Object.keys(itemControls))
    addSlider($('itemOptions'),key);
  for (const [group,section,catalog] of [
    ['items','toolSettings',ItemCatalog],
    ['interactions','interactionSettings',ItemCatalog],
    ['exposure','interactionSettings',ItemCatalog],
    ['anchors','anchorSettings',ActionCatalog]
  ]) {
    for (const [id,entry] of Object.entries(catalog[group])) {
      const key=group+'-'+id;
      const hint=entry.ability || entry.grants?.join(' + ') || entry.needs?.map(group=>group.join(' + ')).join(' or ') || 'Placement likelihood at suitable sites';
      itemControls[key]=[entry.name,0,3,hint];
      addSlider($(section).querySelector('.settingsBody'),key);
    }
  }
  for (const key of Object.keys(interiorControls))
    addSlider($('objectSettings').querySelector('.settingsBody'),key);
  function updateTotals() {
    for (const key of Object.keys(controls)) {
      let inherited=$(key).valueAsNumber;
      for (const scope of ['typeFields','localFields']) {
        const id=scope+'-'+key, slider=$(id);
        if (!slider) continue;
        const total=$(id+'Total');
        total.hidden=inherited===1 || !Number.isFinite(inherited);
        inherited*=slider.valueAsNumber;
        total.textContent=total.hidden ? '' : 'Effective '+factor(inherited);
      }
    }
  }
  function showTypes() {
    const kind=typeChoice.value, config=TD.regionTypes[kind];
    const edit=regionSettings[kind] ||= {settings:{},subregions:{}};
    function populate(id,values,defaults,local) {
      const area=$(id);
      area.replaceChildren();
      for (const key of Object.keys(controls)) {
        if (local && key.startsWith('region')) continue;
        addSlider(area,key,id,values,defaults);
      }
      const reset=document.createElement('button');
      reset.textContent=local ? 'Use region defaults' : 'Use world defaults';
      reset.onclick=()=>{
        for (const key of Object.keys(values)) delete values[key];
        populate(id,values,defaults,local);
        saveSettings();
      };
      area.append(reset);
    }
    populate('typeFields',edit.settings,config.settings,false);
    localChoice.replaceChildren();
    $('localSettings').hidden=!Object.keys(config.subregions).length;
    if ($('localSettings').hidden) {
      $('localFields').replaceChildren();
      return;
    }
    for (const name of Object.keys(config.subregions))
      localChoice.add(new Option(name[0].toUpperCase()+name.slice(1),name));
    localChoice.value=Object.hasOwn(config.subregions,localChoices[kind]) ? localChoices[kind] : config.defaultSubregion;
    function selectLocal() {
      const name=localChoice.value;
      localChoices[kind]=name;
      const item=edit.subregions[name] ||= {settings:{}};
      populate('localFields',item.settings,config.subregions[name].settings,true);
    }
    selectLocal();
    localChoice.onchange=()=>{ selectLocal(); saveSettings(); };
  }
  for (const [kind,type] of Object.entries(TD.regionTypes).sort((a,b)=>a[1].label.localeCompare(b[1].label)))
    typeChoice.add(new Option(type.label,kind));
  typeChoice.value=Object.hasOwn(TD.regionTypes,preferences.selectedType) ? preferences.selectedType : 'meadow';
  showTypes();
  typeChoice.onchange=()=>{ showTypes(); saveSettings(); };
  function setSidebar(open,remember=true) {
    sidebar.hidden=!open;
    toggle.setAttribute('aria-expanded',String(open));
    toggle.title=open ? 'Hide settings' : 'Show settings';
    if (remember) saveSettings();
  }
  for (const section of sections) {
    section.open=preferences.sections?.[section.id] ?? section.open;
    section.ontoggle=saveSettings;
  }
  setSidebar(preferences.sidebarOpen ?? true,false);
  toggle.onclick=()=>setSidebar(sidebar.hidden);
  function loadSettings() {
    try {
      const saved = JSON.parse(localStorage.getItem(settingsKey));
      if (saved) return saved;
    } catch {}
    // Some mobile browsers give a local HTML file fresh storage on reload.
    return location.protocol === 'file:' ? history.state?.[settingsKey] || {} : {};
  }
  function saveSettings() {
    updateTotals();
    const previous = loadSettings();
    const values = {mode, variants, ...terrainOptions(), sidebarOpen:!sidebar.hidden,
      sections:Object.fromEntries(sections.map(s=>[s.id,s.open])),
      selectedType:typeChoice.value, localChoices};
    for (const id of fields) {
      const field = $(id);
      if (field.validity.valid && field.valueAsNumber > 0) values[id] = field.valueAsNumber;
      else if (Number.isFinite(previous[id])) values[id] = previous[id];
    }
    try { localStorage.setItem(settingsKey, JSON.stringify(values)); } catch {}
    if (location.protocol === 'file:') {
      try { history.replaceState({...history.state, [settingsKey]:values}, ''); } catch {}
    }
  }
  // The program supplies the views and their order. A new preview can
  // reuse its renderer's icon or fall back to the generic layers symbol.
  const icons={
    expand:'M9 3H3v6m12-6h6v6M3 15v6h6m6 0h6v-6',
    detail:'M3 3h7v5H3zM14 10h7v4h-7zM14 18h7v4h-7zM6 8v12h8M6 12h8',
    next:'M5 5l10 7-10 7z M19 5v14',
    build:'M6 3.5v17L20 12z',
    close:'M6 6l12 12M18 6L6 18',
    height:'M2 17l5-8 5 8 4-6 6 9H2zM15 5h6m-3-3v6',
    final:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M2 12h20M12 2c-6 5-6 15 0 20 6-5 6-15 0-20',
    climate:'M12 7a5 5 0 1 0 0 10 5 5 0 1 0 0-10M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4L19 5',
    terrain:'M2 19l8-15 5 9 3-5 5 11zM7 10l3 2 3-2m2 3 3 6',
    regions:'M2 6l7-3 6 3 7-3v15l-7 3-6-3-7 3zM9 3v15m6-12v15',
    subregions:'M3 3h18v18H3zM3 11h18M11 3v8m4 0v10M3 16h12',
    depth:'M2 6q2.5-3 5 0t5 0 5 0 5 0M2 12q2.5-3 5 0t5 0 5 0 5 0M2 18q2.5-3 5 0t5 0 5 0 5 0',
    gameplay:'M3 4h6v6H3zM15 14h6v6h-6zM9 7h8a2 2 0 0 1 0 4H7a3 3 0 0 0 0 6h8',
    items:'M14 13a6 6 0 1 0-3-3L2 19v3h4v-3h3v-3h2zM17 7h.1',
    interiors:'M3 21h18M5 21V10a7 7 0 0 1 14 0v11M9 21V10a3 3 0 0 1 6 0v11M5 11h4m6 0h4M12 3v4',
    objects:'M3 10l9-8 9 8M5 9v12h14V9M10 21v-7h4v7',
    connectivity:'M12 2a3 3 0 1 0 0 6 3 3 0 1 0 0-6M5 15a3 3 0 1 0 0 6 3 3 0 1 0 0-6M19 15a3 3 0 1 0 0 6 3 3 0 1 0 0-6M10.5 7.6l-4 7.8m7-7.8 4 7.8M8 18h8',
    Regions:'M2 6l7-3 6 3 7-3v15l-7 3-6-3-7 3zM9 3v15m6-12v15',
    'Inner areas':'M3 3h18v18H3zM3 11h18M11 3v8m4 0v10M3 16h12',
    Areas:'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
    Connections:'M10 13a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-2 2M14 11a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l2-2',
    Progression:'M4 21V4m0 1c6-6 10 5 16 0v10c-6 5-10-6-16 0',
    Topology:'M9 2h6v6H9zM2 16h6v6H2zM16 16h6v6h-6zM12 8v4M5 16v-4h14v4',
    'City routes':'M5 14a3 3 0 1 0 0 6 3 3 0 1 0 0-6M8 17h10a3 3 0 1 0 0-6H6a3 3 0 1 1 0-6h14m-3-3 3 3-3 3',
    layers:'M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5'
  };
  function iconButton(button,label,path) {
    const ns='http://www.w3.org/2000/svg';
    const svg=document.createElementNS(ns,'svg'),shape=document.createElementNS(ns,'path');
    svg.setAttribute('viewBox','0 0 24 24');
    svg.setAttribute('aria-hidden','true');
    shape.setAttribute('d',path || icons.layers);
    svg.append(shape);
    button.classList.add('geoIcon');
    button.title=label;
    button.setAttribute('aria-label',label);
    button.replaceChildren(svg);
  }
  iconButton(expand,'Open graph full screen',icons.expand);
  iconButton(detail,'Detailed view',icons.detail);
  iconButton($('next'),$('next').textContent,icons.next);
  iconButton($('go'),$('go').textContent,icons.build);
  iconButton($('geoClose'),$('geoClose').title,icons.close);

  function choices(container,options,selected,choose) {
    // Preserve keyboard focus when only the selection changes.
    if (container.childElementCount!==options.length ||
        options.some(({id},i)=>container.children[i].value!==id)) {
      container.replaceChildren(...options.map(({id,title,renderer})=>{
        const button=document.createElement('button');
        button.value=id;
        iconButton(button,title,icons[id] || icons[renderer]);
        return button;
      }));
    }
    for (const button of container.children) {
      button.setAttribute('aria-pressed',String(button.value===selected));
      button.onclick=()=>{
        if (button.value===selected) return;
        if (container===layers) currentRoom=undefined;
        choose(button.value);
        saveSettings();
        if (map) render();
      };
    }
    container.hidden=!options.length;
  }
  function viewOptions(view) {
    const renderer=renderers[view.renderer];
    const names=Object.keys(renderer.variants || {});
    const variant=names.includes(variants[view.id]) ? variants[view.id] : names[0];
    const title=variant ? view.title+' – '+variant : view.title;
    return {view,renderer,names,variant,title,key:JSON.stringify([view.id,variant])};
  }
  function selectView() {
    const list=localBuilder.views;
    const view=list.find(v=>v.id===mode) || list.find(v=>v.primary) || list[0];
    mode=view.id;
    const parent=view.parent || mode;
    choices(layers,list.filter(v=>!v.parent),parent,id=>mode=id);
    const options=viewOptions(view);
    const {names,variant}=options;
    const group=list.filter(v=>v.id===parent || v.parent===parent);
    if (group.length>1) {
      choices(views,group.map(v=>({...v,title:v.detail || v.title})),mode,id=>mode=id);
    } else choices(views,names.map(id=>({id,title:id})),variant,key=>variants[view.id]=key);
    return options;
  }
  const pack = (r, g, b) => (255 << 24) | (Math.round(b) << 16) | (Math.round(g) << 8) | Math.round(r);
  const nextFrame = () => new Promise((resolve) => setTimeout(resolve, 0));

  function showLegend(entries) {
    $('legend').replaceChildren(...Object.entries(entries).map(([name,color])=>{
      const item=document.createElement('span'),dot=document.createElement('i');
      dot.style.backgroundColor=typeof color==='string' ? color : 'rgb('+color.join(',')+')';
      item.append(dot,name);
      return item;
    }));
  }

  // Convert the starting temperature field into the same square and
  // diagonal halves used by the coast. A single outlying corner may
  // take a half tile, never a one-triangle spike.
  function climateColours({cols,rows,baseClimate,coast}) {
    const colours=Object.values(climates).map(rgb=>pack(...rgb));
    // Keep offshore air masses visible while showing the fitted land
    // at full intensity, including diagonal coast tiles and small islands.
    const offshore=Object.values(climates).map(([r,g,b])=>pack(14+r*0.15,33+g*0.15,49+b*0.15));
    const bands=new Uint8Array((cols+1)*(rows+1));
    for (let y=0; y<=rows; y++) for (let x=0; x<=cols; x++) {
      const a=Math.max(0,y-1)*cols, b=Math.min(rows-1,y)*cols;
      const l=Math.max(0,x-1), r=Math.min(cols-1,x);
      const sum=baseClimate[a+l]+baseClimate[a+r]+baseClimate[b+l]+baseClimate[b+r];
      bands[y*(cols+1)+x]=Math.floor(sum*colours.length/1024);
    }
    const result=new Uint32Array(4*cols*rows);
    for (let i=0; i<baseClimate.length; i++) {
      const j=i+Math.floor(i/cols);
      const a=bands[j], b=bands[j+1], c=bands[j+cols+2], d=bands[j+cols+1];
      const k=4*i;
      // For each warm threshold, use the same three-corner rule as
      // triIn. Choosing both sides of a diagonal would double its edge.
      const level=Math.min(Math.max(a,b),Math.max(c,d),Math.max(a,c),
                           Math.max(b,d),Math.max(a,d),Math.max(b,c));
      const x=i%cols,y=Math.floor(i/cols);
      for (let side=0;side<4;side++) {
        const palette=TD.triIn(coast,x,y,side) ? colours : offshore;
        const edge=side===0 ? Math.min(a,b) : side===1 ? Math.min(b,c) : side===2 ? Math.min(c,d) : Math.min(d,a);
        result[k+side]=palette[Math.min(level,edge)];
      }
    }
    return result;
  }

  // Derived drawing indexes live exactly as long as their source data.
  const shelvesByShape=new WeakMap(), sitesByObjects=new WeakMap(), graphs=new WeakMap();
  function memo(cache,key,make) {
    if (!cache.has(key)) cache.set(key,make());
    return cache.get(key);
  }
  const sitesFor=(world,data)=>memo(sitesByObjects,data.objects,()=>WorldObjects.index(
    {...world,regions:data.regions,subs:data.subs},data.objects));
  const biomeLegend=Object.fromEntries(Object.values(TD.regionTypes).map(t=>[t.label,t.color]));
  function entranceActions(world,data,markers) {
    const sites=sitesFor(world,data),lookup=new Map();
    const markerAt=markers && InteriorDraw.markerIndex(data.interiors);
    for(const m of data.interiors) for(const e of m.exits) if (e.target==null)
      lookup.set(e.object+'-'+e.building,m);
    function find(x,y) {
      if (markerAt) {
        const marker=markerAt(x,y);
        if (marker) return marker;
      }
      const o=sites.objects[sites.at(x,y)?.object];
      if (!o) return;
      const building=sites.buildingAt(x,y);
      return lookup.get(o.id+'-'+building);
    }
    return {
      entranceAt:find,
      hint:'tap a building or entrance to go inside',
      inspect:(x,y)=>find(x,y)?.title || describeSite(sites,x,y),
      activate(x,y) {
        const m=find(x,y);
        if (!m) return false;
        enter(m.id);
        return true;
      }
    };
  }
  const renderers={
    ownership:{prepare({data:{triangles,owners,cols,rows,masks}}) {
      // Provisional territories have IDs long before biomes or names.
      const flatColours=new Uint32Array(4*cols*rows),tints=new Map();
      for (let j=0;j<flatColours.length;j++) {
        const id=masks && !(masks[j>>2] & (1<<(j&3))) ? -1 : triangles ? triangles[j] : owners[j>>2];
        if (!tints.has(id)) tints.set(id,id<0 ? pack(21,48,64) :
          pack(72+124*TD.hash2(id,0,1),108+85*TD.hash2(id,0,2),90+95*TD.hash2(id,0,3)));
        flatColours[j]=tints.get(id);
      }
      return {flatColours,legend:{}};
    }},
    height:{prepare({data:{altitude,coast,cols,land:mask,water}}) {
      const flatColours=new Uint32Array(4*altitude.length);
      const sea=pack(21,48,64);
      const legend={Low:lowTiers[0],High:lowTiers.at(-1)};
      for (let i=0;i<altitude.length;i++) {
        const z=Math.max(0,Math.min(lowTiers.length-1,altitude[i]));
        const a=lowTiers[Math.floor(z)],b=lowTiers[Math.ceil(z)];
        const land=water?.[i] ? pack(74,140,146) : pack(...a.map((v,k)=>v+(b[k]-v)*(z-Math.floor(z))));
        for (let side=0;side<4;side++)
          flatColours[4*i+side]=(mask ? mask[i] : TD.triIn(coast,i%cols,Math.floor(i/cols),side)) ? land : sea;
      }
      return {flatColours,legend};
    }},
    climate:{prepare:({data})=>({flatColours:climateColours(data),legend:climates})},
    terrain:{prepare({relief,data}) {
      const legend=Object.fromEntries(relief.map((rgb,i)=>['Tier '+i,rgb]));
      if (data.depthCorners) for (let d=1;d<=13;d+=2) legend['Depth '+d]=waterColour(d,false);
      return {legend};
    }},
    regions:{prepare:({data})=>({
      legend:biomeLegend, summary:data.regions.length.toLocaleString()+' regions',
      items:data.regions, name:item=>TD.regionTypes[item.kind].label,
      regionTriangles:data.regionTriangles
    })},
    subregions:{prepare:({data})=>({
      legend:biomeLegend, summary:data.subs.length.toLocaleString()+' subregions',
      items:data.subs, name:item=>item.name,
      regionTriangles:data.regionTriangles,subTriangles:data.subTriangles
    })},
    objects:{prepare({world,data,px}) {
      const sites=sitesFor(world,data);
      return {legend:worldObjectPalette,summary:objectSummary(sites),
        inspect:(x,y)=>describeSite(sites,x,y),hint:'tap a site to inspect it',
        draw:g=>drawWorldObjects(g,sites,px,world)};
    }},
    interior:{prepare:({data:{interior:m}})=>{
      const terrain=(m.scale || m.diving) && Interiors.terrain(m);
      const near=(p,x,y)=>p && (['down','shaft','wall','dive'].includes(p.form)
        ? Math.floor(x)===p.x && Math.floor(y)===p.y
        : Math.hypot(p.x+.5-x,p.y+.5-y)<1.5);
      const gate=(x,y)=>m.exits.find(e=>near(Interiors.departure(e),x,y));
      return {
        image:m,exitAt:gate,legend:{...(m.diving?{'Scuba mask':'#49a6b0',['Air pocket · '+m.diving.capacity+' steps']:'#92fff1'}:{}),
          ...Object.fromEntries(m.exits.flatMap(e=>[
          ...(e.form==='shaft' && e.returnVia!=='light'?[['Drop landing','#acb9cc']]:[]),
          ...(Interiors.departure(e)?[[gateName(e),e.returnVia==='light'?'#9bfff2':e.form==='down'?'#d8a2ff':'#ffdf80']]:[])]))},
        inspect(x,y) {
          const e=gate(x,y);
          if (e) return gateName(e)+' · '+(e.target==null?'Surface · '+e.door.join(', '):e.form==='shaft'?'House':e.door.join(', '));
          if (m.exits.some(q=>near(q,x,y))) return 'Drop landing · Arrival only';
          if(m.diving) {
            const pocket=m.diving.pockets.find(p=>p.x===Math.floor(x) && p.y===Math.floor(y));
            if(!terrain.mask[Math.floor(y)*m.w+Math.floor(x)]) return '';
            if(pocket) {
              const supply=Oxygen.reach(m,terrain.mask,pocket,false);
              return {text:'Air pocket · '+m.diving.capacity+' steps · One breath with doors open',
                paint(g,s) {
                  const size=s*picture.naturalWidth/m.w;
                  for(let i=0;i<supply.length;i++) if(supply[i]>0) {
                    g.fillStyle=supply[i]*2>=m.diving.capacity?'#89ffe865':'#ffd1705c';
                    g.fillRect(i%m.w*size,Math.floor(i/m.w)*size,size,size);
                  }
                }};
            }
            return 'Flooded · Scuba mask required · '+m.diving.pockets.length+' air pockets';
          }
          if (m.scale) {
            const i=Math.floor(y)*m.w+Math.floor(x);
            if (!terrain.mask[i]) return '';
            const [u,v]=Interiors.worldAt(m,Math.floor(x),Math.floor(y));
            return 'Tier '+terrain.levels[i]+' · Overworld position · '+u+', '+v;
          }
          return '';
        },
        activate(x,y) {
          const e=gate(x,y);
          if (!e) return false;
          travel(e);
          return true;
        }
      };
    }},
    interiors:{prepare(ctx) {
      const frame=renderers.surface.prepare({...ctx,markers:true});
      return {...frame,legend:{Cave:InteriorDraw.entryColors.cave,Dungeon:InteriorDraw.entryColors.dungeon,Temple:InteriorDraw.entryColors.temple,Building:InteriorDraw.entryColors.house},summary:ctx.data.interiors.length+' interiors',
        draw(g) {
          frame.draw(g);
          InteriorDraw.overview(g,ctx.data.interiors,ctx.px);
        }};
    }},
    gameplay:{variants:{Regions:{},'Inner areas':{}},prepare:ctx=>GameplayDraw.prepare(ctx)},
    items:{prepare(ctx) {
      return ItemDraw.layer(renderers.surface.prepare(ctx),ctx.data,ctx.px,ctx.round??-1,true,ctx.world);
    }},
    final:{prepare(ctx) {
      return ItemDraw.layer(renderers.surface.prepare(ctx),ctx.data,ctx.px,-1,false);
    }},
    surface:{prepare(ctx) {
      // Draw the same physical objects on the biome-coloured ground.
      // Labels and administrative outlines belong to the ownership views.
      return {enterRoom(id){enter(id);return true;},...renderers.objects.prepare(ctx),...entranceActions(ctx.world,ctx.data,ctx.markers),regionTriangles:ctx.data.regionTriangles,
        subTriangles:ctx.data.subTriangles,legend:{...biomeLegend,...worldObjectPalette}};
    }},
    connectivity:{variants:TravelMap.views,prepare({world,data,px,variant}) {
      const sites=sitesFor(world,data);
      const graph=memo(graphs,data.graph,()=>TravelMap.prepare(data.graph,px));
      const view=TravelMap.views[data.variant || variant];
      return {legend:view.legend,summary:view.summary(graph),
        areas:graph.cells,areaColors:TravelMap.palette(graph,view),
        inspect:(x,y)=>TravelMap.inspect(graph,sites,view,x,y),hint:'tap an area or crossing to inspect it',
        draw:g=>TravelMap.draw(g,graph,view,px,sites)};
    }}
  };

  // Request the selected output once. Its program resolves all missing
  // dependencies, including private planning passes with no view.
  function receive(updates) {
    const changed=previews.apply(updates);
    for (const [key,output] of layerCache) if (changed.has(output.id)) layerCache.delete(key);
  }
  const pending=new Map();
  async function request(target,inspectStep=false,focus,event) {
    if (!builder) {
      if (inspectStep) return localBuilder.subgraph(target,focus,event);
      receive(localBuilder.resume(target).previews);
      return;
    }
    const request=JSON.stringify([target,inspectStep,focus,event]);
    if (!pending.has(request)) {
      let resolve,reject;
      const promise=new Promise((ok,fail)=>{resolve=ok;reject=fail;});
      pending.set(request,{promise,resolve,reject});
      builder.postMessage({request,target,inspectStep,focus,event});
    }
    return pending.get(request).promise;
  }
  function cancelRequests() {
    for (const request of pending.values()) request.resolve();
    pending.clear();
  }

  // The graph borrows the same zoomable viewer and painter as every layer.
  // Leave the previous picture hidden until the selected output is ready.
  function showResult(panel,node,event,target,world,summary) {
    const token=++revision;
    const surface=$('geoSurface'),site=$('geoSite'),stage=$('geoStage');
    const note=document.createElement('p');
    note.className='diagramNote';
    note.textContent='Loading map…';
    panel.append(note);
    async function open() {
      let options,grid;
      if (event.preview) {
        options=viewOptions(localBuilder.views.find(v=>v.id===event.preview));
      } else {
        const response=await request(target,true,node.id,event.id);
        if (token!==revision) return;
        const {renderer,data,source}=response.result;
        grid=source ? {...previews.read(source),...data} : data;
        const title=event.key.replace(/-/g,' ').replace(/^./,c=>c.toUpperCase());
        options=viewOptions({renderer,title});
      }
      const output=await paintMap(world,token,options,grid);
      if (!output || token!==revision) return;
      if (!await display(output,world,token)) {
        note.textContent='Could not display the map.';
        return;
      }
      panel.replaceChildren(surface,site);
      surface.inert=false;
      $('legend').hidden=false;
      status.textContent=output.title+' · '+output.label;
    }
    open().catch(error=>{
      if (token===revision) note.textContent='Map unavailable. '+error.message;
    });
    return ()=>{
      if (token===revision) {
        ++revision;
        painters.cancel();
        status.textContent=summary;
      }
      stage.prepend(surface,site);
      surface.inert=true;
      $('legend').hidden=true;
    };
  }

  async function render() {
    diagram.reset(detailed);
    painters.cancel();
    const token=++revision,world=map;
    const options=selectView();
    inside.hidden=true;townFocus.hidden=true;rounds.hidden=true;
    const {view,title}=options;
    $('geoSurface').inert=detailed;
    $('legend').hidden=detailed;
    if (previews.pending(view.id).length) {
      status.textContent='Generating '+title+'…';
      try { await request(view.id); }
      catch (error) {
        if (token===revision) status.textContent=title+' unavailable. '+error.message;
        return;
      }
      if (token!==revision) return;
    }
    if (detailed) {
      const summary=title+' · Seed '+world.seed;
      status.textContent=summary;
      return diagram.show(focus=>request(view.id,true,focus),
        (panel,node,event)=>showResult(panel,node,event,view.id,world,summary));
    }
    if(view.renderer==='items' && currentRoom==null) {
      showRounds(previews.read(view.id).itemPlan);
      options.round=round;
      options.key+=':'+round;
    }
    if(view.renderer==='objects') townList(previews.read(view.id).objects,world);
    const room=(view.renderer==='interiors' || currentRoom!=null) && navigation(previews.read(view.id).interiors);
    const output=room ? await paintMap(world,token,viewOptions({renderer:'interior',title:room.title}),{
      interior:room,itemPlan:previews.read(view.id).itemPlan,
      overview:view.id==='items',round:view.id==='items'?round:-1})
      : await paintMap(world,token,options);
    if (output && token===revision) return display(output,world,token);
  }

  async function paintMap(world,token,{view,renderer,variant,title,key,round},grid) {
    if (!grid) {
      if (layerCache.has(key)) return layerCache.get(key);
      grid=previews.read(view.id);
    }
    const detailedObjects=['objects','final','interiors','items'].includes(view.renderer);
    const detailPx=Math.floor(Math.sqrt(15500000/(world.width*world.height)));
    const px=Math.max(1,Math.min(detailedObjects?Math.max(8,Math.min(24,detailPx)):8,Math.floor(8000/world.width),Math.floor(6000/world.height)));
    const shelves=grid.shapes && memo(shelvesByShape,grid.shapes,()=>TD.indexAtlasShelves(grid.shapes,grid));
    const relief=shelves ? reliefPalette(shelves.material) : [];
    let frame=renderer.prepare({world,data:grid,px,variant,relief,round});
    if (frame.image) {
      const m=frame.image,canvas=document.createElement('canvas');
      const scale=Math.min(24,Math.floor(6000/Math.max(m.w,m.h)));
      canvas.width=m.w*scale;canvas.height=m.h*scale;
      InteriorDraw.draw(canvas.getContext('2d'),m,scale);
      if (grid.itemPlan) {
        frame=ItemDraw.layer(frame,grid,scale,grid.round,grid.overview,world,m);
        frame.draw(canvas.getContext('2d'));
      }
      const label=m.title+' · '+m.w+' × '+m.h+' · '+m.rooms.length+(m.rooms.length===1?' room':' rooms')+(m.scale?' · '+m.scale+'× travel':'');
      return encode(canvas,token,frame,{title,label,width:m.w,height:m.h});
    }
    const {flatColours,regionTriangles,subTriangles,items=[],areaColors}=frame;
    const label=[world.width.toLocaleString()+' × '+world.height.toLocaleString(),frame.summary].filter(Boolean).join(' · ');
    status.textContent = 'Rendering…';
    await nextFrame();
    if (token !== revision) return;
    const w = world.width * px,
      h = world.height * px,
      canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const g = canvas.getContext('2d', { alpha: false, willReadFrequently: true });
    const {pitch,cols,rows,surface,depthCorners,temperature,dampness}=grid;
    const territories=!!regionTriangles;
    const unit = pitch * px;
    // Where a channel opens into the sea, let both water palettes
    // meet in the shallows. Coverage still comes from the exact tile masks.
    const estuary=new Float32Array(flatColours ? 0 : surface.length);
    if (!flatColours) for (const {from,seaCell,flow} of shelves.rivers.mouths) {
      const x=(from%cols+seaCell%cols)/2;
      const y=(Math.floor(from/cols)+Math.floor(seaCell/cols))/2;
      const span=1.5+0.7*Math.sqrt(flow)/pitch;
      for(let v=Math.max(0,Math.floor(y-span-1));v<=Math.min(rows-1,y+span+1);v++) {
        for(let u=Math.max(0,Math.floor(x-span-1));u<=Math.min(cols-1,x+span+1);u++) {
          const i=v*cols+u;
          const weight=Math.min(1,1-(Math.hypot(u-x,v-y)-0.6)/span);
          if (weight>estuary[i]) estuary[i]=weight;
        }
      }
    }
    // A compact palette per biome, elevation and face. Neighbouring localities
    // also get a small colour difference, including when both are the same biome.
    const kinds = territories ? Object.keys(earth) : [null];
    const biomeIndex = Int16Array.from(territories ? grid.regions : [],r=>kinds.indexOf(r.kind));
    function depthPalette(lake) {
      const colours=[];
      for (let d=0;d<256;d++) {
        // Until bathymetry runs, show just the water mask.
        const rgb=depthCorners ? waterColour(d,lake) : lake ? [74,140,146] : [21,48,64];
        colours.push(pack(...rgb),pack(...rgb.map((v,k)=>v+[9,17,18][k])));
      }
      return colours;
    }
    const rgbValue = (hex) => pack(...[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)));
    const walls = DRAW.wallColors.map(rgbValue),
      waterfall = rgbValue(DRAW.fallColor);
    const freshwater = Array.from({ length: 21 }, (_, n) => {
      const d = Math.min(1, Math.sqrt(n / 20));
      return pack(73 - 42 * d, 157 - 48 * d, 187 - 39 * d);
    });
    const shallows=palette=>Array.from({length:33},(_,n)=>palette.map(rgb=>{
      const t=n/32;
      const mix=(v,w)=>v+(w-v)*t*t*(3-2*t);
      return pack(mix(rgb&255,66),mix((rgb>>>8)&255,125),mix((rgb>>>16)&255,129));
    }));
    const seaShades=shallows(depthPalette(false)), lakeShades=shallows(depthPalette(true)), riverShades=shallows(freshwater);
    const border = pack(44, 55, 53),
      innerBorder = pack(76, 84, 75);
    const palette = kinds.map((kind) =>
      relief.map((base) => {
        const mix = territories ? 0.65 : 0;
        const color=earth[kind] || base;
        const tint = base.map((v, k) => v * (1 - mix) + color[k] * mix);
        return Array.from({ length: 88 }, (_, j) => pack(...tint.map((v) => Math.max(0, Math.min(255, v + j - 52)))));
      })
    );
    g.font = '500 14px Georgia, serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    const metrics = new Map();
    const labels = items.map(item => {
      const name=frame.name(item);
      if (!metrics.has(name)) metrics.set(name, g.measureText(name));
      const m = metrics.get(name);
      return {
        name, wet: item.kind === 'lake' || item.kind === 'lake water' || item.kind === 'waterway',
        halfWidth: Math.ceil(Math.max(m.width / 2, m.actualBoundingBoxLeft, m.actualBoundingBoxRight) + 2),
        halfHeight: Math.ceil(Math.max(m.actualBoundingBoxAscent, m.actualBoundingBoxDescent) + 2)
      };
    });
    if (labels.length) labelCentres(labels, subTriangles || regionTriangles, cols, unit);
    const overlap = labels.reduce((n,label)=>Math.max(n,2*label.halfHeight),0);
    const settings={w,h,unit,px,cols,rows,pitch,areaColors,seed:world.seed,maxTier:TD.MAXT,
      walls,waterfall,seaShades,lakeShades,riverShades,border,innerBorder,palette,biomeIndex,colours:Object.values(earth)};
    function makeBand(first,last,copy) {
      const readFrom=Math.max(0,first-overlap);
      const tile0=Math.max(0,Math.floor((readFrom-1)/px));
      const tileCount=Math.ceil(last/px)-tile0;
      const row0=Math.max(0,Math.floor((readFrom-1)/unit)-1);
      const row1=Math.min(rows,Math.ceil(last/unit)+1);
      // Transfer only this band's input rows, including interpolation
      // neighbours. Do not copy entire world arrays into every worker.
      const transfer=[];
      function slice(field,stride=cols,from=row0,to=row1) {
        if (!field || !copy) return field;
        const part=field.slice(from*stride,to*stride);
        transfer.push(part.buffer);
        return part;
      }
      // Grain varies from -4.5 to 4.5, bounding the pigment kernel.
      const radius=blendRadius(4.5,pitch);
      const from=Math.max(0,row0-radius);
      const job={first,last,readFrom,row0,tile0,
        areas:frame.areas && slice(frame.areas,world.width,tile0,tile0+tileCount),
        owner:territories && slice(grid.owner,cols,from,row1+radius),ownerOffset:(row0-from)*cols,
        faces:flatColours ? [] : Array.from({length:tileCount},(_,i)=>shelves.facesAtY(tile0+i)),
        falls:flatColours ? [] : Array.from({length:tileCount},(_,i)=>shelves.fallsAtY(tile0+i)),
        material:!flatColours && slice(shelves.material,4*cols), riverTiles:!flatColours && slice(shelves.riverTiles,cols*pitch*pitch),
        lakeBits:!flatColours && slice(shelves.lakeBits),channelShade:!flatColours && slice(shelves.channelShade),depthCorners:slice(depthCorners,cols+1,row0,row1+1),
        surface:!flatColours && slice(surface),temperature:!flatColours && slice(temperature),dampness:!flatColours && slice(dampness),
        flatColours:slice(flatColours,4*cols),estuary:!flatColours && slice(estuary),
        regionTriangles:territories && slice(regionTriangles,4*cols),
        subTriangles:slice(subTriangles,4*cols)};
      return {job,transfer};
    }
    let painted=0;
    function put({y,pixels}) {
      const strip=new ImageData(pixels,w);
      g.putImageData(strip,0,y);
      painted+=strip.height;
      status.textContent='Rendering '+Math.round(100*painted/h)+'%';
    }
    // Limit setup and memory costs on smaller exports.
    const limit=w*h<1000000 ? 0 : w*h<3000000 ? 3 : 5;
    const workers=parallel ? Math.min(limit,navigator.hardwareConcurrency || 2) : 0;
    let complete=false;
    if (workers>1) {
      try {
        complete=await painters.paint(workers,settings,labels,makeBand,put);
      } catch {
        parallel=false;
        painted=0;
        for (const label of labels) label.distance=Infinity;
      }
    }
    if (token!==revision) return;
    if (!complete) {
      const job={...settings,labels,...makeBand(0,h,false).job};
      for (const strip of rasterBand(job,TD.fbm,TD.waterBlocks)) {
        put(strip);
        if (strip.y%256===0) await nextFrame();
        if (token!==revision) return;
      }
    }
    // Draw the same mitred faces and facing colours as the terrain tiles.
    if (!flatColours && px >= 3) {
      // The tile painter puts strata on a south face only where the north
      // and south triangles of that tile are both wall.
      for (const face of shelves.faces) {
        if (face.f < 1 || face.f > 3) continue;
        for (let y = Math.floor(face.y0); y < face.y1; y++) {
          const hits = [],
            line = y + 0.8;
          for (let k = 0; k < 4; k++) {
            const a = face.poly[k],
              b = face.poly[(k + 1) % 4];
            if (a[1] > line !== b[1] > line) hits.push(a[0] + ((line - a[1]) * (b[0] - a[0])) / (b[1] - a[1]));
          }
          if (hits.length !== 2) continue;
          for (let x = Math.ceil(Math.min(...hits) - 0.5); x + 0.5 < Math.max(...hits); x++)
            if (shelves.wallAt(x + 0.5, y + 0.2)) DRAW.wallStrata(g, x, y, px);
        }
      }
    }
    g.strokeStyle = 'rgba(65,59,39,0.58)';
    g.lineWidth = Math.max(0.5, px / 6);
    for (let i = 0; !flatColours && i < shelves.faces.length; i++) {
      if (i % 256 === 0) g.beginPath();
      const p = shelves.faces[i].poly;
      g.moveTo(p[2][0] * px, p[2][1] * px);
      g.lineTo(p[3][0] * px, p[3][1] * px);
      if (i % 256 === 255 || i === shelves.faces.length - 1) g.stroke();
    }
    // Keep strata and the crest outline off the open lip of a spillway.
    g.fillStyle = DRAW.fallColor;
    if (!flatColours) for (const {drop} of shelves.crossings) {
      const ys = drop.map(p => p[1]*px);
      for (let y = Math.floor(Math.min(...ys)); y < Math.max(...ys); y++) paintSpan(drop,y,null,0,px,w,g);
    }
    g.lineJoin = 'round';
    g.lineWidth = 3;
    g.strokeStyle = '#283831';
    g.fillStyle = '#f3edda';
    for (const label of labels) {
      if (!Number.isFinite(label.distance)) continue;
      g.strokeText(label.name, label.x, label.y);
      g.fillText(label.name, label.x, label.y);
    }
    frame.draw?.(g);
    const output=await encode(canvas,token,frame,{id:view.id,title,label});
    if (output && view.id) {
      if (view.id==='items') for(const [k,v] of layerCache) if(v.id==='items') layerCache.delete(k);
      layerCache.set(key,output);
    }
    return output;
  }

  async function encode(canvas,token,frame,output) {
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    canvas.width = canvas.height = 1;
    if (token !== revision) return;
    if (!blob) {
      status.textContent = output.label + ' · PNG encoding failed';
      return;
    }
    return {...output,blob,legend:frame.legend,inspect:frame.inspect,activate:frame.activate,hint:frame.hint};
  }

  async function display({id,blob,title,label,legend,inspect:identify,activate:use,hint,width,height},world,token) {
    // Keep the displayed PNG alive through encoding and decoding. A later
    // build or layer selection may supersede this one during either step.
    const next = new Image();
    const url = URL.createObjectURL(blob);
    next.src = url;
    try {
      await next.decode();
    } catch {
      URL.revokeObjectURL(url);
      if (token === revision) {
        status.textContent = 'Could not display the new map.';
      }
      return;
    }
    if (token !== revision) {
      URL.revokeObjectURL(url);
      return;
    }
    width??=world.width;height??=world.height;
    inspect=identify && ((u,v,r=0)=>identify(u*width,v*height,r*width));
    activate=use && ((u,v,r=0)=>use(u*width,v*height,r*width));
    picture.dataset.coordinates=[width,height,id?'world':title].join('/');
    picture.dataset.arrival=id && returnPoint ? [(returnPoint[0]+.5)/width,(returnPoint[1]+.5)/height].join(',') : '';
    returnPoint=undefined;
    picture.title=hint ? 'Open full screen and '+hint : 'Open full screen';
    const previous = imageURL;
    imageURL = url;
    picture.alt = title + ' map, ' + width + ' by ' + height + ' tiles, seed ' + world.seed;
    picture.src = imageURL;
    picture.hidden = false;
    showLegend(legend);
    status.textContent = label;
    if (previous) URL.revokeObjectURL(previous);
    return true;
  }

  function build() {
    const dimension = (input, base) => {
      const n = Math.min(base * 50, Math.max(1, Math.trunc(input.valueAsNumber || base)));
      input.value = n;
      return n;
    };
    const w = dimension($('mapWidth'), TD.W),
      h = dimension($('mapHeight'), TD.H);
    const seed = Math.max(1, Math.trunc($('seed').valueAsNumber || 1));
    $('seed').value = seed;
    const sizes = terrainOptions();
    for (const id of ['regionSize','subregionSize']) {
      const field = $(id);
      sizes[id] = field.valueAsNumber > 0 ? field.valueAsNumber : 1;
      field.value = sizes[id];
    }
    syncScale();
    saveSettings();
    ++revision;
    diagram.reset(detailed);
    painters.cancel();
    if (busy || pending.size) {
      cancelRequests();
      builder?.terminate();
      builder=null;
    }
    const target=selectView().view.id;
    busy=true;
    currentRoom=roomList=returnPoint=activate=undefined;round=-1;
    inside.hidden=true;townFocus.hidden=true;rounds.hidden=true;
    map=null;
    inspect=null;
    status.textContent='Generating '+w.toLocaleString()+' × '+h.toLocaleString()+'…';
    function ready(updates) {
      receive(updates);
      map={seed,width:w,height:h};
      busy=false;
      render();
    }
    function local() {
      ready(localBuilder.to(target,seed,w,h,sizes).previews);
    }
    if (!useWorker) { local(); return; }
    if (!builder) {
      const source = `
        const buildWorld = WorldObjects.createBuilder();
        onmessage = ({data:{seed,w,h,sizes,target,request,inspectStep,focus,event}}) => {
          if (request) {
            try {
              if (inspectStep) postMessage({request,diagram:buildWorld.subgraph(target,focus,event)});
              else postMessage({request,updates:buildWorld.resume(target).previews});
            }
            catch (error) { postMessage({request,error:error.message}); }
          } else {
            postMessage({updates:buildWorld.to(target,seed,w,h,sizes).previews});
          }
        };`;
      const url = URL.createObjectURL(new Blob([$('generator').textContent,'\n',$('objects').textContent,source],{type:'text/javascript'}));
      try {
        builder = new Worker(url);
      } catch {
        useWorker = false;
        local();
        return;
      } finally { URL.revokeObjectURL(url); }
    }
    const worker = builder;
    worker.onmessage = ({data}) => {
      if (worker !== builder) return;
      if (!data.request) { ready(data.updates); return; }
      const job=pending.get(data.request);
      if (!job) return;
      pending.delete(data.request);
      if (data.error) job.reject(new Error(data.error));
      else {
        if (data.updates) receive(data.updates);
        job.resolve(data.diagram);
      }
    };
    worker.onerror = worker.onmessageerror = () => {
      if (worker !== builder) return;
      worker.terminate();
      builder = null;
      useWorker = false;
      cancelRequests();
      local();
    };
    worker.postMessage({seed,w,h,sizes,target});
  }
  function applyScale(factor) {
    $('mapWidth').value = TD.W * factor;
    $('mapHeight').value = TD.H * factor;
  }
  function syncScale() {
    const n = $('mapWidth').valueAsNumber / TD.W;
    $('geoScale').value = Number.isInteger(n) && n >= 1 && n <= 50 && n === $('mapHeight').valueAsNumber / TD.H ? n : '';
  }
  const params = new URLSearchParams(location.search);
  {
    const saved = preferences;
    $('regionGrammar').checked = saved.regionGrammar===true;
    $('regionGrammar').onchange = saveSettings;
    for (const id of fields) if (Number.isFinite(saved[id]) && saved[id] > 0) $(id).value = saved[id];
    saved.straightness ??= saved.hexagonality;
    for (const id of sliders) if (Number.isFinite(saved[id])) $(id).value = saved[id];
    mode=Number.isInteger(saved.mode) ? legacy[saved.mode] : saved.mode;
    if (Number.isInteger(saved.travelView)) variants.connectivity=Object.keys(TravelMap.views)[saved.travelView];
    Object.assign(variants,saved.variants);
  }
  if (params.has('regionGrammar')) $('regionGrammar').checked=['1','true'].includes(params.get('regionGrammar'));
  if (params.has('layer')) mode=params.get('layer');
  for (const [id,renderer] of Object.entries(renderers)) {
    if (!renderer.variants || !params.has(id)) continue;
    const value=Object.keys(renderer.variants).find(key=>key.toLowerCase()===params.get(id).toLowerCase());
    if (value) {mode=id;variants[id]=value;}
  }
  if (params.has('scale')) applyScale(Math.max(1, Math.min(50, parseInt(params.get('scale'), 10) || 1)));
  for (const [id, param] of [
    ['mapWidth', 'width'],
    ['mapHeight', 'height'],
    ['seed', 'seed'], ['regionSize','regionSize'], ['subregionSize','subregionSize']
  ])
    if (params.has(param)) $(id).value = params.get(param);
  for (const id of sliders) {
    if (params.has(id)) $(id).value = params.get(id);
    const update = () => { $(id+'Value').value = percentage(id)?$(id).value+'%':(controls[id] || townControls[id] || itemControls[id] || interiorControls[id] || WorldObjects.settings[id]) ? factor($(id).valueAsNumber) : $(id).value; };
    update();
    $(id).oninput = () => { update(); saveSettings(); };
  }
  $('mapWidth').oninput = $('mapHeight').oninput = syncScale;
  $('geoScale').oninput = (e) => {
    if (Number.isFinite(e.target.valueAsNumber)) applyScale(Math.max(1, Math.min(50, Math.trunc(e.target.valueAsNumber))));
  };
  for (const key of ['regionSize','subregionSize']) $(key+'Slider').value=$(key).value;
  for (const id of [...fields, 'geoScale']) $(id).addEventListener('input', saveSettings);
  for (const id of [...fields, 'geoScale'])
    $(id).onkeydown = (e) => {
      if (e.key === 'Enter') build();
    };
  $('go').onclick = build;
  $('next').onclick = () => {
    $('seed').value = Number($('seed').value) + 1;
    build();
  };
  build();
}

if (typeof module !== 'undefined') module.exports = { atlasLabelLayout, borderTriangle, blendRadius, bandShading };
