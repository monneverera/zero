/**
 * Loader — indikator "AI sedang menyusun jawaban" sebelum token pertama.
 *
 * const l = loader(); textEl.appendChild(l);   // buat node loader
 * l.remove();                                  // hapus saat token pertama datang
 *
 * OPTS dipakai bersama: ubah di Pengaturan > Loader langsung berlaku untuk
 * loader berikutnya. Opsi dipetakan ke CSS custom property di elemen
 * (--ld-*), jadi semua style bisa diatur tanpa mengubah kode animasi.
 * Style 3D memakai --ld-persp, --ld-depth, dan data-axis (sumbu putar).
 */

/** Style loader yang tersedia. */
export type LoaderStyle =
  | 'dots' | 'orbit' | 'wave' | 'pulse' | 'bars' | 'sparkle' | 'ring' | 'typing'
  // style 3D (perspektif dari --ld-persp, kedalaman dari --ld-depth)
  | 'cube' | 'coin' | 'helix' | 'gyro';

export interface LoaderOptions {
  /** Style animasi aktif. */
  style: LoaderStyle;
  /** Warna utama ('' = ikut warna teks). */
  color: string;
  /** Warna kedua untuk aksen/gradient ('' = ikut warna utama). */
  color2: string;
  /** Ukuran relatif (1 = normal). */
  scale: number;
  /** Durasi satu siklus dalam ms. */
  speed: number;
  /** Jumlah elemen (titik/batang/gerigi) sesuai style, 2..12. */
  count: number;
  /** Tebal elemen dalam px. */
  weight: number;
  /** Jarak antar elemen dalam px. */
  gap: number;
  /** Opasitas dasar 0..1. */
  opacity: number;
  /** Sudut miring animasi (derajat), dipakai orbit/wave/ring. */
  tilt: number;
  /** Teks pendamping di samping loader ('' = tanpa teks). */
  label: string;
  /* ---- khusus 3D ---- */
  /** Jarak perspektif dalam px (makin kecil makin dramatis). */
  persp: number;
  /** Kedalaman/ukuran sisi 3D dalam px. */
  depth: number;
  /** Sumbu putar untuk style 3D: 'y' (berputar), 'x' (jungkir), 'xy' (miring). */
  axis: 'y' | 'x' | 'xy';
}

export const OPTS: LoaderOptions = {
  style: 'dots',
  color: '',
  color2: '',
  scale: 1,
  speed: 1200,
  count: 3,
  weight: 6,
  gap: 5,
  opacity: 1,
  tilt: 0,
  label: '',
  persp: 240,
  depth: 16,
  axis: 'y',
};

/**
 * Buat node loader sesuai OPTS.
 * `aria-label` membuat pembaca layar mengumumkannya sebagai status.
 */
export function loader(o: LoaderOptions = OPTS): HTMLElement {
  const el = document.createElement('span');
  el.className = `ld ld-${o.style}`;
  el.setAttribute('role', 'status');
  el.setAttribute('aria-label', 'Menyusun jawaban');
  el.style.setProperty('--ld-speed', `${o.speed}ms`);
  el.style.setProperty('--ld-scale', String(o.scale));
  el.style.setProperty('--ld-weight', `${o.weight}px`);
  el.style.setProperty('--ld-gap', `${o.gap}px`);
  el.style.setProperty('--ld-opacity', String(o.opacity));
  el.style.setProperty('--ld-tilt', `${o.tilt}deg`);
  el.style.setProperty('--ld-persp', `${o.persp}px`);
  el.style.setProperty('--ld-depth', `${o.depth}px`);
  el.dataset.axis = o.axis;
  if (o.color) el.style.setProperty('--ld-color', o.color);
  if (o.color2) el.style.setProperty('--ld-color2', o.color2);

  // Style yang butuh satu node tetap hanya menampilkan elemen pertamanya (lihat CSS).
  const n = Math.max(1, Math.min(12, Math.round(o.count)));
  for (let i = 0; i < n; i++) {
    const d = document.createElement('i');
    d.style.setProperty('--k', String(i));
    d.style.setProperty('--n', String(n));
    // Kubus 3D butuh enam bidang; style lain cukup elemen kosong.
    if (o.style === 'cube') {
      for (let f = 0; f < 6; f++) d.appendChild(document.createElement('span'));
    }
    el.appendChild(d);
  }
  if (o.label) {
    const s = document.createElement('span');
    s.className = 'ld-label';
    s.textContent = o.label;
    el.appendChild(s);
  }
  return el;
}

/** Ganti loader di suatu kontainer dengan loader baru (dipakai preview pengaturan). */
export function rerender(host: HTMLElement, o: LoaderOptions = OPTS): HTMLElement {
  host.querySelectorAll('.ld').forEach(x => x.remove());
  const el = loader(o);
  host.appendChild(el);
  return el;
}
