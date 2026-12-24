/* ======================= PENGATURAN > TAMPILAN: definisi setting =======================
 * Panel pengaturan dibangun dari data GROUPS di bawah, jadi menambah setting cukup
 * menambah satu baris di sini. Kontrol yang sudah dibuat disimpan di `controls`,
 * dan nilainya disimpan ke localStorage ('tdc-v1') setiap kali berubah.
 */
import { MD, type MarkdownFlags } from '../markdown/helpers';
import { OPTS } from '../token-stream';
import { MDView } from '../markdown/md-view';
import { UI, UI_PROMPT } from '../uiEngine/uiEngine';
import { OPTS as LD, rerender as rerenderLoader, type LoaderOptions } from '../loader';
import { P, rs } from '../app/dom';
import { initAppearance, resetAppearance } from './appearance';
import { opts as glassOpts } from '../liquid/liquid';

/** Nilai satu kontrol pengaturan. */
type SettingValue = string | number | boolean;

/** Satu entri kontrol di panel pengaturan. */
type Control = {
  def: SettingValue;
  view?: boolean;
  item: SettingItem;
  get: () => SettingValue;
  set: (v: SettingValue) => void;
};

/** Definisi satu setting di GROUPS. */
type SettingItem = {
  key: string;
  label: string;
  type: 'select' | 'color' | 'range' | 'check' | 'text';
  opts?: Record<string, string | number[]>;
  min?: number;
  max?: number;
  step?: number;
  ph?: string;
  maxlen?: number;
  val: SettingValue;
  unit?: string;
  view?: boolean;
  /** true = simpan/reset ditangani modulnya sendiri, bukan ikut tdc-v1. */
  own?: boolean;
  css?: (v: string) => [string, string][];
  apply?: (v: string | number | boolean, raw?: SettingValue) => void;
};

/** Satu grup collapsible di panel. */
type SettingGroup = { title: string; open?: boolean; items: SettingItem[] };

const EASES: Record<string, string> = {
  'Gravitasi': 'cubic-bezier(.5, 0, .9, .4)',
  'Ease-in': 'ease-in',
  'Tajam (cepat)': 'cubic-bezier(.7, 0, 1, .3)',
  'Linear': 'linear',
};
const DIRS: Record<string, number[]> = {
  'Atas': [0, -1], 'Bawah': [0, 1], 'Kiri': [-1, 0], 'Kanan': [1, 0],
  'Kiri-atas': [-.7, -.7], 'Kanan-atas': [.7, -.7], 'Kiri-bawah': [-.7, .7], 'Kanan-bawah': [.7, .7],
  'Dari dalam': [0, 0],
};
const ORIGINS: Record<string, string> = { 'Bawah': '50% 100%', 'Tengah': '50% 50%', 'Atas': '50% 0%' };
const MODES: Record<string, string> = { 'Kata': 'word', 'Huruf': 'char' };
const THEMES: Record<string, string> = { 'Gelap': 'dark', 'Terang': 'light', 'Ikuti sistem': 'system' };
const FONTS: Record<string, string> = {
  'Sistem': 'system-ui, -apple-system, "Segoe UI", sans-serif',
  'Serif': 'Georgia, "Times New Roman", serif',
  'Mono': 'ui-monospace, Menlo, Consolas, monospace',
  'Rounded': 'ui-rounded, Nunito, "Segoe UI", sans-serif',
};

/** Ambil elemen wajib; melempar kalau markup shell tidak lengkap. */
function el<T extends Element = HTMLElement>(sel: string): T {
  const e = document.querySelector<T>(sel);
  if (!e) throw new Error(`Elemen ${sel} tidak ditemukan`);
  return e;
}

