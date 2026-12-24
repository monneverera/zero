// Panel Pengaturan > Appearance: SATU tempat kustomisasi untuk kaca normal
// (mode B, elemen [data-glass]) dan playground penuh (mode A, WebGL).
// Slider opsi kaca diteruskan ke keduanya lewat set(); slider khusus playground
// lewat setPlayground(). Nilai kaca normal disimpan ke localStorage.
import { set, reset, opts, save, setA11y, a11y, playgroundBackground, setPlayground } from '../liquid/liquid';
import type { GlassOptions } from '../liquid/liquid-glass';

type A11yKey = keyof ReturnType<typeof a11y>;

/** Kunci opsi: milik kaca normal (GlassOptions) atau hanya dibaca playground. */
type Key = keyof GlassOptions | 'clear' | 'grain' | 'refl' | 'prof' | 'w' | 'h' | 'round' | 'merge'
  | 'drag' | 'fric' | 'grav' | 'bounce' | 'stretch' | 'cohes' | 'pull' | 'pullAmount';

/** Satu kontrol slider di panel. */
type Num = { key: Key; label: string; min: number; max: number; step: number };
/** Satu kontrol checkbox opsi kaca atau preferensi aksesibilitas. */
type Check = { key: Key | A11yKey; label: string; a11y?: boolean };
/** Satu kontrol warna opsi kaca. */
type Color = { key: keyof GlassOptions; label: string };
type Grup = { title: string; open?: boolean; nums?: Num[]; checks?: Check[]; colors?: Color[] };

/** Nilai awal playground untuk opsi yang tidak ada di kaca normal (konstanta P di liquid-glass.js). */
const UI_ONLY: Record<string, number | boolean> = {
  clear: .94, grain: 0, refl: 1, prof: 3, w: 90, h: 70, round: 1, merge: 40,
  drag: 260, fric: 1.2, grav: 0, bounce: .7, stretch: .45, cohes: 6, pull: false, pullAmount: 1,
};

/** Preset cepat: nilai kaca normal dan playground sekaligus. */
const PRESETS: Record<'buram' | 'jeli', { glass: GlassOptions; ui: Record<string, unknown> }> = {
  buram: { glass: { blur: 28, tint: .2, disp: .01 }, ui: { blur: 28, clear: .8, tint: .2, grain: .35, disp: .01 } },
  jeli: { glass: { stiff: 70, damp: 2.5, tint: .25, hue: 330 }, ui: { stiff: 70, damp: 2.5, stretch: .9, cohes: 14, merge: 65, tint: .25, hue: 330 } },
};

/** Terapkan preset ke kaca normal dan playground sekaligus. */
function applyPreset(name: 'buram' | 'jeli'): void {
  const p = PRESETS[name];
  set(p.glass, false);
  setPlayground(p.ui);
}

