import zlib from 'node:zlib';import fs from 'node:fs';
const H=(x,y)=>{let r=[];for(const a of [11,5039,700001]){let v=(Math.imul(x>>>0,73856093)^Math.imul(y>>>0,19349663))>>>0;v=(v+a)>>>0;v=Math.imul(v^(v>>>16),2654435769)>>>0;v=Math.imul(v^(v>>>13),1540483477)>>>0;v=(v^(v>>>16))>>>0;r.push((v>>>8)/16777216);}return r;};
const T=6.2831853;
export function light(qx,qy,ph,o){let x=qx+o.warp*Math.sin(T*(qy*0.55+0.13)+ph)+o.warp*0.5*Math.sin(T*(qy*1.1-qx*0.4)-2*ph);let y=qy+o.warp*Math.sin(T*(qx*0.5+0.41)-ph)+o.warp*0.5*Math.sin(T*(qx*1.2+qy*0.3)+2*ph);
 const cx=Math.floor(x),cy=Math.floor(y);let S=0,M=0;for(let j=-1;j<=1;j++)for(let i=-1;i<=1;i++){const h=H(cx+i,cy+j);const m=h[2]<0.5?1:-1;const px=cx+i+0.5+o.jit*Math.sin(T*h[0]+m*ph),py=cy+j+0.5+o.jit*Math.sin(T*h[1]+m*ph+1.3);const d=Math.hypot(x-px,y-py);const e=Math.exp(-o.k*d);S+=e;M=Math.max(M,e);}
 return Math.pow(1.5*(1-M/S),o.pw);}
const crc=b=>zlib.crc32(b);const chunk=(t,d)=>{const b=Buffer.concat([Buffer.from(t),d]);const l=Buffer.alloc(4);l.writeUInt32BE(d.length);const c=Buffer.alloc(4);c.writeUInt32BE(crc(b)>>>0);return Buffer.concat([l,b,c]);};
const png=(f,w,h,g)=>{const ih=Buffer.alloc(13);ih.writeUInt32BE(w,0);ih.writeUInt32BE(h,4);ih[8]=8;const raw=Buffer.alloc((w+1)*h);for(let y=0;y<h;y++)for(let x=0;x<w;x++)raw[y*(w+1)+x+1]=g[y*w+x];fs.writeFileSync(f,Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',ih),chunk('IDAT',zlib.deflateSync(raw)),chunk('IEND',Buffer.alloc(0))]));};
const V=[{warp:0.06,jit:0.36,k:12,pw:1.0},{warp:0.09,jit:0.38,k:16,pw:1.2},{warp:0.09,jit:0.38,k:22,pw:1.0},{warp:0.12,jit:0.4,k:16,pw:1.6}];
const N=420,W=N*2,G=new Uint8Array(W*W);const dir=process.argv[2];
V.forEach((o,n)=>{for(const ph of [0.7,3.9]){let sum=0,step=0,arr=new Float64Array(N*N);let c=0,mean=0;for(let y=0;y<1400;y+=5)for(let x=0;x<1400;x+=5){mean+=light(x/140,y/140,ph,o);c++;}mean/=c;
 const val=(x,y)=>{const g=light(x/140,y/140,ph,o)-mean;return 128*(1+0.6*(0.9*g))+255*0.10*0.6*Math.max(g,0);};
 for(let y=0;y<N;y++)for(let x=0;x<N;x++){const v=val(x,y);arr[y*N+x]=v;sum+=v;if(x)step=Math.max(step,Math.abs(v-arr[y*N+x-1]));if(y)step=Math.max(step,Math.abs(v-arr[(y-1)*N+x]));if(ph<1)G[((n>>1)*N+y)*W+(n&1)*N+x]=Math.max(0,Math.min(255,v));}
 console.log(n,JSON.stringify(o),'ph',ph,'mean',mean.toFixed(3),'avg',(sum/N/N).toFixed(1),'step',step.toFixed(1),'min',arr.reduce((a,b)=>Math.min(a,b)).toFixed(0),'max',arr.reduce((a,b)=>Math.max(a,b)).toFixed(0));}});
png(dir+'/water.png',W,W,G);