// view:true = tidak ikut di-reset oleh preset animasi
const GROUPS: SettingGroup[] = [
  { title: 'Tema & composer', open: true, items: [
    { key: 'theme',  label: 'Tema',            type: 'select', opts: THEMES, val: 'Gelap', view: true, apply: v => applyTheme(String(v)) },
    { key: 'accent', label: 'Warna aksen',     type: 'color', val: '#10a37f', view: true, css: v => P('--accent', v) },
    { key: 'gblurc', label: 'Blur composer',   type: 'range', min: 0, max: 40, step: 1, val: 22, unit: 'px', view: true, css: v => P('--glass-blur', v + 'px') },
    { key: 'gopc',   label: 'Opasitas kaca',   type: 'range', min: 15, max: 95, step: 1, val: 62, unit: '%', view: true, css: v => P('--glass-pct', v + '%') },
  ]},
  { title: 'Teks pesan', items: [
    { key: 'font',   label: 'Font',            type: 'select', opts: FONTS, val: 'Sistem', view: true, css: v => P('--ff', v) },
    { key: 'fs',     label: 'Ukuran',          type: 'range', min: 13, max: 30, step: 1, val: 17, unit: 'px', view: true, css: v => P('--fs', v + 'px') },
    { key: 'fw',     label: 'Tebal',           type: 'range', min: 300, max: 800, step: 100, val: 400, unit: '', view: true, css: v => P('--fw', v) },
    { key: 'ls',     label: 'Jarak huruf',     type: 'range', min: -1, max: 4, step: .5, val: 0, unit: 'px', view: true, css: v => P('--ls', v + 'px') },
    { key: 'lh',     label: 'Tinggi baris',    type: 'range', min: 1.2, max: 2.3, step: .05, val: 1.7, unit: '', view: true, css: v => P('--lh', v) },
  ]},
  { title: 'Markdown', items: [
    { key: 'mdbreaks', label: 'Baris baru jadi break', type: 'check', val: false, view: true, apply: v => { MD.breaks = !!v; } },
    { key: 'mdhl',     label: 'Syntax highlight',      type: 'check', val: true,  view: true, apply: v => { MD.highlight = !!v; } },
    { key: 'mdmath',   label: 'Rumus (KaTeX)',         type: 'check', val: true,  view: true, apply: v => { MD.math = !!v; } },
    { key: 'mdtab',    label: 'Link buka tab baru',    type: 'check', val: true,  view: true, apply: v => { MD.newTab = !!v; } },
  ]},
  { title: 'UI engine', items: [
    { key: 'uion',   label: 'UI engine aktif',      type: 'check', val: true, view: true, apply: v => { MD.ui = !!v; } },
    { key: 'uiauto', label: 'Tombol langsung kirim', type: 'check', val: true, view: true, apply: v => { UI.autoSend = !!v; } },
    { key: 'uianim', label: 'Animasi komponen',     type: 'check', val: true, view: true, apply: v => document.documentElement.classList.toggle('no-ui-anim', !v) },
    { key: 'uir',    label: 'Kebulatan komponen',   type: 'range', min: 6, max: 28, step: 1, val: 16, unit: 'px', view: true, css: v => P('--ui-r', v + 'px') },
  ]},
  { title: 'Animasi: gerak', open: true, items: [
    { key: 'height', label: 'Jarak jatuh',  type: 'range', min: 0, max: 240, step: 2, val: 56, unit: 'px', apply: () => updateDrop() },
    { key: 'dir',    label: 'Arah',         type: 'select', opts: DIRS, val: 'Atas', apply: () => updateDrop() },
    { key: 'origin', label: 'Titik tumpu',  type: 'select', opts: ORIGINS, val: 'Bawah', css: v => P('--origin', v) },
    { key: 'scale',  label: 'Skala awal',   type: 'range', min: .2, max: 4, step: .1, val: 2.2, unit: '×', css: v => P('--start-scale', v) },
    { key: 'rotate', label: 'Miring awal',  type: 'range', min: -90, max: 90, step: 1, val: 0, unit: '°', css: v => P('--start-rotate', v + 'deg') },
    { key: 'skew',   label: 'Skew awal',    type: 'range', min: -45, max: 45, step: 1, val: 0, unit: '°', css: v => P('--start-skew', v + 'deg') },
    { key: 'dur',    label: 'Durasi',       type: 'range', min: 300, max: 2500, step: 50, val: 750, unit: 'ms', css: v => P('--duration', v + 'ms') },
    { key: 'ease',   label: 'Easing jatuh', type: 'select', opts: EASES, val: 'Gravitasi', css: v => P('--fall-ease', v) },
  ]},
  { title: 'Animasi: napak', items: [
    { key: 'sqx',    label: 'Lebar squash',  type: 'range', min: .8, max: 1.6, step: .01, val: 1.06, unit: '×', css: v => P('--squash-x', v) },
    { key: 'sqy',    label: 'Tinggi squash', type: 'range', min: .4, max: 1.2, step: .01, val: .92, unit: '×', css: v => P('--squash-y', v) },
    { key: 'bounce', label: 'Pantulan',      type: 'range', min: 0, max: 50, step: 1, val: 0, unit: 'px', css: v => P('--bounce', v + 'px') },
    { key: 'flash',  label: 'Flash terang',  type: 'range', min: 1, max: 3, step: .05, val: 1, unit: '×', css: v => P('--flash', v) },
  ]},
  { title: 'Animasi: blur & warna', items: [
    { key: 'sblur',  label: 'Blur awal',       type: 'range', min: 0, max: 40, step: 1, val: 14, unit: 'px', css: v => P('--start-blur', v + 'px') },
    { key: 'iblur',  label: 'Blur napak',      type: 'range', min: 0, max: 30, step: 1, val: 6, unit: 'px', css: v => P('--impact-blur', v + 'px') },
    { key: 'aura',   label: 'Aura teks',       type: 'range', min: 0, max: 30, step: 1, val: 0, unit: 'px', css: v => P('--aura', v + 'px'), apply: () => updateAura() },
    { key: 'tint',   label: 'Warna awal',      type: 'check', val: false, apply: () => updateTint() },
    { key: 'tintc',  label: 'Warna teks awal', type: 'color', val: '#7aa2ff', apply: () => updateTint() },
  ]},
  { title: 'Animasi: glow', items: [
    { key: 'glow',   label: 'Glow aktif',         type: 'check', val: true, apply: v => document.documentElement.classList.toggle('no-glow', !v) },
    { key: 'gcolor', label: 'Warna glow/percik',  type: 'color', val: '#10a37f', css: v => P('--glow-color', v), apply: () => updateAura() },
    { key: 'gsize',  label: 'Tebal',              type: 'range', min: 1, max: 20, step: 1, val: 6, unit: 'px', css: v => P('--glow-size', v + 'px') },
    { key: 'gblur',  label: 'Blur glow',          type: 'range', min: 0, max: 24, step: 1, val: 6, unit: 'px', css: v => P('--glow-blur', v + 'px') },
    { key: 'gop',    label: 'Intensitas',         type: 'range', min: 0, max: 1, step: .05, val: .8, unit: '', css: v => P('--glow-opacity', v) },
  ]},
  { title: 'Animasi: percikan', items: [
    { key: 'sparks', label: 'Jumlah',        type: 'range', min: 0, max: 14, step: 1, val: 0, unit: '', apply: v => { OPTS.sparks = +v; } },
    { key: 'sdist',  label: 'Jarak lontar',  type: 'range', min: 10, max: 120, step: 2, val: 34, unit: 'px', apply: v => { OPTS.sparkDist = +v; } },
    { key: 'ssize',  label: 'Ukuran',        type: 'range', min: 1, max: 10, step: .5, val: 3, unit: 'px', css: v => P('--spark-size', v + 'px') },
  ]},
  { title: 'Animasi: pecahan & timing', items: [
    { key: 'mode',   label: 'Pecah per',      type: 'select', opts: MODES, val: 'Kata', apply: v => { OPTS.mode = v === 'char' ? 'char' : 'word'; } },
    { key: 'stagger', label: 'Jeda huruf',    type: 'range', min: 0, max: 150, step: 5, val: 35, unit: 'ms', apply: v => { OPTS.stagger = +v; } },
    { key: 'jitter', label: 'Acak delay',     type: 'range', min: 0, max: 400, step: 10, val: 0, unit: 'ms', apply: v => { OPTS.jitter = +v; } },
    { key: 'speed',  label: 'Jeda token (demo)', type: 'range', min: 20, max: 500, step: 10, val: 60, unit: 'ms' },
    { key: 'autosc', label: 'Auto-scroll',    type: 'check', val: true, apply: v => { OPTS.autoScroll = !!v; } },
  ]},
];

