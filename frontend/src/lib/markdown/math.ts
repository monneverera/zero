/**
 * Render rumus KaTeX untuk node markdown.
 *
 * Diadaptasi dari chat-token-drop.html baris 1385-1405 (`loadKatex`, `renderMath`).
 * Bedanya: KaTeX di-bundle sebagai modul npm, bukan script CDN, karena Next.js
 * melarang pemuatan script eksternal seperti itu. CSS diimpor statis agar ikut
 * di-bundle webpack.
 *
 * Modul ini hanya dipakai di client - `math.ts` tidak diimpor dari server
 * component mana pun.
 */

import 'katex/dist/katex.min.css';
import { MD } from './helpers';

/** Elemen dengan atribut data hasil parse blok/inline rumus. */
type MathEl = HTMLElement & { dataset: { tex?: string; display?: string } };

/** Promise bersama agar modul KaTeX hanya dimuat sekali (guard). */
let katexP: Promise<typeof import('katex')> | null = null;

/**
 * Muat modul KaTeX secara malas dan kembalikan API-nya.
 *
 * Dynamic import dibungkus sekali saja: pemanggilan berikutnya memakai Promise
 * yang sama. Bila pemuatan gagal, guard di-reset supaya percobaan berikutnya
 * bisa memuat ulang. Tidak pernah melempar sinkron - pemanggil cukup
 * menampilkan rumus sebagai teks TeX.
 */
export function loadKatex(): Promise<typeof import('katex')> {
  if (katexP) return katexP;
  const p: Promise<typeof import('katex')> = import('katex').catch((e: unknown) => {
    katexP = null;
    throw e;
  });
  katexP = p;
  return p;
}

/**
 * Render semua `[data-tex]` di dalam `root` dengan KaTeX.
 *
 * Bila KaTeX gagal dimuat (offline, CSP, dll) rumus dibiarkan tampil sebagai
 * teks TeX mentah. Bila satu rumus gagal di-render, try/catch menjaga elemen
 * itu tetap berisi teks mentahnya tanpa menghentikan rumus lain.
 */
export function renderMath(root: HTMLElement): void {
  if (!MD.math) return;
  const els = root.querySelectorAll<MathEl>('[data-tex]');
  if (!els.length) return;
  void renderAll(els);
}

/** Bagian async dari renderMath: semua kegagalan ditangani di dalam. */
async function renderAll(els: NodeListOf<MathEl>): Promise<void> {
  let K: typeof import('katex');
  try {
    K = await loadKatex();
  } catch {
    return; // gagal/offline: rumus tetap tampil sebagai teks TeX
  }
  els.forEach((el: MathEl): void => {
    const tex: string = el.dataset.tex ?? '';
    try {
      K.render(tex, el, { displayMode: !!el.dataset.display, throwOnError: false });
      el.classList.add('rendered');
    } catch {
      el.textContent = tex; // gagal render: tampilkan teks mentah
    }
  });
}
