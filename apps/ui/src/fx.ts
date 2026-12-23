// @ts-nocheck 图形计算，全是数，标类型只会更难读
// 画面引擎：底图 + 8 套屏幕特效（着色器）、火花与击杀图标（2D 叠加）。只有动画在播时才全速画。
import { sheet } from './icons';

export const EFFECTS = [
  { id: 'spark', key: 'impactSparks', name: '冲击火花', say: '火星从屏幕四边迸进来', a: [1, .29, .16], b: [1, .86, .66], n: 150 },
  { id: 'fire', key: 'frenzyKill', name: '狂热击杀', say: '边缘烧起来，人越多火越大', a: [1, .16, .05], b: [1, .72, .2], n: 190 },
  { id: 'bolt', key: 'blueStorm', name: '电磁风暴', say: '电弧沿着屏幕边乱窜', a: [.16, .5, 1], b: [.78, .95, 1], n: 110 },
  { id: 'neon', key: 'neonPulse', name: '霓虹脉冲', say: '光框一圈圈往里收', a: [1, .12, .62], b: [.3, .9, 1], n: 90 },
  { id: 'toxic', key: 'toxicSurge', name: '剧毒涌动', say: '毒液从边上漫进来', a: [.38, .95, .1], b: [.9, 1, .5], n: 100 },
  { id: 'amber', key: 'amberOverdrive', name: '琥珀超载', say: '屏幕像熔岩一样裂开', a: [1, .5, .04], b: [1, .9, .5], n: 130 },
  { id: 'frost', key: 'frostShock', name: '寒霜震爆', say: '冰晶从四角长出来', a: [.42, .8, 1], b: [.94, .99, 1], n: 120 },
  { id: 'lite', key: 'liteCompetitive', name: '轻量竞技', say: '只闪一下，绝不挡视野', a: [1, .42, .32], b: [1, .92, .84], n: 60 },
];
export const css = (c, k = 1) => `rgba(${c.map(v => Math.round(v * 255)).join(',')},${k})`;