/* ---- Loader: style + kustomisasi penuh (semua opsi dari loader.ts) ---- */
const LD_STYLES: Record<string, string> = {
  'Titik': 'dots', 'Denyut': 'pulse', 'Equalizer': 'bars', 'Orbit': 'orbit',
  'Busur': 'arc', 'Gumpalan': 'blob', 'Kilau teks': 'shimmer', 'Jatuh': 'drop',
  'Garis': 'lines', 'Grid': 'grid',
  'Kubus 3D': 'cube', 'Bola 3D': 'orb', 'Simpul 3D': 'knot', 'Giro 3D': 'gyro',
  'Heliks 3D': 'helix', 'Kristal 3D': 'crystal', 'Gelombang 3D': 'wavegrid',
  'Pusaran 3D': 'vortex', 'Donat 3D': 'donut',
};
const LD_GROUPS: SettingGroup[] = [
  { title: 'Loader: style', open: true, items: [
    { key: 'ldstyle', label: 'Style', type: 'select', opts: LD_STYLES, val: 'Titik', view: true, apply: v => { LD.style = v as LoaderOptions['style']; } },
    { key: 'ldlabel', label: 'Teks pendamping', type: 'select', opts: { 'Tanpa teks': '', 'Menyusun…': 'Menyusun…', 'Berpikir…': 'Berpikir…', 'Sebentar…': 'Sebentar…' }, val: 'Tanpa teks', view: true, apply: v => { LD.label = String(v); } },
    { key: 'ldsize', label: 'Ukuran', type: 'range', min: 12, max: 120, step: 1, val: 36, unit: 'px', apply: v => { LD.size = +v; } },
    { key: 'ldcount', label: 'Jumlah elemen', type: 'range', min: 1, max: 12, step: 1, val: 3, unit: '', apply: v => { LD.count = +v; } },
    { key: 'ldgap', label: 'Jarak elemen', type: 'range', min: 0, max: 30, step: 1, val: 6, unit: 'px', apply: v => { LD.gap = +v; } },
    { key: 'ldthick', label: 'Ketebalan', type: 'range', min: 1, max: 24, step: 1, val: 4, unit: 'px', apply: v => { LD.thickness = +v; } },
    { key: 'ldspread', label: 'Amplitudo', type: 'range', min: .2, max: 2, step: .05, val: 1, unit: '×', apply: v => { LD.spread = +v; } },
  ]},
  { title: 'Loader: waktu & warna', items: [
    { key: 'ldspeed', label: 'Durasi siklus', type: 'range', min: 200, max: 6000, step: 50, val: 900, unit: 'ms', apply: v => { LD.speed = +v; } },
    { key: 'ldcolor', label: 'Warna utama', type: 'color', val: '#10a37f', apply: v => { LD.color = String(v); } },
    { key: 'ldcolor2', label: 'Warna aksen', type: 'color', val: '#7aa2ff', apply: v => { LD.color2 = String(v); } },
    { key: 'ldglow', label: 'Glow', type: 'range', min: 0, max: 30, step: 1, val: 0, unit: 'px', apply: v => { LD.glow = +v; } },
    { key: 'ldblur', label: 'Blur', type: 'range', min: 0, max: 12, step: .5, val: 0, unit: 'px', apply: v => { LD.blur = +v; } },
  ]},
  { title: 'Loader 3D: bahan & cahaya', items: [
    { key: 'ldshading', label: 'Bahan', type: 'select', opts: { Solid: 'solid', Toon: 'toon', Kaca: 'glass', Neon: 'neon', 'Kawat': 'wire' }, val: 'Solid', apply: v => { LD.shading = v as LoaderOptions['shading']; } },
    { key: 'ldwire', label: 'Overlay wireframe', type: 'check', val: false, apply: v => { LD.wireframe = !!v; } },
    { key: 'ldspec', label: 'Kilap (specular)', type: 'range', min: 0, max: 2, step: .05, val: .6, unit: '', apply: v => { LD.specular = +v; } },
    { key: 'ldrim', label: 'Rim light', type: 'range', min: 0, max: 2, step: .05, val: .6, unit: '', apply: v => { LD.rim = +v; } },
  ]},
  { title: 'Loader 3D: rotasi & kamera', items: [
    { key: 'ldrotx', label: 'Putar sumbu X', type: 'range', min: -3, max: 3, step: .1, val: 0, unit: '×', apply: v => { LD.rotX = +v; } },
    { key: 'ldroty', label: 'Putar sumbu Y', type: 'range', min: -3, max: 3, step: .1, val: 1, unit: '×', apply: v => { LD.rotY = +v; } },
    { key: 'ldtiltx', label: 'Miring X', type: 'range', min: -90, max: 90, step: 1, val: 15, unit: '°', apply: v => { LD.tiltX = +v; } },
    { key: 'ldtiltY', label: 'Miring Y', type: 'range', min: -90, max: 90, step: 1, val: 0, unit: '°', apply: v => { LD.tiltY = +v; } },
    { key: 'ldparallax', label: 'Ikuti pointer', type: 'check', val: false, apply: v => { LD.parallax = !!v; } },
    { key: 'ldfov', label: 'Perspektif (FOV)', type: 'range', min: 15, max: 90, step: 1, val: 38, unit: '°', apply: v => { LD.fov = +v; } },
    { key: 'ldzoom', label: 'Zoom', type: 'range', min: .4, max: 1.6, step: .05, val: 1, unit: '×', apply: v => { LD.zoom = +v; } },
  ]},
];

