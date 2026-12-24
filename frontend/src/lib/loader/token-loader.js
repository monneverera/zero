/* =========================================================
   token-loader.js  (modul loader animasi, tanpa dependensi)

   10 style: dots, pulse, bars, orbit, arc, blob, shimmer, drop, lines, grid
   Semua bisa dikustom: ukuran, warna (gradient), kecepatan, easing, jumlah,
   jarak, ketebalan, amplitudo, stagger, arah, bentuk, opasitas minimum,
   blur, glow, label (posisi, font, animasi), kartu pembungkus, pause.

   Pakai:
     import { createLoader } from './token-loader.js';
     const loader = createLoader(el, { style: 'orbit', color: '#10a37f', label: 'Berpikir' });
     loader.update({ speed: 700 });      // ubah live
     loader.setStyle('bars');            // ganti style (warna/label tetap)
     loader.hide();                      // fade out lalu dilepas dari DOM
     loader.destroy();

   CSS disuntik otomatis (satu tag <style id="tl-css">), semua class berawalan
   "tl-", jadi aman dipakai bersama CSS Modules. Aman untuk SSR: tidak
   menyentuh document saat di-import.
   ========================================================= */

const CSS_ID = 'tl-css';

export const EASINGS = {
  smooth: 'cubic-bezier(.4, 0, .2, 1)',
  'ease-in-out': 'ease-in-out',
  linear: 'linear',
  spring: 'cubic-bezier(.34, 1.56, .64, 1)',
  bounce: 'cubic-bezier(.68, -.55, .27, 1.55)',
  gravity: 'cubic-bezier(.5, 0, .9, .4)',
  snap: 'cubic-bezier(.7, 0, .3, 1)',
};

export const FONTS = {
  system: 'system-ui, -apple-system, "Segoe UI", Roboto, sans-serif',
  serif: 'Georgia, "Times New Roman", serif',
  mono: 'ui-monospace, "SF Mono", Menlo, Consolas, monospace',
  rounded: 'ui-rounded, "SF Pro Rounded", "Varela Round", Nunito, system-ui, sans-serif',
};

export const DEFAULTS = {
  style: 'dots',
  size: 36,            // px, ukuran dasar animasi
  count: 3,            // jumlah elemen (titik, batang, garis, ring, ...)
  gap: 6,              // px, jarak antar elemen
  thickness: 4,        // px, tebal garis / ring / batang
  length: 0.3,         // 0.1 - 0.95, panjang busur (arc)
  spread: 1,           // pengali amplitudo (tinggi lompat, radius, jangkauan, deformasi)
  speed: 1000,         // ms per siklus
  easing: 'smooth',    // lihat EASINGS
  stagger: 0.12,       // 0 - 0.5, selisih fase antar elemen (pecahan siklus)
  minOpacity: 0.25,    // 0 - 1, opasitas terendah
  shape: 'round',      // round | square | pill
  direction: 'normal', // normal | reverse | alternate
  color: '#10a37f',
  color2: '',          // kosong = tanpa gradient
  glow: 0,             // px
  glowColor: '',       // kosong = ikut color
  blur: 0,             // px
  label: '',
  labelPos: 'right',   // right | left | bottom | top
  labelSize: 14,
  labelWeight: 500,
  labelFont: 'system',
  labelColor: '',
  labelAnim: 'none',   // none | shimmer | dots | pulse
  card: false,
  cardBg: '',
  cardPadding: 14,
  cardRadius: 24,
  paused: false,
  reduceMotion: true,  // hormati prefers-reduced-motion
};

/* ------------------------------------------------------------------
   Registry style. "use" = kunci kontrol yang relevan untuk style itu.
   "text: true" = labelnya sendiri yang dianimasikan (tanpa grafik).
   ------------------------------------------------------------------ */