// Rentang mengikuti demo (liquid-glass.html) dan tabel dokumen LIQUID-GLASS-AGENT.md.
const GROUPS: Grup[] = [
  { title: 'Buram dan bening', open: true, nums: [
    { key: 'blur', label: 'Buram', min: 0, max: 60, step: 1 },
    { key: 'clear', label: 'Kejernihan', min: 0, max: 1, step: .01 },
    { key: 'tint', label: 'Kadar warna', min: 0, max: .8, step: .01 },
    { key: 'hue', label: 'Rona warna', min: 0, max: 360, step: 1 },
    { key: 'sat', label: 'Saturasi', min: 0, max: 2.5, step: .05 },
    { key: 'grain', label: 'Butiran es', min: 0, max: 1, step: .01 },
  ]},
  { title: 'Optik', nums: [
    { key: 'ior', label: 'Indeks bias', min: 1, max: 2.5, step: .01 },
    { key: 'thick', label: 'Tebal kaca', min: 0, max: 120, step: 1 },
    { key: 'bevel', label: 'Lebar lengkung tepi', min: 4, max: 100, step: 1 },
    { key: 'prof', label: 'Profil tepi', min: 1.5, max: 7, step: .1 },
    { key: 'gap', label: 'Jarak ke latar', min: 0, max: 150, step: 1 },
    { key: 'disp', label: 'Dispersi pelangi', min: 0, max: .15, step: .005 },
    { key: 'refl', label: 'Pantulan Fresnel', min: 0, max: 3, step: .05 },
    { key: 'spec', label: 'Kilau', min: 0, max: 2, step: .05 },
    { key: 'light', label: 'Arah cahaya', min: 0, max: 360, step: 1 },
    { key: 'shadow', label: 'Bayangan', min: 0, max: 1, step: .01 },
  ]},
  { title: 'Bentuk tetesan', nums: [
    { key: 'w', label: 'Lebar', min: 30, max: 180, step: 1 },
    { key: 'h', label: 'Tinggi', min: 30, max: 180, step: 1 },
    { key: 'round', label: 'Kebulatan', min: 0, max: 1, step: .01 },
    { key: 'merge', label: 'Peleburan', min: 0, max: 100, step: 1 },
  ]},
  { title: 'Fisika', nums: [
    { key: 'mass', label: 'Massa', min: .2, max: 5, step: .1 },
    { key: 'stiff', label: 'Kekakuan kaca', min: 20, max: 600, step: 5 },
    { key: 'damp', label: 'Redaman goyang', min: 0, max: 30, step: .5 },
    { key: 'drag', label: 'Kekuatan tarikan', min: 20, max: 800, step: 10 },
    { key: 'fric', label: 'Hambatan udara', min: 0, max: 8, step: .1 },
    { key: 'grav', label: 'Gravitasi (px/s²)', min: -2000, max: 2000, step: 50 },
    { key: 'bounce', label: 'Pantulan dinding', min: 0, max: 1, step: .01 },
    { key: 'stretch', label: 'Kelenturan', min: 0, max: 1, step: .01 },
    { key: 'cohes', label: 'Tegangan permukaan', min: 0, max: 30, step: .5 },
    { key: 'squish', label: 'Penyok saat ditekan', min: 0, max: .3, step: .01 },
    { key: 'grow', label: 'Skala kenop aktif', min: 1, max: 2, step: .05 },
  ], checks: [{ key: 'press', label: 'Tombol ikut menyok saat ditekan' }] },
  { title: 'Warna kenop', colors: [{ key: 'solid', label: 'Warna saat diam (kosong = kaca)' }] },
  { title: 'Interaksi (UI ini dan playground)', checks: [
    { key: 'pull', label: 'Tombol dan kartu bisa ditarik' },
  ], nums: [
    { key: 'pullAmount', label: 'Kelenturan tarikan', min: 0, max: 3, step: .1 },
  ] },
  { title: 'Aksesibilitas', checks: [
    { key: 'reduceMotion', label: 'Kurangi gerak', a11y: true },
    { key: 'reduceTransparency', label: 'Kurangi transparansi', a11y: true },
    { key: 'highContrast', label: 'Kontras tinggi', a11y: true },
    { key: 'largeText', label: 'Teks besar', a11y: true },
  ]},
];

/** Opsi milik kaca normal (ada di GlassOptions). */
const isGlassKey = (k: string): k is keyof GlassOptions => k in opts();

/** Nilai awal slider: dari pengaturan kaca normal, atau default playground. */
function initialValue(k: Key): number | string {
  const cur = opts() as Record<string, unknown>;
  if (cur[k] != null && typeof cur[k] !== 'boolean') return cur[k] as number | string;
  return typeof UI_ONLY[k] === 'boolean' ? 0 : (UI_ONLY[k] ?? 0);
}