/** Preset loader siap pakai. */
const LD_PRESETS: Record<string, Partial<LoaderOptions>> = {
  dasar: {},
  orbitCepat: { style: 'orbit', speed: 700, thickness: 8, color: '#7aa2ff' },
  gumpalanLembut: { style: 'blob', count: 2, speed: 4200, gap: 3, color: '#c084fc', color2: '#f0abfc' },
  teksKilau: { style: 'shimmer', label: 'Berpikir', speed: 1800 },
  jatuhBesar: { style: 'drop', label: 'Menyusun', size: 64, speed: 1900 },
  garisTipis: { style: 'lines', count: 3, thickness: 8, speed: 1500 },
  kubusNeon: { style: 'cube', shading: 'neon', speed: 2200, color: '#22d3ee', color2: '#a78bfa', tiltX: 20 },
  bolaKaca: { style: 'orb', shading: 'glass', speed: 5200, color: '#34d399', color2: '#60a5fa' },
  kristal: { style: 'crystal', shading: 'glass', speed: 4600, color: '#f472b6', color2: '#818cf8' },
  pusaran: { style: 'vortex', speed: 4200, color: '#fbbf24', color2: '#f59e0b' },
};

const PRESETS: Record<string, Record<string, SettingValue>> = {
  default: {},
  berat:  { height: 100, scale: 3, dur: 1000, sblur: 24, iblur: 10, sqx: 1.16, sqy: .8, flash: 1.4, gsize: 8, gop: 1, sparks: 5, bounce: 8 },
  halus:  { height: 28, scale: 1.4, dur: 600, sblur: 8, iblur: 3, sqx: 1.02, sqy: .97, glow: false },
  hujan:  { height: 130, scale: 1.8, rotate: -8, dur: 650, sblur: 10, iblur: 4, jitter: 140, speed: 40, gop: .5 },
  meteor: { dir: 'Kiri-atas', height: 150, scale: 2.4, rotate: -20, skew: -12, dur: 800, sblur: 16, iblur: 8, gcolor: '#ff9f43', gop: 1, aura: 14, flash: 1.8, sparks: 7, sdist: 46, ssize: 3, bounce: 6 },
  salju:  { height: 70, scale: 1.2, dur: 1300, ease: 'Linear', sblur: 6, iblur: 2, sqx: 1, sqy: 1, glow: false, jitter: 200, speed: 60, tint: true, tintc: '#cfe6ff' },
  pop:    { dir: 'Dari dalam', origin: 'Tengah', scale: .3, dur: 600, sblur: 10, iblur: 2, sqx: 1.2, sqy: .85, bounce: 10, flash: 1.3, glow: false },
  huruf:  { mode: 'Huruf', stagger: 40, dur: 700, speed: 90, height: 40, scale: 1.8, sblur: 10, iblur: 4 },
};