export const STYLES = {
  dots: {
    name: 'Dots', desc: 'Titik melompat bergantian',
    defaults: { size: 36, count: 3, gap: 6, speed: 900, easing: 'smooth', spread: 1, stagger: 0.15, shape: 'round' },
    use: ['size', 'count', 'gap', 'shape', 'spread', 'speed', 'easing', 'stagger', 'minOpacity', 'direction'],
    ranges: { count: { min: 1, max: 10 } }, labels: { spread: 'Tinggi lompat' },
  },
  pulse: {
    name: 'Pulse', desc: 'Gelombang ring memancar dari inti',
    defaults: { size: 44, count: 2, thickness: 3, speed: 1600, easing: 'ease-in-out', spread: 1, stagger: 0.5, shape: 'round' },
    use: ['size', 'count', 'thickness', 'shape', 'spread', 'speed', 'easing', 'stagger', 'direction'],
    ranges: { count: { min: 1, max: 5 } }, labels: { spread: 'Jangkauan gelombang' },
  },
  bars: {
    name: 'Bars', desc: 'Batang equalizer naik turun',
    defaults: { size: 32, count: 5, gap: 4, thickness: 4, speed: 900, easing: 'ease-in-out', spread: 1, stagger: 0.1, shape: 'round' },
    use: ['size', 'count', 'gap', 'thickness', 'shape', 'spread', 'speed', 'easing', 'stagger', 'minOpacity', 'direction'],
    ranges: { count: { min: 2, max: 16 } }, labels: { spread: 'Tinggi batang' },
  },
  orbit: {
    name: 'Orbit', desc: 'Titik berputar membentuk ekor komet',
    defaults: { size: 40, count: 5, thickness: 4, speed: 1300, easing: 'smooth', spread: 1, stagger: 0.07, shape: 'round' },
    use: ['size', 'count', 'thickness', 'shape', 'spread', 'speed', 'easing', 'stagger', 'direction'],
    ranges: { count: { min: 1, max: 10 } }, labels: { spread: 'Radius orbit' },
  },
  arc: {
    name: 'Arc', desc: 'Busur spinner klasik dengan trek tipis',
    defaults: { size: 32, thickness: 3, length: 0.3, speed: 900, easing: 'linear' },
    use: ['size', 'thickness', 'length', 'speed', 'easing', 'direction'],
  },
  blob: {
    name: 'Blob', desc: 'Gumpalan gradient yang berubah bentuk',
    defaults: { size: 44, count: 2, speed: 4200, easing: 'ease-in-out', spread: 1, stagger: 0.18, blur: 1 },
    use: ['size', 'count', 'spread', 'speed', 'easing', 'stagger', 'direction'],
    ranges: { count: { min: 1, max: 3 } }, labels: { spread: 'Deformasi' },
  },
  shimmer: {
    name: 'Shimmer', desc: 'Teks dengan kilau yang menyapu',
    text: true,
    defaults: { label: 'Berpikir', labelSize: 18, labelWeight: 600, speed: 1800, easing: 'linear', minOpacity: 0.35 },
    use: ['speed', 'easing', 'minOpacity', 'direction'],
  },
  drop: {
    name: 'Drop', desc: 'Huruf jatuh besar ke kecil lalu napak (gaya token)',
    text: true,
    defaults: { label: 'Berpikir', labelSize: 20, labelWeight: 600, speed: 1900, easing: 'smooth', spread: 1, stagger: 0.05 },
    use: ['spread', 'speed', 'easing', 'stagger', 'direction'],
    labels: { spread: 'Tinggi jatuh', stagger: 'Jeda antar huruf' },
  },
  lines: {
    name: 'Lines', desc: 'Garis skeleton dengan sapuan cahaya',
    defaults: { size: 36, count: 3, gap: 8, thickness: 10, speed: 1500, easing: 'linear', stagger: 0.12, minOpacity: 0.18 },
    use: ['size', 'count', 'gap', 'thickness', 'speed', 'easing', 'stagger', 'minOpacity', 'direction'],
    ranges: { count: { min: 1, max: 6 } }, labels: { size: 'Panjang garis' },
  },
  grid: {
    name: 'Grid', desc: 'Kotak-kotak menyala berombak diagonal',
    defaults: { size: 34, count: 3, gap: 3, speed: 1200, easing: 'ease-in-out', stagger: 0.09, shape: 'square' },
    use: ['size', 'count', 'gap', 'shape', 'speed', 'easing', 'stagger', 'minOpacity', 'direction'],
    ranges: { count: { min: 2, max: 6 } }, labels: { count: 'Ukuran grid' },
  },
};

/* ------------------------------------------------------------------
   Skema kontrol (dipakai playground; berguna juga kalau kamu mau
   bikin panel pengaturan sendiri). controlsFor(style) menyaring yang relevan.
   ------------------------------------------------------------------ */