const FRAG = `#version 300 es
precision highp float;
uniform vec2 uRes,uC,uShake;uniform float uFs,uLive,uS0,uT,uDim,uEdge,uW,uZoom,uFlash,uReady,uAR;uniform vec3 uA,uB,uFc;uniform int uM;uniform vec4 uS[4];uniform sampler2D uI;out vec4 o;
float h1(float n){return fract(sin(n*127.1)*43758.5453);}
vec2 h2(vec2 p){return fract(sin(vec2(dot(p,vec2(127.1,311.7)),dot(p,vec2(269.5,183.3))))*43758.5453);}
float bub(vec2 p){vec2 q=p*24.+vec2(0.,-uT*.9),o=h2(floor(q));return step(.6,o.x)*(1.-smoothstep(0.,.05+.2*o.y,length(fract(q)-.5-(o-.5)*.4)));}
float ns(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h2(i).x,h2(i+vec2(1,0)).x,f.x),mix(h2(i+vec2(0,1)).x,h2(i+1.).x,f.x),f.y);}
float nx(vec2 p,float P){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);float a=mod(i.x,P),b=mod(i.x+1.,P);return mix(mix(h2(vec2(a,i.y)).x,h2(vec2(b,i.y)).x,f.x),mix(h2(vec2(a,i.y+1.)).x,h2(vec2(b,i.y+1.)).x,f.x),f.y);}
float fbm(vec2 p){float s=0.,a=.5;for(int i=0;i<5;i++){s+=a*ns(p);p=mat2(1.6,1.2,-1.2,1.6)*p;a*=.5;}return s;}
vec2 vor(vec2 p){vec2 n=floor(p),f=fract(p);float a=9.,b=9.;for(int j=-1;j<2;j++)for(int i=-1;i<2;i++){vec2 g=vec2(i,j);float d=length(g+h2(n+g)-f);if(d<a){b=a;a=d;}else if(d<b)b=d;}return vec2(a,b-a);}
void main(){
 vec2 uv=gl_FragCoord.xy/uRes;float ar=uRes.x/uRes.y;vec2 p=(uv-.5)*vec2(ar,1.),off=vec2(0);float ring=0.;
 for(int i=0;i<4;i++){vec4 s=uS[i];if(s.w<=0.)continue;vec2 d=p-s.xy;float r=length(d),R=s.z*1.75,w=exp(-pow((r-R)*(11.-s.z*5.),2.))*s.w*exp(-s.z*2.8);off-=normalize(d+1e-4)*w*.085;ring+=w;}
 vec2 q=(p-uC)/uZoom+uC+off+uShake;
 // 底图铺满
 vec2 t=vec2(.358,.484)+vec2(q.x-uC.x,uC.y-q.y)/vec2(uS0*uAR,uS0);
 vec2 ca=(p-uC)*(.0015+.011*min(uEdge,1.4))*(1.-uDim*.8)+off*.1;float lod=uDim*5.2;
 vec3 c=vec3(textureLod(uI,t+vec2(ca.x,-ca.y),lod).r,textureLod(uI,t,lod).g,textureLod(uI,t-vec2(ca.x,-ca.y),lod).b)*uReady;
 // 调色：压暗、暗部偏冷、亮部留暖
 float L=dot(c,vec3(.3,.6,.1));c=mix(vec3(L),c,.82);c=pow(c,vec3(1.38))*1.02;c=mix(c*vec3(.72,.82,1.02),c*vec3(1.06,.98,.88),smoothstep(.05,.55,L));
 c*=1.-.62*smoothstep(.35,1.05,length(p*vec2(.86,1.15)));c=mix(c,c*uA*1.4+uA*.012,uDim*.16);c*=mix(1.,.3,uDim);
 vec3 rs=pow(c,vec3(1.32));rs=mix(vec3(dot(rs,vec3(.3,.6,.1))),rs,.78)*vec3(.6,.62,.7);c=mix(rs,c,uLive);
 // 边缘特效
 vec2 e2=.5*vec2(ar,1.)-abs(p);float k=.07,hh=clamp(.5+.5*(e2.y-e2.x)/k,0.,1.),e=mix(e2.y,e2.x,hh)-k*hh*(1.-hh);
 float w=uW,E=uEdge,m=0.,h=0.,an=atan(p.y,p.x)/6.2831853;
 if(E>.002){
  if(uM==0){float x=pow(nx(vec2(an*163.,length(p)*2.6-uT*7.),163.),5.)*4.+pow(nx(vec2(an*441.,length(p)*5.-uT*11.),441.),8.)*9.;m=pow(smoothstep(w*1.4,0.,e),1.8)*.62+x*smoothstep(w*2.6,0.,e)*.5;h=min(x,1.6)*smoothstep(w*1.9,0.,e)*.36;}
  else if(uM==1){vec2 f=vec2(p.x*4.2,p.y*4.2)+normalize(p+1e-4)*uT*-.2;float n=fbm(f*1.5+vec2(0,-uT*2.6)),n2=fbm(f*3.+n*2.+vec2(0,-uT*3.4)),v=(w*1.55*E-e)/(w*1.5)+(n2-.5)*1.9;m=smoothstep(.0,.75,v);h=smoothstep(.62,1.35,v);}
  else if(uM==2){float s=p.x*3.+p.y*3.;for(int i=0;i<4;i++){float fi=float(i),tt=floor(uT*22.+fi*3.)*.37,j=(fbm(vec2(cos(an*6.2831853)*4.+fi*9.,sin(an*6.2831853)*4.+tt*3.))-.5)*w*2.6+(nx(vec2(an*239.,tt*7.+fi),239.)-.5)*w*.55,d=abs(e-w*(.35+.32*fi)-j);float g=step(.35,h1(tt+fi));m+=g*.0045/(d+.0022);h+=g*.0016/(d+.0011);}m=min(m,1.6);h=min(h,1.3);m+=pow(smoothstep(w*1.6,0.,e),2.)*.5;}
  else if(uM==3){float x=e/w-uT*1.5,l=pow(.5+.5*cos(x*6.283*1.15),26.),f=smoothstep(w*3.6,w*.1,e);m=l*f*1.3+pow(smoothstep(w,0.,e),2.)*.6;h=pow(.5+.5*cos((x+.12)*6.283*1.15),40.)*f*.9;}
  else if(uM==4){float n=fbm(p*3.4+vec2(uT*.22,-uT*.3)),n2=fbm(p*6.+n*3.-uT*.3),v=(w*1.4*E-e)/(w*1.5)+(n2-.48)*1.5;m=smoothstep(.08,.3,v)*(.34+.5*n2);h=smoothstep(.05,.15,v)*smoothstep(.34,.16,v)*1.1+bub(p)*smoothstep(.2,.6,v)*.9;}
  else if(uM==5){vec2 v=vor(p*7.+fbm(p*3.)*1.2);float cr=smoothstep(.11,.0,v.y),f=smoothstep(w*3.*(.4+E*.6),0.,e+(fbm(p*5.)-.5)*w);m=cr*f*1.3+f*f*.42;h=smoothstep(.045,0.,v.y)*f*(.6+.5*sin(uT*9.+v.x*9.));}
  else if(uM==6){vec2 v=vor(p*vec2(9.,9.)+fbm(p*4.)*.6),v2=vor(p*24.);float f=smoothstep(0.,1.,(w*2.6*E-e+(v.x-.5)*w*1.5)/(w*1.6));m=f*(.3+.5*v2.x+.25*v.x);h=f*(smoothstep(.07,0.,v.y)*.75+smoothstep(.05,0.,v2.y)*.3);}
  else{m=pow(smoothstep(w*1.3,0.,e),2.2)*.75;h=pow(smoothstep(w*.3,0.,e),2.)*.6;}
 }
 m*=min(E,1.5);h*=min(E,1.5);vec3 g=uA*m+uB*h*1.15;
 c=uM==6?mix(c,g,min(m*.85,.92))+uB*h*.45:c*(1.-min(m*.55,.75))+g;
 c+=(uA*.55+uB*.45)*ring*(.2+.35*E);
 // 文字区压暗
 c*=1.-.8*pow(smoothstep(.5,0.,uv.y),1.2)*(1.-uDim);c*=1.-.62*smoothstep(.86,1.,uv.y)*(1.-uDim);
 if(uFlash>.002){float r=length(p-uC),f=uFlash;vec3 v=uFc;int s=int(uFs);
  if(s==1)f*=mix(.45,1.1,smoothstep(.05,.75,r));else if(s==2)v=mix(uFc,clamp(abs(fract(uT*.22+an+r*.3+vec3(0.,2./3.,1./3.))*6.-3.)-1.,0.,1.),.75);
  else if(s==3)v=mix(uFc,vec3(1),.55*pow(fract(r*2.2-uT*.8),6.)*smoothstep(1.1,.1,r));else if(s==4)f*=.82+.18*sin(uT*15.);
  else if(s==5)v=mix(uFc,vec3(1),.5*pow(.5+.5*cos((an*12.+uT*.5)*6.2831853),6.)*smoothstep(0.,.25,r)*smoothstep(1.,.3,r));
  else if(s==6){vec2 q=p*26.+vec2(0.,-uT*2.),o2=h2(floor(q));v=mix(uFc,vec3(1),smoothstep(.16*o2.x+.04,0.,length(fract(q)-.25-o2*.5))*(.5+.5*sin(uT*5.+o2.y*40.)));}
  else if(s==7)f*=.8+.2*sin(uT*5.);else if(s==8)f*=mix(1.15,.3,smoothstep(.02,.8,r));
  c=mix(c,v,clamp(f,0.,1.));}
 c+=(h2(gl_FragCoord.xy+fract(uT)).x-.5)*.022;
 o=vec4(max(c,vec3(.012,.011,.014)),1.);}`;

