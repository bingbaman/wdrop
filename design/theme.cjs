// SPDX-License-Identifier: GPL-3.0-only
// Original 20 s cue for wdrop. Stereo PCM, no samples.
const hz=48000,N=20*hz, tau=2*Math.PI, fs=require('node:fs');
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
for(const [s,notes] of [[.05,[38,50,57,61,64]],[3.3,[35,54,57,62,66]],[7.54,[31,50,55,59,66]],[11.78,[33,52,57,62,64]],[16,[38,50,54,57,64]]]){
  notes.forEach((n,i)=>play(s,n,i?.073:.17,4.12,(i-2)*.11,'pad'));
}
for (const [s,n] of [[.18,74],[.46,81],[1.08,78],[1.57,76],[2.11,69],[3.5,66],[4.56,73],[5.09,74],[5.72,81],[6.68,78],[7.75,71],[8.82,74],[9.21,78],[9.37,81],[10.4,76],[12,69],[12.79,76],[13.6,73],[14.45,81],[15.15,78],[16.26,74],[16.53,81],[17.32,85],[17.84,86]]){
  play(s,n,.147,1.76,Math.sin(n)*.18);play(s+.265,n,.026,1.6,.38);
}
for(let i=0;i<24;i++){
 const t=3.5+i*4.25/8;
 play(t,[35,31,33][i>>3]+(i%4===3?12:0),.12,.52,0,'kick');
 if(i%2===0)play(t+.263,88,.017,.079,-.29,'bell')
}
for(const t of [3.5,7.75,12,16.25])play(t-.3,76,.029,.5,.25,'lift');
const b=Buffer.alloc(N*4+44);b.write('RIFF');b.writeUInt32LE(b.length-8,4);b.write('WAVEfmt ',8);
b.writeUInt32LE(16,16);b.writeUInt16LE(1,20);b.writeUInt16LE(2,22);b.writeUInt32LE(hz,24);b.writeUInt32LE(4*hz,28);
b.writeUInt16LE(4,32);b.writeUInt16LE(16,34);b.write('data',36);b.writeUInt32LE(4*N,40);
for(let i=0;i<N;i++){
 const env=Math.min(1,(N-i)/42000);b.writeInt16LE(Math.tanh(l[i]*1.6)*30000*env,44+4*i);
 b.writeInt16LE(Math.tanh(r[i]*1.6)*30000*env,46+4*i);
}
fs.writeFileSync('theme.wav',b);
