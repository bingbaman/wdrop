// SPDX-License-Identifier: GPL-3.0-only
// Render the README artwork. See design/README.md.
const {createCanvas, Path2D, loadImage} = require('@napi-rs/canvas');
const fontkit = require('fontkit');
const fs = require('node:fs');
const path = require('node:path');
const output = path.resolve(process.argv[2]||'art');
fs.mkdirSync(output,{recursive:true});
const fonts = ['normal','italic'].map(style => fontkit.openSync(path.join(
  path.dirname(require.resolve('@fontsource-variable/fraunces')), 'files',
  'fraunces-latin-full-'+style+'.woff2')));
const cream='#eef9ff', pink='#80dbff';
const canvas = createCanvas(2400,1200), g=canvas.getContext('2d');
g.scale(2,2);
function save(name){ fs.writeFileSync(path.join(output,name+'.png'),canvas.toBuffer('image/png')); }
function rect(x,y,w,h,r,fill){
  g.beginPath();g.roundRect(x,y,w,h,r);g.fillStyle=fill;g.fill();
}
function haze(x,y,w,h,color) {
  g.save();g.translate(x,y);g.scale(w,h);
  const grd=g.createRadialGradient(0,0,0,0,0,1);
  grd.addColorStop(0,color);grd.addColorStop(1,color.slice(0,7)+'00');
  g.fillStyle=grd;g.fillRect(-1,-1,2,2);g.restore();
}
function ink(text,x,y,px,italic=false,weight=500,tracking=-.048,align='center',color=cream){
  const face=fonts[+italic].getVariation({wght:weight,opsz:144,SOFT:18,WONK:1});
  const run=face.layout(text), step=tracking*face.unitsPerEm, k=px/face.unitsPerEm;
  const space=.07*face.unitsPerEm;
  const w=(run.advanceWidth+text.split(' ').slice(1).length*space+step*(run.glyphs.length-1))*k;
  g.save();g.translate(align==='center'?x-w*.5:x,y);g.scale(k,-k);g.fillStyle=color;
  run.glyphs.forEach((glyph,i)=>{
    const p=run.positions[i];
    g.save();g.translate(p.xOffset,p.yOffset);
    if(glyph.path.commands.length) g.fill(new Path2D(glyph.path.toSVG()));
    g.restore();g.translate(p.xAdvance+step+(glyph.codePoints[0]===32?space:0),0);
  });
  g.restore();return w;
}
function cat(x,y,r,c,angle=0){
  g.save();g.translate(x,y);g.rotate(angle);g.scale(r/48,r/48);g.translate(-24,-24);
  g.fillStyle=c;g.fill(new Path2D('M4 26 6 7Q6 3 10 5L19 11Q24 10 29 11L38 5Q42 3 42 7L44 26C45 37 35 43 24 43S3 37 4 26Z'));
  g.lineCap='round';g.lineWidth=3.35;g.strokeStyle='#0a1c30';
  g.stroke(new Path2D('M15 22v3m18-3v3M19 30q3 4 5 0q2 4 5 0'));g.restore();
}
function star(x,y,r,c,angle){
  g.save();g.translate(x,y);g.rotate(angle);
  g.fillStyle=c;
  for(let i=0;i<3;i++){
    g.rotate(Math.PI/3);
    g.beginPath();g.moveTo(0,-r);
    g.quadraticCurveTo(r*.22,-r,1,0);g.quadraticCurveTo(r*.23,r,0,r);
    g.quadraticCurveTo(-r*.23,r,-1,0);g.quadraticCurveTo(-r*.22,-r,0,-r);
    g.fill();
  }
  g.restore();
}
function ground(){
  g.clearRect(0,0,1200,600);
  rect(0,0,1200,600,15,'#061325');g.save();g.clip();
  haze(0,-10,560,275,'#2569a784');haze(1180,-50,520,298,'#207dbe52');
  haze(0,655,488,328,'#1d6bb361');haze(1150,650,517,292,'#3a8ca954');
  g.restore();cat(63,64,36,pink,-.09);
  ink('wdrop',88,85,54,true,480,-.025,'left');
}
ground();star(1094,111,28,'#72ceff65',.32);star(121,471,21,'#a2e7ff4f',-.23);
ink('Connect to Windows',600,285,91,false,505,-.021);
const w=ink('like a Mac.',600,389,101,true,485,-.021);
rect(600-w/2+6,406,w-15,6,1,pink);save('wdrop-banner');