const controls: Record<string, Control> = {};
let booting = true;
let themeMode = 'dark';
let mq: MediaQueryList | null = null;

function applyTheme(v: string): void {
  themeMode = v;
  document.documentElement.dataset.theme = v === 'system' ? (mq?.matches ? 'light' : 'dark') : v;
}

function updateDrop(): void {
  if (!controls.height || !controls.dir) return;
  const [vx, vy] = DIRS[String(controls.dir.get())];
  const h = Number(controls.height.get());
  rs().setProperty('--drop-x', (vx * h).toFixed(1) + 'px');
  rs().setProperty('--drop-y', (vy * h).toFixed(1) + 'px');
}
function updateAura(): void {
  if (!controls.aura || !controls.gcolor) return;
  rs().setProperty('--aura-color', Number(controls.aura.get()) > 0 ? String(controls.gcolor.get()) : 'transparent');
}
function updateTint(): void {
  if (!controls.tint || !controls.tintc) return;
  if (controls.tint.get()) rs().setProperty('--tint', String(controls.tintc.get()));
  else rs().removeProperty('--tint');
}
function save(): void {
  if (booting) return;
  try {
    const o: Record<string, SettingValue> = {};
    Object.keys(controls).forEach(k => { if (!controls[k].item.own) o[k] = controls[k].get(); });
    localStorage.setItem('tdc-v1', JSON.stringify(o));
  } catch {
    /* storage penuh/diblokir: pengaturan tetap berlaku di sesi ini */
  }
}
function setCSS(it: SettingItem, raw: SettingValue): void {
  const v = it.opts ? it.opts[String(raw)] : raw;
  if (it.css) it.css(String(v)).forEach(([n, x]) => rs().setProperty(n, x));
  if (it.apply) it.apply(v as string | number | boolean, raw);
  save();
}

/* ---- preview di halaman pengaturan ---- */
let pv: HTMLElement | null = null;
let pvTimer: ReturnType<typeof setInterval> | null = null;
let pvView: MDView | null = null;
const PV_TEXT = 'Setiap **token** jatuh, napak ke latar, lalu *blurnya* hilang.\n\n- Geser slider untuk lihat bedanya\n- Coba preset `Meteor` atau `Salju`';

/** Hook dari modul chat yang dipakai tombol di halaman pengaturan. */
export interface SettingsHooks {
  demoUi(): void;
}

