/**
 * Parser inline markdown: penyelesaian delimiter emphasis dan seluruh token
 * inline (escape, kode, math, link/gambar, autolink, entity, break).
 *
 * Disalin dari chat-token-drop.html baris 964-1119 tanpa perubahan logika.
 * Penyesuaian hanya tipe (TypeScript strict) dan import dari './helpers' / './blocks'.
 */

import { ESC_PUNCT, MD, decodeEnt, isPunct, normLabel, safeUrl, textOf } from './helpers';
import type { VNode } from './helpers';
import { itemsToNodes, linkNode, mathNode, parseLinkTail } from './blocks';
import type { Ctx, InlineItem } from './blocks';

/** Varian delimiter emphasis pada InlineItem. */
type DelimItem = Extract<InlineItem, { k: 'd' }>;

/** Varian bracket pada InlineItem. */
type BracketItem = Extract<InlineItem, { k: 'b' }>;

/**
 * Pasangkan delimiter emphasis pada antrean item, mulai dari indeks `from`.
 * Mengubah `items` di tempat (splice) persis seperti versi asal.
 */
export function processEmph(items: InlineItem[], from: number): void {
  let ci: number = from;
  while (ci < items.length) {
    const c = items[ci];
    if (c.k !== 'd' || !c.close || c.n <= 0) { ci++; continue; }
    let found: number = -1;
    for (let oi: number = ci - 1; oi >= from; oi--) {
      const o = items[oi];
      if (o.k === 'd' && o.ch === c.ch && o.open && o.n > 0) {
        // orig selalu diisi renderInline(); `!` hanya agar lolos strict TS
        const odd: boolean | undefined = (o.close || c.open) && (o.orig! + c.orig!) % 3 === 0 && !(o.orig! % 3 === 0 && c.orig! % 3 === 0);
        if (!odd) { found = oi; break; }
      }
    }
    if (found < 0) { ci++; continue; }
    const o = items[found] as DelimItem;                 // found hanya menunjuk item delimiter
    const use: number = c.ch === '~' ? 2 : ((o.n >= 2 && c.n >= 2) ? 2 : 1);
    const inner: InlineItem[] = items.splice(found + 1, ci - found - 1);
    const tag: string = c.ch === '~' ? 'del' : (use === 2 ? 'strong' : 'em');
    o.n -= use; c.n -= use;
    items.splice(found + 1, 0, { k: 'n', node: { tag, children: itemsToNodes(inner) } });
    ci = found + 2;
    if (o.n === 0) { items.splice(found, 1); ci--; }
    if (c.n === 0) items.splice(ci, 1);
  }
}