export class Fx {
  [k: string]: any;
  constructor(glc, c2) {
    this.glc = glc; this.c2 = c2; this.x = c2.getContext('2d');
    const gl = this.gl = glc.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'low-power' });
    this.t0 = performance.now(); this.mode = 0; this.dim = this.dimTo = 0; this.edge = 0; this.w = .1; this.power = 1; this.zoom = this.zoomTo = 1;
    this.live = 0; this.flash = 0; this.fs = 0; this.fc = [1, 1, 1]; this.sh = []; this.ps = []; this.shakeV = 0; this.c = [0, .1]; this.cAt = [.5, .4]; this.kAt = [.5, .5]; this.em = null; this.icon = ''; this.scale = 1; this.hold = 1500;
    this.calm = matchMedia('(prefers-reduced-motion:reduce)').matches; this.ready = 0; this.last = 0;
    this.motes = Array.from({ length: 26 }, () => ({ x: Math.random(), y: Math.random(), z: .3 + Math.random() * .7, s: Math.random() * 6 }));
    if (gl) this.setup(gl);
    this.size(); addEventListener('resize', () => { this.size(); this.wake(); });
    document.addEventListener('visibilitychange', () => this.wake());
  }
  setup(gl) {
    const mk = (t, s) => { const h = gl.createShader(t); gl.shaderSource(h, s); gl.compileShader(h); if (!gl.getShaderParameter(h, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(h)); return h; };
    const p = gl.createProgram(); gl.attachShader(p, mk(gl.VERTEX_SHADER, '#version 300 es\nvoid main(){vec2 v=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(v*2.-1.,0,1);}'));
    gl.attachShader(p, mk(gl.FRAGMENT_SHADER, FRAG)); gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p));
    gl.useProgram(p); gl.bindVertexArray(gl.createVertexArray()); this.u = n => gl.getUniformLocation(p, n); this.U = {};
    for (const n of ['uFs', 'uLive', 'uS0', 'uRes', 'uC', 'uShake', 'uT', 'uDim', 'uEdge', 'uW', 'uZoom', 'uFlash', 'uReady', 'uAR', 'uA', 'uB', 'uFc', 'uM', 'uS']) this.U[n] = this.u(n);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture()); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([20, 18, 22, 255]));
  }
  async load(src) {
    let im; try { im = new Image(); im.src = src; await im.decode(); } catch { im = backdrop(); }
    this.ar = im.width / im.height; const gl = this.gl; if (!gl) return;
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, im); gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); for (const s of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, s, gl.MIRRORED_REPEAT);
    this.ready = 1; this.wake();
  }
  size() {
    const w = innerWidth, h = innerHeight, d = Math.min(devicePixelRatio || 1, 2); this.W = w; this.H = h; this.d = d;
    this.glc.width = Math.round(w * Math.min(d, 1.25)); this.glc.height = Math.round(h * Math.min(d, 1.25)); this.c2.width = w * d; this.c2.height = h * d; this.place();
  }
  place() { const ar = this.W / this.H; this.c = [(this.cAt[0] - .5) * ar, .5 - this.cAt[1]]; }
  aim(c, k) { this.cAt = c; this.kAt = k; this.place(); this.wake(); }
  get ef() { return EFFECTS[this.mode]; }
  /* 触发 */
  shock(s, x = this.kAt[0], y = this.kAt[1]) { this.sh.push({ x: (x - .5) * this.W / this.H, y: .5 - y, t: 0, s: this.calm ? s * .3 : s }); if (this.sh.length > 4) this.sh.shift(); }
  burst(n) {
    const f = this.ef, W = this.W, H = this.H, cx = this.kAt[0] * W, cy = this.kAt[1] * H, id = f.id;
    for (let i = 0; i < f.n * (.45 + n * .2) * this.power; i++) {
      let x, y, a, v; const mid = Math.random() < .45;
      if (mid) { a = Math.random() * 6.283; x = cx + Math.cos(a) * 60; y = cy + Math.sin(a) * 60; v = 260 + Math.random() * 900; }
      else { const s = Math.random() * (W + H) * 2; if (s < W) [x, y] = [s, H]; else if (s < W * 2) [x, y] = [s - W, 0]; else if (s < W * 2 + H) [x, y] = [0, s - W * 2]; else [x, y] = [W, s - W * 2 - H]; a = Math.atan2(H / 2 - y, W / 2 - x) + (Math.random() - .5) * 1.5; v = 240 + Math.random() * 760; }
      const slow = id === 'toxic' || id === 'frost' ? .5 : 1;
      this.ps.push({ x, y, vx: Math.cos(a) * v * slow, vy: Math.sin(a) * v * slow, l: 0, m: (.35 + Math.random() * .75) * (id === 'fire' ? 1.3 : 1), r: .8 + Math.random() * 2.2, hot: Math.random() < .5, k: id, s: Math.random() * 6.28 });
    }
    if (this.ps.length > 900) this.ps.splice(0, this.ps.length - 900);
  }
  edgeHit(n = 1) { this.edge = this.edgeP = Math.min(1.5, .78 + n * .15) * this.power; this.edgeT = 0; this.wake(); }
  kill(n, head, opt = {}) {
    if (opt.icon !== false) this.em = { n, head, t: 0 };
    if (opt.fx !== false) { this.edgeHit(n); this.burst(n); this.shock(.5 + n * .16); if (n >= 5) { setTimeout(() => { this.shock(1.1); this.edgeHit(5); this.burst(4); this.wake(); }, 260); } if (!this.calm) this.shakeV = .004 + n * .0022; }
    this.wake();
  }
  blind(c, max, sec, style = 0, rise = false) { this.fs = style; this.rise = rise; this.fc = c; this.flash = max; this.flashMax = max; this.flashSec = sec; this.flashT = 0; this.wake(); }
  scope(z) { this.zoomTo = z; this.wake(); }
  /* 循环：有动画 60 帧，静止时约 12 帧只走浮尘，藏到后台就停 */
  get busy() { return this.edge > .004 || this.live > 0 || this.sh.length || this.ps.length || this.em || this.flash > .003 || Math.abs(this.dim - this.dimTo) > .004 || Math.abs(this.zoom - this.zoomTo) > .003; }
  wake() { if (!this.run && !document.hidden) { this.run = 1; this.last = performance.now(); requestAnimationFrame(t => this.tick(t)); } }
  tick(now) {
    this.run = 0; if (document.hidden) return; const dt = Math.min(.05, (now - this.last) / 1000); this.last = now; this.step(dt); this.draw((now - this.t0) / 1000);
    if (this.busy) { this.run = 1; requestAnimationFrame(t => this.tick(t)); } else if (!this.calm && this.dimTo < .5) { clearTimeout(this.idle); this.idle = setTimeout(() => this.wake(), 70); }
  }
  step(dt) {
    this.dim += (this.dimTo - this.dim) * Math.min(1, dt * 8); this.zoom += (this.zoomTo - this.zoom) * Math.min(1, dt * 16); if (this.edge) { this.edgeT += dt; this.edge = this.edgeP * (this.edgeT < .38 ? 1 : Math.exp(-(this.edgeT - .38) * 3)); if (this.edge < .01) this.edge = 0; }
    this.live = this.em || this.edge > .3 ? Math.min(1, this.live + dt * 10) : this.live > .01 ? this.live * Math.exp(-dt * 2.4) : 0; this.shakeV *= Math.exp(-dt * 7); for (const s of this.sh) s.t += dt; this.sh = this.sh.filter(s => s.t < 1.5);
    if (this.flash > .003) { this.flashT += dt; const h = .25; this.flash = this.flashT < h ? this.flashMax * (this.rise ? Math.min(1, this.flashT / .2) + .01 : 1) : this.flashMax * Math.max(0, 1 - (this.flashT - h) / this.flashSec) ** 1.6; } else this.flash = 0;
    for (const p of this.ps) { p.l += dt; const g = Math.exp(-dt * 2.6); p.vx *= g; p.vy *= g; p.vy += dt * (p.k === 'fire' ? -260 : p.k === 'toxic' ? 180 : p.k === 'frost' ? 60 : 340); if (p.k === 'bolt') { p.vx += (Math.random() - .5) * 260; p.vy += (Math.random() - .5) * 260; } p.x += p.vx * dt; p.y += p.vy * dt; }
    this.ps = this.ps.filter(p => p.l < p.m); if (this.em) { this.em.t += dt; if (this.em.t * 1000 > this.hold + 350) this.em = null; }
  }
  uni(t, w, h, o) {
    const gl = this.gl, U = this.U, f = EFFECTS[o.mode]; gl.viewport(0, 0, w, h); gl.uniform2f(U.uRes, w, h); gl.uniform2f(U.uC, o.c[0], o.c[1]); gl.uniform2f(U.uShake, o.sx, o.sy); gl.uniform1f(U.uT, t); gl.uniform1f(U.uDim, o.dim); gl.uniform1f(U.uEdge, o.edge); gl.uniform1f(U.uW, o.w);
    gl.uniform1f(U.uZoom, o.zoom); gl.uniform1f(U.uLive, o.live); gl.uniform1f(U.uFlash, o.flash); gl.uniform1f(U.uFs, this.fs); gl.uniform1f(U.uReady, this.ready); const A = this.ar || 1.78, ar = w / h, cx = o.c[0] + ar / 2, cy = .5 - o.c[1]; gl.uniform1f(U.uAR, A); gl.uniform1f(U.uS0, 1.03 * Math.max(cy / .484, (1 - cy) / .516, cx / (.358 * A), (ar - cx) / (.642 * A))); gl.uniform3fv(U.uA, f.a); gl.uniform3fv(U.uB, f.b); gl.uniform3fv(U.uFc, this.fc); gl.uniform1i(U.uM, o.mode);
    const s = new Float32Array(16); o.sh.forEach((k, i) => s.set([k.x, k.y, k.t, k.s], i * 4)); gl.uniform4fv(U.uS, s); gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  draw(t) {
    const sk = this.shakeV, dr = this.calm ? 0 : .0035; if (this.gl) this.uni(t, this.glc.width, this.glc.height, { mode: this.mode, c: this.c, sx: Math.sin(t * .23) * dr + (Math.random() - .5) * sk, sy: Math.cos(t * .19) * dr + (Math.random() - .5) * sk, dim: this.dim, edge: this.edge, live: this.live, w: this.w, zoom: this.zoom, flash: this.flash, sh: this.sh });
    const x = this.x, f = this.ef; x.setTransform(this.d, 0, 0, this.d, 0, 0); x.clearRect(0, 0, this.W, this.H); x.globalCompositeOperation = 'lighter';
    if (this.dim < .5) for (const m of this.motes) { const px = ((m.x + t * .006 * m.z) % 1) * this.W, py = ((m.y - t * .004 * m.z + 1) % 1) * this.H; x.fillStyle = `rgba(255,232,200,${(.1 + .1 * Math.sin(t + m.s)) * m.z * (1 - this.dim * 2)})`; x.beginPath(); x.arc(px, py, m.z * 1.8, 0, 7); x.fill(); }
    for (const p of this.ps) {
      const k = 1 - p.l / p.m, c = p.hot ? f.b : f.a;
      if (p.k === 'frost') { x.save(); x.translate(p.x, p.y); x.rotate(p.s + p.l * 3); x.fillStyle = css(c, k * .85); const r = p.r * 2.6; x.beginPath(); x.moveTo(0, -r * 1.7); x.lineTo(r * .6, 0); x.lineTo(0, r); x.lineTo(-r * .6, 0); x.fill(); x.restore(); }
      else if (p.k === 'toxic' || p.k === 'neon') { x.fillStyle = css(c, k * .75); x.beginPath(); x.arc(p.x, p.y, p.r * (p.k === 'toxic' ? 1.9 : 1.1) * (.4 + k), 0, 7); x.fill(); }
      else { x.strokeStyle = css(c, k); x.lineWidth = p.r * k + .3; x.lineCap = 'round'; x.beginPath(); x.moveTo(p.x, p.y); x.lineTo(p.x - p.vx * .028, p.y - p.vy * .028); x.stroke(); }
    }
    if (this.em) { const e = this.em, ms = e.t * 1000, out = Math.max(0, (ms - this.hold) / 350); x.save(); x.translate(this.kAt[0] * this.W, this.kAt[1] * this.H); this.emblem(x, e.n, e.t, 1 - out, this.scale * (1 + out * .25), f, e.head); x.restore(); }
    x.globalCompositeOperation = 'source-over';
  }
  /* 击杀图标。t 传 9 就是定格 */
  emblem(x, n, t, al, sc, f, head, style = this.icon, exact = false) {
    if (style) {
      const still = t === 9, s = sheet(style, n, head, () => this.wake(), still && !exact); if (!s) return;
      const i = still ? Math.floor(s.frames * .6) : Math.min(s.frames - 1, Math.floor(t * (this.fps || s.fps))), k = (still ? Math.min(340 / s.w, 300 / s.h) : 350 / s.w) * sc;
      x.globalCompositeOperation = 'source-over'; x.globalAlpha = al; x.drawImage(s.img, (i % s.cols) * s.w, Math.floor(i / s.cols) * s.h, s.w, s.h, -s.w * k / 2, -s.h * k / 2, s.w * k, s.h * k); x.globalAlpha = 1; return;
    }
    const E = v => 1 - (1 - Math.min(1, Math.max(0, v))) ** 4, land = E(t / .2), five = n >= 5, spin = five ? (1 - E(t / .9)) * -2.6 : (1 - E(t / .5)) * -.5, k = sc * (1 + .16 * Math.exp(-t * 9) * Math.cos(t * 30));
    x.globalAlpha = al; x.scale(k, k);
    // 垫一层暗底，亮画面上也看得清
    x.globalCompositeOperation = 'source-over'; const bk = x.createRadialGradient(0, 0, 40, 0, 0, 190); bk.addColorStop(0, 'rgba(8,6,10,.72)'); bk.addColorStop(.6, 'rgba(8,6,10,.5)'); bk.addColorStop(1, 'rgba(8,6,10,0)'); x.fillStyle = bk; x.beginPath(); x.arc(0, 0, 190, 0, 7); x.fill(); x.globalCompositeOperation = 'lighter';
    const gl = x.createRadialGradient(0, 0, 8, 0, 0, five ? 270 : 190); const hit = Math.exp(-t * 3.4); gl.addColorStop(0, css(f.a, .3 * hit + .26)); gl.addColorStop(.5, css(f.a, .16 * hit + .07)); gl.addColorStop(1, css(f.a, 0)); x.fillStyle = gl; x.beginPath(); x.arc(0, 0, five ? 270 : 190, 0, 7); x.fill();
    const rays = five ? 14 : 5 + n; for (let i = 0; i < rays; i++) { const a = i / rays * 6.283 + t * .12 + i * i, len = (130 + (i * 53 % 90)) * (.6 + E(t / .3) * .5) * (five ? 1.35 : 1), w = .012 + (i % 3) * .008; const g = x.createLinearGradient(0, 0, Math.cos(a) * len, Math.sin(a) * len); g.addColorStop(.25, css(f.b, (.55 * hit + (five ? .1 : .03)))); g.addColorStop(1, css(f.a, 0)); x.fillStyle = g; x.beginPath(); x.moveTo(0, 0); x.lineTo(Math.cos(a - w) * len, Math.sin(a - w) * len); x.lineTo(Math.cos(a + w) * len, Math.sin(a + w) * len); x.fill(); }
    // 扩散圈
    for (const [d, s] of [[0, 1], [.09, .7]]) { const v = (t - d) / .55; if (v > 0 && v < 1) { x.strokeStyle = css(f.b, (1 - v) ** 2 * s); x.lineWidth = 9 * (1 - v) + .5; x.beginPath(); x.arc(0, 0, 40 + E(v) * 185, 0, 7); x.stroke(); } }
    x.globalCompositeOperation = 'source-over';
    // 底环与刻度
    x.save(); x.rotate(-spin * .6 + t * .05); x.strokeStyle = 'rgba(255,255,255,.22)'; x.lineWidth = 1.2; x.beginPath(); x.arc(0, 0, 160, 0, 7); x.stroke(); for (let i = 0; i < 60; i++) { const a = i / 60 * 6.283, r = i % 12 ? 165 : 174; x.strokeStyle = i % 12 ? 'rgba(255,255,255,.2)' : css(f.a, .95); x.lineWidth = i % 12 ? 1 : 3; x.beginPath(); x.moveTo(Math.cos(a) * 160, Math.sin(a) * 160); x.lineTo(Math.cos(a) * r, Math.sin(a) * r); x.stroke(); } x.restore();
    // 五片帆
    x.save(); x.rotate(spin);
    for (let i = 0; i < 5; i++) {
      const on = i < n, fresh = i === n - 1 || five, fly = fresh ? 1 - land : 0; x.save(); x.rotate(i * 1.2566); x.translate(0, -fly * 190); x.globalAlpha = al * (on ? 1 - fly * .4 : 1);
      const sail = new Path2D('M-2 -37 L-17 -150 Q44 -118 66 -58 Q45 -68 29 -57 Q12 -44 -2 -37 Z'), fold = new Path2D('M-2 -37 L-17 -150 Q16 -104 14 -62 Q9 -46 -2 -37 Z');
      if (!on) { x.fillStyle = 'rgba(10,8,12,.5)'; x.fill(sail); x.strokeStyle = 'rgba(255,255,255,.26)'; x.lineWidth = 1.2; x.stroke(sail); x.restore(); continue; }
      const g = x.createLinearGradient(-14, -146, 50, -46); g.addColorStop(0, '#fff'); g.addColorStop(.3, css(f.b)); g.addColorStop(.62, css(f.a)); g.addColorStop(1, css(f.a.map(v => v * .55))); x.shadowColor = css(f.a); x.shadowBlur = 26 * this.d; x.fillStyle = g; x.fill(sail); x.shadowBlur = 0;
      const g2 = x.createLinearGradient(-16, -146, 14, -40); g2.addColorStop(0, '#6d6572'); g2.addColorStop(.35, '#2b262f'); g2.addColorStop(1, '#0f0c12'); x.fillStyle = g2; x.fill(fold);
      x.strokeStyle = '#fff'; x.lineWidth = 2.2; x.lineJoin = 'miter'; x.beginPath(); x.moveTo(-2, -37); x.lineTo(-17, -150); x.quadraticCurveTo(44, -118, 66, -58); x.stroke(); x.strokeStyle = css(f.b, .8); x.lineWidth = 1; x.beginPath(); x.moveTo(-17, -150); x.quadraticCurveTo(16, -104, 14, -62); x.stroke();
      if (fresh && t < .5) { x.globalAlpha = al * Math.exp(-t * 9); x.fillStyle = '#fff'; x.fill(sail); } x.restore();
    }
    x.restore();
    // 中心
    x.globalAlpha = al; x.fillStyle = '#0c0a0e'; x.beginPath(); x.arc(0, 0, 31, 0, 7); x.fill(); x.lineWidth = 2.5; x.strokeStyle = head ? '#fff' : css(f.a); x.stroke();
    if (head) { x.strokeStyle = css(f.b); x.lineWidth = 3; x.beginPath(); x.arc(0, 0, 12, 0, 7); for (const [a, b] of [[0, -1], [0, 1], [1, 0], [-1, 0]]) { x.moveTo(a * 7, b * 7); x.lineTo(a * 20, b * 20); } x.stroke(); }
    else { x.fillStyle = '#fff'; x.font = '800 42px "Saira Extra Condensed",sans-serif'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.fillText(n, 0, 3); }
    x.globalAlpha = 1;
  }
  /* 缩略图：同一套着色器定格 */
  thumb(i, cv, t = 3.3) { if (!this.gl) return; const g = this.glc, w = g.width, h = g.height; g.width = cv.width; g.height = cv.height; this.uni(t, cv.width, cv.height, { mode: i, c: [0, 0], sx: 0, sy: 0, dim: .18, edge: 1.05, live: 1, w: .12, zoom: 1, flash: 0, sh: [] }); cv.getContext('2d').drawImage(g, 0, 0); g.width = w; g.height = h; }
  badge(cv, n, style, i = this.mode, head = false, exact = false) { const x = cv.getContext('2d'), d = this.d; x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, cv.width, cv.height); x.save(); x.translate(cv.width / 2, cv.height / 2); this.d = 1; this.emblem(x, n, 9, 1, cv.height / 370, EFFECTS[i], head, style, exact); this.d = d; x.restore(); }
}