export const CONTROLS = [
  { key: 'size', label: 'Ukuran', group: 'Bentuk', type: 'range', min: 12, max: 120, step: 1, unit: 'px' },
  { key: 'count', label: 'Jumlah elemen', group: 'Bentuk', type: 'range', min: 1, max: 12, step: 1 },
  { key: 'gap', label: 'Jarak', group: 'Bentuk', type: 'range', min: 0, max: 30, step: 1, unit: 'px' },
  { key: 'thickness', label: 'Ketebalan', group: 'Bentuk', type: 'range', min: 1, max: 24, step: 1, unit: 'px' },
  { key: 'length', label: 'Panjang busur', group: 'Bentuk', type: 'range', min: 0.1, max: 0.95, step: 0.05 },
  { key: 'shape', label: 'Bentuk', group: 'Bentuk', type: 'select', options: [['round', 'Bulat'], ['square', 'Kotak'], ['pill', 'Pil']] },
  { key: 'spread', label: 'Amplitudo', group: 'Bentuk', type: 'range', min: 0.2, max: 2, step: 0.05 },

  { key: 'speed', label: 'Durasi siklus', group: 'Gerak', type: 'range', min: 200, max: 6000, step: 50, unit: 'ms' },
  { key: 'easing', label: 'Easing', group: 'Gerak', type: 'select', options: Object.keys(EASINGS).map(k => [k, k]) },
  { key: 'stagger', label: 'Stagger', group: 'Gerak', type: 'range', min: 0, max: 0.5, step: 0.01 },
  { key: 'direction', label: 'Arah', group: 'Gerak', type: 'select', options: [['normal', 'Normal'], ['reverse', 'Terbalik'], ['alternate', 'Bolak-balik']] },
  { key: 'minOpacity', label: 'Opasitas minimum', group: 'Gerak', type: 'range', min: 0, max: 1, step: 0.05 },
  { key: 'paused', label: 'Jeda animasi', group: 'Gerak', type: 'check' },

  { key: 'color', label: 'Warna utama', group: 'Warna', type: 'color' },
  { key: 'color2', label: 'Warna kedua (gradient)', group: 'Warna', type: 'color', optional: true },

  { key: 'glow', label: 'Glow', group: 'Efek', type: 'range', min: 0, max: 30, step: 1, unit: 'px' },
  { key: 'glowColor', label: 'Warna glow', group: 'Efek', type: 'color', optional: true },
  { key: 'blur', label: 'Blur', group: 'Efek', type: 'range', min: 0, max: 12, step: 0.5, unit: 'px' },
  { key: 'reduceMotion', label: 'Hormati reduced motion', group: 'Efek', type: 'check' },

  { key: 'label', label: 'Teks', group: 'Label', type: 'text', placeholder: 'Berpikir' },
  { key: 'labelPos', label: 'Posisi', group: 'Label', type: 'select', options: [['right', 'Kanan'], ['left', 'Kiri'], ['bottom', 'Bawah'], ['top', 'Atas']], gfxOnly: true },
  { key: 'labelAnim', label: 'Animasi teks', group: 'Label', type: 'select', options: [['none', 'Tidak ada'], ['shimmer', 'Shimmer'], ['dots', 'Titik-titik'], ['pulse', 'Berdenyut']], gfxOnly: true },
  { key: 'labelSize', label: 'Ukuran teks', group: 'Label', type: 'range', min: 10, max: 40, step: 1, unit: 'px' },
  { key: 'labelWeight', label: 'Ketebalan teks', group: 'Label', type: 'range', min: 300, max: 800, step: 100 },
  { key: 'labelFont', label: 'Font', group: 'Label', type: 'select', options: [['system', 'Sistem'], ['serif', 'Serif'], ['mono', 'Mono'], ['rounded', 'Rounded']] },
  { key: 'labelColor', label: 'Warna teks', group: 'Label', type: 'color', optional: true, gfxOnly: true },

  { key: 'card', label: 'Bungkus dengan kartu', group: 'Kartu', type: 'check' },
  { key: 'cardBg', label: 'Warna latar kartu', group: 'Kartu', type: 'color', optional: true },
  { key: 'cardPadding', label: 'Padding', group: 'Kartu', type: 'range', min: 0, max: 40, step: 1, unit: 'px' },
  { key: 'cardRadius', label: 'Radius', group: 'Kartu', type: 'range', min: 0, max: 60, step: 1, unit: 'px' },
];

const ALWAYS = new Set(['color', 'color2', 'glow', 'glowColor', 'blur', 'reduceMotion', 'paused',
  'label', 'labelSize', 'labelWeight', 'labelFont', 'labelPos', 'labelAnim', 'labelColor', 'card', 'cardBg', 'cardPadding', 'cardRadius']);

/** Daftar kontrol yang relevan untuk satu style (dengan rentang dan label khusus style). */
export function controlsFor(style) {
  const st = STYLES[style] || STYLES.dots;
  const use = new Set(st.use);
  return CONTROLS.filter(c => (use.has(c.key) || ALWAYS.has(c.key)) && !(st.text && c.gfxOnly)
    && !(st.text && c.key === 'paused' && false))
    .map(c => ({ ...c, ...(st.ranges && st.ranges[c.key]), ...(st.labels && st.labels[c.key] ? { label: st.labels[c.key] } : null) }));
}

/* ------------------------------------------------------------------
   Preset siap pakai
   ------------------------------------------------------------------ */
export const PRESETS = {
  'chat-dots': { name: 'Chat dots', config: { style: 'dots', color: '#9b9b9b', size: 28, gap: 5, speed: 1000, minOpacity: 0.3 } },
  'neon-orbit': { name: 'Neon orbit', config: { style: 'orbit', size: 48, count: 6, thickness: 5, color: '#00f0ff', color2: '#ff2bd6', glow: 10, speed: 1100 } },
  'soft-blob': { name: 'Soft blob', config: { style: 'blob', size: 52, count: 3, color: '#7aa2ff', color2: '#c084fc', blur: 2, glow: 14, speed: 5000 } },
  equalizer: { name: 'Equalizer', config: { style: 'bars', size: 36, count: 7, thickness: 5, gap: 4, color: '#10a37f', color2: '#38c8d8', speed: 800, stagger: 0.09 } },
  'radar-pulse': { name: 'Radar pulse', config: { style: 'pulse', size: 56, count: 3, thickness: 2, color: '#10a37f', speed: 2200, stagger: 0.33, spread: 1.15 } },
  'thin-arc': { name: 'Thin arc', config: { style: 'arc', size: 26, thickness: 2, length: 0.28, color: '#ececec', speed: 800 } },
  'gradient-arc': { name: 'Gradient arc', config: { style: 'arc', size: 44, thickness: 6, length: 0.75, color: '#f5a524', color2: '#ff6b8a', speed: 1100, glow: 6 } },
  'thinking-shimmer': { name: 'Thinking shimmer', config: { style: 'shimmer', label: 'Berpikir', labelSize: 20, color: '#ffffff', color2: '#7aa2ff', minOpacity: 0.3, speed: 1700 } },
  'token-drop': { name: 'Token drop', config: { style: 'drop', label: 'Menulis jawaban', labelSize: 20, color: '#10a37f', color2: '#7aa2ff', spread: 1.1, speed: 2200, stagger: 0.04 } },
  skeleton: { name: 'Skeleton', config: { style: 'lines', size: 40, count: 4, thickness: 10, gap: 9, color: '#9b9b9b', minOpacity: 0.15, speed: 1500 } },
  'pixel-grid': { name: 'Pixel grid', config: { style: 'grid', size: 36, count: 4, gap: 3, shape: 'square', color: '#b583ff', color2: '#38c8d8', speed: 1300, stagger: 0.07 } },
  'sunset-pills': { name: 'Sunset pills', config: { style: 'dots', size: 40, count: 5, gap: 6, shape: 'pill', color: '#f5a524', color2: '#ff6b8a', speed: 1000, stagger: 0.12, spread: 0.7 } },
  'label-card': { name: 'Dengan kartu', config: { style: 'orbit', size: 22, count: 4, thickness: 3, color: '#10a37f', card: true, label: 'Menyusun jawaban', labelAnim: 'shimmer', speed: 1000, cardRadius: 999, cardPadding: 12 } },
};

