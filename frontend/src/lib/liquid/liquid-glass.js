// Liquid glass untuk elemen DOM. Pakai: const glass = liquidGlass({ blur: 3 })
// Elemen target: <div data-glass> atau <button data-glass='{"blur":10,"press":true}'>
export const defaults = {
  blur: 2, tint: 0.12, hue: 215, sat: 1.4,            // buram dan bening
  ior: 1.5, thick: 30, bevel: 24, prof: 3, gap: 14,   // optik
  disp: 0.03, spec: 0.6, light: 235, shadow: 0.2,
  solid: '', grow: 1.35, // kenop: warna saat diam (mis. '#fff') dan skala saat ditekan
  press: false, mass: 1, stiff: 260, damp: 14, squish: 0.05 // fisika tekan
};

export function liquidGlass(options = {}, selector = '[data-glass]') {
  if (typeof window === 'undefined') return null;
  let cfg = { ...defaults, ...options };
  const NS = 'http://www.w3.org/2000/svg';
  // Pembiasan backdrop lewat SVG hanya tampil di browser berbasis Chromium
  const refracts = /Chrome\//.test(navigator.userAgent);
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('aria-hidden', 'true');
  svg.style.cssText = 'position:absolute;width:0;height:0';
  document.body.appendChild(svg);
  const css = document.createElement('style');
  css.textContent = ':where([data-lg-knob]){transition:scale .28s cubic-bezier(.3,1.7,.5,1),background-color .18s}';
  document.head.appendChild(css);
  const items = new Map();
  let uid = 0;

  function ownConfig(el) {
    try { return { ...cfg, ...JSON.parse(el.dataset.glass || '{}') }; }
    catch { return cfg; }
  }

  function makeMap(w, h, radius, c) {
    const cv = document.createElement('canvas');
    cv.width = w; cv.height = h;
    const ctx = cv.getContext('2d'), img = ctx.createImageData(w, h);
    const r = Math.min(radius, w / 2, h / 2);
    const bevel = Math.max(1, Math.min(c.bevel, w / 2, h / 2));
    const off = new Float32Array(w * h * 2);
    let max = 1;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const px = x + .5 - w / 2, py = y + .5 - h / 2;
      const qx = Math.abs(px) - w / 2 + r, qy = Math.abs(py) - h / 2 + r;
      const ox = Math.max(qx, 0), oy = Math.max(qy, 0), len = Math.hypot(ox, oy);
      const sd = len + Math.min(Math.max(qx, qy), 0) - r;
      const t = Math.min(Math.max(-sd / bevel, .02), 1);
      if (t >= 1) continue;
      let nx = len ? ox / len : +(qx > qy), ny = len ? oy / len : +(qx <= qy);
      nx *= Math.sign(px); ny *= Math.sign(py);
      const u = 1 - t, b = 1 - u ** c.prof, z = c.thick * b ** (1 / c.prof);
      const slope = c.thick / bevel * u ** (c.prof - 1) * b ** (1 / c.prof - 1);
      const a1 = Math.atan(slope), a2 = Math.asin(Math.sin(a1) / c.ior); // hukum Snell
      const m = Math.tan(a1 - a2) * (z + c.gap), i = (y * w + x) * 2;
      off[i] = -nx * m; off[i + 1] = -ny * m;
      max = Math.max(max, m);
    }
    for (let i = 0; i < w * h; i++) {
      img.data[i * 4] = 127.5 + off[i * 2] / max * 127.5;
      img.data[i * 4 + 1] = 127.5 + off[i * 2 + 1] / max * 127.5;
      img.data[i * 4 + 2] = 128;
      img.data[i * 4 + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
    return { url: cv.toDataURL(), scale: max * 2 };
  }

  function buildFilter(it, w, h, radius, c) {
    it.filter.id = `lg-${Math.random().toString(36).slice(2, 9)}`; // id baru agar browser menggambar ulang
    const map = makeMap(w, h, radius, c);
    const channel = (i) => {
      const m = Array(20).fill(0); m[i * 6] = 1; m[18] = 1;
      return `<feDisplacementMap in="SourceGraphic" in2="m" scale="${map.scale * (1 + (i - 1) * c.disp * 4)}" xChannelSelector="R" yChannelSelector="G"/>
        <feColorMatrix values="${m.join(' ')}" result="c${i}"/>`;
    };
    it.filter.setAttribute('width', w);
    it.filter.setAttribute('height', h);
    it.filter.innerHTML = `<feImage href="${map.url}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="m"/>
      ${[0, 1, 2].map(channel).join('')}
      <feBlend in="c0" in2="c1" mode="screen"/><feBlend in2="c2" mode="screen"/>`;
  }

  function render(el) {
    const it = items.get(el), c = ownConfig(el);
    const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
    if (!w || !h) return;
    let radius = getComputedStyle(el).borderTopLeftRadius;
    radius = radius.endsWith('%') ? parseFloat(radius) / 100 * Math.min(w, h) : parseFloat(radius) || 0;
    if (c.solid) {
      el.setAttribute('data-lg-knob', '');
      const on = el.hasAttribute('data-active');
      el.style.scale = on ? c.grow : 1;
      if (!on) {
        el.style.backdropFilter = el.style.webkitBackdropFilter = 'none';
        el.style.backgroundColor = c.solid;
        el.style.boxShadow = '0 2px 8px rgba(0,0,0,.25)';
        return;
      }
    }
    let bf = `blur(${refracts ? c.blur : c.blur + (c.solid ? 0 : 8)}px) saturate(${c.sat})`;
    if (refracts) { buildFilter(it, w, h, radius, c); bf += ` url(#${it.filter.id})`; }
    const s = el.style, a = c.light * Math.PI / 180;
    const lx = Math.cos(a) * 1.5, ly = Math.sin(a) * 1.5;
    s.backdropFilter = s.webkitBackdropFilter = bf;
    s.backgroundColor = `hsla(${c.hue}, 80%, 70%, ${c.tint})`;
    s.boxShadow = `inset ${-lx}px ${-ly}px 1px rgba(255,255,255,${c.spec}), inset ${lx}px ${ly}px 1px rgba(255,255,255,${c.spec * .4}), 0 8px 28px rgba(0,0,0,${c.shadow})`;
  }

  const springPress = (el, it) => {
    let x = 0, v = 0, target = 0, raf = 0, last = 0;
    const tick = (now) => {
      const c = ownConfig(el);
      let dt = Math.min((now - last) / 1000, .033); last = now;
      for (; dt > 0; dt -= .004) {
        const h = Math.min(dt, .004);
        v += (c.stiff * (target - x) - c.damp * v) / c.mass * h; x += v * h;
      }
      el.style.scale = `${1 + x * c.squish} ${1 - x * c.squish}`;
      raf = Math.abs(v) + Math.abs(target - x) > .002 ? requestAnimationFrame(tick) : 0;
    };
    const set = (t) => () => {
      if (ownConfig(el).solid || !ownConfig(el).press || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      target = t;
      if (!raf) { last = performance.now(); raf = requestAnimationFrame(tick); }
    };
    const events = { pointerdown: set(1), pointerup: set(0), pointerleave: set(0), pointercancel: set(0) };
    for (const k in events) el.addEventListener(k, events[k]);

    // Tarik (opsi `pull`): sama seperti playground, elemen melar mengikuti
    // pointer lewat pegas, lalu memantul kembali saat dilepas (tidak kaku).
    // Hanya untuk pointer mouse/pen, bukan sentuhan, supaya menggulir tetap normal.
    let px = 0, py = 0, pvx = 0, pvy = 0, tx = 0, ty = 0, praf = 0, plast = 0, drag = false;
    const pullTick = (now) => {
      const c = ownConfig(el);
      let dt = Math.min((now - plast) / 1000, .033); plast = now;
      const k = (c.stiff * 2) / (c.mass ?? 1), d = Math.max((c.damp * 1.6) / (c.mass ?? 1), 11);
      for (; dt > 0; dt -= .004) {
        const h = Math.min(dt, .004);
        pvx += (k * (tx - px) - d * pvx) * h; px += pvx * h;
        pvy += (k * (ty - py) - d * pvy) * h; py += pvy * h;
      }
      const stretch = c.pullAmount ?? 1, mag = Math.hypot(px, py);
      const amt = Math.min(.65, Math.min(mag / (60 * Math.max(1, stretch)), .35) * Math.min(1, (c.stretch ?? .45) * 1.8) * stretch);
      const ang = 2 * Math.atan2(py, px), da = amt * Math.cos(ang), db = amt * Math.sin(ang);
      el.style.translate = `${px * .6}px ${py * .6}px`;
      el.style.transform = `matrix(${1 + da},${db},${db},${1 - da},0,0)`;
      if (Math.abs(pvx) + Math.abs(pvy) + Math.abs(tx - px) + Math.abs(ty - py) > .01) praf = requestAnimationFrame(pullTick);
      else { praf = 0; el.style.translate = el.style.transform = ''; }
    };
    const wake = () => { if (!praf) { plast = performance.now(); praf = requestAnimationFrame(pullTick); } };
    const move = (e) => {
      const c = ownConfig(el);
      if (!c.pull || !drag) return;
      const r = el.getBoundingClientRect();
      // rect saat ini ikut ter-translate; kurangi dulu untuk dapat posisi asli
      const dx = e.clientX - (r.x - px * .6) - r.width / 2, dy = e.clientY - (r.y - py * .6) - r.height / 2;
      const f = .55 * (c.pullAmount ?? 1) / (1 + Math.hypot(dx, dy) / 90);
      tx = dx * f; ty = dy * f;
      wake();
    };
    const down = (e) => {
      const c = ownConfig(el);
      if (!c.pull || c.solid || e.pointerType === 'touch') return;
      drag = true;
      try { el.setPointerCapture?.(e.pointerId); } catch { /* pointer sudah tidak aktif */ }
    };
    const up = () => {
      if (!drag) return;
      drag = false;
      tx = ty = 0; // lepas: pegas menarik kembali ke posisi semula
      wake();
    };
    el.addEventListener('pointerdown', down);
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);

    it.off = () => {
      cancelAnimationFrame(raf);
      cancelAnimationFrame(praf);
      for (const k in events) el.removeEventListener(k, events[k]);
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
    };
  };

  const sizes = new ResizeObserver((list) => list.forEach((e) => items.has(e.target) && render(e.target)));

  function scan() {
    for (const [el, it] of items) if (!el.isConnected) { it.off(); it.filter.remove(); sizes.unobserve(el); items.delete(el); }
    document.querySelectorAll(selector).forEach((el) => {
      if (items.has(el)) return;
      const filter = document.createElementNS(NS, 'filter');
      filter.id = `lg-${Math.random().toString(36).slice(2, 7)}-${uid++}`;
      for (const [k, v] of Object.entries({ x: 0, y: 0, filterUnits: 'userSpaceOnUse', 'color-interpolation-filters': 'sRGB' })) filter.setAttribute(k, v);
      svg.appendChild(filter);
      const it = { filter, style: el.getAttribute('style') };
      items.set(el, it);
      springPress(el, it);
      const watch = new MutationObserver(() => render(el));
      watch.observe(el, { attributeFilter: ['data-active'] });
      const off = it.off;
      it.off = () => { off(); watch.disconnect(); el.removeAttribute('data-lg-knob'); };
      sizes.observe(el, { box: 'border-box' });
      render(el);
    });
  }

  const dom = new MutationObserver((muts) => { if (muts.some((m) => !svg.contains(m.target))) scan(); });
  dom.observe(document.body, { childList: true, subtree: true });
  scan();

  return {
    update(next) { cfg = { ...cfg, ...next }; items.forEach((_, el) => render(el)); },
    destroy() {
      dom.disconnect(); sizes.disconnect(); svg.remove(); css.remove();
      items.forEach((it, el) => { it.off(); it.style === null ? el.removeAttribute('style') : el.setAttribute('style', it.style); });
      items.clear();
    }
  };
}

// Jadikan `knob` kaca selama `trigger` ditekan atau digeser
export function holdGlass(knob, trigger = knob) {
  let timer;
  const up = () => { timer = setTimeout(() => knob.removeAttribute('data-active'), 220); };
  const down = () => {
    clearTimeout(timer);
    knob.setAttribute('data-active', '');
    const end = () => { removeEventListener('pointerup', end); removeEventListener('pointercancel', end); up(); };
    addEventListener('pointerup', end);
    addEventListener('pointercancel', end);
  };
  trigger.addEventListener('pointerdown', down);
  return () => { clearTimeout(timer); trigger.removeEventListener('pointerdown', down); };
}

// ---------------------------------------------------------------------------
// Mesin WebGL penuh (sama dengan demo). Membuat satu layar UI kaca di dalam `host`.
// Kaca hanya membiaskan latar dan komponen milik layar ini, bukan DOM di luar `host`.
export function createLiquidUI(host, options = {}) {
const root=host.shadowRoot||host.attachShadow({mode:'open'}),offs=[];
let raf=0,dead=false;
const addEventListener=(t,f,o)=>{window.addEventListener(t,f,o);offs.push(()=>window.removeEventListener(t,f,o))};
const emit=(type,detail)=>options.onEvent&&options.onEvent(type,detail);
root.innerHTML=`<style>:host{display:block;position:relative;overflow:hidden;min-height:640px;font:14px system-ui,sans-serif}*{box-sizing:border-box}canvas{position:absolute;inset:0;width:100%;height:100%}
#play{position:absolute;inset:0;overflow:auto;padding:16px;color:#152033;text-shadow:0 0 5px #fff,0 0 2px #fff}
#play[hidden]{display:none}
.pg{max-width:380px;margin:auto;display:flex;flex-direction:column;gap:16px}
.pg .r{display:flex;gap:10px;flex-wrap:wrap;align-items:center;justify-content:center}
.pg button,.pg input[type=search]{border:0;border-radius:99px;padding:12px 18px;font:600 14px system-ui;color:inherit;text-shadow:inherit;background:transparent;-webkit-tap-highlight-color:transparent}
.pg input[type=search]{width:100%}
.pg button.i{width:48px;height:48px;padding:0;border-radius:50%;font-size:20px}
.card{border-radius:26px;padding:16px}
.pg .seg{border-radius:99px;padding:4px;display:flex}
.pg .seg button{flex:1;padding:9px}
.pg .seg [aria-pressed=true]{background:#fff9}
.sl{position:relative;height:44px}
#play.pull [data-glass]:not(.bg){touch-action:none}
.pg [data-glass]:not(.bg){user-select:none;-webkit-user-select:none}
.sl .tr,.sl .th,.sw span,.tab i{display:none}
.sl input{position:absolute;inset:0;width:100%;height:100%;opacity:0;margin:0}
.pg .sw{width:76px;height:38px;padding:0;touch-action:none}
.pg .tab{position:relative;display:flex;padding:6px;border-radius:30px;touch-action:none;user-select:none;-webkit-user-select:none}
.tab .bg{position:absolute;inset:0;border-radius:30px}
.pg .tab button{flex:1;padding:18px 9px;color:transparent;text-shadow:none}
.mw{position:relative;display:flex;justify-content:flex-end;z-index:3}
#menu{position:absolute;right:0;top:68px;width:210px;padding:8px;display:flex;flex-direction:column;visibility:hidden}
.pg #menu button{display:flex;gap:10px;align-items:center;text-align:left;padding:13px 12px}
#menu svg{width:18px;height:18px;fill:transparent;stroke:currentColor;stroke-width:2;transition:fill .15s}
#menu button:active svg,#menu button:hover svg,#menu button:focus-visible svg{fill:currentColor}
#drop{position:absolute;left:0;top:0;width:100px;height:100px;border-radius:50%;touch-action:none;cursor:grab;z-index:4}
#play[hidden]~#drop{display:none}
.pg .r button,.pg .seg button,.pg input,#dots,#num,.card{color:transparent!important;text-shadow:none!important}
.pg input{caret-color:#152033}.pg input::placeholder{color:transparent}
.pg .seg [aria-pressed=true]{background:transparent}
fieldset{border:1px solid var(--acc);border-radius:12px;margin:12px 0}fieldset label{display:flex;gap:8px;align-items:center;min-height:40px}
#play.gerak *{transition:none!important}
#play.hc [data-glass]:not([data-glass^="{"]),#play.hc #menu{outline:2px solid #000}
#play.besar button,#play.besar input,#play.besar .card{font-size:17px}
#play button:focus-visible,#play input:focus-visible,.sl input:focus-visible{opacity:1;outline:3px solid #000;outline-offset:2px}
.sl input:focus-visible{opacity:.01}
</style><div id="stage" style="position:absolute;inset:0"><canvas id="c"></canvas><div id="play"><div class="pg">
<div class="mw"><button class="i" id="dots" data-glass aria-label="Menu lainnya" aria-haspopup="true" aria-expanded="false">⋯</button><div id="menu"></div></div>
<input type="search" data-glass placeholder="Cari sesuatu" aria-label="Cari">
<div class="r"><button data-glass data-say="Disimpan">Simpan</button><button data-glass data-say="Dibagikan">Bagikan</button><button class="i" data-glass data-say="Ditambahkan" aria-label="Tambah">+</button><button class="i" data-glass data-say="Disukai" aria-label="Suka">♥</button></div>
<div class="seg" data-glass><button aria-pressed="true">Hari</button><button aria-pressed="false">Minggu</button><button aria-pressed="false">Bulan</button></div>
<div class="sl" style="--v:40%"><div class="tr"></div><div class="th" data-glass='{"solid":"#fff","grow":1.4,"tint":0.04,"blur":0}'></div><input type="range" value="40" aria-label="Volume"></div>
<div class="r"><button class="sw" role="switch" aria-checked="true" aria-label="Wi-Fi"><span data-glass='{"solid":"#fff","grow":1.35,"tint":0.04,"blur":0}'></span></button><button class="sw" role="switch" aria-checked="false" aria-label="Mode senyap"><span data-glass='{"solid":"#fff","grow":1.35,"tint":0.04,"blur":0}'></span></button></div>
<div class="r" ><button class="i" data-glass data-n="-1" aria-label="Kurang">−</button><b id="num">1</b><button class="i" data-glass data-n="1" aria-label="Lebih">+</button></div>
<div class="card" data-glass><b>Notifikasi</b><div id="toast" aria-live="polite">Ketuk tombol mana saja untuk mencoba.</div></div>
<nav class="tab"><div class="bg" data-glass></div><i aria-hidden="true" data-glass='{"solid":"#fff","grow":1.2,"tint":0.04,"blur":0}'></i><button aria-pressed="true">Beranda</button><button aria-pressed="false">Cari</button><button aria-pressed="false">Profil</button></nav>
</div></div><div id="drop" aria-label="Tetesan uji, seret"></div></div>`;
const $id=id=>root.querySelector('#'+id);
const [stage,c,play,num,toast,dots,menu]=['stage','c','play','num','toast','dots','menu'].map($id);
const ctl=(o={})=>({checked:false,value:0,disabled:false,...o});
const gerak=ctl(),padat=ctl(),kontras=ctl(),besar=ctl(),tarik=ctl(),kunci=ctl(),lentur=ctl({value:1}),tebaltab=ctl({value:20}),aksen=ctl({value:'#2455e6'}),fps=ctl();
const P={"blur": 4.0, "clear": 0.94, "tint": 0.08, "hue": 215.0, "sat": 1.2, "grain": 0.0, "ior": 1.5, "thick": 45.0, "bevel": 42.0, "prof": 3.0, "gap": 25.0, "disp": 0.035, "refl": 1.0, "spec": 0.8, "light": 235.0, "shadow": 0.35, "w": 90.0, "h": 70.0, "round": 1.0, "merge": 40.0, "mass": 1.0, "drag": 260.0, "fric": 1.2, "grav": 0.0, "bounce": 0.7, "stiff": 180.0, "damp": 8.0, "stretch": 0.45, "cohes": 6.0};
const blobs=[],held=null,step=()=>{};
const ICON={none:'',plus:'M12 5v14M5 12h14',heart:'M12 20S4 15 4 9a4 4 0 0 1 8-1 4 4 0 0 1 8 1c0 6-8 11-8 11z',home:'M4 11l8-7 8 7v9h-5v-6H9v6H4z',search:'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4 4',play:'M8 5l11 7-11 7z',star:'M12 3l3 6 6 1-4.5 4 1 6-5.5-3-5.5 3 1-6L3 10l6-1z'};
const svgOf=k=>k==='none'?'':`<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[k]}"/></svg>`;

const TABS=options.tabs||[{label:'Beranda',icon:ICON.home},{label:'Cari',icon:ICON.search},{label:'Profil',icon:'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 21c1-8 15-8 16 0'}];
root.querySelectorAll('.tab button').forEach((b,i)=>b.textContent=TABS[i].label);
const gl=c.getContext('webgl2');
if(!gl)stage.textContent='Perangkat ini tidak mendukung WebGL2. Coba browser yang lebih baru.';
const VS=`#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0,1);}`;
const FS=`#version 300 es
precision highp float;
uniform sampler2D T;uniform vec2 R;uniform float S,blur,clearv,tint,hue,sat,grain,ior,thick,bevel,prof,gap,disp,refl,spec,light,shadow,w,h,roundv,merge,ui;
uniform vec4 B[5],Z[5];uniform int N;uniform vec3 A;uniform vec2 A2;uniform float solid;float gb,gt;out vec4 o;
float sd(vec2 p){float d=1e5;
for(int i=0;i<N;i++){vec2 hs=ui>.5?Z[i].xy:vec2(w,h)*S;float r=ui>.5?Z[i].z:min(hs.x,hs.y)*roundv;vec2 q=p-B[i].xy;vec2 a=B[i].zw;q=mat2(1.-a.x,-a.y,-a.y,1.+a.x)*q;
vec2 e=abs(q)-hs+r;float s=length(max(e,0.))+min(max(e.x,e.y),0.)-r;
float k=max(merge*S,.001),m=clamp(.5+.5*(d-s)/k,0.,1.);d=mix(d,s,m)-k*m*(1.-m);}return d;}
float height(vec2 p){float t=clamp(-sd(p)/(bevel*S),0.,1.);return thick*S*pow(max(1.-pow(1.-t,prof),0.),1./prof);}
float rnd(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
vec3 samp(vec2 p){float rad=gb*S;if(rad<.5)return textureLod(T,p/R,0.).rgb;
vec3 c=vec3(0);float lod=max(log2(rad*.32),0.),ws=0.;
int n=int(clamp(rad,12.,40.));for(int i=0;i<n;i++){float f=(float(i)+.5)/float(n),a=float(i)*2.39996,g=exp(-2.*f);
c+=textureLod(T,(p+vec2(cos(a),sin(a))*sqrt(f)*rad)/R,lod).rgb*g;ws+=g;}return c/ws;}
void main(){vec2 p=vec2(gl_FragCoord.x,R.y-gl_FragCoord.y);
float af=A.z>0.?smoothstep(A.z,A.z+34.*S,distance(p,A.xy)):1.;gb=mix(A2.x,blur,af);gt=mix(A2.y,tint,af);
vec2 L=vec2(cos(radians(light)),sin(radians(light)));
float d=sd(p);vec3 bg=textureLod(T,p/R,0.).rgb;
float sh=exp(-pow(max(sd(p+L*8.*S),0.)/(22.*S),2.));bg*=1.-shadow*.4*sh;
if(d>1.){o=ui>.5?vec4(0,0,0,shadow*.4*sh):vec4(bg,1);return;}
vec2 e=vec2(1.5,0);float z=height(p);
vec3 n=normalize(vec3(height(p-e.xy)-height(p+e.xy),height(p-e.yx)-height(p+e.yx),2.*e.x));
vec3 col;for(int i=0;i<3;i++){float eta=ior+float(i-1)*disp;
vec3 r=refract(vec3(0,0,-1),n,1./eta);vec2 off=r.xy/max(-r.z,.15)*(z+gap*S);
col[i]=samp(p+off)[i];}
float l=dot(col,vec3(.299,.587,.114));col=mix(vec3(l),col,sat);
vec3 tc=clamp(abs(mod(hue/60.+vec3(0,4,2),6.)-3.)-1.,0.,1.);
col=mix(col,tc,gt);col=mix(vec3(.82),col,clearv);
col+=(rnd(floor(p/S))-.5)*grain*.25;
float F0=pow((ior-1.)/(ior+1.),2.),F=F0+(1.-F0)*pow(1.-n.z,5.);
vec3 env=textureLod(T,(p+n.xy*120.*S)/R,4.).rgb*.6+.4;
col=mix(col,env,clamp(F*refl,0.,1.));
vec3 H=normalize(vec3(L*.7,1.));col+=spec*pow(max(dot(n,H),0.),60.);
col+=spec*.6*exp(-abs(d+1.5*S)/(1.5*S))*pow(abs(dot(normalize(n.xy+1e-5),L)),3.);
col=mix(col,vec3(.93),solid);o=ui>.5?vec4(col,clamp(.5-d,0.,1.)):vec4(mix(bg,col,clamp(.5-d,0.,1.)),1);}`;
const pr=gl.createProgram();
for(const [t,s] of [[gl.VERTEX_SHADER,VS],[gl.FRAGMENT_SHADER,FS]]){const sh=gl.createShader(t);gl.shaderSource(sh,s);gl.compileShader(sh);if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS))console.error(gl.getShaderInfoLog(sh));gl.attachShader(pr,sh)}
gl.linkProgram(pr);gl.useProgram(pr);
const U=n=>gl.getUniformLocation(pr,n);
gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());
gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
for(const a of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,a,gl.MIRRORED_REPEAT);