function backdrop() {
  const c = document.createElement('canvas'); c.width = 1600; c.height = 900; const x = c.getContext('2d');
  const sky = x.createLinearGradient(0, 0, 0, 900); sky.addColorStop(0, '#4d5d70'); sky.addColorStop(.52, '#c0a98a'); sky.addColorStop(1, '#3d362f'); x.fillStyle = sky; x.fillRect(0, 0, 1600, 900);
  const glow = x.createRadialGradient(573, 436, 10, 573, 436, 620); glow.addColorStop(0, '#fff3d4'); glow.addColorStop(1, '#fff3d400'); x.fillStyle = glow; x.fillRect(0, 0, 1600, 900);
  const wall = (p, a, b) => { const g = x.createLinearGradient(p[0][0], 0, p[2][0], 0); g.addColorStop(0, a); g.addColorStop(1, b); x.fillStyle = g; x.beginPath(); p.forEach(q => x.lineTo(...q)); x.fill(); };
  wall([[0, 0], [0, 900], [430, 540], [430, 250]], '#2b2723', '#6d5f4e'); wall([[1600, 0], [1600, 900], [760, 540], [760, 210]], '#241f1c', '#7c6a54'); wall([[0, 900], [1600, 900], [760, 540], [430, 540]], '#4a4036', '#5c4f41');
  x.fillStyle = '#453b31'; x.fillRect(620, 440, 96, 104); x.fillRect(900, 470, 210, 190); x.fillStyle = '#574a3c'; x.fillRect(900, 470, 210, 26);
  return c;
}