/* ------------------------------------------------------------------
   CSS (disuntik sekali)
   ------------------------------------------------------------------ */
const CSS = `
.tl{--tl-size:36px;--tl-c1:#10a37f;--tl-c2:#10a37f;--tl-dur:1000ms;--tl-ease:cubic-bezier(.4,0,.2,1);--tl-gap:6px;--tl-th:4px;--tl-spread:1;--tl-st:.12;--tl-min:.25;--tl-minp:25%;--tl-blur:0px;--tl-glow:0px;--tl-glowc:var(--tl-c1);--tl-dir:normal;--tl-play:running;--tl-fs:14px;--tl-fw:500;--tl-ff:system-ui,sans-serif;--tl-len:.3;--tl-r:50%;--tl-rb:99px;
  display:inline-flex;align-items:center;gap:12px;vertical-align:middle;line-height:1;max-width:100%;box-sizing:border-box;transition:opacity .25s ease}
.tl *,.tl *::before,.tl *::after{box-sizing:border-box}
.tl.tl-out{opacity:0}
.tl-pos-left{flex-direction:row-reverse}.tl-pos-bottom{flex-direction:column}.tl-pos-top{flex-direction:column-reverse}
.tl-card{padding:var(--tl-pad,14px);border-radius:var(--tl-rad,24px);background:var(--tl-cbg,color-mix(in srgb,currentColor 8%,transparent))}
.tl-gfx{position:relative;display:inline-flex;flex:none}
.tl-fx .tl-gfx{filter:drop-shadow(0 0 var(--tl-glow) var(--tl-glowc)) blur(var(--tl-blur))}
.tl-a{animation-duration:var(--tl-dur);animation-timing-function:var(--tl-ease);animation-iteration-count:infinite;animation-direction:var(--tl-dir);animation-play-state:var(--tl-play);animation-delay:calc(var(--i,0) * var(--tl-st) * var(--tl-dur) * -1);animation-fill-mode:both}

/* label */
.tl-label{position:relative;font-size:var(--tl-fs);font-weight:var(--tl-fw);font-family:var(--tl-ff);color:var(--tl-lc,inherit);white-space:nowrap}
.tl-la-shimmer .tl-label{color:color-mix(in srgb,var(--tl-lc,currentColor) 55%,transparent)}
.tl-la-shimmer .tl-label::after{content:attr(data-t);position:absolute;left:0;top:0;color:transparent;background:linear-gradient(100deg,transparent 38%,var(--tl-lc,var(--tl-c1)) 50%,transparent 62%) 0 0/250% 100%;-webkit-background-clip:text;background-clip:text;animation:tl-shim var(--tl-dur) linear infinite;animation-direction:var(--tl-dir);animation-play-state:var(--tl-play)}
.tl-la-pulse .tl-label{animation:tl-lp var(--tl-dur) ease-in-out infinite;animation-play-state:var(--tl-play)}
.tl-ld{display:inline-flex;gap:.18em;margin-left:.2em}
.tl-ld i{width:.24em;height:.24em;border-radius:50%;background:currentColor;opacity:.3;animation:tl-ldot var(--tl-dur) ease-in-out infinite;animation-play-state:var(--tl-play);align-self:flex-end;margin-bottom:.12em}
.tl-ld i:nth-child(2){animation-delay:calc(var(--tl-dur) * .16)}.tl-ld i:nth-child(3){animation-delay:calc(var(--tl-dur) * .32)}
@keyframes tl-lp{0%,100%{opacity:1}50%{opacity:.35}}
@keyframes tl-ldot{0%,60%,100%{opacity:.3;transform:translateY(0)}30%{opacity:1;transform:translateY(-.25em)}}
@keyframes tl-shim{0%{background-position:100% 0}100%{background-position:-100% 0}}

/* dots */
.tl-s-dots .tl-gfx{align-items:flex-end;gap:var(--tl-gap);padding-top:calc(var(--tl-size) * .38 * var(--tl-spread))}
.tl-dot{width:calc(var(--tl-size) * .26);height:calc(var(--tl-size) * .26);background:var(--c);border-radius:var(--tl-r);animation-name:tl-bounce}
.tl-sh-pill .tl-dot{width:calc(var(--tl-size) * .5)}
@keyframes tl-bounce{0%,100%{transform:translateY(0);opacity:var(--tl-min)}50%{transform:translateY(calc(var(--tl-size) * -.38 * var(--tl-spread)));opacity:1}}

/* pulse */
.tl-s-pulse .tl-gfx{width:var(--tl-size);height:var(--tl-size);align-items:center;justify-content:center}
.tl-ring{position:absolute;inset:0;border-radius:var(--tl-r);border:var(--tl-th) solid var(--c);animation-name:tl-ripple;opacity:0}
.tl-core{width:30%;height:30%;border-radius:var(--tl-r);background:var(--tl-c1);animation-name:tl-beat}
@keyframes tl-ripple{0%{transform:scale(.25);opacity:1}100%{transform:scale(var(--tl-spread));opacity:0}}
@keyframes tl-beat{0%,100%{transform:scale(.8)}50%{transform:scale(1.15)}}

/* bars */
.tl-s-bars .tl-gfx{height:var(--tl-size);align-items:center;gap:var(--tl-gap)}
.tl-bar{width:var(--tl-th);height:100%;background:var(--c);border-radius:var(--tl-rb);animation-name:tl-eq}
@keyframes tl-eq{0%,100%{transform:scaleY(.2);opacity:var(--tl-min)}50%{transform:scaleY(var(--tl-spread));opacity:1}}

/* orbit */
.tl-s-orbit .tl-gfx{width:var(--tl-size);height:var(--tl-size);align-items:center;justify-content:center}
.tl-orb{position:absolute;left:50%;top:50%;width:calc(var(--tl-size) * var(--tl-spread));height:calc(var(--tl-size) * var(--tl-spread));margin:calc(var(--tl-size) * var(--tl-spread) / -2) 0 0 calc(var(--tl-size) * var(--tl-spread) / -2);animation-name:tl-spin}
.tl-orb::before{content:"";position:absolute;left:50%;top:0;width:calc(var(--tl-th) * 2 * var(--k,1));height:calc(var(--tl-th) * 2 * var(--k,1));margin-left:calc(var(--tl-th) * var(--k,1) * -1);border-radius:var(--tl-r);background:var(--c);opacity:var(--k,1)}
@keyframes tl-spin{to{transform:rotate(360deg)}}

/* arc */
.tl-s-arc .tl-gfx{width:var(--tl-size);height:var(--tl-size)}
.tl-trk{position:absolute;inset:0;border-radius:50%;border:var(--tl-th) solid var(--tl-c1);opacity:.14}
.tl-arcr{position:absolute;inset:0;border-radius:50%;background:conic-gradient(from 0deg,transparent 0turn,var(--tl-c2) calc(var(--tl-len) * .55turn),var(--tl-c1) calc(var(--tl-len) * 1turn),transparent calc(var(--tl-len) * 1turn));-webkit-mask:radial-gradient(farthest-side,transparent calc(100% - var(--tl-th)),#000 calc(100% - var(--tl-th) + .5px));mask:radial-gradient(farthest-side,transparent calc(100% - var(--tl-th)),#000 calc(100% - var(--tl-th) + .5px));animation-name:tl-spin}

/* blob */
.tl-s-blob .tl-gfx{width:var(--tl-size);height:var(--tl-size)}
.tl-blobel{position:absolute;inset:0;background:linear-gradient(135deg,var(--tl-c1),var(--tl-c2));opacity:var(--o,1);animation-name:tl-morph;will-change:transform,border-radius}
@keyframes tl-morph{
0%{border-radius:60% 40% 30% 70% / 60% 30% 70% 40%;transform:rotate(0deg) scale(1)}
25%{border-radius:30% 60% 70% 40% / 50% 60% 30% 60%;transform:rotate(90deg) scale(calc(1 - .1 * var(--tl-spread)))}
50%{border-radius:50% 60% 30% 60% / 30% 60% 70% 40%;transform:rotate(180deg) scale(calc(1 - .2 * var(--tl-spread)))}
75%{border-radius:40% 60% 60% 40% / 70% 30% 60% 40%;transform:rotate(270deg) scale(calc(1 - .08 * var(--tl-spread)))}
100%{border-radius:60% 40% 30% 70% / 60% 30% 70% 40%;transform:rotate(360deg) scale(1)}}

/* shimmer */
.tl-shim{font-size:var(--tl-fs);font-weight:var(--tl-fw);font-family:var(--tl-ff);white-space:pre;color:transparent;background:linear-gradient(100deg,color-mix(in srgb,var(--tl-c1) var(--tl-minp),transparent) 0,color-mix(in srgb,var(--tl-c1) var(--tl-minp),transparent) 36%,var(--tl-c1) 47%,var(--tl-c2) 53%,color-mix(in srgb,var(--tl-c1) var(--tl-minp),transparent) 64%,color-mix(in srgb,var(--tl-c1) var(--tl-minp),transparent) 100%) 0 0/260% 100%;-webkit-background-clip:text;background-clip:text;animation-name:tl-shim;animation-timing-function:var(--tl-ease)}

/* drop (huruf jatuh, napak) */
.tl-s-drop .tl-gfx{font-size:var(--tl-fs);font-weight:var(--tl-fw);font-family:var(--tl-ff);white-space:pre;padding-top:calc(var(--tl-fs) * .2 * var(--tl-spread))}
.tl-ch{display:inline-block;color:var(--c);transform-origin:50% 100%;animation-name:tl-dropch}
@keyframes tl-dropch{
0%{opacity:0;filter:blur(8px);transform:translateY(calc(-1.1em * var(--tl-spread))) scale(2.2);animation-timing-function:cubic-bezier(.5,0,.9,.4)}
24%{opacity:1;filter:blur(3px);transform:translateY(0) scale(1.08,.9)}
32%{filter:blur(1px);transform:translateY(0) scale(.98,1.03)}
42%,76%{opacity:1;filter:blur(0);transform:none}
100%{opacity:0;filter:blur(2px);transform:translateY(.25em) scale(.92)}}

/* lines */
.tl-s-lines .tl-gfx{flex-direction:column;gap:var(--tl-gap);width:calc(var(--tl-size) * 6)}
.tl-line{height:var(--tl-th);width:var(--w,100%);border-radius:var(--tl-rb);background:linear-gradient(90deg,color-mix(in srgb,var(--c) var(--tl-minp),transparent) 30%,var(--c) 50%,color-mix(in srgb,var(--c) var(--tl-minp),transparent) 70%) 0 0/320% 100%;animation-name:tl-sweep}
@keyframes tl-sweep{0%{background-position:100% 0}100%{background-position:-100% 0}}

/* grid */
.tl-s-grid .tl-gfx{display:grid;grid-template-columns:repeat(var(--n,3),1fr);gap:var(--tl-gap);width:var(--tl-size);height:var(--tl-size)}
.tl-cell{background:var(--c);border-radius:var(--tl-r);animation-name:tl-cell}
.tl-sh-square .tl-cell{border-radius:12%}
@keyframes tl-cell{0%,100%{opacity:var(--tl-min);transform:scale(.55)}50%{opacity:1;transform:scale(1)}}

/* reduced motion: hanya denyut opasitas pelan */
.tl-rm .tl-a,.tl-rm .tl-ld i,.tl-rm.tl-la-shimmer .tl-label::after{animation:tl-rm 2s ease-in-out infinite!important}
.tl-rm .tl-orb{transform:none!important}
@keyframes tl-rm{0%,100%{opacity:1}50%{opacity:.4}}
`;

