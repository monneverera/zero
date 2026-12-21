/**
 * Dokumen -> vnode -> DOM, plus MDView (satu instance per pesan AI).
 *
 * Disalin dari chat-token-drop.html baris 1204-1343 tanpa perubahan logika.
 * Penyesuaian hanya tipe (TypeScript strict), import modul, dan `renderMath`
 * yang dipindah ke file terpisah (katex.ts) agar tidak mengimpor CDN di server.
 */

import { EMITTER, OPTS } from '../token-stream';
import { MD, type VNode } from './helpers';
import { parseBlocks, type BlockNode, type Ctx } from './blocks';
import { renderInline } from './inline';
import { highlight } from './highlight';
import { renderMath } from './math';
import { uiBlockHtml } from '../uiEngine/uiEngine';

/** Tunda sebentar (dipakai menunggu animasi selesai). */
const sleep = (ms: number): Promise<void> => new Promise(r => setTimeout(r, ms));

/** Elemen DOM dengan properti internal hasil patching (mirror file asal). */
type PatchedEl = HTMLElement & { _a?: Record<string, string | number | boolean>; _html?: string; _full?: string };
type TextSpan = HTMLSpanElement & { _full?: string };

export function renderBlocks(blocks: BlockNode[], ctx: Ctx, tight: boolean): VNode[] {
  const out: VNode[] = [];
  for (const b of blocks) {
    switch (b.t) {
      case 'p': {
        if (!b.text.trim()) break;
        const kids = renderInline(b.text, ctx);
        if (tight) out.push(...kids); else out.push({ tag: 'p', children: kids });
        break;
      }
      case 'h': out.push({ tag: 'h' + b.level, children: renderInline(b.text, ctx) }); break;
      case 'hr': out.push({ tag: 'hr' }); break;
      case 'code': {
        if (MD.ui && (b.lang || '').toLowerCase() === 'ui') {
          out.push({ tag: 'div', cls: 'uiblock', html: uiBlockHtml(b.text, b.closed) });
          break;
        }
        const lang = (b.lang || '').toLowerCase().replace(/[^\w+#-]/g, '');
        const codeV: VNode = { tag: 'code', cls: lang ? 'language-' + lang : '', children: [{ text: b.text }] };
        if (ctx.final && MD.highlight) { codeV.html = highlight(b.text, lang); codeV.children = []; }
        out.push({ tag: 'div', cls: 'cb', children: [
          { tag: 'div', cls: 'cb-h', children: [
            { tag: 'span', children: [{ text: lang || 'kode', s: true }] },
            { tag: 'button', attrs: { type: 'button', 'data-copy': '1' }, children: [{ text: 'Salin', s: true }] } ] },
          { tag: 'pre', children: [codeV] } ] });
        break;
      }
      case 'math': out.push({ tag: 'div', cls: 'math-block', attrs: { 'data-tex': b.tex, 'data-display': '1' }, children: [{ text: b.tex }] }); break;
      case 'bq': out.push({ tag: 'blockquote', children: renderBlocks(b.blocks, ctx, false) }); break;
      case 'list': {
        const t = !(b.loose || b.items.some(it => it.loose));
        const lis = b.items.map(it => {
          const kids: VNode[] = [];
          if (it.checked !== null) kids.push({ tag: 'input', attrs: { type: 'checkbox', disabled: '', checked: String(it.checked) } });
          kids.push(...renderBlocks(it.blocks, ctx, t));
          return { tag: 'li', cls: it.checked !== null ? 'task' : '', children: kids };
        });
        out.push({ tag: b.ordered ? 'ol' : 'ul', attrs: b.ordered && b.start !== 1 ? { start: String(b.start) } : {}, children: lis });
        break;
      }
      case 'table': {
        const cell = (tag: string, txt: string, al: string): VNode => ({ tag, attrs: al ? { style: 'text-align:' + al } : {}, children: renderInline(txt, ctx) });
        out.push({ tag: 'div', cls: 'tw', children: [{ tag: 'table', children: [
          { tag: 'thead', children: [{ tag: 'tr', children: b.head.map((h, k) => cell('th', h, b.aligns[k])) }] },
          { tag: 'tbody', children: b.rows.map(r => ({ tag: 'tr', children: r.map((c, k) => cell('td', c, b.aligns[k])) })) } ] }] });
        break;
      }
    }
  }
  return out;
}

/** Markdown lengkap -> vnode. `final` true = render statis (highlight + rumus). */
export function mdVNodes(src: string, uid: string, final: boolean): VNode[] {
  const ctx: Ctx = { refs: {}, fn: {}, fnOrder: [], uid, final };
  const lines = src.replace(/\r\n?/g, '\n').split('\n').map(l => l.replace(/^\t+/, (t: string) => '    '.repeat(t.length)));
  const out = renderBlocks(parseBlocks(lines, ctx), ctx, false);
  if (ctx.fnOrder.length) {
    const lis: VNode[] = ctx.fnOrder.map(id => ({ tag: 'li', attrs: { id: 'fn-' + uid + '-' + id }, children: [
      ...renderBlocks(ctx.fn[id].blocks, ctx, true), { text: ' ' },
      { tag: 'a', attrs: { href: '#fnref-' + uid + '-' + id }, children: [{ text: '↩', s: true }] } ] }));
    out.push({ tag: 'section', cls: 'footnotes', children: [{ tag: 'hr' }, { tag: 'ol', children: lis }] });
  }
  return out;
}

/* ---------- vnode -> DOM (patch) ---------- */
export function syncAttrs(e: PatchedEl, v: VNode): void {
  const cls = v.cls || '';
  if (e.className !== cls) e.className = cls;
  const a = v.attrs || {}, prev = e._a || {};
  for (const k in prev) if (!(k in a)) e.removeAttribute(k);
  for (const k in a) { if (k === 'checked') continue; if (prev[k] !== a[k]) e.setAttribute(k, String(a[k])); }
  if (e.tagName === 'INPUT') (e as HTMLInputElement).checked = !!a.checked;
  e._a = a;
}

function mkText(): TextSpan { const s = document.createElement('span') as TextSpan; s.className = 'mt'; return s; }

function setText(c: TextSpan, text: string, anim: boolean): void {
  const old = c._full === undefined ? '' : c._full;
  if (text === old) return;
  if (anim && text.startsWith(old)) EMITTER.emit(c, text.slice(old.length));   // hanya suffix baru yang dianimasikan
  else c.textContent = text;
  c._full = text;
}

function create(v: VNode, anim: boolean): HTMLElement {
  const e = document.createElement(v.tag as string) as PatchedEl;
  syncAttrs(e, v);
  if (v.html !== undefined) e.innerHTML = v.html; else patch(e, v.children || [], anim);
  return e;
}

export function patch(parent: HTMLElement, vs: VNode[], anim: boolean): void {
  for (let i = 0; i < vs.length; i++) {
    const v = vs[i], r = parent.childNodes[i] as HTMLElement | undefined;
    if (v.tag === undefined) {
      if (r && r.nodeType === 1 && r.classList.contains('mt')) setText(r as TextSpan, v.text as string, anim && !v.s);
      else { const c = mkText(); setText(c, v.text as string, anim && !v.s); if (r) parent.replaceChild(c, r); else parent.appendChild(c); }
    } else if (r && r.nodeType === 1 && r.tagName === v.tag.toUpperCase() && !r.classList.contains('mt')) {
      const pr = r as PatchedEl;
      syncAttrs(pr, v);
      if (v.html !== undefined) { if (pr._html !== v.html) { pr.innerHTML = v.html; pr._html = v.html; } }
      else patch(pr, v.children || [], anim);
    } else {
      const e = create(v, anim);
      if (r) parent.replaceChild(e, r); else parent.appendChild(e);
    }
  }
  while (parent.childNodes.length > vs.length) parent.removeChild(parent.lastChild as Node);
}

/* ---------- MDView: satu per pesan AI ---------- */
let mdUid = 0;

type ViewHost = HTMLElement & { _view?: MDView };

export class MDView {
  el: HTMLElement;
  sc: HTMLElement;
  uid: string;
  src: string;
  _raf: number;
  dead: boolean;

  constructor(el: ViewHost, scroller: HTMLElement) {
    if (el._view) el._view.dead = true;
    el._view = this; el.classList.add('md');
    this.el = el; this.sc = scroller; this.uid = 'm' + (++mdUid); this.src = ''; this._raf = 0; this.dead = false;
  }

  set(src: string): void {                 // panggil tiap token masuk (akumulasi teks lengkap)
    this.src = src;
    if (!this._raf) this._raf = requestAnimationFrame(() => { this._raf = 0; this._apply(); });
  }

  _apply(): void {
    if (this.dead) return;
    const sc = this.sc, stick = sc.scrollHeight - sc.scrollTop - sc.clientHeight < 140;
    patch(this.el, mdVNodes(this.src, this.uid, false), true);
    if (OPTS.autoScroll && stick) sc.scrollTop = sc.scrollHeight;
  }

  flush(): void { if (this._raf) { cancelAnimationFrame(this._raf); this._raf = 0; } this._apply(); }

  async finalize(): Promise<void> {       // tunggu animasi selesai, lalu ganti ke render statis
    this.flush();
    const t0 = performance.now();
    while (this.el.querySelector('.fx.drop') && performance.now() - t0 < 6000) {
      await sleep(120);
      if (this.dead || !this.el.isConnected) return;
    }
    if (this.dead || !this.el.isConnected) return;
    this.renderFinal(this.src);
  }

  renderFinal(src: string): void {
    this.src = src;
    const sc = this.sc, top = sc.scrollTop;
    this.el.replaceChildren();
    patch(this.el, mdVNodes(src, this.uid, true), false);
    sc.scrollTop = top;
    renderMath(this.el);
  }
}
