/**
 * Loader — indikator "AI sedang menyusun jawaban" sebelum token pertama.
 *
 * const l = loader(); textEl.appendChild(l.el);  // buat loader
 * l.hide();                                     // fade out lalu lepas dari DOM
 *
 * Mesin animasinya adalah modul resmi token-loader (10 style 2D + 9 style 3D),
 * disalin apa adanya ke ./loader/token-loader.js dan token-loader-3d.js.
 * OPTS dipakai bersama: ubah di Pengaturan > Loader langsung berlaku untuk
 * loader berikutnya.
 */
import { createLoader, resolve, type Loader, type LoaderOptions } from './loader/token-loader.js';
import './loader/token-loader-3d.js';

export type { Loader, LoaderOptions };
export { styleIds, CONTROLS, STYLES } from './loader/token-loader.js';

/**
 * Opsi loader aktif (dipakai bersama oleh chat, pengaturan, dan preview).
 * Sudah di-resolve: semua opsi punya nilai, jadi aman dibaca dan diubah.
 */
export const OPTS: LoaderOptions = resolve({
  style: 'dots',
  size: 36,
  count: 3,
  gap: 6,
  speed: 900,
  color: '#10a37f',
  color2: '',
  label: '',
});

/**
 * Buat loader sesuai OPTS.
 * `role=status` + `aria-label` membuat pembaca layar mengumumkannya.
 */
export function loader(o: Partial<LoaderOptions> = OPTS, host?: HTMLElement): Loader {
  const l = createLoader(host || null, o);
  if (host) host.appendChild(l.el);
  return l;
}

/** Ganti loader di suatu kontainer dengan loader baru (dipakai preview pengaturan). */
export function rerender(host: HTMLElement, o: Partial<LoaderOptions> = OPTS): Loader {
  host.querySelectorAll('.tl').forEach(x => x.remove());
  const l = createLoader(host, o);
  host.appendChild(l.el);
  return l;
}
