/**
 * Helper murni untuk engine markdown: entity, escape, label, indentasi,
 * URL aman, teks vnode, penanda list, deteksi awal blok, delimiter tabel,
 * dan pemecah baris tabel.
 *
 * Disalin dari chat-token-drop.html baris 685-743 tanpa perubahan logika.
 * Satu-satunya penyesuaian teknis: isPunct membangun RegExp dari string,
 * karena literal /[\p{P}\p{S}]/u ditolak tsc saat target ES2017 (proyek ini).
 */

/** Vnode ringan hasil parse markdown (bentuk yang memang dipakai engine). */
export type VNode = {
  tag?: string;                       // undefined = node teks
  text?: string;                      // isi node teks
  children?: VNode[];
  attrs?: Record<string, string | number | boolean>;
  cls?: string;
  html?: string;                      // html mentah (hasil highlight)
  s?: boolean;                        // true = statis, jangan dianimasikan
};

/** Hasil listMarker(): null kalau baris bukan awal item list. */
export type ListMarker = {
  indent: number;
  ordered: boolean;
  bullet: string | null;
  delim: string;
  num: number;
  contentIndent: number;
  rest: string;
};

/** Flag perilaku markdown yang dibaca helper (di file asal: objek MD global, baris 673). */
export type MarkdownFlags = { breaks: boolean; highlight: boolean; math: boolean; newTab: boolean; ui: boolean };

/** Nilai MD di file asal. */
export const MD: MarkdownFlags = { breaks: false, highlight: true, math: true, newTab: true, ui: true };

export const ENT: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', copy: '©', reg: '®', hellip: '…', mdash: '—', ndash: '–', laquo: '«', raquo: '»', times: '×', deg: '°', trade: '™' };

export function decodeEnt(s: string): string {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z][a-z0-9]*);/gi, (m: string, e: string): string => {
    if (e[0] === '#') {
      const n = e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      try { return String.fromCodePoint(n); } catch { return m; }
    }
    return ENT[e.toLowerCase()] ?? m;
  });
}

/** Escape teks sebelum disisipkan ke HTML. */
export const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export const ESC_PUNCT: RegExp = /[!-\/:-@\[-`{-~]/;

// sama persis dengan /[\p{P}\p{S}]/u; dibentuk via string agar lolos target ES2017
const PUNCT_SYMBOL: RegExp = new RegExp('[\\p{P}\\p{S}]', 'u');
export const isPunct = (ch: string): boolean => PUNCT_SYMBOL.test(ch);

export const normLabel = (s: string): string => s.trim().replace(/\s+/g, ' ').toLowerCase();

export const indentOf = (l: string): number => l.match(/^ */)![0].length;

export function safeUrl(u: string | null | undefined, img?: boolean): string {
  u = (u || '').trim();
  if (/^(https?:|mailto:|tel:|#|\/|\.\/|\.\.\/|\?)/i.test(u)) return u;
  if (img && /^data:image\/(png|jpe?g|gif|webp);/i.test(u)) return u;
  if (/^[a-z][a-z0-9+.-]*:/i.test(u)) return '#';          // blok javascript:, data:, dll
  return u;
}

export function textOf(nodes: VNode[]): string { return nodes.map((n: VNode): string => n.tag === undefined ? n.text! : textOf(n.children || [])).join(''); }

/* ---------- BLOK ---------- */
export function listMarker(line: string): ListMarker | null {
  let ordered = false, mk: string, delim = '', num = 0, sp: number, rest: string, indent: number;
  let m = line.match(/^( {0,3})([-+*])( +|$)(.*)$/);
  if (m) { indent = m[1].length; mk = m[2]; sp = m[3].length; rest = m[4]; }
  else {
    m = line.match(/^( {0,3})(\d{1,9})([.)])( +|$)(.*)$/);
    if (!m) return null;
    ordered = true; indent = m[1].length; num = +m[2]; delim = m[3]; mk = m[2] + m[3]; sp = m[4].length; rest = m[5];
  }
  const base = { indent, ordered, bullet: ordered ? null : mk, delim, num };
  if (!rest.trim()) return { ...base, contentIndent: indent + mk.length + 1, rest: '' };
  if (sp >= 5) { rest = ' '.repeat(sp - 1) + rest; sp = 1; }
  return { ...base, contentIndent: indent + mk.length + sp, rest };
}

export function startsBlock(l: string): boolean {
  if (/^ {0,3}(`{3,}|~{3,})/.test(l) || /^ {0,3}#{1,6}(?:[ \t]|$)/.test(l) || /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(l) || /^ {0,3}>/.test(l)) return true;
  if (MD.math && (/^ {0,3}\$\$\s*$/.test(l) || /^ {0,3}\\\[\s*$/.test(l))) return true;
  const mk = listMarker(l);
  return !!(mk && mk.rest.trim() && (!mk.ordered || mk.num === 1));
}

export function isDelim(l: string): boolean { return l.includes('-') && /^ {0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/.test(l); }

export function splitRow(s: string): string[] {
  s = s.trim(); if (s[0] === '|') s = s.slice(1);
  const cells: string[] = []; let buf = '';
  for (let k = 0; k < s.length; k++) {
    const c = s[k];
    if (c === '\\' && s[k + 1] === '|') { buf += '|'; k++; continue; }
    if (c === '|') { cells.push(buf.trim()); buf = ''; continue; }
    buf += c;
  }
  cells.push(buf.trim());
  if (cells.length > 1 && cells[cells.length - 1] === '' && s.trimEnd().endsWith('|')) cells.pop();
  return cells;
}