/* ------------------------------------------------------------------
   Util
   ------------------------------------------------------------------ */
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const toNum = (v, d) => { v = +v; return Number.isFinite(v) ? v : d; };
const okColor = c => {
  if (typeof c !== 'string') return false;
  if (typeof CSS !== 'undefined' && CSS.supports) return CSS.supports('color', c);
  return /^(#|rgb|hsl|[a-z]+$)/i.test(c.trim());
};

function injectCSS() {
  if (typeof document === 'undefined' || document.getElementById(CSS_ID)) return;
  const s = document.createElement('style');
  s.id = CSS_ID; s.textContent = CSS;
  document.head.appendChild(s);
}

/** Gabungkan DEFAULTS + default style + opsi pengguna, lalu validasi dan clamp. */
export function resolve(partial = {}) {
  const style = STYLES[partial.style] ? partial.style : 'dots';
  const o = { ...DEFAULTS, ...STYLES[style].defaults, ...partial, style };
  o.size = clamp(toNum(o.size, 36), 8, 240);
  o.count = Math.round(clamp(toNum(o.count, 3), 1, 16));
  o.gap = clamp(toNum(o.gap, 6), 0, 60);
  o.thickness = clamp(toNum(o.thickness, 4), 1, 40);
  o.length = clamp(toNum(o.length, 0.3), 0.05, 0.98);
  o.spread = clamp(toNum(o.spread, 1), 0.1, 3);
  o.speed = clamp(toNum(o.speed, 1000), 100, 20000);
  o.stagger = clamp(toNum(o.stagger, 0.12), 0, 1);
  o.minOpacity = clamp(toNum(o.minOpacity, 0.25), 0, 1);
  o.glow = clamp(toNum(o.glow, 0), 0, 60);
  o.blur = clamp(toNum(o.blur, 0), 0, 30);
  o.labelSize = clamp(toNum(o.labelSize, 14), 8, 80);
  o.labelWeight = clamp(Math.round(toNum(o.labelWeight, 500) / 100) * 100, 100, 900);
  o.cardPadding = clamp(toNum(o.cardPadding, 14), 0, 80);
  o.cardRadius = clamp(toNum(o.cardRadius, 24), 0, 999);
  if (!EASINGS[o.easing]) o.easing = 'smooth';
  if (!FONTS[o.labelFont]) o.labelFont = 'system';
  if (!['round', 'square', 'pill'].includes(o.shape)) o.shape = 'round';
  if (!['normal', 'reverse', 'alternate'].includes(o.direction)) o.direction = 'normal';
  if (!['right', 'left', 'bottom', 'top'].includes(o.labelPos)) o.labelPos = 'right';
  if (!['none', 'shimmer', 'dots', 'pulse'].includes(o.labelAnim)) o.labelAnim = 'none';
  if (!okColor(o.color)) o.color = DEFAULTS.color;
  ['color2', 'glowColor', 'labelColor', 'cardBg'].forEach(k => { if (o[k] && !okColor(o[k])) o[k] = ''; });
  o.label = String(o.label || '').slice(0, 80);
  o.card = !!o.card; o.paused = !!o.paused; o.reduceMotion = !!o.reduceMotion;
  for (const f of SANITIZE) f(o);
  return o;
}

/* ------------------------------------------------------------------
   Registry: dipakai add-on (mis. token-loader-3d.js) untuk menambah style,
   kontrol, dan opsi baru tanpa mengubah inti.
   build(o, gfx) boleh mengembalikan instance { update(o, root), destroy(), start(), stop() }.
   ------------------------------------------------------------------ */
const SANITIZE = [];
export function registerStyle(id, meta, build) { STYLES[id] = meta; BUILD[id] = build; }
export function registerControls(list) { list.forEach(c => { if (!CONTROLS.some(x => x.key === c.key)) CONTROLS.push(c); }); }
export function registerOptions(defaults, sanitize) { Object.assign(DEFAULTS, defaults); if (sanitize) SANITIZE.push(sanitize); }
export function registerKeep(keys) { keys.forEach(k => { if (!KEEP.includes(k)) KEEP.push(k); }); }

/** Hanya kunci yang berbeda dari default style tsb (untuk disalin/disimpan). */
export function toConfig(opts) {
  const o = resolve(opts), base = resolve({ style: o.style }), out = { style: o.style };
  for (const k in DEFAULTS) if (k !== 'style' && o[k] !== base[k]) out[k] = o[k];
  return out;
}

const SHAPE_R = { round: '50%', square: '18%', pill: '99px' };
const SHAPE_RB = { round: '99px', square: '2px', pill: '99px' };
export const KEEP = ['color', 'color2', 'glow', 'glowColor', 'blur', 'direction', 'paused', 'reduceMotion',
  'label', 'labelPos', 'labelSize', 'labelWeight', 'labelFont', 'labelColor', 'labelAnim', 'card', 'cardBg', 'cardPadding', 'cardRadius'];

const mk = (cls, vars, tag = 'span') => {
  const e = document.createElement(tag);
  e.className = cls;
  if (vars) for (const k in vars) e.style.setProperty(k, vars[k]);
  return e;
};
const grad = o => !!o.color2 && o.color2 !== o.color;
const colorAt = (o, i, n) => (grad(o) && n > 1)
  ? `color-mix(in srgb, var(--tl-c1) ${Math.round(100 - (i / (n - 1)) * 100)}%, var(--tl-c2))`
  : 'var(--tl-c1)';

const BUILD = {
  dots(o, g) {
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-dot', { '--i': i, '--c': colorAt(o, i, o.count) }));
  },
  pulse(o, g) {
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-ring', { '--i': i, '--c': colorAt(o, i, o.count) }));
    g.append(mk('tl-a tl-core'));
  },
  bars(o, g) {
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-bar', { '--i': i, '--c': colorAt(o, i, o.count) }));
  },
  orbit(o, g) {
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-orb', { '--i': i, '--c': colorAt(o, i, o.count), '--k': (0.4 + 0.6 * (i + 1) / o.count).toFixed(2) }));
  },
  arc(o, g) { g.append(mk('tl-trk'), mk('tl-a tl-arcr')); },
  blob(o, g) {
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-blobel', { '--i': i, '--o': (1 - i * 0.3).toFixed(2) }));
  },
  shimmer(o, g) { const t = mk('tl-a tl-shim'); t.textContent = o.label || 'Berpikir'; g.append(t); },
  drop(o, g) {
    const chars = [...(o.label || 'Berpikir')].slice(0, 40);
    chars.forEach((ch, i) => { const s = mk('tl-a tl-ch', { '--i': i, '--c': colorAt(o, i, chars.length) }); s.textContent = ch; g.append(s); });
  },
  lines(o, g) {
    const W = [100, 84, 62, 92, 48, 76];
    for (let i = 0; i < o.count; i++) g.append(mk('tl-a tl-line', { '--i': i, '--w': W[i % W.length] + '%', '--c': colorAt(o, i, o.count) }));
  },
  grid(o, g) {
    const n = o.count; g.style.setProperty('--n', n);
    for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) g.append(mk('tl-a tl-cell', { '--i': r + c, '--c': colorAt(o, r * n + c, n * n) }));
  },
};