/** Bangun grup collapsible + kontrolnya ke dalam host (dipakai Tampilan & Loader). */
function buildGroups(host: HTMLElement, groups: SettingGroup[]): void {
  groups.forEach(g => {
    const det = document.createElement('details');
    det.className = 'grp-d';
    if (g.open) det.open = true;
    det.innerHTML = `<summary>${g.title}</summary>`;
    g.items.forEach(it => {
      const row = document.createElement('div');
      row.className = 'row' + (it.type === 'range' ? '' : ' wide');
      let input: HTMLInputElement;
      if (it.type === 'range') {
        row.innerHTML = `<span>${it.label}</span><input type="range" min="${it.min}" max="${it.max}" step="${it.step}" value="${it.val}"><output></output>`;
        input = row.querySelector('input')!;
        const out = row.querySelector('output')!;
        controls[it.key] = {
          def: it.val, view: it.view, item: it,
          get: () => input.value,
          set: v => { input.value = String(v); out.textContent = String(v) + (it.unit || ''); setCSS(it, input.value); },
        };
        input.addEventListener('input', () => { out.textContent = input.value + (it.unit || ''); setCSS(it, input.value); });
      } else if (it.type === 'select') {
        row.innerHTML = `<span>${it.label}</span><select>${Object.keys(it.opts!).map(k => `<option${k === it.val ? ' selected' : ''}>${k}</option>`).join('')}</select>`;
        const sel = row.querySelector('select')!;
        controls[it.key] = { def: it.val, view: it.view, item: it, get: () => sel.value, set: v => { sel.value = String(v); setCSS(it, sel.value); } };
        sel.addEventListener('change', () => setCSS(it, sel.value));
      } else if (it.type === 'text') {
        row.innerHTML = `<span>${it.label}</span><input type="text" value="${it.val}" placeholder="${it.ph || ''}" maxlength="${it.maxlen || 80}">`;
        input = row.querySelector('input')!;
        controls[it.key] = { def: it.val, view: it.view, item: it, get: () => input.value, set: v => { input.value = String(v); setCSS(it, input.value); } };
        input.addEventListener('input', () => setCSS(it, input.value));
      } else if (it.type === 'color') {
        row.innerHTML = `<span>${it.label}</span><input type="color" value="${it.val}">`;
        input = row.querySelector('input')!;
        controls[it.key] = { def: it.val, view: it.view, item: it, get: () => input.value, set: v => { input.value = String(v); setCSS(it, input.value); } };
        input.addEventListener('input', () => setCSS(it, input.value));
      } else {
        row.innerHTML = `<span>${it.label}</span><input type="checkbox" ${it.val ? 'checked' : ''}>`;
        input = row.querySelector('input')!;
        controls[it.key] = { def: it.val, view: it.view, item: it, get: () => input.checked, set: v => { input.checked = !!v; setCSS(it, input.checked); } };
        input.addEventListener('change', () => setCSS(it, input.checked));
      }
      det.appendChild(row);
    });
    host.appendChild(det);
  });
}

/**
 * Bangun panel pengaturan, pasang semua kontrol, dan pulihkan nilai tersimpan.
 * Dipanggil sekali dari komponen client setelah markup shell terpasang.
 */
export function initSettings(hooks: SettingsHooks): void {
  mq = matchMedia('(prefers-color-scheme: light)');
  mq.addEventListener('change', () => { if (themeMode === 'system') applyTheme('system'); });

  buildGroups(el('#panel'), GROUPS);

  buildGroups(el('#ldPanel'), LD_GROUPS);
  el('#ldPresets').innerHTML = Object.keys(LD_PRESETS).map((k, i) => `<button class="chip" data-ldpreset="${k}">${i === 0 ? 'Default' : k.replace(/([A-Z])/g, ' $1').replace(/^./, c => c.toUpperCase())}</button>`).join('');
  document.querySelectorAll<HTMLElement>('[data-ldpreset]').forEach(b => { b.onclick = () => applyLoaderPreset(b.dataset.ldpreset || 'dasar'); });

  Object.values(controls).forEach(c => setCSS(c.item, c.get()));
  updateDrop(); updateAura(); updateTint();
  try {
    const saved = JSON.parse(localStorage.getItem('tdc-v1') || 'null') as Record<string, SettingValue> | null;
    if (saved)
      Object.keys(saved).forEach(k => {
        if ((k === 'accent' || k === 'gcolor') && saved[k] === '#7aa2ff') return; // default lama (biru) -> pakai hijau baru
        if (controls[k]) controls[k].set(saved[k]);
      });
  } catch {
    /* data tersimpan rusak: pakai default */
  }
  booting = false;

  pv = el<HTMLElement>('#pv');
  el('#pvPlay').addEventListener('click', playPreview);

  // Preview loader: tiap perubahan opsi langsung memperbarui animasinya.
  document.querySelectorAll<HTMLInputElement>('#ldPanel input, #ldPanel select').forEach(i => {
    i.addEventListener('input', playLoaderPreview);
    i.addEventListener('change', playLoaderPreview);
  });
  playLoaderPreview();
  el('#ldReset').addEventListener('click', () => { resetLoader(); });

  // Appearance: panel kaca liquid + tombol salin/reset.
  const lgHost = el<HTMLElement>('#lgPanel');
  initAppearance(lgHost);
  el('#lgReset').addEventListener('click', () => resetAppearance(lgHost));
  el('#lgCopy').addEventListener('click', async (e: Event) => {
    const btn = e.currentTarget as HTMLButtonElement;
    const cfg = `const glass = liquidGlass(${JSON.stringify(glassOpts(), null, 2)});`;
    try { await navigator.clipboard.writeText(cfg); btn.textContent = 'Tersalin ✓'; } catch { window.prompt('Salin ini:', cfg); }
    setTimeout(() => (btn.textContent = 'Salin config'), 1500);
  });
  el('#ldCopy').addEventListener('click', async (e: Event) => {
    const btn = e.currentTarget as HTMLButtonElement;
    const o = LD;
    const css = `/* loader.css sudah ada di app */\nconst LD = ${JSON.stringify(o, null, 2)};`;
    try { await navigator.clipboard.writeText(css); btn.textContent = 'Tersalin ✓'; } catch { window.prompt('Salin ini:', css); }
    setTimeout(() => (btn.textContent = 'Salin CSS + config'), 1500);
  });

  // Tema yang diubah dari menu sidebar disinkronkan ke kontrol Tema di sini.
  document.addEventListener('tdc-theme', (e: Event) => {
    const t = (e as CustomEvent<string>).detail;
    if (controls.theme) controls.theme.set(t === 'light' ? 'Terang' : 'Gelap');
  });

  // Tab halaman: Profil / Tampilan / Loader.
  document.querySelectorAll<HTMLElement>('#pageTabs [data-tab]').forEach(t => {
    t.onclick = () => showTab(t.dataset.tab || 'tampilan');
  });

  // Profil pengguna (disimpan di perangkat ini).
  initProfile();
  document.querySelectorAll<HTMLElement>('[data-preset]').forEach(b => { b.onclick = () => applyPreset(b.dataset.preset || 'default'); });
  el('#resetAll').addEventListener('click', () => { resetAll(true); playPreview(); });
  el('#copyUiPrompt').addEventListener('click', async (e: Event) => {
    const btn = e.currentTarget as HTMLButtonElement;
    try { await navigator.clipboard.writeText(UI_PROMPT); btn.textContent = 'Tersalin ✓'; } catch { window.prompt('Salin ini:', UI_PROMPT); }
    setTimeout(() => (btn.textContent = 'Salin prompt UI engine'), 1500);
  });
  el('#demoUi').addEventListener('click', () => hooks.demoUi());
  el('#copyCss').addEventListener('click', async (e: Event) => {
    const cs = getComputedStyle(document.documentElement);
    const names = ['--drop-x', '--drop-y', '--start-scale', '--start-rotate', '--start-skew', '--origin', '--start-blur', '--impact-blur',
      '--squash-x', '--squash-y', '--bounce', '--flash', '--aura', '--aura-color', '--duration', '--fall-ease',
      '--glow-color', '--glow-size', '--glow-blur', '--glow-opacity', '--spark-size'];
    if (rs().getPropertyValue('--tint')) names.push('--tint');
    const o = OPTS;
    const cfg = `// JS:\nconst OPTS = { mode: '${o.mode}', stagger: ${o.stagger}, jitter: ${o.jitter}, sparks: ${o.sparks}, sparkDist: ${o.sparkDist}, autoScroll: ${o.autoScroll} };`;
    const css = ':root {\n' + names.map(n => `  ${n}: ${cs.getPropertyValue(n).trim()};`).join('\n') + '\n}\n\n' + cfg;
    const btn = e.currentTarget as HTMLButtonElement;
    try { await navigator.clipboard.writeText(css); btn.textContent = 'Tersalin ✓'; } catch { window.prompt('Salin ini:', css); }
    setTimeout(() => (btn.textContent = 'Salin CSS + config'), 1500);
  });
}

