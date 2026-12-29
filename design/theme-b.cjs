// SPDX-License-Identifier: GPL-3.0-only
// Original 22 s cue for wdrop. Stereo PCM, no samples.
const hz=48000,N=22*hz, tau=2*Math.PI, fs=require('node:fs');
const l=new Float32Array(N),r=new Float32Array(N);
const pitch=n=>440*Math.pow(2,(n-69)/12);
function play(start,note,amp,len,pan=0,style='bell'){
  const a=Math.floor(start*hz), p=tau*pitch(note);
  for(let i=a;i<Math.min(a+len*hz,N);i++){
    let t=(i-a)/hz,u=t/len,q=p*t,val;
    if(style==='bell'){
      val=Math.exp(-5*u)*(1-Math.exp(-550*t))*
      (Math.sin(q+.52*Math.sin(q*2.001)*Math.exp(-12*t))+.19*Math.sin(q*2.004)+.057*Math.sin(3.003*q));
    }else if(style==='pad'){
      val=Math.pow(Math.sin(Math.PI*u),1.4)*(.55*Math.sin(q)+.26*Math.sin(q*.997)+.15*Math.sin(2.001*q));
    }else if(style==='kick'){
      val=Math.exp(-6*u)*(1-Math.exp(-340*t))*Math.sin(q+6*(1-Math.exp(-42*t)));
    }else{
      val=Math.sin(Math.PI*u)**2*Math.sin(q*(.58+.5*u))*(.6+.3*Math.sin(q*2.5123));
    }
    l[i]+=amp*val*(1-pan);r[i]+=amp*val*(1+pan);
  }
}
for(const [s,notes] of [[0,[38,50,57,61,64]],[3.46,[35,54,57,62,66]],[7.34,[31,50,55,59,66]],[11.56,[33,52,57,62,64]],[15.36,[35,54,57,62,66]],[19,[38,50,54,57,64]]]){
  notes.forEach((n,i)=>play(s,n,i?.073:.17,4.12,(i-2)*.11,'pad'));
}
for (const [s,n] of [[.13,74],[.63,78],[1.34,81],[1.66,73],[2.56,69],[3.86,78],[4.86,74],[5.36,73],[6.55,69],[7.55,71],[8.26,79],[8.38,83],[8.5,86],[9.5,78],[10.24,74],[11.32,76],[12.45,69],[12.94,81],[13.9,73],[14.46,76],[15.14,78],[16.24,81],[16.44,78],[16.65,74],[17.14,73],[18.40,69],[19.43,74],[19.68,81],[20.08,86]]){
  play(s,n,.147,1.76,Math.sin(n)*.18);play(s+.265,n,.026,1.6,.38);
}
for(let i=0;i<32;i++){
 const t=3.86+i/2;
 play(t,[35,31,33,35][i>>3]+(i%4===3?12:0),.12,.52,0,'kick');
 if(i%2===0)play(t+.263,88,.017,.079,-.29,'bell')
}
for(const t of [1.34,3.86,8.26,12.94,16.24,19.43])play(t-.3,76,.029,.5,.25,'lift');
const b=Buffer.alloc(N*4+44);b.write('RIFF');b.writeUInt32LE(b.length-8,4);b.write('WAVEfmt ',8);
b.writeUInt32LE(16,16);b.writeUInt16LE(1,20);b.writeUInt16LE(2,22);b.writeUInt32LE(hz,24);b.writeUInt32LE(4*hz,28);
b.writeUInt16LE(4,32);b.writeUInt16LE(16,34);b.write('data',36);b.writeUInt32LE(4*N,40);
for(let i=0;i<N;i++){
 const env=Math.min(1,(N-i)/42000);b.writeInt16LE(Math.tanh(l[i]*2.0)*30000*env,44+4*i);
 b.writeInt16LE(Math.tanh(r[i]*2.0)*30000*env,46+4*i);
}
fs.writeFileSync('theme-b.wav',b);