// style 3D membangun geometri di dalam instance-nya, jadi DOM tidak perlu dibangun ulang saat count/shape/warna berubah
const sigOf = o => { const d3 = STYLES[o.style].d3; return [o.style, d3 ? '' : o.count, STYLES[o.style].text || o.label ? o.label : '', o.labelPos, o.labelAnim, o.card, d3 ? '' : o.shape, d3 ? '' : grad(o)].join('|'); };

/* ------------------------------------------------------------------
   API utama
   ------------------------------------------------------------------ */
export function createLoader(target, options = {}) {
  injectCSS();
  const host = typeof target === 'string' ? document.querySelector(target) : target;
  let opts = resolve(options), sig = '', inst = null;
  const root = document.createElement('div');
  root.setAttribute('role', 'status');
  root.setAttribute('aria-live', 'polite');

  function build() {
    if (inst && inst.destroy) inst.destroy();
    inst = null;
    root.replaceChildren();
    const st = STYLES[opts.style];
    const gfx = mk('tl-gfx');
    gfx.setAttribute('aria-hidden', 'true');
    inst = BUILD[opts.style](opts, gfx) || null;
    root.append(gfx);
    if (!st.text && opts.label) {
      const l = mk('tl-label');
      l.textContent = opts.label; l.dataset.t = opts.label;
      if (opts.labelAnim === 'dots') l.append(mk('tl-ld', null, 'span'));
      if (opts.labelAnim === 'dots') { const d = l.lastChild; d.append(document.createElement('i'), document.createElement('i'), document.createElement('i')); }
      root.append(l);
    }
  }

  function paint() {
    const o = opts, s = root.style, set = (k, v) => s.setProperty(k, v);
    const st = STYLES[o.style];
    root.className = ['tl', 'tl-s-' + o.style, 'tl-sh-' + o.shape, 'tl-pos-' + o.labelPos,
      !st.text && o.labelAnim !== 'none' ? 'tl-la-' + o.labelAnim : '',
      o.card ? 'tl-card' : '', (o.glow > 0 || o.blur > 0) ? 'tl-fx' : '',
      o.reduceMotion && typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches ? 'tl-rm' : '',
    ].filter(Boolean).join(' ');
    set('--tl-size', o.size + 'px'); set('--tl-c1', o.color); set('--tl-c2', o.color2 || o.color);
    set('--tl-dur', o.speed + 'ms'); set('--tl-ease', EASINGS[o.easing]);
    set('--tl-gap', o.gap + 'px'); set('--tl-th', o.thickness + 'px'); set('--tl-len', o.length);
    set('--tl-spread', o.spread); set('--tl-st', o.stagger);
    set('--tl-min', o.minOpacity); set('--tl-minp', Math.round(o.minOpacity * 100) + '%');
    set('--tl-blur', o.blur + 'px'); set('--tl-glow', o.glow + 'px'); set('--tl-glowc', o.glowColor || 'var(--tl-c1)');
    set('--tl-dir', o.direction); set('--tl-play', o.paused ? 'paused' : 'running');
    set('--tl-fs', o.labelSize + 'px'); set('--tl-fw', o.labelWeight); set('--tl-ff', FONTS[o.labelFont]);
    set('--tl-r', SHAPE_R[o.shape]); set('--tl-rb', SHAPE_RB[o.shape]);
    if (o.labelColor) set('--tl-lc', o.labelColor); else s.removeProperty('--tl-lc');
    set('--tl-pad', o.cardPadding + 'px'); set('--tl-rad', o.cardRadius + 'px');
    if (o.cardBg) set('--tl-cbg', o.cardBg); else s.removeProperty('--tl-cbg');
    root.setAttribute('aria-label', o.label || 'Memuat');
  }

  function render() {
    const next = sigOf(opts);
    if (next !== sig) { build(); sig = next; }
    paint();
    if (inst && inst.update) inst.update(opts, root);
  }

  render();
  if (host) host.appendChild(root);

  const api = {
    el: root,
    get options() { return { ...opts }; },
    /** Ubah sebagian opsi; hanya membangun ulang DOM bila struktur berubah. */
    update(partial = {}) { opts = resolve({ ...opts, ...partial }); render(); return api; },
    /** Ganti style: pakai default style baru, tapi warna/efek/label/kartu tetap. */
    setStyle(id, extra = {}) {
      const keep = {}; KEEP.forEach(k => { keep[k] = opts[k]; });
      const wasText = !!STYLES[opts.style].text, isText = !!(STYLES[id] && STYLES[id].text);
      if (wasText !== isText) { delete keep.label; delete keep.labelSize; delete keep.labelWeight; }  // ikut default style baru
      opts = resolve({ ...keep, ...extra, style: id }); render(); return api;
    },
    /** Ganti SEMUA opsi sekaligus (reset ke default style + config ini). */
    set(config = {}) { opts = resolve(config); render(); return api; },
    pause() { return api.update({ paused: true }); },
    resume() { return api.update({ paused: false }); },
    show() {
      if (host && !root.isConnected) host.appendChild(root);
      if (inst && inst.start) inst.start();
      requestAnimationFrame(() => root.classList.remove('tl-out')); return api;
    },
    /** Fade out lalu lepas dari DOM (remove=false: hanya sembunyikan). */
    hide(remove = true) {
      root.classList.add('tl-out');
      const done = () => { if (remove) { root.remove(); if (inst && inst.stop) inst.stop(); } };
      if (typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches) done(); else setTimeout(done, 260);
      return api;
    },
    destroy() { if (inst && inst.destroy) inst.destroy(); inst = null; root.remove(); root.replaceChildren(); },
    toConfig() { return toConfig(opts); },
  };
  return api;
}

export const styleIds = () => Object.keys(STYLES);