let W=1,H=1,S=1,photo=null;
const bg=document.createElement('canvas'),x=bg.getContext('2d');
var awake=0,busy=true,frames=0,since=0;
function wake(){awake=performance.now()+600}
for(const ev of ['pointerdown','pointerup','pointercancel','input','change','click','keydown','scroll','resize'])addEventListener(ev,wake,{capture:true,passive:true});
addEventListener('pointermove',e=>{if(e.buttons||e.pointerType==='touch'||e.target.closest?.('#menu'))wake()},{capture:true,passive:true});
function paint(){wake();bg.width=c.width;bg.height=c.height;
if(photo){const k=Math.max(bg.width/photo.width,bg.height/photo.height);x.drawImage(photo,(bg.width-photo.width*k)/2,(bg.height-photo.height*k)/2,photo.width*k,photo.height*k)}
else{x.setTransform(S,0,0,S,0,0);x.fillStyle='#f3efe4';x.fillRect(0,0,W,H);
['#ff5a36','#ffc21c','#12a37f','#2455e6','#7b3fd1'].forEach((col,i)=>{x.fillStyle=col;x.beginPath();x.arc((i*.27+.08)%1*W,(i*.41+.18)%1*H,55+i*12,0,7);x.fill()});
x.strokeStyle='#15203355';x.lineWidth=1;for(let i=0;i<Math.max(W,H);i+=28){x.beginPath();x.moveTo(i,0);x.lineTo(i,H);x.moveTo(0,i);x.lineTo(W,i);x.stroke()}
x.fillStyle='#152033';x.font='800 54px system-ui';for(let y=80;y<H;y+=150)x.fillText('kaca cair',24+(y%300)/4,y);x.setTransform(1,0,0,1,0,0)}
gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,bg);gl.generateMipmap(gl.TEXTURE_2D)}
const ro=new ResizeObserver(()=>{W=stage.clientWidth;H=stage.clientHeight;S=Math.min(devicePixelRatio||1,1.5);c.width=W*S;c.height=H*S;gl.viewport(0,0,c.width,c.height);paint()});ro.observe(stage);
const loc={};['R','S','N','B','blur','clear','tint','hue','sat','grain','ior','thick','bevel','prof','gap','disp','refl','spec','light','shadow','w','h','round','merge'].forEach(k=>loc[k]=U(k==='clear'?'clearv':k==='round'?'roundv':k));
let last=0,acc=0;
function frame(t){acc+=Math.min((t-last)/1000,.05);last=t;while(acc>=1/240){step(1/240);acc-=1/240}
if(gerak.checked)for(const o of blobs)o.a=o.b=o.va=o.vb=0;
const now=performance.now();
if(play.hidden&&(held||blobs.some(o=>Math.abs(o.vx)+Math.abs(o.vy)>10||Math.abs(o.va)+Math.abs(o.vb)>.02)))wake();
if(now-since>500){fps.textContent=frames?Math.round(frames*1000/(now-since))+' fps':'Diam, hemat daya';frames=0;since=now}
if(!busy&&now>awake){raf=requestAnimationFrame(frame);return}
busy=false;frames++;
for(const k in P)if(loc[k])gl.uniform1f(loc[k],P[k]);
gl.uniform2f(loc.R,c.width,c.height);gl.uniform1f(loc.S,S);gl.uniform1i(loc.N,play.hidden?blobs.length:0);
const a=new Float32Array(20);blobs.forEach((o,i)=>a.set([o.x*S,o.y*S,o.a,o.b],i*4));gl.uniform4fv(loc.B,a);
gl.uniform1f(U('ui'),0);gl.uniform1f(U('solid'),padat.checked?.8:0);gl.drawArrays(gl.TRIANGLES,0,3);if(!play.hidden)drawUI();
for(const o of blobs)o.el.style.transform=`translate(${o.x}px,${o.y}px) translate(-50%,-50%) matrix(${1+o.a},${o.b},${o.b},${1-o.a},0,0)`;raf=requestAnimationFrame(frame)}
const $=s=>play.querySelector(s),nav=$('.tab'),tabs=[...nav.querySelectorAll('button')],range=$('.sl input'),slide=$('.sl');
const spr=(x=0)=>({x,v:0,t:x});
const run=(s,dt,k,d)=>{if(gerak.checked){s.x=s.t;s.v=0;return}if(Math.abs(s.v)>.01||Math.abs(s.t-s.x)>.002)busy=true;for(;dt>0;dt-=.004){const h=Math.min(dt,.004);s.v+=(k*(s.t-s.x)-d*s.v)*h;s.x+=s.v*h}};
const tab={pos:spr(0),a:spr(),down:false,now:0},vol={a:spr(),down:false};
const sws=[...play.querySelectorAll('.sw')].map(el=>({el,pos:spr(el.ariaChecked==='true'?1:0),a:spr(),down:false,drag:false,x0:0,p0:0}));
const stat=[...play.querySelectorAll('[data-glass]')].filter(el=>!el.dataset.glass).map(el=>({el,a:spr(),down:false}));
for(const q of stat)if(!q.el.classList.contains('bg'))q.el.addEventListener('pointerdown',()=>q.down=true);
const mark=i=>{if(i===tab.now)return;tab.now=i;emit('tab',i);tabs.forEach((t,n)=>t.setAttribute('aria-pressed',n===i));toast.textContent=tabs[i].textContent+' dipilih'};
const flip=(q,on)=>{q.el.setAttribute('aria-checked',on);emit('switch',{label:q.el.ariaLabel,on});q.pos.t=on?1:0;toast.textContent=q.el.ariaLabel+(on?' aktif':' mati')};
play.onclick=e=>{const b=e.target.closest('button');if(!b)return;const q=sws.find(s=>s.el===b);
if(q){if(q.skip){q.skip=false;return}flip(q,b.ariaChecked!=='true')}
else if(b.dataset.n){num.textContent=Math.max(0,+num.textContent + +b.dataset.n)}
else if(b.closest('.tab')){if(!e.detail){const i=tabs.indexOf(b);mark(i);tab.pos.t=i}}
else if(b.hasAttribute('aria-pressed')){for(const s of b.parentNode.children)s.setAttribute('aria-pressed',s===b);toast.textContent=b.textContent+' dipilih'}
else if(b.dataset.say)toast.textContent=b.dataset.say};
const finger=e=>{const r=nav.getBoundingClientRect(),w=(r.width-12)/3;tab.pos.t=Math.max(0,Math.min(2,(e.clientX-r.left-6)/w-.5));mark(Math.round(tab.pos.t))};
nav.addEventListener('pointerdown',e=>{tab.down=true;nav.setPointerCapture(e.pointerId);finger(e)});
nav.addEventListener('pointermove',e=>{if(tab.down)finger(e)});
range.addEventListener('pointerdown',()=>vol.down=true);
for(const q of sws){q.el.addEventListener('pointerdown',e=>{q.down=true;q.drag=false;q.x0=e.clientX;q.p0=q.pos.x;q.el.setPointerCapture(e.pointerId)});
q.el.addEventListener('pointermove',e=>{if(!q.down)return;const d=e.clientX-q.x0;if(Math.abs(d)>2)q.drag=true;if(q.drag)q.pos.t=Math.max(0,Math.min(1,q.p0+d/26))})}
const release=()=>{if(tab.down){tab.down=false;tab.pos.t=tab.now}vol.down=false;
for(const q of sws){if(q.down&&q.drag){flip(q,q.pos.t>.5);q.skip=true;setTimeout(()=>q.skip=false,50)}q.down=false}
for(const q of stat)q.down=false};
addEventListener('pointerup',release);addEventListener('pointercancel',release);