/** Parse satu baris/teks inline menjadi daftar vnode. */
export function renderInline(src: string, ctx: Ctx): VNode[] {
  const items: InlineItem[] = []; let buf: string = '';
  const flush = (): void => { if (buf) { items.push({ k: 't', v: buf }); buf = ''; } };
  const n: number = src.length; let i: number = 0;
  let m: RegExpMatchArray | null;
  while (i < n) {
    const c: string = src[i];

    if (MD.math && c === '\\' && src[i + 1] === '(') {                       // \( rumus \)
      const e: number = src.indexOf('\\)', i + 2);
      if (e > i + 2) { flush(); items.push({ k: 'n', node: mathNode(src.slice(i + 2, e).trim(), false) }); i = e + 2; continue; }
    }
    if (c === '\\') {                                                        // escape / hard break
      const nx: string = src[i + 1];
      if (nx === '\n') { flush(); items.push({ k: 'n', node: { tag: 'br' } }); i += 2; continue; }
      if (nx && ESC_PUNCT.test(nx)) { buf += nx; i += 2; continue; }
      buf += c; i++; continue;
    }
    if (c === '`') {                                                         // kode inline
      let j: number = i; while (src[j] === '`') j++;
      const len: number = j - i; let k: number = j, found: number = -1;
      while (k < n) {
        const p: number = src.indexOf('`', k); if (p < 0) break;
        let q: number = p; while (src[q] === '`') q++;
        if (q - p === len) { found = p; break; }
        k = q;
      }
      if (found >= 0) {
        let code: string = src.slice(j, found).replace(/\n/g, ' ');
        if (code.length > 2 && code[0] === ' ' && code[code.length - 1] === ' ' && code.trim()) code = code.slice(1, -1);
        flush(); items.push({ k: 'n', node: { tag: 'code', children: [{ text: code }] } }); i = found + len; continue;
      }
      buf += src.slice(i, j); i = j; continue;
    }
    if (c === '$' && MD.math) {                                              // $rumus$ dan $$rumus$$
      if (src[i + 1] === '$') {
        const e: number = src.indexOf('$$', i + 2);
        if (e > i + 2) { flush(); items.push({ k: 'n', node: mathNode(src.slice(i + 2, e).trim(), true) }); i = e + 2; continue; }
      } else if (src[i + 1] && !/\s/.test(src[i + 1])) {
        let e: number = i + 1;
        while ((e = src.indexOf('$', e)) >= 0 && src[e - 1] === '\\') e++;
        if (e > i + 1 && !/\s/.test(src[e - 1]) && !/\d/.test(src[e + 1] || '')) {
          flush(); items.push({ k: 'n', node: mathNode(src.slice(i + 1, e), false) }); i = e + 1; continue;
        }
      }
    }
    if (c === '!' && src[i + 1] === '[') { flush(); items.push({ k: 'b', img: true, pos: i + 2, active: true }); i += 2; continue; }
    if (c === '[') {
      const f: RegExpMatchArray | null = src.slice(i).match(/^\[\^([^\]\s]+)\]/);  // [^catatan]
      if (f && ctx.fn[f[1]]) {
        flush();
        let idx: number = ctx.fnOrder.indexOf(f[1]); if (idx < 0) { ctx.fnOrder.push(f[1]); idx = ctx.fnOrder.length - 1; }
        items.push({ k: 'n', node: { tag: 'sup', cls: 'fnref', attrs: { id: 'fnref-' + ctx.uid + '-' + f[1] },
          children: [{ tag: 'a', attrs: { href: '#fn-' + ctx.uid + '-' + f[1] }, children: [{ text: String(idx + 1), s: true }] }] } });
        i += f[0].length; continue;
      }
      flush(); items.push({ k: 'b', img: false, pos: i + 1, active: true }); i++; continue;
    }
    if (c === ']') {
      flush();
      let bi: number = -1;
      for (let x: number = items.length - 1; x >= 0; x--) if (items[x].k === 'b') { bi = x; break; }
      if (bi < 0) { buf += c; i++; continue; }
      const op = items[bi] as BracketItem;                 // bi hanya menunjuk item bracket
      if (!op.active) { items[bi] = { k: 't', v: op.img ? '![' : '[' }; buf += c; i++; continue; }
      const label: string = src.slice(op.pos!, i);         // pos selalu diisi saat bracket dibuat
      let dest: string | null = null, title: string = '', after: number = i + 1;
      if (src[i + 1] === '(') { const r = parseLinkTail(src, i + 2); if (r) { dest = r.href; title = r.title; after = r.end; } }
      if (dest === null) {
        const rm: RegExpMatchArray | null = src.slice(i + 1).match(/^\[([^\]]*)\]/);
        let key: string = label;
        if (rm) { if (rm[1].trim()) key = rm[1]; after = i + 1 + rm[0].length; }
        const ref = ctx.refs[normLabel(key)];
        if (ref) { dest = ref.href; title = ref.title || ''; } else after = i + 1;
      }
      if (dest === null) { items[bi] = { k: 't', v: op.img ? '![' : '[' }; buf += c; i++; continue; }
      const inner: InlineItem[] = items.splice(bi + 1); items.pop();
      processEmph(inner, 0);
      const kids: VNode[] = itemsToNodes(inner);
      let node: VNode;
      if (op.img) { node = { tag: 'img', attrs: { src: safeUrl(dest, true), alt: textOf(kids), loading: 'lazy' } }; if (title) node.attrs!.title = title; }
      else node = linkNode(dest, title, kids);
      items.push({ k: 'n', node });
      if (!op.img) items.forEach(it => { if (it.k === 'b' && !it.img) it.active = false; });
      i = after; continue;
    }
    if (c === '<') {
      if ((m = src.slice(i).match(/^<((?:https?|ftp):\/\/[^\s<>]*|mailto:[^\s<>]+)>/i))) {
        flush(); items.push({ k: 'n', node: linkNode(m[1], '', [{ text: m[1] }]) }); i += m[0].length; continue;
      }
      if ((m = src.slice(i).match(/^<([^\s@<>]+@[^\s@<>]+\.[^\s@<>]+)>/))) {
        flush(); items.push({ k: 'n', node: linkNode('mailto:' + m[1], '', [{ text: m[1] }]) }); i += m[0].length; continue;
      }
      if ((m = src.slice(i).match(/^<br\s*\/?>/i))) { flush(); items.push({ k: 'n', node: { tag: 'br' } }); i += m[0].length; continue; }
      buf += c; i++; continue;                                               // HTML mentah ditampilkan sebagai teks (aman)
    }
    if (c === '*' || c === '_' || (c === '~' && src[i + 1] === '~')) {       // emphasis / strong / coret
      let j: number = i; while (src[j] === c) j++;
      const run: number = j - i;
      if (c === '~' && run !== 2) { buf += src.slice(i, j); i = j; continue; }
      const before: string = i > 0 ? src[i - 1] : ' ', after: string = j < n ? src[j] : ' ';
      const wsB: boolean = /\s/.test(before), wsA: boolean = /\s/.test(after), pB: boolean = isPunct(before), pA: boolean = isPunct(after);
      const left: boolean = !wsA && (!pA || wsB || pB), right: boolean = !wsB && (!pB || wsA || pA);
      const open: boolean = c === '_' ? (left && (!right || pB)) : left;
      const close: boolean = c === '_' ? (right && (!left || pA)) : right;
      flush(); items.push({ k: 'd', ch: c, n: run, orig: run, open, close }); i = j; continue;
    }
    if (c === '&' && (m = src.slice(i).match(/^&(?:#x[0-9a-f]+|#\d+|[a-z][a-z0-9]*);/i))) { buf += decodeEnt(m[0]); i += m[0].length; continue; }
    if (c === '\n') {                                                        // soft / hard break
      const hm: RegExpMatchArray | null = buf.match(/ {2,}$/);
      if (hm) { buf = buf.slice(0, -hm[0].length); flush(); items.push({ k: 'n', node: { tag: 'br' } }); }
      else { buf = buf.replace(/ +$/, ''); if (MD.breaks) { flush(); items.push({ k: 'n', node: { tag: 'br' } }); } else buf += ' '; }
      i++; continue;
    }
    if ((c === 'h' || c === 'H' || c === 'w' || c === 'W') && (i === 0 || !/\w/.test(src[i - 1])) &&
        (m = src.slice(i).match(/^(?:https?:\/\/|www\.)[^\s<]+/i))) {        // URL telanjang (GFM autolink)
      let u: string = m[0];
      while (/[?!.,:;*_~'"]$/.test(u)) u = u.slice(0, -1);
      while (u.endsWith(')') && u.split('(').length < u.split(')').length) u = u.slice(0, -1);
      if (u.length > 6) {
        flush(); items.push({ k: 'n', node: linkNode(/^www\./i.test(u) ? 'https://' + u : u, '', [{ text: u }]) });
        i += u.length; continue;
      }
    }
    buf += c; i++;
  }
  flush(); processEmph(items, 0);
  return itemsToNodes(items);
}
