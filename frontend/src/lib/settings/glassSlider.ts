/**
 * Slider kaca cair ringan untuk panel Pengaturan.
 *
 * Logikanya diambil dari slider di liquid-glass.js (playground):
 * - input range asli tetap jadi satu-satunya sumber nilai, tapi dibuat transparan
 *   dan ditumpuk di atas, jadi keyboard, sentuh, dan klik di mana pun tetap jalan;
 * - rel dan isi terisi digambar sebagai lapisan biasa;
 * - kenop bergerak dengan pegas (run: v += (k*(target-x) - d*v) * dt), melar
 *   searah gerak saat digeser, lalu bergoyang saat berhenti;
 * - kenop aktif sedikit membesar (grow) dan menyok saat ditekan (squish).
 * Bedanya dengan playground: elemen kenop adalah DOM sungguhan, jadi kaca
 * liquid mode B ([data-glass]) bisa memasang pembiasan di atasnya.
 */

/** Nilai satu pegas: posisi, kecepatan, dan target. */
type Spring = { x: number; v: number; t: number };

export interface GlassSliderOpts {
  label: string;
  min: number;
  max: number;
  step: number;
  value: number;
  /** Slider nonaktif (mis. tebal tab sebelum opsi tab dinyalakan). */
  disabled?: boolean;
  /** Dipanggil saat nilai berubah karena geseran (setara event input). */
  onInput?: (v: number) => void;
  /** Dipanggil saat nilai selesai diubah (setara event change). */
  onChange?: (v: number) => void;
}

const PREFS = {
  stiff: 420,
  damp: 26,
  grow: 1.12,
  squish: 0.04,
  stretch: 0.5,
};

const spring = (x = 0): Spring => ({ x, v: 0, t: x });
const clamp = (v: number, a: number, b: number): number => Math.max(a, Math.min(b, v));

/** Kurangi gerak: langsung ke target tanpa animasi. */
function reduced(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Integrasi pegas dengan langkah kecil supaya stabil di semua frame rate. */
function run(s: Spring, dt: number, k: number, d: number): boolean {
  if (reduced()) { s.x = s.t; s.v = 0; return false; }
  let moving = false;
  for (let left = dt; left > 0; left -= 0.004) {
    const h = Math.min(left, 0.004);
    s.v += (k * (s.t - s.x) - d * s.v) * h;
    s.x += s.v * h;
  }
  if (Math.abs(s.v) > 0.01 || Math.abs(s.t - s.x) > 0.002) moving = true;
  return moving;
}

/**
 * Ganti satu input range dengan slider kaca. Elemen yang dikembalikan menjaga
 * API yang dipakai panel: `.value`, `.disabled`, `input`/`change`, dan sibling
 * `output` untuk label angka. `setValue` memperbarui nilai + kenop sekaligus
 * (dipakai tombol Reset).
 */
export function glassSlider(o: GlassSliderOpts): { el: HTMLElement; input: HTMLInputElement; setValue: (v: number) => void } {
  const wrap = document.createElement('div');
  wrap.className = 'gs';

  const track = document.createElement('div');
  track.className = 'gs-track';
  const fill = document.createElement('div');
  fill.className = 'gs-fill';
  track.append(fill);

  const knob = document.createElement('div');
  knob.className = 'gs-knob';
  knob.dataset.glass = '{"solid":"#ffffff","tint":0.06,"blur":2,"grow":1.15,"round":1}';

  const input = document.createElement('input');
  input.type = 'range';
  input.min = String(o.min);
  input.max = String(o.max);
  input.step = String(o.step);
  input.value = String(o.value);
  input.disabled = !!o.disabled;
  input.setAttribute('aria-label', o.label);

  wrap.append(track, knob, input);

  const frac = (): number => {
    const span = o.max - o.min;
    return span > 0 ? clamp((Number(input.value) - o.min) / span, 0, 1) : 0;
  };

  const pos = spring(frac());
  const press = spring();
  const def = spring();
  let down = false;
  let raf = 0;
  let last = 0;

  const draw = (): void => {
    const f = frac();
    const p = clamp(pos.x, 0, 1);
    const wobble = clamp(def.x, -0.3, 0.35);
    const hold = clamp(press.x, 0, 1);
    const grow = 1 + hold * (PREFS.grow - 1);
    const w = (1 + wobble) * grow;
    const h = (1 - wobble * 0.6 - hold * PREFS.squish) * grow;
    fill.style.width = `${p * 100}%`;
    knob.style.left = `${p * 100}%`;
    knob.style.transform = `translate(-50%, -50%) scale(${w}, ${h})`;
  };

  const frame = (t: number): void => {
    const dt = Math.min((t - last) / 1000 || 0.016, 0.05);
    last = t;
    pos.t = frac();
    press.t = down ? 1 : 0;
    // Kelenturan mengikuti kecepatan kenop, sama seperti knob() di playground.
    const vx = (pos.t - pos.x) / Math.max(dt, 0.001);
    def.t = reduced() ? 0 : clamp(Math.abs(vx) * 0.02, 0, 0.6) * PREFS.stretch;
    const a = run(pos, dt, PREFS.stiff, PREFS.damp);
    const b = run(press, dt, 700, 46);
    const c = run(def, dt, PREFS.stiff * 1.5, Math.max(PREFS.damp * 1.6, 10));
    draw();
    raf = a || b || c ? requestAnimationFrame(frame) : 0;
  };

  const wake = (): void => {
    if (raf) return;
    last = performance.now();
    raf = requestAnimationFrame(frame);
  };

  input.addEventListener('pointerdown', () => { down = true; wake(); });
  const release = (): void => { if (!down) return; down = false; wake(); };
  window.addEventListener('pointerup', release);
  window.addEventListener('pointercancel', release);
  input.addEventListener('input', () => {
    wake();
    draw();
    o.onInput?.(Number(input.value));
  });
  input.addEventListener('change', () => o.onChange?.(Number(input.value)));
  input.addEventListener('focus', () => wrap.classList.add('gs-focus'));
  input.addEventListener('blur', () => wrap.classList.remove('gs-focus'));

  draw();
  return {
    el: wrap,
    input,
    setValue: (v: number) => {
      input.value = String(v);
      pos.t = frac();
      wake();
    },
  };
}
