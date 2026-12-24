// Kaca liquid (mode B): ditempel ke elemen [data-glass] yang sudah ada.
// Modul aslinya ada di liquid-glass.js; di sini hanya pengelolaan instance,
// penyimpanan pengaturan, dan preferensi aksesibilitas.
import { liquidGlass, defaults, type GlassHandle, type GlassOptions } from './liquid-glass';

/** Kunci localStorage untuk pengaturan kaca. */
const KEY = 'lg-v1';

/** Preferensi aksesibilitas: menerapkan kelas ke <html> dan ikut ke opsi kaca. */
type A11y = { reduceMotion: boolean; reduceTransparency: boolean; highContrast: boolean; largeText: boolean };

const A11Y: A11y = { reduceMotion: false, reduceTransparency: false, highContrast: false, largeText: false };

let handle: GlassHandle | null = null;
let current: GlassOptions = { ...defaults };
/** Opsi yang hanya dipahami playground (w/h, merge, gravitasi, dst.) tetap disimpan di sini. */
const extra: Record<string, unknown> = {};
/** API playground penuh (mode A) yang sedang aktif; panel Appearance mengubah keduanya sekaligus. */
type PlaygroundApi = { set: (next?: Record<string, unknown>) => void; background?: (src?: string) => void };
let playUI: PlaygroundApi | null = null;

/** Daftarkan playground aktif agar panel Appearance bisa mengubahnya juga. */
export function attachPlayground(ui: PlaygroundApi | null | undefined): void {
  playUI = ui ?? null;
  // Opsi yang hanya ada di playground dipulihkan dari penyimpanan begitu playground siap.
  playUI?.set({ ...extra });
  if (extra.accent) document.documentElement.style.setProperty('--accent', String(extra.accent));
}

/** Ganti latar playground aktif (dipakai input foto di panel Appearance). */
export function playgroundBackground(src?: string): void {
  playUI?.background?.(src);
}

/** Kirim opsi yang hanya dipahami playground (mis. w/h, pull, accent, tabThickness). */
export function setPlayground(next: Record<string, unknown>): void {
  set(next as GlassOptions, true);
}

/** Nilai tersimpan (localStorage) digabung dengan default; data rusak diabaikan. */
function load(): GlassOptions {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const stored = JSON.parse(raw) as Record<string, unknown>;
      // Kunci yang bukan opsi kaca normal (mis. w, merge, gravitasi) disimpan
      // terpisah lalu diteruskan ke playground saat dipasang.
      for (const [k, v] of Object.entries(stored)) {
        if (!(k in defaults)) { extra[k] = v; delete stored[k]; }
      }
      return { ...defaults, ...(stored as GlassOptions) };
    }
  } catch {
    /* data tersimpan rusak: pakai default */
  }
  return { ...defaults };
}

/** Simpan pengaturan; localStorage bisa gagal (mode privat, kuota) jadi dibungkus try/catch. */
export function save(next: GlassOptions): void {
  try { localStorage.setItem(KEY, JSON.stringify({ ...next, ...extra })); } catch { /* abaikan */ }
}

/** Pengaturan aktif saat ini. */
export const opts = (): GlassOptions => ({ ...current });

/** Terapkan preferensi aksesibilitas: kelas di <html> dan opsi kaca yang menyertainya. */
function applyA11y(): void {
  const r = document.documentElement;
  r.classList.toggle('lg-gerak', A11Y.reduceMotion);
  r.classList.toggle('lg-padat', A11Y.reduceTransparency);
  r.classList.toggle('lg-kontras', A11Y.highContrast);
  r.classList.toggle('lg-besar', A11Y.largeText);
}

/** Set satu preferensi aksesibilitas (dipakai panel Appearance dan playground). */
export function setA11y(k: keyof A11y, v: boolean): void {
  A11Y[k] = v;
  applyA11y();
  if (k === 'reduceTransparency') handle?.update({ tint: v ? Math.max(current.tint ?? 0, 0.8) : (current.tint ?? defaults.tint ?? 0) });
  playUI?.set({ [k]: v });
}

/** Nilai preferensi aksesibilitas saat ini. */
export const a11y = (): A11y => ({ ...A11Y });

/**
 * Perbarui pengaturan kaca dan simpan. `persist: false` untuk perubahan sementara
 * (misalnya saat slider digeser sebelum dilepas). Playground aktif ikut diubah,
 * supaya panel Appearance mengendalikan kedua mode sekaligus.
 */
export function set(next: GlassOptions, persist = true): void {
  // Kunci yang bukan opsi kaca normal (mis. w/h, merge, gravitasi, pull) disimpan
  // terpisah: playground menerimanya, kaca normal mengabaikannya.
  const glass: GlassOptions = {};
  for (const [k, v] of Object.entries(next)) {
    if (k in defaults) (glass as Record<string, unknown>)[k] = v;
    else extra[k] = v;
  }
  current = { ...current, ...glass };
  // Beberapa opsi khusus playground juga dibaca kaca normal (mis. pull).
  const shared: Record<string, unknown> = {};
  for (const k of ['pull', 'pullAmount'] as const) if (k in next) shared[k] = next[k as keyof GlassOptions];
  handle?.update({ ...glass, ...shared } as GlassOptions);
  playUI?.set(next);
  // Warna aksen tab juga dipakai UI Next chat, bukan hanya playground.
  if (typeof extra.accent === 'string') document.documentElement.style.setProperty('--accent', extra.accent);
  if (persist) save(current);
}

/** Pasang kaca ke semua elemen [data-glass]. Aman dipanggil sekali saat mount. */
export function init(): void {
  if (handle || typeof window === 'undefined') return;
  current = load();
  handle = liquidGlass(current);
  // Opsi khusus playground yang tersimpan (mis. pull) juga berlaku untuk kaca
  // normal, dan warna aksen tab ikut ke seluruh UI.
  const shared: Record<string, unknown> = {};
  for (const k of ['pull', 'pullAmount', 'accent'] as const) if (extra[k] != null) shared[k] = extra[k];
  if (Object.keys(shared).length) {
    handle?.update(shared as GlassOptions);
    if (typeof extra.accent === 'string') document.documentElement.style.setProperty('--accent', extra.accent);
  }
}

/** Lepas kaca dan pulihkan style elemen. Dipanggil saat unmount. */
export function destroy(): void {
  handle?.destroy();
  handle = null;
}

/** Kembalikan semua opsi ke default (tombol Reset). */
export function reset(): void {
  current = { ...defaults };
  handle?.update(current);
  save(current);
}
