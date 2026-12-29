// SPDX-License-Identifier: GPL-3.0-only
// Offline motion design. Input is wdrop's isolated --preview --capture output.
const {createCanvas,Path2D,loadImage}=require('@napi-rs/canvas');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs'), path=require('node:path');
const [lang='en',root='.',out='.',mode='proof']=process.argv.slice(2), zh=lang==='zh';
const FPS=60,DURATION=22,W=1920,H=1080;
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
 const cue=JSON.parse(fs.readFileSync(path.resolve(root,'motion.json'),'utf8'));
 const back=[bg[0],bg[2]];
 const langTitle=(cn,en)=>zh?cn:en;
 function heading(title,light=false,y=134){
   txt(title,960,y,77,light?ink:white,580,'center',-.035,1580)
 }
 function point(x,y,r,lit){
   light(x,y,r*5,r*5,lit?'#0064c866':'#37cfff8d');
   g.fillStyle=lit?blue:'#a0ecff';g.beginPath();g.arc(x,y,r,0,2*pi);g.fill()
 }
 function dim(x,y,r,col){
   g.fillStyle=col;g.beginPath();g.arc(x,y,r,0,pi*2);g.fill()
 }
 function device(x,y,phone){
   const w=phone?232:458,h=phone?455:300;
   g.save();g.translate(x,y);g.lineWidth=5;g.strokeStyle='#8bc4ea';g.fillStyle='#071528';
   rounded(-w/2,-h/2,w,h,phone?50:21);g.fill();g.stroke();
   if(phone){rounded(-42,-h/2+19,84,19,12);g.fillStyle='#5381a1';g.fill()}
   else{rounded(-w/2-38,h/2+13,w+76,10,5);g.fillStyle='#a1ccec';g.fill()}
   g.restore()
 }
 function frame(t){
  const f=Math.min(1319,Math.round(t*FPS)), [x,y,u,gap,replaced,...seq]=cue.frames[f];
  const paper=smooth((t-7.1)/.65)*(1-smooth((t-11.73)/.55));
  g.globalAlpha=1;g.drawImage(back[0],0,0);
  if(paper>0)sub(paper,0,()=>g.drawImage(back[1],0,0));
  if(t<3.48){
    const k=1-smooth((t-2.55)/.83);
    sub(k,0,()=>{
      const raised=35*(1-outQ(t/.7));
      device(410,526+raised,true);device(1505,526+raised,false);
      for(let j=0;j<40;j++){
       const tx=608+17.5*j;
       const h=4+seq[j]*(10+67*(.55+.45*Math.sin(j*.37+t*4))*Math.sin(pi*j/40)**.52*(.3+.7*(.5+.5*Math.sin(j*2.13+t*5))));
       rounded(tx,526-h,6,2*h,3);g.fillStyle=tx<x||replaced?ice:'#6e8baa';g.fill()
      }
      sub(1-replaced,0,()=>txt('iPhone',960,218,91,white,580,'center'));
      if(replaced){
        const part=outQ((t-1.64)/.42);
        sub(part,25*(1-part),()=>txt('Windows',960,218,91,white,580,'center'))
      }
      const w=gap;rounded(960-w*.5,249,w,4,2);g.fillStyle=ice;g.fill();
      const a=smooth((t-1.29)/.35);
      sub(a,0,()=>{for(let j=0;j<3;j++)ring(1505,526,39+j*30+8*Math.sin(t*6+j),2,'#78cfff8f')});
      sub(1-a,0,()=>mark(sleep,410,526,145));
      txt(zh?'让声音，换个地方。':'Let the sound travel.',960,904,65,white,500,'center',-.029);
    });
  }
  if(t>3.14&&t<7.46){
    const a=outQ((t-3.14)/.82),v=fade(t,3.15,7.46,.53);
    sub(v,0,()=>{
      heading(langTitle('在电脑上，接着听。','Keep listening on your PC.'));
      const w=1050-(1-a)*460;
      const exit=smooth((t-6.55)/.92);
      light(960,770,825,222,'#258fff36');
      card(player,960,540+(1-a)*80-64*exit,w-120*exit);
      txt(zh?'隔空播放   /   音频与屏幕镜像':'AirPlay   /   Audio and screen mirroring',960,978,38,ice,500,'center',-.01)
    });
  }
  if(t>7.35&&t<12.1){
    const a=outQ((t-7.35)/.95);
    sub(fade(t,7.35,12.1,.57),0,()=>{
      heading(langTitle('照片，隔空传到电脑。','A photo lands on your PC.'),true,119);
      light(960,890,630,148,'#3d6bac55');
      card(t<8.26?drop:files,960,546+(1-a)*100,735-(1-a)*218);
      if(t>=8.26&&t<9.16){
        const p=outQ((t-8.26)/.9);
        sub(1-p,0,()=>{rounded(628-p*12,438-p*12,664+p*24,110+p*24,23);g.strokeStyle=ice;g.lineWidth=6;g.stroke()})
      }
      txt(zh?'隔空投送   /   需要 NekoDrop 和兼容的无线网卡':'AirDrop   /   Requires NekoDrop and compatible Wi-Fi',960,996,37,blue,500,'center',-.01)
    });
  }
  if(t>11.93&&t<16){
    const a=outQ((t-11.93)/.96),v=fade(t,11.93,16,.58);
    sub(v,0,()=>{
      heading(langTitle('复制一句话。','Copy a line.'),false,119);
      card(clip,960,540,735*a);
      if(t>=12.94&&t<15.28){
        const h=outQ((t-12.94)/.53);
        rounded(625,478,669*h,110,21);g.fillStyle='#5fd3ff26';g.fill();
        sub(smooth((t-12.94)/.2),0,()=>{
          rounded(1217,499,65,65,32);g.fillStyle='#8ae6ff';g.fill();
          g.strokeStyle=ink;g.lineWidth=5;g.lineCap='round';g.beginPath();g.moveTo(1233,531);g.lineTo(1245,542);g.lineTo(1268,519);g.stroke()
        })
      }
      txt(zh?'共享剪贴板   /   通过 Mac、CrossPaste 和接力中转':'Clipboard   /   Via a Mac with CrossPaste and Handoff',960,996,38,ice,500,'center',-.01);
    })
  }
  if(t>15.95&&t<19.11){
    sub(fade(t,15.95,19.11,.56),0,()=>{
      const p=outQ((t-16.24)/.72);
      txt(zh?'到另一台设备，粘贴。':'Paste it on the other device.',960,308,84,white,560,'center',-.035);
      rounded(392,427,1136,218,42);g.fillStyle='#203b56';g.fill();
      g.save();g.beginPath();g.rect(445,452,1000*p,165);g.clip();
      txt(zh?'明天上午十点，在咖啡馆见。':'Meet me at the café tomorrow at ten.',960,560,zh?71:61,white,500,'center',-.022,922);
      g.restore();
      const a=497+p*928;
      if(t<18.4){rounded(a,492,7,87,3);g.fillStyle=ice;g.fill()}
      txt(zh?'粘贴效果示意':'Paste preview',960,780,33,'#9dbdda',500,'center',0);
    })
  }
  if(t<19.8) {
    const visible=(t>4.2&&t<6.55)||(t>8.26&&t<11.32)||(t>12.94&&t<15.14)||(t>16.22&&t<18.4);
    const rad=(14+8*Math.sin(pi*u))*(visible?0:1)*(1-fade(t,3.95,6.65,.18))*(1-fade(t,8.26,11.42,.14))*(1-fade(t,12.94,15.24,.13));
    if(rad>0){
      for(let j=12;j>0;j--){
        const [px,py]=cue.frames[Math.max(0,f-j)];
        if(Math.hypot(px-x,py-y)<440)dim(px,py,rad*(1-j*.072),paper>.6?'#036ab424':'#83dcff32');
      }
      point(x,y,rad*(t>=19.43?.02+.98*(1-smooth((t-19.43)/.32)):1),paper>.6);
    }
  }
  if(t>=19.12){
    const a=outQ((t-19.12)/.65);
    sub(a,0,()=>{
      g.translate(...cue.offset);mark(cat,960,367,235*a);
      sub(smooth((t-19.26)/.48),28*(1-a),()=>txt('wdrop',960,625,162,white,650,'center',-.055,1000,'"Segoe UI"'));
      sub(smooth((t-19.5)/.63),0,()=>txt(zh?'连接 Windows，像连接 Mac 一样。':'Connect to Windows like a Mac.',960,754,56,ice,500,'center',-.02))
    });
  }
 }
 if(mode==='proof'){
   const proof=createCanvas(1440,810),p=proof.getContext('2d');
   [.96,2.2,5.4,8.23,10.3,14.35,16.7,17.8,20.85].forEach((t,i)=>{
     frame(t);p.drawImage(c,(i%3)*480,270*Math.floor(i/3),480,270)
   });
   fs.writeFileSync(path.resolve(out,lang+'-cineproof.png'),proof.toBuffer('image/png'));return
 }
 const job=spawn('ffmpeg',['-hide_banner','-loglevel','error','-n','-f','rawvideo','-pixel_format','rgba','-video_size',W+'x'+H,'-framerate',''+FPS,'-i','pipe:0','-i',path.resolve(root,'theme-b.wav'),'-c:v','libx264','-pix_fmt','yuv420p','-preset','veryfast','-threads','6','-crf','16','-vf','scale=out_color_matrix=bt709:out_range=tv,format=yuv420p','-color_primaries','bt709','-color_trc','bt709','-colorspace','bt709','-c:a','aac','-b:a','192k','-movflags','+faststart',path.resolve(out,'wdrop-cinetic-'+lang+'.mp4')],{stdio:['pipe','ignore','inherit'],windowsHide:true});
 const exit=once(job,'exit');
 for(let f=0;f<DURATION*FPS;f++){
   frame(f/FPS);
   if(!job.stdin.write(c.data()))await once(job.stdin,'drain');
 }
 job.stdin.end();if((await exit)[0]!==0)throw Error('encode failed');
}
render().catch(e=>{console.error(e);process.exitCode=1});