for(const [ic,t] of options.menu||[['star','Favoritkan'],['search','Cari di sini'],['home','Ke beranda'],['heart','Sukai']]){const b=document.createElement('button');b.innerHTML=svgOf(ic);b.append(t);b.dataset.say=t;menu.appendChild(b)}
const mn={open:false,x:spr(),y:spr()},others=[...play.querySelector('.pg').children].slice(1);
const setMenu=v=>{mn.open=v;dots.setAttribute('aria-expanded',v)};
play.addEventListener('click',e=>setMenu(!!e.target.closest('#dots')&&!mn.open));
addEventListener('keydown',e=>{if(e.key==='Escape')setMenu(false)});
// tetesan ditarik keluar dari tombol, lehernya meregang lalu putus, baru melebar jadi menu
function drawMenu(dt,rect){mn.x.t=mn.y.t=mn.open?1:0;
const k=P.stiff/P.mass,q=Math.min(.9,.48+P.damp/80),kx=k*(mn.open?.85:.4),ky=k*(mn.open?.45:1.3);
run(mn.x,dt,kx,2*Math.sqrt(kx)*q);run(mn.y,dt,ky,2*Math.sqrt(ky)*(mn.open?q:.95));
const go=mn.x.x,grow=mn.y.x,cl=v=>Math.max(0,Math.min(1,v)),show=mn.open||Math.abs(go)>.02||Math.abs(grow)>.02||Math.abs(mn.x.v)>.2,was=mn.show;mn.show=show;
menu.style.visibility=show?'visible':'hidden';menu.style.opacity=cl((grow-.1)/.5);menu.style.filter=`blur(${8*(1-cl(grow))}px)`;menu.style.transform='';menu.style.pointerEvents=mn.open?'auto':'none';
dots.style.opacity=show?cl(1-Math.max(go,grow)*5):1;
const b=rect(dots),r=rect(menu);
for(const el of others){const o=rect(el),hit=show&&o.y<r.y+r.h&&o.y+o.h>r.y;el.style.opacity=hit?cl(1-go*1.4):1}
if(!show&&!was)return;
for(const n in P)if(loc[n])gl.uniform1f(loc[n],P[n]);
gl.uniform1f(U('solid'),padat.checked?.8:0);
// tombol itu sendiri yang meleleh: satu badan utama, sisa tombol, dan leher cair di antaranya
const lerp=(a,z,t)=>a+(z-a)*t,g2=Math.max(0,grow),t=cl(grow),bx=b.x+b.w/2,by=b.y+b.h/2,br=b.w/2;
const hw=Math.max(8,lerp(br,r.w/2,g2)),hh=Math.max(8,lerp(br,r.h/2,g2)),cx=lerp(bx,r.x+r.w/2,go),cy=lerp(by,r.y+r.h/2,go);
const wave=Math.sin(Math.PI*cl(go)),long=-Math.min(Math.abs(mn.x.v)*.11,.3);
// isi menu dan ikon ikut bergerak, mengecil, dan melar bersama badan cairnya
menu.style.transform=`translate(${cx-r.x-r.w/2}px,${cy-r.y-r.h/2}px) scale(${2*hw/r.w},${2*hh/r.h*(1-long)})`;
dots.style.translate=`${cx-bx}px ${cy-by}px`;
const B=[cx*S,cy*S,long,0],Z=[hw*S,hh*S,lerp(Math.min(hw,hh),Math.min(hw,hh,26),t)*S,0];
const blob=(x,y,rad)=>{if(rad>1){B.push(x*S,y*S,0,0);Z.push(rad*S,rad*S,rad*S,0)}};
// membuka: sisa tombol tertinggal lalu habis. menutup: hanya badan menu, ujungnya menjulur ke posisi tombol
if(mn.open){blob(bx,by,br*cl(1-go*1.15));blob(lerp(bx,cx,.55),lerp(by,cy,.45),16*wave)}
else blob(lerp(cx,bx,.45*wave),lerp(cy,by,.6*wave),Math.min(hw,hh)*.6*wave);
const bev=lerp(Math.min(P.bevel,br*.6),Math.min(P.bevel,22),t);
gl.uniform1i(loc.N,B.length/4);gl.uniform1f(loc.merge,80*wave);gl.uniform1f(loc.bevel,bev);gl.uniform1f(loc.thick,P.thick*bev/P.bevel);
gl.uniform4fv(U('B[0]'),B);gl.uniform4fv(U('Z[0]'),Z);
const x0=Math.min(b.x,cx-hw)-60,y0=Math.min(b.y,cy-hh)-60,x1=Math.max(b.x+b.w,cx+hw)+60,y1=Math.max(b.y+b.h,cy+hh)+60;
gl.scissor(x0*S,c.height-y1*S,(x1-x0)*S,(y1-y0)*S);gl.drawArrays(gl.TRIANGLES,0,3);
gl.uniform1i(loc.N,1);gl.uniform1f(loc.merge,0)}
// tetesan uji bebas: membiaskan semua yang ada di bawahnya, termasuk kaca dan teks
const dp={x:spr(60),y:spr(330),a:spr(),b:spr(),down:false,ox:0,oy:0};
drop1=$id('drop');
drop1.addEventListener('pointerdown',e=>{const r=c.getBoundingClientRect();dp.down=true;dp.ox=dp.x.x-(e.clientX-r.left);dp.oy=dp.y.x-(e.clientY-r.top);drop1.setPointerCapture(e.pointerId)});
drop1.addEventListener('pointermove',e=>{if(!dp.down)return;const r=c.getBoundingClientRect();dp.x.t=Math.max(0,Math.min(r.width,e.clientX-r.left+dp.ox));dp.y.t=Math.max(0,Math.min(r.height,e.clientY-r.top+dp.oy))});
for(const ev of ['pointerup','pointercancel'])drop1.addEventListener(ev,()=>dp.down=false);
const words=[...play.querySelectorAll('.r button,.seg button,#dots,#num,.card b,#toast,.pg input[type=search]')];
function drawDrop(dt,rect){g.setTransform(1,0,0,1,0,0);g.drawImage(c,0,0);g.setTransform(S,0,0,S,0,0);
g.textBaseline='middle';
for(const el of words){let al=1;for(let e=el;e!==play;e=e.parentElement)if(e.style.opacity!=='')al*=+e.style.opacity;
const r=rect(el),left=el.matches('.card b,#toast,input'),x=el.matches('input')?r.x+18:left?r.x:r.x+r.w/2;g.globalAlpha=al;
if(el.matches('.seg [aria-pressed=true]'))box(r.x,r.y,r.w,r.h,'#ffffff99');
g.fillStyle=kontras.checked?'#000':'#152033';g.textAlign=left?'left':'center';g.font=`600 ${(el.matches('.i')?20:14)+(besar.checked?3:0)}px system-ui`;
g.fillText(el.matches('input')?el.value||el.placeholder:el.textContent,x,r.y+r.h/2)}
g.globalAlpha=1;g.setTransform(1,0,0,1,0,0);
gl.bindTexture(gl.TEXTURE_2D,compTex);gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,comp);glassOff();gl.drawArrays(gl.TRIANGLES,0,3);glassOn();
const k=P.stiff/P.mass,px=dp.x.x,py=dp.y.x,f=P.drag/P.mass;
for(const s of [dp.x,dp.y])run(s,dt,f,1.4*Math.sqrt(f));
const vx=dt?(dp.x.x-px)/dt:0,vy=dt?(dp.y.x-py)/dt:0,sp=Math.hypot(vx,vy),am=sp&&!gerak.checked?Math.min(sp/2000,.35)*P.stretch/(sp*sp):0;
dp.a.t=am*(vx*vx-vy*vy);dp.b.t=am*2*vx*vy;for(const s of [dp.a,dp.b])run(s,dt,k,Math.max(P.damp/P.mass,4));
drop1.style.transform=`translate(${dp.x.x-50}px,${dp.y.x-50}px)`;
for(const n in P)if(loc[n])gl.uniform1f(loc[n],P[n]);
if(options.testDrop)lens(dp.x.x-50,dp.y.x-50,100,100,50,1,dp.a.x,dp.b.x)}
var drop1;
const comp=document.createElement('canvas'),g=comp.getContext('2d');
const bgTex=gl.getParameter(gl.TEXTURE_BINDING_2D),compTex=gl.createTexture();
gl.bindTexture(gl.TEXTURE_2D,compTex);gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
for(const a of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,a,gl.MIRRORED_REPEAT);
gl.bindTexture(gl.TEXTURE_2D,bgTex);
const box=(x,y,w,h,fill)=>{g.fillStyle=fill;g.beginPath();g.roundRect(x,y,w,h,Math.min(w,h)/2);g.fill()};
const rgb=v=>[1,3,5].map(i=>parseInt(v.slice(i,i+2),16));
const tint2=t=>{const a=rgb(aksen.value);return `rgb(${[21,32,51].map((v,i)=>Math.round(v+(a[i]-v)*t))})`};
aksen.oninput=()=>play.style.setProperty('--aksen',aksen.value);
const apply=()=>{play.classList.toggle('gerak',gerak.checked);play.classList.toggle('hc',kontras.checked);play.classList.toggle('besar',besar.checked);wake()};
for(const [el,m] of [[gerak,'(prefers-reduced-motion: reduce)'],[padat,'(prefers-reduced-transparency: reduce)'],[kontras,'(prefers-contrast: more)'],[besar,'not all']]){el.checked=matchMedia(m).matches;el.onchange=apply}
apply();
kunci.checked=false;tebaltab.disabled=true;kunci.onchange=()=>tebaltab.disabled=!kunci.checked;
const tip={x:0,y:0};
tarik.checked=false;lentur.disabled=true;tarik.onchange=()=>{play.classList.toggle('pull',tarik.checked);lentur.disabled=!tarik.checked};
for(const ev of ['pointerdown','pointermove'])addEventListener(ev,e=>{tip.x=e.clientX;tip.y=e.clientY},true);
function lens(x,y,w,h,rad,knob,da=0,db=0,fix=0){const hw=w/2,hh=h/2,min=Math.min(hw,hh),bev=Math.min(P.bevel,min*(knob?.9:.6)),f=bev/P.bevel,m=64;
gl.scissor((x-m)*S,c.height-(y+h+m)*S,(w+2*m)*S,(h+2*m)*S);
gl.uniform1f(loc.w,hw);gl.uniform1f(loc.h,hh);gl.uniform1f(loc.round,Math.min(1,rad/min)*P.round);
gl.uniform1f(loc.bevel,bev);gl.uniform1f(loc.thick,P.thick*f);gl.uniform1f(loc.gap,P.gap*(knob?f:1));
gl.uniform1f(loc.blur,knob?0:P.blur);gl.uniform1f(loc.tint,knob?0:P.tint);if(knob){const s=knob;gl.uniform1f(loc.clear,1);gl.uniform1f(loc.grain,0);
// kekuatan optik ikut transisi, jadi distorsi memudar halus sampai nol
gl.uniform1f(loc.thick,(fix||P.thick*f)*s);gl.uniform1f(loc.gap,P.gap*f*s);gl.uniform1f(loc.sat,1+(P.sat-1)*s);
for(const n of ['spec','refl','shadow'])gl.uniform1f(loc[n],P[n]*s)}
gl.uniform1f(U('solid'),!knob&&padat.checked?.8:0);
gl.uniform4f(U('Z[0]'),hw*S,hh*S,Math.min(min,rad)*P.round*S,0);
gl.uniform4f(U('B[0]'),(x+hw)*S,(y+hh)*S,da,db);gl.drawArrays(gl.TRIANGLES,0,3)}
function glassOn(){gl.enable(gl.BLEND);gl.blendFuncSeparate(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA,gl.ZERO,gl.ONE);gl.enable(gl.SCISSOR_TEST);gl.uniform1f(U('ui'),1);gl.uniform1i(loc.N,1);gl.uniform1f(loc.merge,0)}
function glassOff(){gl.disable(gl.BLEND);gl.disable(gl.SCISSOR_TEST);gl.uniform1f(U('ui'),0);gl.uniform1i(loc.N,0)}
let then=0;
function drawUI(){const now=performance.now(),dt=Math.min((now-then)/1000,.033);then=now;
const cr=c.getBoundingClientRect(),rect=el=>{const r=el.getBoundingClientRect();return{x:r.left-cr.left,y:r.top-cr.top,w:r.width,h:r.height}};
// kaca di bawah kaca: render dulu container yang menyusut seukuran indikator saat diam
const ta=Math.max(0,Math.min(1,tab.a.x)),td=6*ta;
if(ta>.002){const nr=rect(nav);glassOff();gl.drawArrays(gl.TRIANGLES,0,3);glassOn();lens(nr.x+td,nr.y+td,nr.w-2*td,nr.h-2*td,30,false);glassOff();
const u=drawUI.under||(drawUI.under=document.createElement('canvas'));u.width=c.width;u.height=c.height;u.getContext('2d').drawImage(c,0,0)}
// lapisan 1: latar dan kaca diam
glassOff();gl.drawArrays(gl.TRIANGLES,0,3);glassOn();
for(const q of stat){q.a.t=q.down?1:0;run(q.a,dt,P.stiff/P.mass,Math.max(P.damp/P.mass,8));
const wide=q.el.offsetWidth>150,k=1+q.a.x*(wide?.02:.08)*(.5+P.stretch),es=q.el.style;
es.transform=es.translate=es.scale='';const r=rect(q.el); // ukur posisi asli dulu
let ux=0,uy=0;if(q.down&&tarik.checked&&!gerak.checked){const dx=tip.x-cr.left-r.x-r.w/2,dy=tip.y-cr.top-r.y-r.h/2,f=.55*lentur.value/(1+Math.hypot(dx,dy)/90);ux=dx*f;uy=dy*f}
q.px=q.px||spr();q.py=q.py||spr();q.px.t=ux;q.py.t=uy;
for(const s of [q.px,q.py])run(s,dt,P.stiff*2/P.mass,Math.max(P.damp*1.6/P.mass,11));
const pull=Math.min(.65,Math.min(Math.hypot(q.px.x,q.py.x)/(60*Math.max(1,+lentur.value)),wide?.08:.35)*Math.min(1,P.stretch*1.8)*lentur.value),ang=2*Math.atan2(q.py.x,q.px.x),da=pull*Math.cos(ang),db=pull*Math.sin(ang),mx=q.px.x*.6,my=q.py.x*.6;
es.translate=`${mx}px ${my}px`;es.scale=k;es.transform=`matrix(${1+da},${db},${db},${1-da},0,0)`;
if(!(q.el===dots&&mn.show))lens(r.x-r.w*(k-1)/2+mx,r.y-r.h*(k-1)/2+my,r.w*k,r.h*k,q.rad??=parseFloat(getComputedStyle(q.el).borderTopLeftRadius)||0,false,da,db)}
// lapisan 2: isi yang berada di belakang kenop
if(comp.width!==c.width||comp.height!==c.height){comp.width=c.width;comp.height=c.height}g.drawImage(c,0,0);g.setTransform(S,0,0,S,0,0);
const knobs=[],knob=(st,on,x,y,w,h,gx,gy)=>{// fluid: melar searah gerak, lalu bergoyang saat berhenti
const mid=x+w/2,vx=dt>0&&st.lx!==undefined?(mid-st.lx)/dt:0;st.lx=mid;st.def=st.def||spr();st.def.t=(gerak.checked?0:Math.min(Math.abs(vx)/1200,.6)*P.stretch);
run(st.def,dt,P.stiff*1.5/P.mass,Math.max(P.damp*1.6/P.mass,10));const d=Math.max(-.3,Math.min(.35,st.def.x));
st.a.t=on?1:0;run(st.a,dt,st.a.t?700:480,st.a.t?46:44);const a=Math.max(0,Math.min(1,st.a.x)),W2=w*(1+a*gx)*(1+d*a),H2=h*(1+a*gy)*(1-d*.6*a);knobs.push({a,x:x-(W2-w)/2,y:y-(H2-h)/2,w:W2,h:H2})};
const s=rect(slide),v=range.value/100,cx=s.x+28+v*(s.w-56);
box(s.x,s.y+19,s.w,6,'#15203333');box(s.x,s.y+19,Math.max(6,cx-s.x),6,'#2455e6');
knob(vol,vol.down,cx-28,s.y+6,56,32,.4,.45);
for(const q of sws){if(q.drag&&q.down){q.pos.x=q.pos.t;q.pos.v=0}else run(q.pos,dt,800,52);const r=rect(q.el),p=Math.max(0,Math.min(1,q.pos.x)),mix=(a,b)=>Math.round(a+(b-a)*p);
box(r.x,r.y,r.w,r.h,`rgba(${mix(120,18)},${mix(130,163)},${mix(150,127)},${.45+.55*p})`);
knob(q,q.down,r.x+3+q.pos.x*26,r.y+3,44,32,.28,.34)}
run(tab.pos,dt,380,36);const n=rect(nav),tw=(n.w-12)/3;
// satu garis tepat di tepi kaca container, supaya biasannya terlihat
g.lineWidth=1;g.strokeStyle='#15203355';g.beginPath();g.roundRect(n.x+.5,n.y+.5,n.w-1,n.h-1,n.h/2);g.stroke();
knob(tab,tab.down||Math.abs(tab.pos.t-tab.pos.x)>.08,n.x+6+tab.pos.x*tw,n.y+6,tw,n.h-12,.2,.4);
const white=k=>{g.globalAlpha=1-k.a;g.shadowColor='#0004';g.shadowBlur=8*S;box(k.x,k.y,k.w,k.h,'#fff');g.shadowBlur=0;g.globalAlpha=1};
const tk=knobs[knobs.length-1];
if(ta>.002){g.save();g.beginPath();g.roundRect(tk.x,tk.y,tk.w,tk.h,tk.h/2);g.clip();
g.setTransform(1,0,0,1,0,0);g.drawImage(drawUI.under,0,0);g.setTransform(S,0,0,S,0,0);
g.lineWidth=1.5;g.strokeStyle='#15203366';g.beginPath();g.roundRect(n.x+td,n.y+td,n.w-2*td,n.h-2*td,n.h/2);g.stroke();g.restore()}
knobs.slice(0,-1).forEach(white);
if(tk.a<.998){const sm=drawUI.sm||(drawUI.sm=document.createElement('canvas'));sm.width=Math.ceil(c.width/5);sm.height=Math.ceil(c.height/5);
sm.getContext('2d').drawImage(comp,0,0,sm.width,sm.height);
g.save();g.globalAlpha=1-tk.a;g.beginPath();g.roundRect(tk.x,tk.y,tk.w,tk.h,tk.h/2);g.clip();g.setTransform(1,0,0,1,0,0);g.drawImage(sm,0,0,c.width,c.height);g.setTransform(S,0,0,S,0,0);
box(tk.x,tk.y,tk.w,tk.h,'#ffffff40');g.restore()}
g.font=`600 ${besar.checked?17:14}px system-ui`;g.textAlign='center';g.textBaseline='middle';g.fillStyle='#152033';
g.strokeStyle='#152033';g.lineWidth=2;g.lineCap=g.lineJoin='round';
const icons2=solid=>tabs.forEach((t,i)=>{const tx=n.x+6+(i+.5)*tw,ty=n.y+n.h/2;
g.fillStyle=g.strokeStyle=solid?aksen.value:'#152033';g.lineWidth=2;
g.save();g.translate(tx-11,ty-20);g.scale(.92,.92);
const path=new Path2D(TABS[i].icon);
if(solid)g.fill(path);g.stroke(path);
if(solid&&TABS[i].icon===ICON.search){g.strokeStyle='#fff';g.lineWidth=1.6;g.beginPath();g.arc(11,11,3.8,Math.PI,Math.PI*1.5);g.stroke()}
g.restore();
g.fillStyle=solid?aksen.value:'#152033';g.fillText(t.textContent,tx,ty+13)});
icons2(false);g.save();g.beginPath();g.roundRect(tk.x,tk.y,tk.w,tk.h,tk.h/2);g.clip();icons2(true);g.restore();
g.setTransform(1,0,0,1,0,0);
// lapisan 3: kenop kaca membiaskan semua yang di bawahnya
gl.bindTexture(gl.TEXTURE_2D,compTex);gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,comp);if(mn.open||mn.show||!drawUI.mip){gl.generateMipmap(gl.TEXTURE_2D);drawUI.mip=true}glassOff();gl.drawArrays(gl.TRIANGLES,0,3);glassOn();
for(const k of knobs)if(k.a>.002)lens(k.x,k.y,k.w,k.h,k.h/2,k.a,0,0,kunci.checked&&k===knobs[knobs.length-1]?+tebaltab.value:0);
drawMenu(dt,rect);
drawDrop(dt,rect);
glassOff();gl.bindTexture(gl.TEXTURE_2D,bgTex)}