/** Putar ulang animasi preview di halaman pengaturan. */
export function playPreview(): void {
  if (!pv) return;
  if (pvTimer) clearInterval(pvTimer);
  pv.replaceChildren();
  pvView = new MDView(pv, pv);
  const toks = PV_TEXT.match(/\s*\S+/g) || [];
  let i = 0;
  let buf = '';
  pvTimer = setInterval(() => {
    if (i >= toks.length) {
      if (pvTimer) clearInterval(pvTimer);
      void pvView?.finalize();
      return;
    }
    buf += toks[i++];
    pvView?.set(buf);
  }, Number(controls.speed.get()));
}

/** Kembalikan semua kontrol ke default (`includeView` juga me-reset tema/teks). */
export function resetAll(includeView: boolean): void {
  Object.values(controls).forEach(c => { if (!c.item.own && (includeView || !c.view)) c.set(c.def); });
  if (includeView) {
    const lg = document.querySelector<HTMLElement>('#lgPanel');
    if (lg) resetAppearance(lg);
  }
}

/** Terapkan preset animasi lalu putar preview. */
export function applyPreset(name: string): void {
  resetAll(false);
  const p = PRESETS[name] || {};
  Object.keys(p).forEach(k => { if (controls[k]) controls[k].set(p[k]); });
  playPreview();
}

/* ---- tab halaman pengaturan ---- */
/** Tampilkan satu tab (Profil / Tampilan / Loader / Appearance) dan sembunyikan sisanya. */
export function showTab(name: string): void {
  document.querySelectorAll<HTMLElement>('#pageTabs [data-tab]').forEach(t => t.setAttribute('aria-selected', String(t.dataset.tab === name)));
  document.querySelectorAll<HTMLElement>('#settingsPage [data-pane]').forEach(p => { p.hidden = p.dataset.pane !== name; });
  const sc = document.querySelector('#settingsPage .page-scroll');
  if (sc) sc.scrollTop = 0;
  if (name === 'loader') playLoaderPreview();
  if (name === 'tampilan') playPreview();
}

