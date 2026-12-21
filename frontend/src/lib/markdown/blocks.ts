/**
 * Parser blok markdown: heading, list, tabel, code fence, blockquote, catatan
 * kaki, referensi link, rumus blok, dan paragraf.
 *
 * Disalin dari chat-token-drop.html baris 744-963 tanpa perubahan logika.
 * Penyesuaian hanya tipe (TypeScript strict) dan import dari './helpers'.
 */

import { MD, decodeEnt, indentOf, isDelim, listMarker, normLabel, safeUrl, splitRow, startsBlock } from './helpers';
import type { ListMarker, VNode } from './helpers';

/* ---------- TIPE KONTEKS ---------- */

/** Definisi referensi link: [id]: url "title". */
export type RefDef = { href: string; title: string };

/** Definisi catatan kaki: [^id]: isi. */
export type FnDef = { blocks: BlockNode[] };

/** Konteks parse, dibagi antar level blok dan inline. */
export type Ctx = {
  uid: string;
  final: boolean;
  refs: Record<string, RefDef>;
  fn: Record<string, FnDef>;
  fnOrder: string[];
};

/** Node blok hasil parseBlocks (bentuk object literal dari file asal). */
export type BlockNode =
  | { t: 'code'; lang: string; text: string; closed: boolean }
  | { t: 'math'; tex: string }
  | { t: 'h'; level: number; text: string }
  | { t: 'hr' }
  | { t: 'bq'; blocks: BlockNode[] }
  | { t: 'table'; head: string[]; aligns: string[]; rows: string[][] }
  | { t: 'p'; text: string }
  | { t: 'list'; ordered: boolean; start: number; items: ListItem[]; loose: boolean };

/** Satu item list hasil parseList. */
export type ListItem = { blocks: BlockNode[]; checked: boolean | null; loose: boolean };

/** Item antrean inline; dipakai renderInline dan processEmph. */
export type InlineItem =
  | { k: 't'; v: string }
  | { k: 'd'; ch: string; n: number; orig?: number; open: boolean; close: boolean }
  | { k: 'b'; img: boolean; pos: number; active: boolean }
  | { k: 'n'; node: VNode };

/* ---------- BLOK ---------- */

