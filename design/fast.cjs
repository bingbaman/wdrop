// SPDX-License-Identifier: GPL-3.0-only
// Offline motion design. Input is wdrop's isolated --preview --capture output.
const {createCanvas,Path2D,loadImage}=require('@napi-rs/canvas');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs'), path=require('node:path');
const [lang='en',root='.',out='.',mode='proof']=process.argv.slice(2), zh=lang==='zh';
const gif=mode==='gif';
const FPS=gif?20:60,DURATION=15,W=1920,H=1080;
const c=createCanvas(W,H),g=c.getContext('2d');
const pi=Math.PI, clamp=x=>Math.max(0,Math.min(x,1));
const smooth=x=>(x=clamp(x),x*x*(3-2*x)), outQ=x=>1-(1-clamp(x))**4;
const colors=['#08182a','#101f36','#e7f6ff','#051527'];
const ice='#8adfff',white='#f5fbff',ink='#081c36',blue='#0866b4';
const textFont=zh?'"Microsoft YaHei UI"':'"Segoe UI"';
const A=lang=>[
 ['AirPlay',...(lang?['小屏幕。','大声场。','播放 iPhone 的声音，也能镜像屏幕。']:['Small screen.','Big sound.','Stream audio or mirror your iPhone.'])],
 ['AirDrop',...(lang?['手机上选。','电脑上收。','需安装 NekoDrop，搭配兼容的无线网卡。']:['Pick a file.','Drop it here.','Requires NekoDrop and compatible Wi-Fi.'])],
 [lang?'共享剪贴板':'Clipboard',...(lang?['在这边复制。','去那边粘贴。','由 Mac 中转，使用 CrossPaste 和接力。']:['Copy here.','Paste there.','Via a Mac with CrossPaste and Handoff.'])]
];
const captions=A(zh);
function txt(s,x,y,sz,col,weight=650,align='left',tracking=-.04,maxw=1720,font=textFont){
  g.save();g.font=weight+' '+sz+'px '+font;g.textAlign=align;g.letterSpacing=(sz*tracking)+'px';
  g.fillStyle=col;g.fillText(s,x,y,maxw);g.restore();
}
function sub(t,dy,fn){g.save();g.globalAlpha*=clamp(t);g.translate(0,dy);fn();g.restore();}
function light(x,y,w,h,col){
  g.save();g.translate(x,y);g.scale(w,h);
  const r=g.createRadialGradient(0,0,0,0,0,1);r.addColorStop(0,col);r.addColorStop(1,col.slice(0,7)+'00');
  g.fillStyle=r;g.fillRect(-1,-1,2,2);g.restore();
}
function ring(x,y,r,line,col){
  g.strokeStyle=col;g.lineWidth=line;g.beginPath();g.arc(x,y,r,0,2*pi);g.stroke();
}
function surface(){
  const bg=createCanvas(W,H),b=bg.getContext('2d');
  b.drawImage(c,0,0);return bg;
}
function backdrop(i){
  g.fillStyle=colors[i];g.fillRect(0,0,W,H);
  if(i===2){light(1550,100,1200,1000,'#73cbff66');light(400,220,1120,880,'#fffffffd');}
  else{light(1540,100,1130,1140,'#1c62958b');light(-40,1050,1300,1000,'#173c71ac');light(1560,1140,850,710,'#15548d63');}
  return surface();
}
function mouse(x,y,press){
  g.save();g.translate(x,y);g.scale(1-press*.14,1-press*.14);
  const arrow=new Path2D('M0 0 3 43 13 33 22 52 31 48 22 29 36 28Z');
  g.lineJoin='round';g.lineWidth=4;g.strokeStyle='#071222';g.stroke(arrow);g.fillStyle=white;g.fill(arrow);
  g.restore()
}
function rounded(x,y,w,h,r){g.beginPath();g.roundRect(x,y,w,h,r);}
function card(img,x,y,width,angle=0){
  const h=img.height/img.width*width;
  g.save();g.translate(x,y);g.rotate(angle);
  rounded(-width/2,-h/2,width,h,width*.032);g.fillStyle='#0a1829';g.fill();
  g.clip();g.drawImage(img,-width/2,-h/2,width,h);
  g.restore()
}
function mark(cat,x,y,w){g.drawImage(cat,x-w/2,y-w/2,w,w)}
function aura(t,k){
  g.save();g.globalAlpha*=k;
  for(let i=0;i<4;i++){
    const f=(t*.26+i/4)%1;
    ring(960,514,100+f*1000,1.9,'rgba(135,219,255,'+(.38*Math.sin(pi*f)*(1-f))+')')
  }g.restore();
}
function wave(t,alpha){
  g.save();g.globalAlpha*=alpha;
  for(let j=0;j<98;j++){
    const x=j*20,y=944+22*Math.sin(t*2+j/9);
    const h=7+(14+54*Math.sin(j/12+t*1.8)**2)*(.55+.45*Math.cos(j*.85-t*6));
    rounded(x,y-h,6,h*2,3);g.fillStyle='#85dfff69';g.fill()
  }g.restore()
}
async function render(){
 const png=async file=>loadImage(path.resolve(root,file+'.png'));
 const cat=await png('Awake'),sleep=await png('Doze');
 const tab=async (page,folder='final')=>png(lang+'-'+folder+'/wdrop-'+page+'-glass');
 const [play,drop,files,clip,player]=await Promise.all([tab('hover'),tab('drop'),tab('drop','files'),tab('clipboard'),tab('player')]);
 const bg=colors.map((_,i)=>backdrop(i));
 const beat=60/128;
 const pulse=b=>Math.exp(-7*(b-Math.floor(b)));
 const langTitle=(cn,en)=>zh?cn:en;
 function frame(t){
   const b=t/beat;
   const i=b<4?-1:b<12?0:b<20?1:b<28?2:3;
   const base=i===-1||i===3?0:i+1;
   g.globalAlpha=1;g.drawImage(bg[base],0,0);
   if(i<0||i===3){
     const s=i<0?b:b-28,a=outQ(s/1.2);
     aura(t,.62);
     light(960,440,940,655,'#2192ff37');
     if(i<0){
       const start=outQ(.46+s*.76);
       mark(sleep,960,485-191*start,570-347*start);
       sub(smooth((s-.07)/.59),70*(1-start),()=>txt(langTitle('连接 Windows','Connect to Windows'),960,554,zh?116:124,white,700,'center'));
       sub(smooth((s-.89)/.44),68*(1-outQ((s-.89)/.53)),()=>txt(langTitle('像连接 Mac 一样。','like a Mac.'),960,706,zh?116:130,ice,700,'center'));
       sub(smooth((s-1.63)/.5),0,()=>txt('wdrop',960,846,51,'#abcce3',600,'center',-.03,420,'"Segoe UI"'));
       if(s>=2)ring(960,294,124+outQ((s-2)/1.98)*150,3,'rgba(131,226,255,'+(.52*(1-smooth((s-2)/1.96)))+')')
     }else{
       mark(cat,960,367,273+146*(1-a));
       sub(smooth(s/.46),55*(1-a),()=>txt('wdrop',960,665,182,white,700,'center',-.052,1000,'"Segoe UI"'));
       sub(smooth((s-.45)/.52),0,()=>txt(zh?'开源  ·  Windows':'Open source for Windows',960,786,46,ice,550,'center',-.01));
       if(!gif)txt('Music   /   EDM Detection Mode   ·   Kevin MacLeod   ·   CC BY 4.0   ·   edited',960,984,27,'#a8bfd7',450,'center',.006,1480,'"Segoe UI"');
     }
     return
   }
   const q=b-4-i*8, bright=i===1,accent=bright?blue:ice,fg=bright?ink:white,muted=bright?'#275678':'#bdd4ed';
   const [tag,l1,l2,subline]=captions[i];
   const enter=outQ(q/.96),x=134;
   if(!i)wave(t,.58+.42*pulse(q));
   txt(tag,x,334,43,accent,650,'left',-.02);
   sub(1,36*(1-enter),()=>txt(l1,x,486,zh?111:113,fg,700,'left',-.049,815));
   const second=outQ((q-.84)/.58);
   sub(second,40*(1-second),()=>txt(l2,x,618,zh?111:113,accent,700,'left',-.049,815));
   sub(smooth((q-1.49)/.56),0,()=>txt(subline,x+3,736,zh?35:38,muted,500,'left',-.014,810));
   txt(zh?'界面预览':'UI PREVIEW',x,121,26,muted,600,'left',.09);
   txt('0'+(i+1)+'   /   03',x,854,26,muted,600,'left',.055,400,'Consolas');
   // Eight marks per scene. The midpoint is the contact, never a crossfade.
   for(let j=0;j<8;j++){
     const active=Math.floor(q)===j;
     rounded(x+j*31,904-(active?6:0),19,active?15:4,2);
     g.fillStyle=j<=q?accent:bright?'#9ec1df':'#47638a';g.fill()
   }
   const cx=1403+132*(1-enter),cy=540+40*(1-enter);
   const contact=outQ((q-4)/.8), k=.95+.05*enter+.03*q/8;
   const w=755*k;
   const sheet=i===0?(q<4?play:player):i===1?(q<4?drop:files):clip;
   g.save();g.translate(cx,cy);
   light(12,240,625,335,bright?'#38659248':'#020714ba');
   if(i===0 && q>=4){
     card(sheet,0,0,820-65*(1-contact));
   }else{
     card(sheet,0,0,w,.045*(1-enter));
   }
   if(i===1&&q>=4){
     for(let n=0;n<3;n++){
       const progress=q-4-n*.5;
       if(progress<0||progress>1.25)continue;
       sub(1-smooth(progress/1.25),0,()=>{
         rounded(-w*.452,w*(-.149+n*.164),.904*w,.145*w,19);
         g.fillStyle='#68cfff30';g.fill();g.strokeStyle=ice;g.lineWidth=3;g.stroke()
       })
     }
   }
   if(i!==1&&q>=2.18&&q<4.15){
      const p=smooth((q-2.18)/1.82);
      const endX=i===0?.305*w:.40*w,endY=i===0?-.195*w:-.007*w;
      sub(smooth((q-2.18)/.32)*(1-smooth((q-3.94)/.21)),0,()=>mouse(endX-224*(1-p),endY+194*(1-p)-24*Math.sin(pi*p),smooth((q-3.67)/.31)));
   }
   if(i===2&&q>=4) {
     sub(smooth((q-4)/.22)*(1-smooth((q-7.05)/.68)),0,()=>{
       rounded(-w*.454,-w*.063,w*.908,w*.165,19);g.fillStyle='#88dfff21';g.fill();
       const tx=w*.400,ty=-w*.008;
       rounded(tx-30,ty-30,60,60,30);g.fillStyle=ice;g.fill();
       g.strokeStyle=ink;g.lineWidth=5;g.lineCap='round';g.beginPath();g.moveTo(tx-14,ty);g.lineTo(tx-4,ty+10);g.lineTo(tx+15,ty-11);g.stroke();
       ring(tx,ty,30+60*contact,3,'rgba(151,224,255,'+(1-contact)+')');
     })
   }
   g.restore()
 }
 if(mode==='proof'){
   const proof=createCanvas(1440,810),p=proof.getContext('2d');
   [1.22,2.81,4.25,6.65,7.95,10.39,11.88,12.6,14.5].forEach((t,i)=>{
     frame(t);p.drawImage(c,(i%3)*480,270*Math.floor(i/3),480,270)
   });
   fs.writeFileSync(path.resolve(out,lang+'-quickproof.png'),proof.toBuffer('image/png'));return
 }
 const input=['-hide_banner','-loglevel','error','-n','-f','rawvideo','-pixel_format','rgba','-video_size',W+'x'+H,'-framerate',''+FPS,'-i','pipe:0'];
 const output=gif?[
   '-filter_complex','[0:v]scale=896:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full:max_colors=248[p];[b][p]paletteuse=dither=none:diff_mode=rectangle',
   '-loop','0',path.resolve(out,'wdrop-fast-'+lang+'.gif')
 ]:['-i',path.resolve(root,'selected.wav'),'-c:v','libx264','-pix_fmt','yuv420p','-preset','veryfast','-threads','6','-crf','16','-vf','scale=out_color_matrix=bt709:out_range=tv,setsar=1,format=yuv420p,setparams=range=limited:color_primaries=bt709:color_trc=bt709:colorspace=bt709','-color_primaries','bt709','-color_trc','bt709','-colorspace','bt709','-c:a','aac','-b:a','192k','-af','volume=-1.7dB','-metadata','comment=Music: EDM Detection Mode by Kevin MacLeod (incompetech.com), https://incompetech.com/music/royalty-free/index.html?isrc=USUAN1500026 | CC BY 4.0 https://creativecommons.org/licenses/by/4.0/ | 15-second excerpt, level and fades adjusted.','-movflags','+faststart',path.resolve(out,'wdrop-fast-'+lang+'.mp4') ];
 const job=spawn('ffmpeg',input.concat(output),{stdio:['pipe','ignore','inherit'],windowsHide:true});
 const exit=once(job,'exit');
 for(let f=0;f<DURATION*FPS;f++){
   frame(f/FPS);
   if(!job.stdin.write(c.data()))await once(job.stdin,'drain');
 }
 job.stdin.end();if((await exit)[0]!==0)throw Error('encode failed');
}
render().catch(e=>{console.error(e);process.exitCode=1});