/** Bangun panel Appearance ke dalam host, lalu pasang event tiap kontrol. */
export function initAppearance(host: HTMLElement): void {
  host.innerHTML = `<div class="lg-pg-row">${
    (['buram', 'jeli'] as const).map(n => `<button type="button" class="chip" data-lgp="${n}">${n[0].toUpperCase() + n.slice(1)}</button>`).join('')
  }</div>
  <p class="lg-note">Pengaturan kaca berlaku untuk UI Next chat dan playground sekaligus; opsi khusus playground tetap tersimpan dan dipakai saat playground dibuka.</p>
  <div class="row wide lg-top"><span>Warna aksen (tab aktif, tombol, playground)</span><input type="color" data-lgx="accent" value="${String(initialValue('accent' as Key) || '#10a37f')}"></div>
  <div class="row wide lg-top"><span>Atur tebal kaca slider tab sendiri</span><input type="checkbox" data-lgx="tabOn"></div>
  <div class="row"><span>Tebal slider tab</span><input type="range" data-lgx="tabThickness" min="1" max="120" step="1" value="20" disabled><output>20</output></div>
  <div class="row wide lg-top"><span>Pakai fotomu sebagai latar playground</span><input type="file" accept="image/*" data-lgx="photo"></div>
  ${GROUPS.map(g => `<details class="grp-d"${g.open ? ' open' : ''}><summary>${g.title}</summary>${
    (g.nums || []).map(n => {
      const v = initialValue(n.key);
      return `<div class="row"><span>${n.label}</span><input type="range" data-lg="${n.key}" min="${n.min}" max="${n.max}" step="${n.step}" value="${v}"><output>${v}</output></div>`;
    }).join('')
  }${
    (g.colors || []).map(c => `<div class="row wide"><span>${c.label}</span><input type="color" data-lgc="${c.key}" value="${(opts() as Record<string, unknown>)[c.key] || '#ffffff'}"></div>`).join('')
  }${
    (g.checks || []).map(ch => `<div class="row wide"><span>${ch.label}</span><input type="checkbox" ${ch.a11y ? `data-lga="${ch.key}"` : `data-lgb="${ch.key}"`}${(ch.a11y ? a11y()[ch.key as A11yKey] : (opts() as Record<string, unknown>)[ch.key]) ? ' checked' : ''}></div>`).join('')
  }</details>`).join('')}`;

  // Slider: kaca normal dan playground diubah bersamaan.
  host.querySelectorAll<HTMLInputElement>('input[data-lg]').forEach(i => {
    const key = i.dataset.lg as Key;
    const out = i.parentElement?.querySelector('output');
    i.addEventListener('input', () => {
      const v = Number(i.value);
      if (out) out.textContent = String(v);
      if (isGlassKey(key)) set({ [key]: v }, false);
      else setPlayground({ [key]: v });
    });
    i.addEventListener('change', () => save(opts()));
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lgc]').forEach(i => {
    i.addEventListener('input', () => set({ [i.dataset.lgc as keyof GlassOptions]: i.value }, false));
    i.addEventListener('change', () => save(opts()));
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lgb]').forEach(i => {
    const key = i.dataset.lgb as keyof GlassOptions;
    i.addEventListener('change', () => set({ [key]: i.checked }));
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lga]').forEach(i => {
    i.addEventListener('change', () => setA11y(i.dataset.lga as A11yKey, i.checked));
  });

  // Preset: kaca normal dan playground diubah bersamaan.
  host.querySelectorAll<HTMLButtonElement>('button[data-lgp]').forEach(b => {
    b.addEventListener('click', () => applyPreset(b.dataset.lgp as 'buram' | 'jeli'));
  });

  // Kontrol playground tambahan.
  const accent = host.querySelector<HTMLInputElement>('input[data-lgx="accent"]')!;
  accent.addEventListener('input', () => setPlayground({ accent: accent.value }));
  const tabOn = host.querySelector<HTMLInputElement>('input[data-lgx="tabOn"]')!;
  const tabThick = host.querySelector<HTMLInputElement>('input[data-lgx="tabThickness"]')!;
  const tabValue = (): number | null => (tabOn.checked ? Number(tabThick.value) : null);
  tabOn.addEventListener('change', () => {
    tabThick.disabled = !tabOn.checked;
    setPlayground({ tabThickness: tabValue() });
  });
  tabThick.addEventListener('input', () => {
    tabThick.nextElementSibling!.textContent = tabThick.value;
    setPlayground({ tabThickness: tabValue() });
  });
  const photo = host.querySelector<HTMLInputElement>('input[data-lgx="photo"]')!;
  photo.addEventListener('change', () => {
    const f = photo.files?.[0];
    if (f) playgroundBackground(URL.createObjectURL(f));
  });
}

/** Tombol Reset kaca: kembalikan slider, warna, dan checkbox ke default. */
export function resetAppearance(host: HTMLElement): void {
  reset();
  const cur = opts() as Record<string, unknown>;
  host.querySelectorAll<HTMLInputElement>('input[data-lg]').forEach(i => {
    const k = i.dataset.lg as string;
    const v = cur[k] ?? UI_ONLY[k];
    if (v == null) return;
    i.value = String(v);
    const out = i.parentElement?.querySelector('output');
    if (out) out.textContent = String(v);
    if (!isGlassKey(k)) setPlayground({ [k]: v });
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lgc]').forEach(i => {
    i.value = String(cur[i.dataset.lgc as string] || '#ffffff');
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lgb]').forEach(i => {
    i.checked = !!cur[i.dataset.lgb as string];
  });
  host.querySelectorAll<HTMLInputElement>('input[data-lga]').forEach(i => {
    i.checked = false;
    setA11y(i.dataset.lga as A11yKey, false);
  });
}