export function parseBlocks(lines: string[], ctx: Ctx): BlockNode[] {
  const out: BlockNode[] = [], n = lines.length;
  let i = 0;
  while (i < n) {
    const line = lines[i];
    if (!line.trim()) { i++; continue; }
    let m: RegExpMatchArray | null;

    // code fence (``` atau ~~~); belum ditutup = lanjut sampai akhir (cocok untuk streaming)
    if ((m = line.match(/^( {0,3})(`{3,}|~{3,})[ \t]*(.*)$/)) && !(m[2][0] === '`' && m[3].includes('`'))) {
      const ind = m[1].length, ch = m[2][0], len = m[2].length, info = m[3].trim();
      const strip = new RegExp('^ {0,' + ind + '}'), body: string[] = [];
      let closed = false; i++;
      while (i < n) {
        const c = lines[i].match(/^ {0,3}(`{3,}|~{3,})[ \t]*$/);
        if (c && c[1][0] === ch && c[1].length >= len) { closed = true; i++; break; }
        body.push(lines[i].replace(strip, '')); i++;
      }
      out.push({ t: 'code', lang: info.split(/\s+/)[0] || '', text: body.join('\n'), closed });
      continue;
    }

    // rumus blok: $$ ... $$
    if (MD.math && (m = line.match(/^ {0,3}\$\$(.*)$/))) {
      const rest = m[1], t = rest.trim(), k = t.indexOf('$$');
      if (k < 0 || k === t.length - 2) {
        if (k >= 0) { out.push({ t: 'math', tex: t.slice(0, k).trim() }); i++; continue; }
        const tex: string[] = []; if (t) tex.push(rest); i++;
        while (i < n) {
          const l = lines[i];
          if (/^\s*\$\$\s*$/.test(l)) { i++; break; }
          if (/\$\$\s*$/.test(l)) { tex.push(l.replace(/\$\$\s*$/, '')); i++; break; }
          tex.push(l); i++;
        }
        out.push({ t: 'math', tex: tex.join('\n').trim() }); continue;
      }
    }
    // rumus blok: \[ ... \]
    if (MD.math && (m = line.match(/^ {0,3}\\\[(.*)$/))) {
      const rest = m[1], t = rest.trim(), k = t.indexOf('\\]');
      if (k < 0 || k === t.length - 2) {
        if (k >= 0) { out.push({ t: 'math', tex: t.slice(0, k).trim() }); i++; continue; }
        const tex: string[] = []; if (t) tex.push(rest); i++;
        while (i < n) {
          const l = lines[i];
          if (/^\s*\\\]\s*$/.test(l)) { i++; break; }
          if (/\\\]\s*$/.test(l)) { tex.push(l.replace(/\\\]\s*$/, '')); i++; break; }
          tex.push(l); i++;
        }
        out.push({ t: 'math', tex: tex.join('\n').trim() }); continue;
      }
    }

    // heading ATX
    if ((m = line.match(/^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/))) {
      out.push({ t: 'h', level: m[1].length, text: (m[2] || '').trim() }); i++; continue;
    }
    // hr
    if (/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(line)) { out.push({ t: 'hr' }); i++; continue; }

    // blockquote
    if (/^ {0,3}>/.test(line)) {
      const inner: string[] = [];
      while (i < n) {
        const l = lines[i];
        if (/^ {0,3}>/.test(l)) { inner.push(l.replace(/^ {0,3}> ?/, '')); i++; }
        else if (l.trim() && inner.length && inner[inner.length - 1].trim() && !startsBlock(l)) { inner.push(l); i++; }   // lazy continuation
        else break;
      }
      out.push({ t: 'bq', blocks: parseBlocks(inner, ctx) }); continue;
    }

    // definisi catatan kaki [^id]: ...
    if ((m = line.match(/^ {0,3}\[\^([^\]\s]+)\]:[ \t]*(.*)$/))) {
      const id = m[1], body: string[] = [m[2]]; i++;
      while (i < n) {
        const l = lines[i];
        if (!l.trim()) {
          let k = i; while (k < n && !lines[k].trim()) k++;
          if (k < n && indentOf(lines[k]) >= 2) { while (i < k) { body.push(''); i++; } continue; }
          break;
        }
        if (indentOf(l) >= 2) { body.push(l.replace(/^ {1,4}/, '')); i++; continue; }
        if (!/^ {0,3}\[\^[^\]\s]+\]:/.test(l) && !startsBlock(l) && body[body.length - 1] !== '') { body.push(l); i++; continue; }
        break;
      }
      ctx.fn[id] = { blocks: parseBlocks(body, ctx) }; continue;
    }
    // definisi referensi [id]: url "title"
    if ((m = line.match(/^ {0,3}\[([^\]]+)\]:[ \t]*(<[^>]*>|\S+)(?:[ \t]+("[^"]*"|'[^']*'|\([^)]*\)))?[ \t]*$/))) {
      const key = normLabel(m[1]);
      if (!(key in ctx.refs)) ctx.refs[key] = { href: m[2].replace(/^<|>$/g, ''), title: (m[3] || '').slice(1, -1) };
      i++; continue;
    }

    // list
    if (listMarker(line)) { const r = parseList(lines, i, ctx); out.push(r.list); i = r.next; continue; }

    // tabel
    if (i + 1 < n && line.includes('|') && isDelim(lines[i + 1])) {
      const head = splitRow(line), al = splitRow(lines[i + 1]);
      if (head.length === al.length) {
        const aligns = al.map(c => (c.startsWith(':') && c.endsWith(':')) ? 'center' : c.endsWith(':') ? 'right' : c.startsWith(':') ? 'left' : '');
        const rows: string[][] = []; i += 2;
        while (i < n && lines[i].trim() && lines[i].includes('|') && !startsBlock(lines[i])) {
          const r = splitRow(lines[i]); while (r.length < head.length) r.push('');
          rows.push(r.slice(0, head.length)); i++;
        }
        out.push({ t: 'table', head, aligns, rows }); continue;
      }
    }

    // code indent
    if (/^ {4,}\S/.test(line)) {
      const body: string[] = [];
      while (i < n && (/^ {4,}/.test(lines[i]) || !lines[i].trim())) { body.push(lines[i].slice(4)); i++; }
      while (body.length && !body[body.length - 1].trim()) body.pop();
      out.push({ t: 'code', lang: '', text: body.join('\n'), closed: true }); continue;
    }

    // paragraf (+ setext heading)
    let para: string[] | null = [line]; i++;
    while (i < n) {
      const l = lines[i];
      if (!l.trim()) break;
      const s = l.match(/^ {0,3}(={2,}|-{2,})[ \t]*$/);
      if (s) { out.push({ t: 'h', level: s[1][0] === '=' ? 1 : 2, text: para.map(x => x.trim()).join('\n') }); i++; para = null; break; }
      if (startsBlock(l)) break;
      para.push(l); i++;
    }
    if (para) out.push({ t: 'p', text: para.map(x => x.replace(/^[ \t]+/, '')).join('\n') });
  }
  return out;
}