play.addEventListener('click',e=>{const b=e.target.closest('button[data-say]');if(b)emit(b.closest('#menu')?'menu':'press',b.dataset.say)});
range.addEventListener('input',()=>emit('slider',+range.value));
play.addEventListener('pointermove',wake);
function set(next={}){
  const map={accent:[aksen,'value'],reduceMotion:[gerak,'checked'],reduceTransparency:[padat,'checked'],highContrast:[kontras,'checked'],largeText:[besar,'checked'],pull:[tarik,'checked'],pullAmount:[lentur,'value']};
  for(const [k,v] of Object.entries(next)){
    if(k in P)P[k]=v;
    else if(map[k])map[k][0][map[k][1]]=v;
    else if(k==='tabThickness'){kunci.checked=v!=null;tebaltab.value=v??20;}
  }
  // Efek samping yang biasanya dipicu event input asli, dijalankan juga di sini
  // supaya set() dari luar (panel pengaturan) benar-benar mengubah tampilan.
  aksen.oninput&&aksen.oninput();tebaltab.disabled=!kunci.checked;lentur.disabled=!tarik.checked;
  play.classList.toggle('pull',tarik.checked);apply();
}
function background(src){
  if(!src){photo=null;paint();return;}
  const im=new Image();im.crossOrigin='anonymous';im.onload=()=>{if(!dead){photo=im;paint();}};im.src=src;
}
if(!options.testDrop)$id('drop').remove();
set(options.settings);
if(options.background)background(options.background);
raf=requestAnimationFrame(t=>{last=t;raf=requestAnimationFrame(frame);});
return{set,background,get settings(){return{...P};},destroy(){dead=true;cancelAnimationFrame(raf);ro.disconnect();offs.forEach(f=>f());root.innerHTML='';gl.getExtension('WEBGL_lose_context')?.loseContext();}};
}
