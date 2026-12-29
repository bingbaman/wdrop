// SPDX-License-Identifier: GPL-3.0-only
// Offline motion design. Input is wdrop's isolated --preview --capture output.
const {createCanvas,Path2D,loadImage}=require('@napi-rs/canvas');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs'), path=require('node:path');
const [lang='en',root='.',out='.',mode='proof']=process.argv.slice(2), zh=lang==='zh';
const FPS=30,DURATION=20,W=1920,H=1080;
const c=createCanvas(W,H),g=c.getContext('2d');
const pi=Math.PI, clamp=x=>Math.max(0,Math.min(x,1));
const smooth=x=>(x=clamp(x),x*x*(3-2*x)), outQ=x=>1-(1-clamp(x))**4;
const fade=(t,start,end,d=.46)=>smooth((t-start)/d)*smooth((end-t)/d);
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
 function frame(t){
  g.globalAlpha=1;g.drawImage(bg[0],0,0);
  const start=3.5, span=4.25;
  if(t<start+.23){
    const a=smooth((t-.06)/.6)*(1-smooth((t-3.03)/.55));
    aura(t,a);sub(a,0,()=>light(960,434,780,510,'#338ace4d'));
    sub(a,0,()=>{
      const u=outQ((t-.22)/1.35),y=540-266*u;
      mark(sleep,960,y,675-470*u);
      sub(smooth((t-.63)/.55),55*(1-u),()=>txt(zh?'连接 Windows':'Connect to Windows',960,554,zh?117:126,white,700,'center'));
      sub(smooth((t-.94)/.54),58*(1-outQ((t-.94)/.81)),()=>txt(zh?'像连接 Mac 一样。':'like a Mac.',960,704,zh?118:132,ice,700,'center'));
      sub(smooth((t-1.25)/.5),0,()=>txt('wdrop',960,850,50,'#abcce3',600,'center',-.03,420,'"Segoe UI"'));
    });
  }
  for(let i=0;i<3;i++){
    const q=t-start-i*span,bright=i===1,accent=bright?blue:ice;
    if(q<-.24||q>=span+.22)continue;
    const mix=smooth((q+.24)/.45);
    sub(mix,0,()=>g.drawImage(bg[i+1],0,0));
    const enter=outQ(q/.95),leave=smooth((q-span+.40)/.54);
    const vis=fade(q,-.03,span+.04,.38);
    if(i===0) wave(q+2,vis);
    const [tag,l1,l2,subline]=captions[i];
    const foreground=bright?ink:white, muted=bright?'#305f81':'#bbd4ec';
    sub(vis,0,()=>{
      const x=145;
      txt(tag,x,337,43,accent,650,'left',-.02);
      sub(smooth((q-.02)/.44),65*(1-enter)-20*leave,()=>txt(l1,x,487,zh?110:115,foreground,700,'left',-.049,822));
      sub(smooth((q-.2)/.44),65*(1-outQ((q-.19)/.72))-20*leave,()=>txt(l2,x,620,zh?110:115,accent,700,'left',-.049,822));
      sub(smooth((q-.6)/.55),17*(1-outQ((q-.55)/.6)),()=>txt(subline,x+3,735,zh?34:37,muted,500,'left',-.012,805));
      txt(zh?'界面预览':'UI PREVIEW',x,129,26,muted,600,'left',.09);
      txt('0'+(i+1)+'   /   03',x,856,26,muted,600,'left',.055,400,'Consolas');
      const w=706+30*clamp(q/span),cx=1402+258*(1-enter)-70*leave,cy=540+60*(1-enter)-20*leave;
      const pop=i===0?smooth((q-2.22)/.4):0;
      const current=i===0?play:i===1?(q<1.47?drop:files):clip;
      g.save();g.translate(cx,cy);
      const k=1-.075*leave;g.scale(k,k);
      light(30,260,680,285,bright?'#0a326a45':'#02071498');
      if(i!==0||pop<1){
        sub(1-pop,-52*pop,()=>card(current,0,0,w*(1-.11*pop),.04*(1-enter)));
      }
      if(pop>0)sub(pop,(1-pop)*100,()=>card(player,0,0,740+55*pop));
      if(i===1 && q>1.47 && q<1.98){
        sub(1-smooth((q-1.47)/.51),0,()=>{
          rounded(-w*.45,-w*.14,w*.9,w*.15,18);
          g.strokeStyle=ice;g.lineWidth=3;g.stroke()
        })
      }
      if(i===0&&q<2.4||i===2){
        const f=i===0?2.22:2.45, d=clamp((q-f+.92)/.92),s=smooth(d);
        const x=i===0?.306*w:.397*w, y=i===0?-.195*w:-.02*w;
        const m=smooth((q-f+.99)/.26)*(1-smooth((q-f-.05)/.27));
        sub(m,0,()=>mouse(x-197*(1-s),y+182*(1-s)-33*Math.sin(pi*d),Math.max(0,1-Math.abs(q-f)*9)));
        if(q>f&&q<f+.54)sub(1-(q-f)/.54,0,()=>ring(x,y,10+88*(q-f),4,ice));
      }
      g.restore();
    });
  }
  if(t>=16.05){
    const q=t-16.25,k=smooth((q+.2)/.48);
    sub(k,0,()=>{
      g.drawImage(bg[0],0,0);aura(q+2.3,.72);
      const a=outQ(q/.9);
      mark(cat,960,353+50*(1-a),280*a);
      sub(smooth((q-.13)/.57),36*(1-a),()=>txt('wdrop',960,666,185,white,700,'center',-.052,1000,'"Segoe UI"'));
      sub(smooth((q-.55)/.52),12*(1-a),()=>txt(zh?'开源  ·  Windows':'Open source for Windows',960,789,45,ice,550,'center',-.01));
    });
    sub(smooth((t-19.34)/.65),0,()=>g.drawImage(bg[0],0,0));
  }
 }
 if(mode==='proof'){
   const proof=createCanvas(1440,810),p=proof.getContext('2d');
   [0.65,2,4.8,6.55,8.85,10.7,13.3,14.35,18.45].forEach((t,i)=>{
     frame(t);p.drawImage(c,(i%3)*480,270*Math.floor(i/3),480,270)
   });
   fs.writeFileSync(path.resolve(out,lang+'-proof.png'),proof.toBuffer('image/png'));return
 }
 const job=spawn('ffmpeg',['-hide_banner','-loglevel','error','-n','-f','rawvideo','-pixel_format','rgba','-video_size',W+'x'+H,'-framerate',''+FPS,'-i','pipe:0','-i',path.resolve(root,'theme.wav'),'-c:v','libx264','-pix_fmt','yuv420p','-preset','veryfast','-crf','16','-c:a','aac','-b:a','192k','-movflags','+faststart',path.resolve(out,'wdrop-'+lang+'.mp4')],{stdio:['pipe','ignore','inherit'],windowsHide:true});
 const exit=once(job,'exit');
 for(let f=0;f<DURATION*FPS;f++){
   frame(f/FPS);
   if(!job.stdin.write(c.data()))await once(job.stdin,'drain');
 }
 job.stdin.end();if((await exit)[0]!==0)throw Error('encode failed');
}
render().catch(e=>{console.error(e);process.exitCode=1});