/* ---- preview loader ---- */
let ldHost: HTMLElement | null = null;

/** Gambar ulang loader di halaman pengaturan sesuai opsi sekarang. */
export function playLoaderPreview(): void {
  ldHost = ldHost || document.querySelector<HTMLElement>('#ldPreview');
  if (ldHost) rerenderLoader(ldHost);
}

/** Opsi loader default (dipakai reset & dasar preset). */
const LD_DEFAULTS: LoaderOptions = { ...LD };

/**
 * Terapkan opsi loader lalu sinkronkan semua kontrolnya.
 * Urutan penting: kontrol di-set dulu (yang juga menulis ke LD), baru nilai
 * yang tidak punya kontrol (warna kosong = ikut teks) dikembalikan.
 */
function syncLoaderControls(o: LoaderOptions): void {
  const labelOpts = controls.ldlabel?.item.opts || {};
  const byKey: Record<string, SettingValue> = {
    ldsize: o.size, ldcount: o.count, ldgap: o.gap, ldthick: o.thickness, ldspread: o.spread,
    ldspeed: o.speed, ldglow: o.glow, ldblur: o.blur,
    ldcolor: o.color || '#10a37f', ldcolor2: o.color2 || '#7aa2ff',
    ldstyle: Object.keys(LD_STYLES).find(k => LD_STYLES[k] === o.style) || 'Titik',
    ldlabel: Object.keys(labelOpts).find(k => labelOpts[k] === o.label) || 'Tanpa teks',
    ldshading: o.shading || 'solid', ldwire: o.wireframe, ldspec: o.specular, ldrim: o.rim,
    ldrotx: o.rotX, ldroty: o.rotY, ldtiltx: o.tiltX, ldtiltY: o.tiltY, ldparallax: o.parallax,
    ldfov: o.fov, ldzoom: o.zoom,
  };
  Object.keys(byKey).forEach(k => controls[k]?.set(byKey[k]));
  LD.color = o.color;
  LD.color2 = o.color2;
  playLoaderPreview();
}

/** Kembalikan opsi loader ke default lalu gambar ulang. */
export function resetLoader(): void {
  syncLoaderControls(LD_DEFAULTS);
}

/** Terapkan preset loader di atas default. */
export function applyLoaderPreset(name: string): void {
  syncLoaderControls({ ...LD_DEFAULTS, ...(LD_PRESETS[name] || {}) });
}

/* ---- profil pengguna ---- */
const PKEY = 'tdc-profile-v1';
const PROF_GROUPS: SettingGroup[] = [
  { title: 'Identitas', open: true, items: [
    { key: 'pname', label: 'Nama tampilan', type: 'text', val: 'Remon', ph: 'Nama kamu', maxlen: 40, own: true, apply: () => renderProfile() },
    { key: 'pav', label: 'Avatar', type: 'text', val: '', ph: 'Kosong = inisial nama', maxlen: 2, own: true, apply: () => renderProfile() },
    { key: 'pbio', label: 'Bio singkat', type: 'text', val: '', ph: 'Satu baris tentang kamu', maxlen: 80, own: true, apply: () => renderProfile() },
  ]},
];

/** Baca/tulis profil dari localStorage dan perbarui kartu profil. */
function renderProfile(): void {
  const nama = String(controls.pname?.get() ?? 'Remon');
  const av = String(controls.pav?.get() ?? '');
  const bio = String(controls.pbio?.get() ?? '');
  const profil = { name: nama, avatar: av || nama.slice(0, 1).toUpperCase(), bio };
  try { localStorage.setItem(PKEY, JSON.stringify(profil)); } catch { /* storage penuh: abaikan */ }
  const avEl = document.querySelector('#profAv');
  const nmEl = document.querySelector('#profName');
  const bioEl = document.querySelector('#profBio');
  if (avEl) avEl.textContent = profil.avatar;
  if (nmEl) nmEl.textContent = profil.name;
  if (bioEl) bioEl.textContent = profil.bio || 'Belum ada bio.';
  // Kartu profil di sidebar ikut diperbarui lewat event (shell.ts mendengarkannya).
  document.dispatchEvent(new CustomEvent('tdc-profile', { detail: profil }));
}

function initProfile(): void {
  buildGroups(el('#profPanel'), PROF_GROUPS);
  try {
    const saved = JSON.parse(localStorage.getItem(PKEY) || 'null') as { name?: string; avatar?: string; bio?: string } | null;
    if (saved) {
      if (saved.name && controls.pname) controls.pname.set(saved.name);
      if (saved.avatar && controls.pav) controls.pav.set(saved.avatar);
      if (saved.bio && controls.pbio) controls.pbio.set(saved.bio);
    }
  } catch { /* data rusak: pakai default */ }
  renderProfile();
}

export { controls, GROUPS, PRESETS };
export type { Control, SettingItem, SettingValue, MarkdownFlags };