export function parseList(lines: string[], i: number, ctx: Ctx): { list: BlockNode; next: number } {
  const n = lines.length, first = listMarker(lines[i]) as ListMarker;
  const same = (mk: ListMarker | null): boolean => !!mk && mk.ordered === first.ordered && (mk.ordered ? mk.delim === first.delim : mk.bullet === first.bullet);
  const list: BlockNode = { t: 'list', ordered: first.ordered, start: first.num, items: [], loose: false };
  const items = (list as Extract<BlockNode, { t: 'list' }>).items;
  while (i < n) {
    const mk = listMarker(lines[i]);
    if (!same(mk)) break;
    const m = mk as ListMarker;
    const item: string[] = [m.rest], ci = m.contentIndent;
    let j = i + 1, innerBlank = false;
    while (j < n) {
      const l = lines[j];
      if (!l.trim()) {
        let k = j; while (k < n && !lines[k].trim()) k++;
        if (k < n && indentOf(lines[k]) >= ci) { for (let b = j; b < k; b++) item.push(''); j = k; innerBlank = true; continue; }
        break;
      }
      const ind = indentOf(l), prevBlank = item[item.length - 1] === '';
      if (ind >= ci) { item.push(l.slice(ci)); j++; continue; }
      if (!prevBlank && ind > m.indent && listMarker(l)) { item.push(l.slice(ind)); j++; continue; }       // sarang dengan indent kurang
      if (!prevBlank && !startsBlock(l) && !listMarker(l)) { item.push(l.trim()); j++; continue; }          // lazy continuation
      break;
    }
    i = j;
    const blocks = parseBlocks(item, ctx);
    let checked: boolean | null = null;
    if (blocks[0] && blocks[0].t === 'p') {
      const tm = blocks[0].text.match(/^\[([ xX])\](?:[ \t]+|$)/);
      if (tm) { checked = tm[1] !== ' '; blocks[0].text = blocks[0].text.slice(tm[0].length); if (!blocks[0].text) blocks.shift(); }
    }
    items.push({ blocks, checked, loose: innerBlank && blocks.length > 1 });
    let k = i; while (k < n && !lines[k].trim()) k++;
    if (k < n && same(listMarker(lines[k]))) { if (k > i) (list as Extract<BlockNode, { t: 'list' }>).loose = true; i = k; continue; }
    break;
  }
  return { list, next: i };
}

/* ---------- INLINE ---------- */
export function mathNode(tex: string, display: boolean): VNode {
  return { tag: 'span', cls: display ? 'math math-d' : 'math', attrs: display ? { 'data-tex': tex, 'data-display': '1' } : { 'data-tex': tex }, children: [{ text: tex }] };
}

export function linkNode(href: string, title: string, kids: VNode[]): VNode {
  const attrs: Record<string, string> = { href: safeUrl(href) };
  if (title) attrs.title = title;
  if (MD.newTab && !attrs.href.startsWith('#')) { attrs.target = '_blank'; attrs.rel = 'noopener noreferrer'; }
  return { tag: 'a', attrs, children: kids };
}

export function parseLinkTail(s: string, p: number): { href: string; title: string; end: number } | null {
  const n = s.length;
  while (p < n && /\s/.test(s[p])) p++;
  let href = '';
  if (s[p] === '<') { const e = s.indexOf('>', p); if (e < 0 || s.slice(p, e).includes('\n')) return null; href = s.slice(p + 1, e); p = e + 1; }
  else {
    let d = 0; const st = p;
    while (p < n) {
      const ch = s[p];
      if (ch === '\\' && p + 1 < n) { p += 2; continue; }
      if (/\s/.test(ch)) break;
      if (ch === '(') d++; else if (ch === ')') { if (d === 0) break; d--; }
      p++;
    }
    href = s.slice(st, p);
  }
  while (p < n && /\s/.test(s[p])) p++;
  let title = '';
  if (s[p] === '"' || s[p] === "'" || s[p] === '(') {
    const q = s[p] === '(' ? ')' : s[p], e = s.indexOf(q, p + 1);
    if (e < 0) return null;
    title = s.slice(p + 1, e); p = e + 1;
    while (p < n && /\s/.test(s[p])) p++;
  }
  if (s[p] !== ')') return null;
  return { href: decodeEnt(href.replace(/\\(.)/g, '$1')), title: decodeEnt(title), end: p + 1 };
}

export function itemsToNodes(items: InlineItem[]): VNode[] {
  const out: VNode[] = [];
  const pushText = (t: string): void => {
    if (!t) return;
    const l = out[out.length - 1];
    if (l && l.tag === undefined) l.text = (l.text || '') + t; else out.push({ text: t });
  };
  for (const it of items) {
    if (it.k === 't') pushText(it.v);
    else if (it.k === 'd') pushText(it.ch.repeat(it.n));
    else if (it.k === 'b') pushText(it.img ? '![' : '[');
    else out.push(it.node);
  }
  return out;
}
