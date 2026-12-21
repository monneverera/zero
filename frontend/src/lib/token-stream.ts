/**
 * TokenStream — animasi token (dipakai semua pesan AI).
 *
 * const ts = new TokenStream(el, OPTS, scrollEl);
 * ts.push(token);   // panggil tiap token datang dari stream
 *
 * OPTS dipakai bersama, jadi ubah di Pengaturan > Tampilan langsung berlaku.
 */

export interface TokenStreamOptions {
  mode: 'word' | 'char';
  stagger: number;
  jitter: number;
  sparks: number;
  sparkDist: number;
  autoScroll: boolean;
}

// dibutuhkan _unit(); di file asal berada tepat setelah OPTS
const REDUCED: boolean = typeof window !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

export class TokenStream {
  el: HTMLElement | null;
  o: TokenStreamOptions;
  scrollEl: HTMLElement | null;
  _raf: number;

  constructor(el: HTMLElement | null, opts: TokenStreamOptions, scrollEl?: HTMLElement | null) {
    this.el = el; this.o = opts; this.scrollEl = scrollEl || el; this._raf = 0;
  }

  _unit(text: string, delay: number, sparks: number): HTMLSpanElement {
    const u = document.createElement('span');
    u.className = 'u';
    if (delay > 0) u.style.setProperty('--delay', delay.toFixed(0) + 'ms');
    const fx = document.createElement('span');
    fx.className = REDUCED ? 'fx' : 'fx drop';
    fx.textContent = text;
    fx.addEventListener('animationend', (e: AnimationEvent) => {          // bersihkan setelah selesai
      if (e.animationName === 'tokDrop') fx.classList.remove('drop');
    });
    u.appendChild(fx);
    for (let i = 0; !REDUCED && i < sparks; i++) {
      const d = document.createElement('i');
      d.className = 'spark';
      const a = Math.PI * (i + .5 + (Math.random() - .5) * .6) / sparks;
      const dist = this.o.sparkDist * (.6 + Math.random() * .6);
      d.style.setProperty('--dx', (Math.cos(a) * dist).toFixed(1) + 'px');
      d.style.setProperty('--dy', (-Math.sin(a) * dist * .9).toFixed(1) + 'px');
      d.addEventListener('animationend', () => d.remove());
      u.appendChild(d);
    }
    return u;
  }

  _pushOne(el: HTMLElement, text: string, extra: number): void {
    const o = this.o;
    const m = text.match(/^(\s*)([\s\S]*)$/)!;
    const lead = m[1], body = m[2];
    if (lead) el.appendChild(document.createTextNode(lead));   // spasi/enter di luar kotak animasi
    if (!body) return;
    const base = (o.jitter > 0 ? Math.random() * o.jitter : 0) + extra;
    let node: HTMLElement;
    if (o.mode === 'char' && body.length > 1) {
      node = document.createElement('span');
      node.className = 'w';
      [...body].forEach((ch: string, i: number) => node.appendChild(this._unit(ch, base + i * o.stagger, Math.min(o.sparks, 2))));
    } else {
      node = this._unit(body, base, o.sparks);
    }
    el.appendChild(node);
  }

  // animasikan teks baru ke dalam elemen mana pun (dipakai engine markdown)
  emit(el: HTMLElement, text: string): void {
    const parts = text.match(/\s*\S+|\s+$/g) || [];             // chunk multi-kata dipecah per kata
    parts.forEach((p: string, i: number) => this._pushOne(el, p, i * this.o.stagger));
  }

  push(text: string): void {
    const sc = this.scrollEl;
    if (!sc || !this.el) return;
    const stick = sc.scrollHeight - sc.scrollTop - sc.clientHeight < 140;   // cuma auto-scroll kalau user di dasar
    this.emit(this.el, text);
    if (this.o.autoScroll && stick) this._scroll();
  }

  clear(): void { this.el?.replaceChildren(); }

  _scroll(): void {
    const sc = this.scrollEl;
    if (!sc || this._raf) return;
    this._raf = requestAnimationFrame(() => { this._raf = 0; if (sc) sc.scrollTop = sc.scrollHeight; });
  }
}

export const OPTS: TokenStreamOptions = { mode: 'word', stagger: 35, jitter: 0, sparks: 0, sparkDist: 34, autoScroll: true };

/** Emitter global untuk animasi token (dipakai MDView saat menambal teks). */
export const EMITTER: TokenStream = new TokenStream(null, OPTS, null);
