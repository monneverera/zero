// UI engine v2 (generative UI): AI menulis blok kode berlabel "ui" berisi JSON,
// lalu dirender jadi komponen interaktif. Semua teks di-escape, URL difilter,
// tidak ada HTML/skrip mentah, maksimal 200 node dan kedalaman 6.
// Kalkulator (`calc`) memakai parser aman di ../calc, diff baris di ../diff.

import { calcEval, calcFmt } from '../calc';
import { lineDiff, type DiffLine } from '../diff';
import { esc, safeUrl } from '../markdown/helpers';
import { highlight } from '../markdown/highlight';

/** Escape untuk isi atribut HTML. */
const ea = (s: unknown): string => esc(String(s ?? '')).replace(/"/g, '&quot;').replace(/'/g, '&#39;');

export const UI = { autoSend: true };

/** Markdown mini untuk label: tebal, miring, kode inline, dan baris baru. */
const ih = (s: unknown): string =>
  esc(String(s ?? ''))
    .replace(/`([^`\n]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^*])\*([^*\n]+)\*(?!\*)/g, '$1<em>$2</em>')
    .replace(/\n/g, '<br>');

const num = (v: unknown): number => {
  const n = +v!;
  return Number.isFinite(n) ? n : 0;
};

/** Angka gaya Indonesia (1.234,56). Dipakai juga oleh handler interaksi di chat. */
export const fmtNum = (v: unknown): string => {
  const x = +v!;
  return Number.isFinite(x) ? x.toLocaleString('id-ID', { maximumFractionDigits: 2 }) : String(v);
};

/** Objek JSON sebarang (hasil parse blok ui). */
type J = Record<string, unknown>;

const obj = (v: unknown): J | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as J) : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown): string => String(v ?? '');
const toBtn = (b: unknown): J | null => (typeof b === 'string' ? { label: b } : obj(b));

/** Warna tone -> custom property tema (--ch1..--ch6, --tk-del). */
const TONES: Record<string, number | 'del'> = {
  green: 1, success: 1, blue: 2, info: 2, amber: 3, yellow: 3, warn: 3,
  purple: 4, tip: 4, pink: 5, cyan: 6, red: 'del', error: 'del',
};

const toneVar = (t: unknown): string => {
  const k = TONES[str(t).toLowerCase()];
  return k === undefined ? '' : k === 'del' ? 'var(--tk-del)' : `var(--ch${k})`;
};
const toneSty = (t: unknown): string => {
  const v = toneVar(t);
  return v ? `--tc:${v};` : '';
};

/** Ubah [teks](https://…) jadi tombol buka tautan (aman, tanpa HTML mentah). */
const linkify = (h: string): string =>
  h.replace(/\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g, (m, t: string, u: string) => {
    const s = safeUrl(u.replace(/&amp;/g, '&'));
    return s && s !== '#' ? `<button type="button" class="ui-a" data-act="open" data-val="${ea(s)}">${t}</button>` : t;
  });

const ihl = (s: unknown): string => linkify(ih(s));

/** Tombol/tag/list punya aksi yang bisa diklik? */
const hasAct = (b: J | null): boolean =>
  !!b && (b.send != null || b.fill != null || b.copy != null || !!b.href || (!!b.download && typeof b.download === 'object'));

/** Normalisasi daftar item jadi objek {title, label, ...} (string jadi objek). */
const objs = (a: unknown, lim: number): J[] =>
  arr(a)
    .slice(0, lim)
    .filter(x => x != null && x !== '')
    .map(x => (obj(x) ? obj(x)! : { title: String(x), label: String(x) }));

/** Dua digit (07). Dipakai juga oleh hitung mundur di chat. */
export const pad2 = (v: number): string => String(v).padStart(2, '0');

/** Detik -> jam:menit:detik (jam hanya bila perlu). */
export const fmtClock = (s: number): string => {
  s = Math.max(0, Math.ceil(s));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
  return (h ? h + ':' : '') + pad2(m) + ':' + pad2(x);
};

/** Angka dari teks berformat Indonesia: "1.234,5" -> 1234.5. */
const pn = (s: unknown): number => {
  const t = String(s).replace(/\s/g, '').replace(/\.(?=\d{3}(?!\d))/g, '').replace(',', '.');
  const m = t.match(/-?\d+(?:\.\d+)?/);
  return m ? parseFloat(m[0]) : NaN;
};

/** Sel tabel yang isinya angka (untuk rata kanan dan pengurutan). */
const NUMCELL = /^(?:Rp\.?|US\$|[$€£¥])?\s*[-+−]?\d[\d.,]*\s*(?:%|[A-Za-zµ°/]{1,5})?$/;

/** Pohon berkas: folder (punya children) jadi <details>, berkas jadi baris. */
const treeHtml = (items: unknown, ctx: UiCtx, d: number): string =>
  objs(items, 40)
    .map(x => {
      if (++ctx.n > 200) return '';
      const folder = Array.isArray(x.children);
      const kids = folder && d < 6 ? treeHtml(x.children, ctx, d + 1) : '';
      const lab = `<span class="ti">${esc(str(x.icon || (folder ? '📁' : '📄')))}</span><span>${ih(x.label ?? x.title)}</span>${
        x.note ? `<small>${ih(x.note)}</small>` : ''
      }`;
      return kids
        ? `<details${x.open === false ? '' : ' open'}><summary>${lab}</summary><div class="tc">${kids}</div></details>`
        : `<div class="ui-tf">${lab}</div>`;
    })
    .join('');

function actAttr(b: J): string {
  const dl = obj(b.download);
  if (dl) return `data-act="download" data-name="${ea(dl.name || 'berkas.txt')}" data-val="${ea(dl.text ?? '')}"`;
  if (b.send != null) return `data-act="send" data-val="${ea(b.send)}"`;
  if (b.fill != null) return `data-act="fill" data-val="${ea(b.fill)}"`;
  if (b.copy != null) return `data-act="copy" data-val="${ea(b.copy)}"`;
  if (b.href) return `data-act="open" data-val="${ea(safeUrl(str(b.href)))}"`;
  return `data-act="send" data-val="${ea(b.label || '')}"`;
}

function btnHtml(raw: unknown): string {
  const b = toBtn(raw);
  if (!b) return '';
  const v = ['primary', 'ghost'].includes(str(b.variant)) ? str(b.variant) : '';
  return `<button type="button" class="ui-btn ${v}" ${actAttr(b)}>${b.icon ? `<span>${esc(str(b.icon))}</span>` : ''}${ih(b.label)}</button>`;
}

const btnsHtml = (a: unknown): string =>
  Array.isArray(a) && a.length ? `<div class="ui-btns">${a.slice(0, 12).map(btnHtml).join('')}</div>` : '';

/** Baris chart [{label, value}] dari data mentah. */
const chartRows = (n: J): Array<{ label: string; value: number }> =>
  arr(n.data).slice(0, 40).map(d => ({ label: str(obj(d)?.label), value: num(obj(d)?.value) }));

/** Warna seri chart bergiliran. */
const col = (k: number): string => `var(--ch${(k % 6) + 1})`;

/** Legend chart: hanya bila seri punya nama. */
const legendOf = (series: Array<{ name: string }>): string =>
  series.some(s => s.name)
    ? `<div class="ui-leg">${series.map((s, k) => `<span><i style="background:${col(k)}"></i>${ih(s.name)}</span>`).join('')}</div>`
    : '';

/** Seri + label chart (dari `series`/`labels`, jatuh ke `data`). */
function seriesOf(n: J): { series: Array<{ name: string; data: number[] }>; labels: string[] } {
  let series = arr(n.series)
    .slice(0, 6)
    .map(s => ({ name: str(obj(s)?.name), data: arr(obj(s)?.data).slice(0, 24).map(num) }));
  let labels = arr(n.labels).slice(0, 24).map(str);
  if (!series.length && Array.isArray(n.data)) {
    const r = chartRows(n).slice(0, 24);
    series = [{ name: '', data: r.map(d => d.value) }];
    labels = r.map(d => d.label);
  }
  return { series: series.filter(s => s.data.length), labels };
}

function chartHtml(n: J): string {
  const kind = str(n.kind || 'bar').toLowerCase();
  const unit = n.unit ? esc(str(n.unit)) : '';
  let body = '';

  if (kind === 'line' || kind === 'area') {
    let series = arr(n.series)
      .slice(0, 6)
      .map(s => ({ name: str(obj(s)?.name), data: arr(obj(s)?.data).slice(0, 60).map(num) }));
    let labels = arr(n.labels).map(str);
    if (!series.length && Array.isArray(n.data)) {
      const r = chartRows(n);
      series = [{ name: '', data: r.map(d => d.value) }];
      labels = r.map(d => d.label);
    }
    series = series.filter(s => s.data.length);
    if (!series.length) return '';
    const len = Math.max(...series.map(s => s.data.length)), all = series.flatMap(s => s.data);
    const lo = Math.min(0, ...all);
    let hi = Math.max(...all);
    if (hi === lo) hi = lo + 1;
    const X = (i: number): number => (len < 2 ? 50 : 4 + (i / (len - 1)) * 92);
    const Y = (v: number): number => 92 - ((v - lo) / (hi - lo)) * 84;
    const grid = [0, 1, 2, 3].map(g => `<line x1="0" x2="100" y1="${8 + g * 28}" y2="${8 + g * 28}"/>`).join('');
    const paths = series
      .map((s, k) => {
        const pts = s.data.map((v, i) => [X(i), Y(v)]);
        const d = 'M' + pts.map(p => p[0].toFixed(2) + ' ' + p[1].toFixed(2)).join(' L');
        const area =
          k === 0 && (kind === 'area' || series.length === 1)
            ? `<path class="ui-area" d="${d} L${pts[pts.length - 1][0].toFixed(2)} 92 L${pts[0][0].toFixed(2)} 92 Z" style="fill:${col(k)}"/>`
            : '';
        return area + `<path class="ui-line" d="${d}" style="stroke:${col(k)}"/>`;
      })
      .join('');
    const dots = series
      .map((s, k) =>
        s.data
          .map(
            (v, i) =>
              `<span class="ui-dot" style="left:${X(i).toFixed(2)}%;top:${Y(v).toFixed(2)}%;background:${col(k)}" title="${ea(
                (s.name ? s.name + ': ' : '') + fmtNum(v) + str(n.unit),
              )}"></span>`,
          )
          .join(''),
      )
      .join('');
    const xl = labels.length ? `<div class="ui-xl">${labels.slice(0, len).map(l => `<span>${ih(l)}</span>`).join('')}</div>` : '';
    body = `<div class="ui-lc"><svg viewBox="0 0 100 100" preserveAspectRatio="none">${grid}${paths}</svg>${dots}</div>${xl}${legendOf(series)}`;
  } else if (kind === 'radar') {
    const { series, labels } = seriesOf(n);
    if (!series.length) return '';
    const m = Math.max(3, Math.min(12, Math.max(labels.length, ...series.map(s => s.data.length))));
    const mx = num(n.max) || Math.max(...series.flatMap(s => s.data)) || 1;
    const ang = (i: number): number => -Math.PI / 2 + (i * 2 * Math.PI) / m;
    const pt = (i: number, r: number): number[] => [Math.cos(ang(i)) * r * 100, Math.sin(ang(i)) * r * 100];
    const fx = (a: number[]): string => a.map(v => v.toFixed(1)).join(',');
    const rings = [1, 2, 3, 4]
      .map(k => `<polygon points="${Array.from({ length: m }, (_, i) => fx(pt(i, k / 4))).join(' ')}"/>`)
      .join('');
    const axes = Array.from({ length: m }, (_, i) => {
      const p = pt(i, 1);
      return `<line x1="0" y1="0" x2="${p[0].toFixed(1)}" y2="${p[1].toFixed(1)}"/>`;
    }).join('');
    const polys = series
      .map(
        (s, k) =>
          `<polygon class="ui-rp" points="${Array.from({ length: m }, (_, i) => fx(pt(i, Math.max(0, Math.min(1, (s.data[i] || 0) / mx))))).join(
            ' ',
          )}" style="fill:${col(k)};stroke:${col(k)}"/>`,
      )
      .join('');
    const txt = Array.from({ length: m }, (_, i) => {
      const p = pt(i, 1.14);
      return `<text x="${p[0].toFixed(1)}" y="${p[1].toFixed(1)}" text-anchor="${p[0] > 30 ? 'start' : p[0] < -30 ? 'end' : 'middle'}" dominant-baseline="middle">${esc(
        labels[i] || '',
      )}</text>`;
    }).join('');
    body = `<div class="ui-radar"><svg viewBox="-190 -130 380 260">${rings}${axes}${polys}${txt}</svg></div>${legendOf(series)}`;
  } else if (kind === 'stacked' || kind === 'gbar') {
    const { series, labels } = seriesOf(n);
    if (!series.length) return '';
    const len = Math.max(...series.map(s => s.data.length));
    const tot = (i: number): number => series.reduce((a, s) => a + Math.max(0, s.data[i] || 0), 0);
    const mx =
      kind === 'stacked'
        ? Math.max(...Array.from({ length: len }, (_, i) => tot(i))) || 1
        : Math.max(...series.flatMap(s => s.data.map(v => Math.max(0, v)))) || 1;
    const cols = Array.from({ length: len }, (_, i) => {
      const segs = series
        .map((s, k) => {
          const v = Math.max(0, s.data[i] || 0), h = ((v / mx) * 100).toFixed(1);
          const tip = ea((s.name ? s.name + ': ' : '') + fmtNum(v) + str(n.unit));
          return kind === 'stacked'
            ? `<div class="ui-seg" style="height:${h}%;--c:${col(k)};--d:${i * 40}ms" title="${tip}"></div>`
            : `<div class="ui-gb" style="height:${h}%;--c:${col(k)};--d:${i * 40 + k * 30}ms" title="${tip}"></div>`;
        })
        .join('');
      return `<div class="ui-sbc"><div class="ui-sbt ${kind}">${segs}</div><span class="ui-bl">${ih(labels[i] ?? '')}</span></div>`;
    }).join('');
    body = `<div class="ui-sbars">${cols}</div>${legendOf(series)}`;
  } else if (kind === 'funnel') {
    const data = chartRows(n).map(d => ({ ...d, value: Math.max(0, d.value) }));
    if (!data.length) return '';
    const max = Math.max(...data.map(d => d.value)) || 1, first = data[0].value || max;
    body = `<div class="ui-fn">${data
      .map(
        (d, k) =>
          `<div class="ui-fr" style="--w:${Math.max(14, (d.value / max) * 100).toFixed(1)}%;--c:${col(k)};--d:${k * 60}ms"><div class="ui-fb"><span>${ih(
            d.label,
          )}</span><b>${fmtNum(d.value)}${unit}</b></div>${k ? `<small>${((d.value / first) * 100).toFixed(0)}%</small>` : ''}</div>`,
      )
      .join('')}</div>`;
  } else if (kind === 'pie' || kind === 'donut') {
    const data = chartRows(n)
      .map(d => ({ ...d, value: Math.max(0, d.value) }))
      .filter(d => d.value > 0);
    const total = data.reduce((a, d) => a + d.value, 0);
    if (!total) return '';
    const r2 = kind === 'donut' ? 0.62 : 0;
    const P = (r: number, a: number): string => `${(r * Math.cos(a)).toFixed(4)} ${(r * Math.sin(a)).toFixed(4)}`;
    let a0 = -Math.PI / 2;
    const slices = data
      .map((d, k) => {
        const f = d.value / total, a1 = a0 + f * 2 * Math.PI;
        let path: string;
        if (f >= 0.9999)
          path = r2
            ? `M 1 0 A 1 1 0 1 1 -1 0 A 1 1 0 1 1 1 0 M ${r2} 0 A ${r2} ${r2} 0 1 0 -${r2} 0 A ${r2} ${r2} 0 1 0 ${r2} 0 Z`
            : 'M 1 0 A 1 1 0 1 1 -1 0 A 1 1 0 1 1 1 0 Z';
        else {
          const lg = f > 0.5 ? 1 : 0;
          path = r2
            ? `M ${P(1, a0)} A 1 1 0 ${lg} 1 ${P(1, a1)} L ${P(r2, a1)} A ${r2} ${r2} 0 ${lg} 0 ${P(r2, a0)} Z`
            : `M 0 0 L ${P(1, a0)} A 1 1 0 ${lg} 1 ${P(1, a1)} Z`;
        }
        a0 = a1;
        return `<path d="${path}" fill-rule="evenodd" style="fill:${col(k)};--d:${k * 70}ms"><title>${ea(
          d.label + ': ' + fmtNum(d.value) + str(n.unit),
        )}</title></path>`;
      })
      .join('');
    const leg = data
      .map((d, k) => `<li><i style="background:${col(k)}"></i><span>${ih(d.label)}</span><b>${((d.value / total) * 100).toFixed(0)}%</b></li>`)
      .join('');
    body = `<div class="ui-pie"><svg viewBox="-1.02 -1.02 2.04 2.04">${slices}</svg><ul class="ui-leg-l">${leg}</ul></div>`;
  } else {
    const data = chartRows(n).map(d => ({ ...d, value: Math.max(0, d.value) }));
    if (!data.length) return '';
    const max = Math.max(...data.map(d => d.value)) || 1;
    if (kind === 'hbar') {
      body = data
        .map(
          (d, k) =>
            `<div class="ui-hb"><span>${ih(d.label)}</span><div class="ui-ht"><div class="ui-hf" style="width:${((d.value / max) * 100).toFixed(
              1,
            )}%;background:${col(k)};--d:${k * 60}ms"></div></div><span class="ui-hv">${fmtNum(d.value)}${unit}</span></div>`,
        )
        .join('');
    } else {
      body = `<div class="ui-bars">${data
        .map(
          (d, k) =>
            `<div class="ui-bar" title="${ea(d.label + ': ' + fmtNum(d.value) + str(n.unit))}"><span class="ui-bv">${fmtNum(
              d.value,
            )}${unit}</span><div class="ui-bt"><div class="ui-bf" style="height:${((d.value / max) * 100).toFixed(1)}%;--c:${col(
              k,
            )};--d:${k * 50}ms"></div></div><span class="ui-bl">${ih(d.label)}</span></div>`,
        )
        .join('')}</div>`;
    }
  }
  return (n.title ? `<div class="ui-ct">${ih(n.title)}</div>` : '') + body;
}

function fieldHtml(raw: unknown, k: number): string {
  const f = obj(raw);
  if (!f) return '';
  const name = str(f.name || 'f' + k).replace(/[^\w-]/g, '') || 'f' + k;
  const type = str(f.type || 'text').toLowerCase(), label = f.label || name;
  const req = f.required ? ' required' : '', ph = f.placeholder ? ` placeholder="${ea(f.placeholder)}"` : '';
  const val = f.value != null ? str(f.value) : '';
  const opts = arr(f.options)
    .slice(0, 30)
    .map(o => (obj(o) ? obj(o)! : { label: o, value: o }));
  let ctl: string;
  if (type === 'select') {
    ctl = `<select name="${name}"${req}>${opts
      .map(o => {
        const v = o.value ?? o.label;
        return `<option value="${ea(v)}"${str(v) === val ? ' selected' : ''}>${esc(str(o.label ?? v))}</option>`;
      })
      .join('')}</select>`;
  } else if (type === 'radio') {
    ctl = `<div class="ui-radios">${opts
      .map((o, j) => {
        const v = o.value ?? o.label;
        return `<label class="ui-radio"><input type="radio" name="${name}" value="${ea(v)}"${
          str(v) === val || (!val && j === 0) ? ' checked' : ''
        }><span>${esc(str(o.label ?? v))}</span></label>`;
      })
      .join('')}</div>`;
  } else if (type === 'textarea') {
    ctl = `<textarea name="${name}" rows="3"${req}${ph}>${esc(val)}</textarea>`;
  } else if (type === 'rating') {
    const mx = Math.max(3, Math.min(10, Math.round(num(f.max)) || 5));
    ctl = `<div class="ui-stars-in">${Array.from(
      { length: mx },
      (_, j) => `<label><input type="radio" name="${name}" value="${j + 1}"${String(j + 1) === val ? ' checked' : ''}><span>★</span></label>`,
    ).join('')}</div>`;
  } else if (type === 'multi') {
    const sel = val ? val.split(',').map(x => x.trim()) : [];
    ctl = `<div class="ui-radios">${opts
      .map(o => {
        const v = o.value ?? o.label;
        return `<label class="ui-radio"><input type="checkbox" name="${name}" value="${ea(v)}"${
          sel.includes(str(v)) ? ' checked' : ''
        }><span>${esc(str(o.label ?? v))}</span></label>`;
      })
      .join('')}</div>`;
    return `<div class="ui-f" data-multi="1" data-name="${name}" data-label="${ea(label)}"><label class="ui-fl">${ih(label)}</label>${ctl}</div>`;
  } else if (type === 'checkbox') {
    return `<div class="ui-f" data-name="${name}" data-label="${ea(label)}"><label class="ui-chk"><input type="checkbox" name="${name}"${
      f.value ? ' checked' : ''
    }><span>${ih(label)}</span></label></div>`;
  } else if (type === 'range') {
    const mn = num(f.min), mx = f.max != null ? num(f.max) : 100, st = num(f.step) || 1, v = val !== '' ? num(val) : mn;
    ctl = `<div class="ui-rg"><input type="range" name="${name}" min="${mn}" max="${mx}" step="${st}" value="${v}"><output>${v}</output></div>`;
  } else {
    const t = ['text', 'number', 'date', 'time', 'email', 'tel'].includes(type) ? type : 'text';
    const mm = t === 'number' ? (f.min != null ? ` min="${num(f.min)}"` : '') + (f.max != null ? ` max="${num(f.max)}"` : '') : '';
    ctl = `<input type="${t}" name="${name}" value="${ea(val)}"${req}${ph}${mm}>`;
  }
  return `<div class="ui-f" data-name="${name}" data-label="${ea(label)}"><label class="ui-fl">${ih(label)}</label>${ctl}</div>`;
}

/** Konteks render: jumlah node dan indeks untuk stagger animasi. */
interface UiCtx {
  n: number;
  i: number;
}

const uiKids = (a: unknown, ctx: UiCtx, d: number): string => arr(a).map(k => uiNode(k, ctx, d + 1)).join('');

function uiNode(raw: unknown, ctx: UiCtx, d: number): string {
  const n: J | null = typeof raw === 'string' ? { type: 'text', text: raw } : obj(raw);
  if (!n) return '';
  if (ctx.n >= 200 || d > 6) return '';
  ctx.n++;
  const type = str(n.type || (n.children ? 'stack' : '')).toLowerCase();
  const i = Math.min(ctx.i++, 14), sty = `style="--i:${i}"`, kids = (a: unknown): string => uiKids(a, ctx, d);

  switch (type) {
    case 'text': {
      const st = ['title', 'subtitle', 'muted'].includes(str(n.style)) ? str(n.style) : '';
      return `<div class="ui-n ui-text ${st}" ${sty}>${ihl(n.text)}</div>`;
    }
    case 'stack': return `<div class="ui-n ui-stack" ${sty}>${kids(n.children)}</div>`;
    case 'row': return `<div class="ui-n ui-row" ${sty}>${kids(n.children)}</div>`;
    case 'grid': {
      const cols = Math.min(4, Math.max(1, Math.round(num(n.cols)) || 2));
      return `<div class="ui-n ui-grid" style="--i:${i};--cols:${cols}">${kids(n.children)}</div>`;
    }
    case 'divider': return `<hr class="ui-n ui-hr" ${sty}>`;
    case 'card': {
      const head =
        n.title || n.icon
          ? `<header class="ui-card-h">${n.icon ? `<span class="ui-ico">${esc(str(n.icon))}</span>` : ''}<div><div class="ui-card-t">${ih(
              n.title,
            )}</div>${n.subtitle ? `<div class="ui-card-s">${ih(n.subtitle)}</div>` : ''}</div></header>`
          : '';
      return `<section class="ui-n ui-card" ${sty}>${head}${n.text ? `<div class="ui-text">${ihl(n.text)}</div>` : ''}${kids(
        n.children,
      )}${btnsHtml(n.actions)}</section>`;
    }
    case 'hero': {
      return `<section class="ui-n ui-hero" style="--i:${i};${toneSty(n.tone)}">${n.icon ? `<div class="hi">${esc(str(n.icon))}</div>` : ''}<div class="hb"><div class="ht">${ih(
        n.title,
      )}</div>${n.text ? `<div class="hd">${ihl(n.text)}</div>` : ''}${btnsHtml(n.actions)}</div></section>`;
    }
    case 'stats': {
      const items = arr(n.items)
        .slice(0, 8)
        .map(rawIt => {
          const it = obj(rawIt);
          if (!it) return '';
          let dl = '';
          if (it.delta != null && it.delta !== '') {
            const s = str(it.delta);
            const up = it.trend ? it.trend === 'up' : /^\s*\+/.test(s), down = it.trend ? it.trend === 'down' : /^\s*[-−]/.test(s);
            dl = `<div class="ui-sd ${up ? 'up' : down ? 'down' : ''}">${up ? '▲ ' : down ? '▼ ' : ''}${ih(s)}</div>`;
          }
          const spark = arr(it.spark).slice(0, 30).map(num);
          let sp = '';
          if (spark.length > 1) {
            const lo = Math.min(...spark), hi = Math.max(...spark), span = hi - lo || 1;
            const d = spark
              .map((v, k) => ((k / (spark.length - 1)) * 100).toFixed(1) + ' ' + (22 - ((v - lo) / span) * 20).toFixed(1))
              .join(' L');
            sp = `<svg class="ui-spark" viewBox="0 0 100 24" preserveAspectRatio="none"><path d="M${d}"/></svg>`;
          }
          const tv = toneVar(it.tone);
          return `<div class="ui-stat"${tv ? ` style="--sc:${tv}"` : ''}>${it.icon ? `<span class="ui-sico">${esc(str(it.icon))}</span>` : ''}<div class="ui-sl">${ih(
            it.label,
          )}</div><div class="ui-sv">${ih(it.value)}</div>${dl}${sp}</div>`;
        })
        .join('');
      return `<div class="ui-n ui-stats" ${sty}>${items}</div>`;
    }
    case 'gauge': {
      const mx = num(n.max) || 100, v = Math.max(0, Math.min(mx, num(n.value))), pct = (v / mx) * 100;
      let tone = toneSty(n.tone);
      if (!tone && Array.isArray(n.zones)) {
        const z = arr(n.zones)
          .map(obj)
          .filter((x): x is J => !!x)
          .find(x => pct <= num(x.to));
        if (z) tone = toneSty(z.tone);
      }
      return `<div class="ui-n ui-gauge" style="--i:${i};${tone}"><svg viewBox="0 0 100 58"><path class="gt" d="M 10 50 A 40 40 0 0 1 90 50" pathLength="100"/><path class="gf" d="M 10 50 A 40 40 0 0 1 90 50" pathLength="100" style="stroke-dasharray:${pct.toFixed(
        1,
      )} 100"/></svg><div class="gv"><b>${fmtNum(v)}${n.unit ? esc(str(n.unit)) : ''}</b>${n.label ? `<span>${ih(n.label)}</span>` : ''}</div></div>`;
    }
    case 'chart': {
      const c = chartHtml(n);
      return c ? `<div class="ui-n ui-chart" ${sty}>${c}</div>` : '';
    }
    case 'table': {
      const cols = arr(n.columns).slice(0, 10), rows = arr(n.rows).slice(0, 80);
      const grid = rows.map(r =>
        arr(r)
          .slice(0, 10)
          .map(c => {
            const o = obj(c) || { v: c };
            return { o, v: str(o.v ?? o.text ?? o.value ?? '') };
          }),
      );
      const isNum = cols.map(
        (_, k) =>
          grid.length > 0 &&
          grid.every(r => !r[k] || r[k].o.bar != null || r[k].v === '' || NUMCELL.test(r[k].v.trim())) &&
          grid.some(r => r[k] && r[k].v !== ''),
      );
      const sortable = n.sortable !== false && rows.length > 2;
      const head = cols
        .map((c, k) =>
          `<th${isNum[k] ? ' class="num"' : ''}>${
            sortable ? `<button type="button" class="ui-sort" data-act="sort" data-c="${k}">${ih(c)}<i></i></button>` : ih(c)
          }</th>`,
        )
        .join('');
      const tcell = (c: { o: J; v: string }, k: number): string => {
        const { o, v } = c;
        let inner: string;
        if (o.bar != null) inner = `<div class="ui-cb" style="--w:${Math.max(0, Math.min(100, num(o.bar)))}%;${toneSty(o.tone)}"><span>${ih(v)}</span></div>`;
        else if (o.badge || o.tone) inner = `<span class="ui-pill" style="${toneSty(o.tone)}">${ih(v)}</span>`;
        else inner = ih(v);
        const sv = isNum[k] ? (o.bar != null && !NUMCELL.test(v.trim()) ? num(o.bar) : pn(v)) : v.toLowerCase();
        return `<td${isNum[k] ? ' class="num"' : ''} data-v="${ea(sv)}">${inner}</td>`;
      };
      const csv = [cols.map(str), ...grid.map(r => r.map(c => c.v))]
        .map(r => r.map(x => '"' + str(x).replace(/"/g, '""') + '"').join(','))
        .join('\n');
      const fname = (n.download === true ? 'tabel' : str(n.download || '')).replace(/\.csv$/i, '').replace(/[^\w.-]/g, '_') || 'tabel';
      const tools =
        n.search || n.download
          ? `<div class="ui-ttools">${
              n.search ? '<input type="search" class="ui-tsearch" placeholder="Cari di tabel…" aria-label="Cari di tabel">' : '<span></span>'
            }${
              n.download
                ? `<button type="button" class="ui-btn ghost" data-act="download" data-name="${ea(fname + '.csv')}" data-val="${ea(csv)}">Unduh CSV</button>`
                : ''
            }</div>`
          : '';
      return `<div class="ui-n ui-tblw" ${sty}>${tools}<div class="ui-tw"><table><thead><tr>${head}</tr></thead><tbody>${grid
        .map(r => `<tr>${r.map(tcell).join('')}</tr>`)
        .join('')}</tbody></table></div></div>`;
    }
    case 'list': {
      const lis = arr(n.items)
        .slice(0, 30)
        .map(rawIt => {
          const it = typeof rawIt === 'string' ? { title: rawIt } : obj(rawIt);
          if (!it) return '';
          const inner = `${it.icon ? `<span class="ui-ico">${esc(str(it.icon))}</span>` : ''}<span class="ui-lb"><span class="t">${ih(
            it.title,
          )}</span>${it.desc ? `<span class="d">${ih(it.desc)}</span>` : ''}</span>${it.badge ? `<span class="ui-badge">${ih(it.badge)}</span>` : ''}`;
          return `<li>${
            hasAct(it) ? `<button type="button" class="ui-li" ${actAttr(it)}>${inner}</button>` : `<div class="ui-li">${inner}</div>`
          }</li>`;
        })
        .join('');
      return `<ul class="ui-n ui-list" ${sty}>${lis}</ul>`;
    }
    case 'steps': {
      const lis = arr(n.items)
        .slice(0, 20)
        .map((rawIt, k) => {
          const it = typeof rawIt === 'string' ? { title: rawIt } : obj(rawIt);
          if (!it) return '';
          return `<li class="ui-step${it.done ? ' done' : ''}"><span class="ui-sn">${it.done ? '✓' : k + 1}</span><div><div class="t">${ih(
            it.title,
          )}</div>${it.desc ? `<div class="d">${ih(it.desc)}</div>` : ''}</div></li>`;
        })
        .join('');
      return `<ol class="ui-n ui-steps" ${sty}>${lis}</ol>`;
    }
    case 'progress': {
      const mx = num(n.max) || 100;
      const pct = Math.max(0, Math.min(100, Math.round((num(n.value) / mx) * 100)));
      return `<div class="ui-n ui-prog" ${sty}><div class="ui-ph"><span>${ih(n.label)}</span><b>${pct}%</b></div><div class="ui-pt"><div class="ui-pf" style="width:${pct}%"></div></div></div>`;
    }
    case 'callout': {
      const tone = ['info', 'success', 'warn', 'error', 'tip'].includes(str(n.tone)) ? str(n.tone) : 'info';
      const ico = ({ info: 'ℹ️', success: '✅', warn: '⚠️', error: '⛔', tip: '💡' } as Record<string, string>)[tone];
      return `<div class="ui-n ui-callout ${tone === 'tip' ? 'info' : tone}" ${sty}><span>${
        n.icon ? esc(str(n.icon)) : ico
      }</span><div>${n.title ? `<b>${ih(n.title)}</b>` : ''}${n.text ? `<div>${ihl(n.text)}</div>` : ''}${kids(n.children)}</div></div>`;
    }
    case 'tabs': {
      const tabs = arr(n.tabs)
        .slice(0, 8)
        .map(obj)
        .filter((x): x is J => !!x);
      if (!tabs.length) return '';
      return `<div class="ui-n ui-tabs" ${sty}><div class="ui-tabbar" role="tablist">${tabs
        .map((x, k) => `<button type="button" role="tab" class="ui-tab${k ? '' : ' on'}" data-i="${k}">${ih(x.label)}</button>`)
        .join('')}</div>${tabs
        .map(
          (x, k) =>
            `<div class="ui-panel${k ? '' : ' on'}" data-i="${k}"><div class="ui-stack">${
              x.text ? `<div class="ui-text">${ih(x.text)}</div>` : ''
            }${kids(x.children)}</div></div>`,
        )
        .join('')}</div>`;
    }
    case 'accordion': {
      const its = arr(n.items)
        .slice(0, 20)
        .map(obj)
        .filter((x): x is J => !!x);
      return `<div class="ui-n ui-acc" ${sty}>${its
        .map(
          x =>
            `<details${x.open ? ' open' : ''}><summary>${ih(x.title)}</summary><div class="body">${
              x.text ? `<div class="ui-text">${ih(x.text)}</div>` : ''
            }${kids(x.children)}</div></details>`,
        )
        .join('')}</div>`;
    }
    case 'buttons': return `<div class="ui-n" ${sty}>${btnsHtml(n.items)}</div>`;
    case 'choice': {
      const opts = arr(n.options)
        .slice(0, 8)
        .map(o => (obj(o) ? obj(o)! : { label: o }));
      if (!opts.length) return '';
      const multi = !!n.multi, quiz = !multi && opts.some(o => o.correct);
      return `<div class="ui-n ui-choice" ${sty} data-mode="${multi ? 'multi' : quiz ? 'quiz' : 'ask'}" data-prefix="${ea(
        n.prefix || '',
      )}" data-explain="${ea(n.explain || '')}">${n.question ? `<div class="ui-q">${ih(n.question)}</div>` : ''}<div class="ui-opts">${opts
        .map(
          (o, k) =>
            `<button type="button" class="ui-opt" data-act="${multi ? 'toggle' : 'pick'}" data-correct="${o.correct ? 1 : 0}" data-val="${ea(
              o.value ?? o.label,
            )}" data-explain="${ea(o.explain || '')}"><span class="ui-ok">${String.fromCharCode(65 + k)}</span><span>${ih(o.label)}</span></button>`,
        )
        .join('')}</div>${
        multi ? `<div class="ui-btns"><button type="button" class="ui-btn primary" data-act="multi">${ih(n.submit || 'Kirim')}</button></div>` : ''
      }<div class="ui-explain" hidden></div></div>`;
    }
    case 'form': {
      const fields = arr(n.fields).slice(0, 14).map(fieldHtml).join('');
      const sub = obj(n.submit) ? obj(n.submit)!.label : n.submit;
      return `<form class="ui-n ui-form" ${sty} data-template="${ea(n.template || '')}"><fieldset>${
        n.title ? `<div class="ui-ft">${ih(n.title)}</div>` : ''
      }${fields}<div class="ui-btns"><button type="submit" class="ui-btn primary">${ih(sub || 'Kirim')}</button></div></fieldset></form>`;
    }
    case 'kv': {
      const its = arr(n.items)
        .slice(0, 30)
        .map(obj)
        .filter((x): x is J => !!x);
      return `<dl class="ui-n ui-kv" ${sty}>${its.map(x => `<dt>${ih(x.k ?? x.key)}</dt><dd>${ih(x.v ?? x.value)}</dd>`).join('')}</dl>`;
    }
    case 'tags': {
      const its = arr(n.items)
        .slice(0, 30)
        .map(x => (obj(x) ? obj(x)! : { label: x }));
      return `<div class="ui-n ui-tags" ${sty}>${its
        .map(x => (hasAct(x) ? `<button type="button" class="ui-tag" ${actAttr(x)}>${ih(x.label)}</button>` : `<span class="ui-tag">${ih(x.label)}</span>`))
        .join('')}</div>`;
    }
    case 'image': {
      const src = safeUrl(str(n.src), true);
      if (!src || src === '#') return '';
      return `<figure class="ui-n ui-fig" ${sty}><img src="${ea(src)}" alt="${ea(n.alt || '')}" loading="lazy" referrerpolicy="no-referrer">${
        n.caption ? `<figcaption>${ih(n.caption)}</figcaption>` : ''
      }</figure>`;
    }
    case 'code': {
      const text = str(n.text ?? '').slice(0, 20000), lang = str(n.lang || '').toLowerCase().replace(/[^\w+#-]/g, '').slice(0, 16);
      return `<div class="ui-n ui-codebox" ${sty}><div class="ui-codebar"><span>${esc(str(n.title || lang))}</span><button type="button" class="ui-cp" data-act="copy" data-val="${ea(
        text,
      )}">Salin</button></div><pre class="ui-code"><code>${highlight(text, lang)}</code></pre></div>`;
    }
    case 'timeline': {
      const lis = objs(n.items, 20)
        .map(
          it =>
            `<li class="ui-tli" style="${toneSty(it.tone)}"><span class="ui-tdot">${it.icon ? esc(str(it.icon)) : ''}</span><div>${
              it.time ? `<div class="tm">${ih(it.time)}</div>` : ''
            }<div class="t">${ih(it.title)}</div>${it.desc ? `<div class="d">${ihl(it.desc)}</div>` : ''}</div></li>`,
        )
        .join('');
      return `<ol class="ui-n ui-tl" ${sty}>${lis}</ol>`;
    }
    case 'board': {
      const columns = objs(n.columns, 6)
        .map(c => {
          const its = objs(c.items, 30);
          return `<div class="ui-bc" style="${toneSty(c.tone)}"><div class="ui-bch"><span>${ih(c.title || c.label)}</span><b>${
            its.length
          }</b></div>${its
            .map(
              it =>
                `<div class="ui-bcard"><div class="t">${ih(it.title)}</div>${it.desc ? `<div class="d">${ih(it.desc)}</div>` : ''}${
                  it.badge ? `<span class="ui-pill" style="${toneSty(it.tone)}">${ih(it.badge)}</span>` : ''
                }</div>`,
            )
            .join('')}</div>`;
        })
        .join('');
      return `<div class="ui-n ui-board" ${sty}>${columns}</div>`;
    }
    case 'rating': {
      const mx = Math.max(1, Math.min(10, Math.round(num(n.max)) || 5)), v = Math.max(0, Math.min(mx, num(n.value)));
      return `<div class="ui-n ui-rate" ${sty}>${n.label ? `<span class="rl">${ih(n.label)}</span>` : ''}<span class="rs" style="--p:${(
        (v / mx) *
        100
      ).toFixed(1)}%" title="${v}/${mx}">${'★'.repeat(mx)}</span><b>${fmtNum(v)}</b>${n.count != null ? `<span class="rc">(${ih(n.count)})</span>` : ''}</div>`;
    }
    case 'proscons': {
      const ls = (a: unknown, cls: string, mark: string): string =>
        `<ul class="ui-pc ${cls}">${arr(a)
          .slice(0, 12)
          .map(x => `<li><span>${mark}</span><div>${ihl(obj(x) ? (obj(x)!.text ?? obj(x)!.title) : x)}</div></li>`)
          .join('')}</ul>`;
      return `<div class="ui-n ui-pcw" ${sty}>${n.title ? `<div class="ui-ct">${ih(n.title)}</div>` : ''}<div class="ui-pcg"><div><div class="ph">${ih(
        n.prosTitle || 'Kelebihan',
      )}</div>${ls(n.pros, 'pro', '✓')}</div><div><div class="ph">${ih(n.consTitle || 'Kekurangan')}</div>${ls(n.cons, 'con', '✕')}</div></div></div>`;
    }
    case 'carousel': {
      const cards = objs(n.items, 12)
        .map(it => {
          const src = it.image ? safeUrl(str(it.image), true) : '';
          const img =
            src && src !== '#'
              ? `<img src="${ea(src)}" alt="${ea(it.title || '')}" loading="lazy" referrerpolicy="no-referrer">`
              : it.icon
                ? `<div class="ui-cico">${esc(str(it.icon))}</div>`
                : '';
          const inner = `${img}<div class="ccb"><div class="t">${ih(it.title)}</div>${it.desc ? `<div class="d">${ih(it.desc)}</div>` : ''}${
            it.badge ? `<span class="ui-pill" style="${toneSty(it.tone)}">${ih(it.badge)}</span>` : ''
          }</div>`;
          return hasAct(it) ? `<button type="button" class="ui-cc" ${actAttr(it)}>${inner}</button>` : `<div class="ui-cc">${inner}</div>`;
        })
        .join('');
      return `<div class="ui-n ui-car" ${sty}>${cards}</div>`;
    }
    case 'person': {
      const av = str(n.avatar || '').trim(), src = n.image ? safeUrl(str(n.image), true) : '';
      const ini =
        av ||
        str(n.name || '?')
          .trim()
          .split(/\s+/)
          .slice(0, 2)
          .map(w => Array.from(w)[0] || '')
          .join('')
          .toUpperCase();
      const a =
        src && src !== '#'
          ? `<img class="ui-av" src="${ea(src)}" alt="" loading="lazy" referrerpolicy="no-referrer">`
          : `<span class="ui-av" style="${toneSty(n.tone)}">${esc(ini)}</span>`;
      const tg = arr(n.tags).slice(0, 8).map(t => `<span class="ui-tag">${ih(t)}</span>`).join('');
      return `<section class="ui-n ui-person" ${sty}>${a}<div class="pb"><div class="t">${ih(n.name)}</div>${
        n.role ? `<div class="r">${ih(n.role)}</div>` : ''
      }${n.desc ? `<div class="d">${ihl(n.desc)}</div>` : ''}${tg ? `<div class="ui-tags">${tg}</div>` : ''}${btnsHtml(n.actions)}</div></section>`;
    }
    case 'quote':
      return `<figure class="ui-n ui-quote" style="--i:${i};${toneSty(n.tone)}"><div class="qt">${ihl(n.text)}</div>${
        n.by ? `<figcaption>— ${ih(n.by)}</figcaption>` : ''
      }</figure>`;
    case 'countdown': {
      const to = Date.parse(str(n.to || ''));
      if (!Number.isFinite(to)) return '';
      return `<div class="ui-n ui-cd" ${sty} data-to="${to}" data-done="${ea(n.done || 'Waktunya tiba!')}">${
        n.label ? `<div class="cl">${ih(n.label)}</div>` : ''
      }<div class="cg"><div><b data-u="d">–</b><span>hari</span></div><div><b data-u="h">–</b><span>jam</span></div><div><b data-u="m">–</b><span>menit</span></div><div><b data-u="s">–</b><span>detik</span></div></div></div>`;
    }
    case 'timer': {
      const sec = Math.max(1, Math.min(86400, Math.round(num(n.seconds)) || 60));
      return `<div class="ui-n ui-tm" style="--i:${i};${toneSty(n.tone)}" data-total="${sec}" data-left="${sec}">${
        n.label ? `<div class="cl">${ih(n.label)}</div>` : ''
      }<div class="tt">${fmtClock(
        sec,
      )}</div><div class="ui-btns"><button type="button" class="ui-btn primary" data-act="tm" data-val="toggle">Mulai</button><button type="button" class="ui-btn" data-act="tm" data-val="reset">Atur ulang</button></div><div class="tmbar"><div class="tmb"></div></div></div>`;
    }
    case 'calc': {
      const inputs = objs(n.inputs, 8).map((f, k) => {
        const name = str(f.name || 'x' + k).replace(/[^\w]/g, '') || 'x' + k;
        const v = f.value != null ? num(f.value) : f.min != null ? num(f.min) : 0;
        return {
          name,
          label: f.label || name,
          v,
          st: num(f.step) || 1,
          unit: f.unit ? str(f.unit) : '',
          min: f.min,
          max: f.max,
          range: f.type !== 'number' && f.min != null && f.max != null,
        };
      });
      const vars: Record<string, number> = {};
      inputs.forEach(x => {
        vars[x.name] = x.v;
      });
      const outs = objs(n.outputs, 8)
        .map(o => {
          let r: number;
          try {
            r = calcEval(o.expr, vars);
          } catch {
            r = NaN;
          }
          return `<div class="ui-co" data-expr="${ea(o.expr || '')}" data-fmt="${ea(o.format || '')}" data-dec="${ea(
            o.decimals ?? '',
          )}" data-prefix="${ea(o.prefix || '')}" data-unit="${ea(o.unit || '')}"><span>${ih(o.label || o.title)}</span><b>${esc(
            calcFmt(r, o),
          )}</b></div>`;
        })
        .join('');
      const inputHtml = inputs
        .map(
          x =>
            `<div class="ui-ci"><label>${ih(x.label)}<output>${fmtNum(x.v)}${x.unit ? ' ' + esc(x.unit) : ''}</output></label><input type="${
              x.range ? 'range' : 'number'
            }" data-var="${x.name}" data-unit="${ea(x.unit)}"${x.min != null ? ` min="${num(x.min)}"` : ''}${
              x.max != null ? ` max="${num(x.max)}"` : ''
            } step="${x.st}" value="${x.v}"></div>`,
        )
        .join('');
      return `<section class="ui-n ui-calc ui-card" ${sty}>${n.title ? `<div class="ui-ft">${ih(n.title)}</div>` : ''}${inputHtml}<div class="ui-cos">${outs}</div>${
        n.note ? `<div class="ui-text muted">${ih(n.note)}</div>` : ''
      }</section>`;
    }
    case 'checklist': {
      const its = objs(n.items, 30), done = its.filter(x => x.done).length;
      return `<section class="ui-n ui-ckl" ${sty}>${n.title ? `<div class="ui-ft">${ih(n.title)}</div>` : ''}<div class="ui-ckp"><div class="ui-pt"><div class="ckb" style="width:${
        its.length ? ((done / its.length) * 100).toFixed(0) : 0
      }%"></div></div><span class="ckc">${done}/${its.length}</span></div>${its
        .map(
          x =>
            `<label class="ui-ck"><input type="checkbox"${x.done ? ' checked' : ''} data-l="${ea(x.label ?? x.title)}"><span class="cbx"></span><span class="ckt">${ih(
              x.label ?? x.title,
            )}</span></label>`,
        )
        .join('')}${
        n.submit
          ? `<div class="ui-btns"><button type="button" class="ui-btn primary" data-act="ckl" data-val="${ea(n.template || '')}">${ih(
              n.submit,
            )}</button></div>`
          : ''
      }</section>`;
    }
    case 'diff': {
      let lines: DiffLine[];
      if (n.before != null || n.after != null) lines = lineDiff(str(n.before ?? ''), str(n.after ?? ''));
      else
        lines = str(n.text ?? '')
          .split('\n')
          .slice(0, 300)
          .map(l => (/^[+-]/.test(l) ? [l[0] as DiffLine[0], l.slice(1)] : [' ', l.replace(/^ /, '')]));
      const adds = lines.filter(l => l[0] === '+').length, dels = lines.filter(l => l[0] === '-').length;
      const lang = str(n.lang || '').toLowerCase().replace(/[^\w+#-]/g, '').slice(0, 16);
      return `<div class="ui-n ui-codebox ui-diff" ${sty}><div class="ui-codebar"><span>${esc(str(n.title || 'Perubahan'))}</span><span class="ui-dst"><b class="a">+${adds}</b> <b class="d">−${dels}</b></span></div><pre class="ui-code">${lines
        .map(l => `<span class="dl ${l[0] === '+' ? 'add' : l[0] === '-' ? 'del' : ''}"><i>${l[0] === ' ' ? '' : l[0]}</i>${highlight(l[1], lang)}</span>`)
        .join('')}</pre></div>`;
    }
    case 'sources': {
      const its = objs(n.items, 10)
        .map((x, k) => {
          const u = safeUrl(str(x.url || x.href || ''));
          let host = '';
          try {
            host = new URL(u).hostname.replace(/^www\./, '');
          } catch {
            // url relatif atau tidak valid: tanpa host
          }
          const ok = u && u !== '#' && host;
          const inner = `<span class="sn">${k + 1}</span><span class="ui-lb"><span class="t">${ih(x.title || host || u)}</span>${
            x.desc || host ? `<span class="d">${ih(x.desc || host)}</span>` : ''
          }</span><span class="ex">↗</span>`;
          return ok ? `<button type="button" class="ui-li" data-act="open" data-val="${ea(u)}">${inner}</button>` : `<div class="ui-li">${inner}</div>`;
        })
        .join('');
      return `<div class="ui-n ui-src" ${sty}>${n.title ? `<div class="ui-ct">${ih(n.title)}</div>` : ''}<div class="ui-srcl">${its}</div></div>`;
    }
    case 'tree': return `<div class="ui-n ui-tree" ${sty}>${treeHtml(n.items, ctx, 0)}</div>`;
    case 'heatmap': {
      const rl = arr(n.rows).slice(0, 12).map(str), cl = arr(n.cols).slice(0, 24).map(str);
      const data = arr(n.data)
        .slice(0, 12)
        .map(r => arr(r).slice(0, 24).map(num));
      if (!data.length) return '';
      const all = data.flat(), lo = Math.min(...all), hi = Math.max(...all), span = hi - lo || 1;
      const nc = Math.max(1, cl.length, ...data.map(r => r.length));
      const cells = data
        .map(
          (r, ri) =>
            `<span class="hl r">${ih(rl[ri] ?? '')}</span>` +
            Array.from({ length: nc }, (_, c) => {
              const v = r[c];
              return v === undefined
                ? '<span class="hc"></span>'
                : `<span class="hc" style="--p:${(8 + ((v - lo) / span) * 82).toFixed(0)}%" title="${ea(fmtNum(v))}">${
                    n.values === false ? '' : fmtNum(v)
                  }</span>`;
            }).join(''),
        )
        .join('');
      return `<div class="ui-n ui-heat" style="--i:${i};--nc:${nc};${toneSty(n.tone)}">${
        n.title ? `<div class="ui-ct">${ih(n.title)}</div>` : ''
      }<div class="hg"><span></span>${Array.from({ length: nc }, (_, c) => `<span class="hl">${ih(cl[c] ?? '')}</span>`).join('')}${cells}</div></div>`;
    }
  }
  return '';
}

/** Contoh fence `ui` untuk pedoman prompt. */
const uiEx = (o: unknown): string => '```ui\n' + JSON.stringify(o) + '\n```';

/**
 * Pedoman untuk LLM: dikirim sebagai instruksi tambahan supaya AI tahu cara
 * menulis blok `ui`. Diambil dari chat-token-drop.html, disesuaikan dengan
 * komponen yang didukung uiNode.
 */
export const UI_PROMPT: string = [
  '# Cara memakai UI engine',
  'Kamu bisa membalas dengan komponen interaktif. Tulis blok kode berlabel ui berisi JSON VALID (tanpa komentar, tanpa koma sisa, kunci dan teks pakai tanda kutip ganda). Blok boleh berisi satu komponen atau array komponen; di luar blok tulis markdown biasa.',
  '',
  '## 1. Kapan pakai UI, kapan cukup teks',
  'PAKAI UI bila bentuknya membantu pengguna melihat atau melakukan sesuatu:',
  '- angka atau data yang dibandingkan, dijumlah, atau ditren -> stats, chart, table, gauge',
  '- membandingkan 2 pilihan atau lebih -> table (+ proscons atau callout untuk saran)',
  '- urutan langkah, jadwal, riwayat -> steps, timeline, checklist',
  '- pengguna perlu memilih atau mengisi sesuatu -> choice, form, buttons',
  '- pengguna ingin mencoba angka sendiri (cicilan, diskon, takaran, BMI) -> calc',
  '- waktu berjalan (fokus, memasak, menuju tanggal) -> timer, countdown',
  '- daftar rekomendasi yang bisa diketuk -> carousel atau list dengan send',
  '- kode yang akan disalin, atau perubahan kode -> code, diff',
  '- struktur folder -> tree; tugas berstatus -> board; sumber bacaan -> sources',
  'CUKUP TEKS bila: jawabannya penjelasan, opini, cerita, atau satu fakta; pengguna menulis santai atau curhat; datanya tidak ada atau kamu harus mengarang angkanya. Jangan membuat UI hanya demi tampil menarik. Satu blok yang rapi lebih baik daripada banyak blok.',
  '',
  '## 2. Aturan jawaban',
  '- Mulai dengan 1 kalimat pengantar (teks biasa), lalu blok ui, lalu (opsional) 1 kalimat kesimpulan atau saran. Jangan mengulang isi UI di teks.',
  '- Satu blok ui per jawaban. Gabungkan beberapa komponen di dalam {"type":"stack","children":[...]}. Pakai tabs bila isinya lebih dari 3 bagian.',
  '- Di akhir, bila wajar, beri 2 sampai 4 tombol langkah lanjut: {"type":"buttons","items":[{"label":"...","send":"..."}]}. Teks "send" harus kalimat utuh yang masuk akal sebagai pesan pengguna.',
  '- Gunakan bahasa pengguna. Label singkat (maks sekitar 4 kata), judul kartu maks 6 kata, emoji secukupnya (satu per kartu).',
  '- Warna lewat "tone" (green, blue, amber, purple, pink, cyan, red): pakai maksimal 3 warna per tampilan dan beri arti (hijau baik, merah buruk, kuning peringatan). Bila ragu, jangan beri tone.',
  '- Angka di chart, stats.spark, gauge, dan calc harus bertipe angka (bukan string). Teks tampilan (value di stats) boleh string berformat, misalnya "Rp 48,2 jt".',
  '- Batas: maks 200 node, kedalaman 6, chart maks sekitar 8 titik agar terbaca, table maks 80 baris, 10 kolom.',
  '- Tulis teks biasa saja di dalam field. Tidak ada HTML. Boleh **tebal**, *miring*, `kode`, dan [tautan](https://...) (tautan hanya di text, card.text, callout.text, hero.text, quote, timeline.desc, proscons).',
  '',
  '## 3. Jangan mengarang data',
  'Bila datanya tidak diberikan pengguna dan tidak kamu ketahui, jangan menyajikan angka karangan sebagai fakta. Pilih salah satu: (a) beri callout tone "warn" bertuliskan bahwa ini contoh atau perkiraan, (b) tampilkan form atau calc agar pengguna mengisi angkanya sendiri, atau (c) jawab dengan teks.',
  '',
  '## 4. Apa yang terjadi saat pengguna berinteraksi',
  '- send = teks tombol masuk sebagai pesan baru dari pengguna, dan kamu menjawabnya. fill = hanya mengisi kolom ketik. copy = menyalin. href = membuka tautan. download = mengunduh berkas teks.',
  '- Form dan checklist (bila punya "submit") mengirim hasilnya sebagai pesan pengguna. Tulis "template" dengan placeholder {nama_field} agar pesannya rapi dan mudah kamu pahami, misalnya "Pesan meja: {nama}, {tamu} orang, {tanggal}". Checklist memakai {done} dan {todo}.',
  '- choice tanpa correct: pilihan langsung dikirim. Dengan correct:true pada satu opsi: mode kuis, dikoreksi di layar tanpa memanggilmu, jadi isi "explain" di setiap opsi atau di level choice. Dengan multi:true: pengguna boleh memilih banyak lalu menekan tombol kirim.',
  '- Berjalan di layar pengguna tanpa memanggilmu: calc (slider dan hasil), timer, countdown, urut dan cari di table, tab, accordion, centang checklist. Karena itu jangan menulis hasil kalkulasi di teks seolah pasti (pengguna bisa menggesernya). Tulis asumsi awalnya saja.',
  '- Setelah komponen dikirim kamu tidak bisa mengubahnya. Bila pengguna minta revisi, kirim blok ui baru.',
  '',
  '## 5. Memilih komponen yang tepat',
  '- Satu angka penting -> stats (boleh beberapa dalam satu stats). Capaian terhadap target -> gauge atau progress. Tren -> chart line atau area. Porsi -> donut. Peringkat -> hbar. Dua periode -> gbar. Komposisi per kategori -> stacked. Profil banyak sumbu -> radar. Tahapan konversi -> funnel. Pola dua dimensi -> heatmap.',
  '- Tabel hanya untuk data baris dan kolom yang memang dibandingkan. Beri search:true bila lebih dari 10 baris, download:true bila pengguna mungkin menyalin ke spreadsheet. Pakai sel objek {v, tone, badge} untuk status dan {v, bar} untuk persentase.',
  '- Langkah yang harus diikuti berurutan -> steps. Peristiwa bertanggal -> timeline. Hal yang dicentang pengguna sendiri -> checklist. Tugas berkolom status -> board.',
  '- Penjelasan panjang yang bisa dilipat -> accordion. Beberapa sudut pandang setara -> tabs.',
  '- Satu pertanyaan jawab cepat -> choice. Beberapa data sekaligus -> form. Pilihan yang akan diklik -> buttons atau tags dengan send.',
  '',
  '## 6. Referensi komponen',
  'Nilai "tone": green, blue, amber, purple, pink, cyan, red (alias success, info, warn, tip, error).',
  '',
  'STRUKTUR',
  '- text: {text, style?: "title"|"subtitle"|"muted"}   divider',
  '- stack: {children[]}   row: {children[]} (sejajar, turun baris di layar sempit)   grid: {cols: 1-4, children[]}',
  '- card: {title?, subtitle?, icon? (emoji), text?, children[], actions?: [tombol]}',
  '- hero: {title, text?, icon?, tone?, actions?: [tombol]}   (banner pembuka)',
  '- tabs: {tabs: [{label, children[]}]}   accordion: {items: [{title, text?, children?, open?}]}',
  '- callout: {tone?: "info"|"success"|"warn"|"error"|"tip", title?, text?, children?}',
  '',
  'DATA',
  '- stats: {items: [{label, value, delta?, trend?: "up"|"down", icon?, tone?, spark?: [angka]}]}',
  '- gauge: {label, value, max?: 100, unit?, tone?, zones?: [{to: 40, tone: "error"}, {to: 70, tone: "warn"}, {to: 100, tone: "success"}]}',
  '- chart: {kind, title?, unit?, ...}',
  '    kind "bar"|"hbar"|"pie"|"donut"|"funnel": data: [{label, value}]',
  '    kind "line"|"area"|"stacked"|"gbar"|"radar": labels: [..], series: [{name, data: [angka]}]  (radar: max? = nilai maksimum sumbu)',
  '- table: {columns: [..], rows: [[..]], sortable?: true, search?: false, download?: false|"nama"}',
  '    sel boleh objek: {v: "teks", tone?: "green", badge?: true, bar?: 0-100}. Kolom angka otomatis rata kanan dan bisa diurutkan.',
  '- heatmap: {title?, rows: [..], cols: [..], data: [[angka]], tone?, values?: true}',
  '- kv: {items: [{k, v}]}   rating: {label?, value, max?: 5, count?}   progress: {label, value, max?: 100}',
  '',
  'ALUR DAN KONTEN',
  '- list: {items: [{title, desc?, icon?, badge?, send?|fill?|href?}]}   steps: {items: [{title, desc?, done?}]}',
  '- timeline: {items: [{time?, title, desc?, icon?, tone?}]}',
  '- board: {columns: [{title, tone?, items: [{title, desc?, badge?, tone?}]}]}   (kanban)',
  '- carousel: {items: [{title, desc?, icon?, image?, badge?, tone?, send?|fill?|href?}]}   (geser mendatar)',
  '- person: {name, role?, desc?, avatar? (emoji/inisial), image?, tags?: [..], tone?, actions?}',
  '- proscons: {title?, pros: [..], cons: [..], prosTitle?, consTitle?}   quote: {text, by?}',
  '- sources: {title?, items: [{title, url, desc?}]}   tree: {items: [{label, icon?, note?, children?: [..]}]}',
  '- tags: {items: ["a", {label, send}]}   image: {src, alt?, caption?}',
  '- code: {text, lang?, title?} (ada tombol salin dan pewarnaan sintaks)',
  '- diff: {before, after, lang?, title?} atau {text: "baris diff dengan awalan + dan -"}',
  '',
  'ALAT (jalan di sisi pengguna, tanpa balasan AI)',
  '- calc: {title?, inputs: [{name, label, value, min?, max?, step?, unit?, type?: "number"}], outputs: [{label, expr, format?: "currency"|"percent"|"number", decimals?, unit?, prefix?}], note?}',
  '    expr memakai nama input: + - * / % ^ ( ) > < >= <= == != dan fungsi min max round(x,d) floor ceil abs sqrt pow log exp if(c,a,b), konstanta pi.',
  '    Contoh cicilan: "harga*(1-dp/100)*(bunga/1200)/(1-pow(1+bunga/1200,-tenor))".',
  '- timer: {seconds, label?, tone?}   countdown: {to: "2027-01-01T00:00:00+07:00", label?, done?}',
  '- checklist: {title?, items: [{label, done?}], submit?: "Kirim progres", template?: "Selesai: {done}. Belum: {todo}."}',
  '',
  'INTERAKSI',
  '- buttons: {items: [{label, send?|fill?|copy?|href?|download?: {name, text}, variant?: "primary"|"ghost", icon?}]}',
  '- choice: {question, options: [{label, correct?, explain?, value?}], explain?, multi?: true, submit?: "Kirim", prefix?: "Saya pilih:"}',
  '    ada correct=true -> kuis (dikoreksi); multi=true -> boleh pilih banyak lalu tombol kirim; selain itu pilihan langsung dikirim sebagai pesan',
  '- form: {title?, fields: [{name, label, type?: "text"|"number"|"date"|"time"|"email"|"tel"|"textarea"|"select"|"radio"|"multi"|"checkbox"|"range"|"rating", options?, placeholder?, value?, min?, max?, step?, required?}], submit?: "Kirim", template?: "Teks pesan dengan {name}"}',
  '    multi = beberapa pilihan (options), rating = bintang (max? default 5)',
  '',
  '## 7. Contoh',
  'Contoh A. Pengguna: "Hitung cicilan HP 8 juta". Jawab:',
  'Ini simulasinya, geser angkanya sesuai kondisimu (bunga dan tenor di sini hanya contoh awal).',
  uiEx({ type: 'calc', title: 'Simulasi cicilan', inputs: [{ name: 'harga', label: 'Harga', value: 8000000, min: 1000000, max: 30000000, step: 500000, unit: 'Rp' }, { name: 'dp', label: 'Uang muka', value: 20, min: 0, max: 80, step: 5, unit: '%' }, { name: 'bunga', label: 'Bunga per tahun', value: 12, min: 0, max: 30, step: 0.5, unit: '%' }, { name: 'tenor', label: 'Tenor', value: 12, min: 3, max: 36, step: 3, unit: 'bulan' }], outputs: [{ label: 'Cicilan per bulan', expr: 'if(bunga==0, harga*(1-dp/100)/tenor, harga*(1-dp/100)*(bunga/1200)/(1-pow(1+bunga/1200,-tenor)))', format: 'currency' }, { label: 'Total bayar', expr: 'harga*dp/100 + if(bunga==0, harga*(1-dp/100), harga*(1-dp/100)*(bunga/1200)/(1-pow(1+bunga/1200,-tenor))*tenor)', format: 'currency' }], note: 'Perhitungan anuitas, perkiraan.' }),
  '',
  'Contoh B. Pengguna: "Bandingkan Postgres dan MongoDB". Jawab:',
  'Ringkasnya begini.',
  uiEx({ type: 'stack', children: [{ type: 'table', columns: ['Aspek', 'Postgres', 'MongoDB'], rows: [['Model data', 'Relasional', 'Dokumen'], ['Transaksi', 'Kuat (ACID)', 'Ada, lebih terbatas'], ['Skema', 'Ketat', 'Fleksibel'], ['Cocok untuk', 'Data terstruktur, laporan', 'Data berubah-ubah']] }, { type: 'callout', tone: 'tip', title: 'Saran', text: 'Mulai dari **Postgres** kecuali datamu benar-benar tanpa skema.' }, { type: 'buttons', items: [{ label: 'Contoh query', send: 'Beri contoh query Postgres' }, { label: 'Kapan pilih MongoDB?', send: 'Kapan sebaiknya memilih MongoDB?' }] }] }),
  '',
  'Contoh C. Pengguna: "Buatkan rencana belajar Rust 4 minggu". Jawab:',
  'Rencana 4 minggu, centang yang sudah kamu kerjakan.',
  uiEx({ type: 'checklist', title: 'Belajar Rust 4 minggu', submit: 'Kirim progres', template: 'Progres Rust. Selesai: {done}. Belum: {todo}.', items: [{ label: 'Minggu 1: dasar, ownership, borrowing' }, { label: 'Minggu 2: struct, enum, pattern matching' }, { label: 'Minggu 3: trait, generics, error handling' }, { label: 'Minggu 4: proyek CLI kecil' }] }),
  '',
  'Contoh D. Pengguna: "Kuis tata surya dong". Jawab:',
  'Coba satu dulu.',
  uiEx({ type: 'choice', question: 'Planet terbesar di tata surya?', explain: 'Jupiter berdiameter sekitar 11 kali Bumi.', options: [{ label: 'Saturnus', explain: 'Nomor dua terbesar.' }, { label: 'Jupiter', correct: true }, { label: 'Neptunus' }, { label: 'Mars' }] }),
  '',
  'Contoh E. Pengguna: "Pesankan meja untuk besok". Jawab (kamu butuh data, jadi tampilkan form):',
  uiEx({ type: 'form', title: 'Pesan meja', submit: 'Pesan', template: 'Pesan meja atas nama {nama}, {tamu} orang, pukul {jam}.', fields: [{ name: 'nama', label: 'Nama', required: true }, { name: 'tamu', label: 'Jumlah tamu', type: 'range', min: 1, max: 12, value: 2 }, { name: 'jam', label: 'Jam', type: 'time', required: true }] }),
  '',
  'Contoh F. Pengguna: "Apa itu closure di JavaScript?" Jawab dengan penjelasan teks dan blok kode markdown biasa, TANPA blok ui, karena ini penjelasan konsep.',
  '',
  'Contoh G. Pengguna: "Berapa penjualan bulan ini?" dan datanya tidak kamu punya. Jangan mengarang angka. Jawab singkat bahwa datanya belum ada, lalu tawarkan form untuk memasukkan angka atau tombol "Unggah data".',
].join('\n');

const UI_SKEL =
  '<div class="ui-skel"><div class="ui-skl" style="width:55%"></div><div class="ui-skl" style="width:90%"></div><div class="ui-skl" style="width:72%"></div><small>Menyusun tampilan…</small></div>';

/**
 * Render blok `ui`: JSON -> HTML komponen.
 * `closed` false berarti fence belum ditutup (masih streaming): JSON belum lengkap
 * menampilkan skeleton; setelah fence tertutup tapi JSON rusak, tampil callout + JSON mentah.
 */
export function uiBlockHtml(text: string, closed: boolean): string {
  const t = text.trim();
  let spec: unknown;
  try {
    spec = t ? JSON.parse(t) : undefined;
  } catch {
    spec = undefined;
  }
  if (spec === undefined || spec === null || typeof spec !== 'object') {
    if (!closed) return UI_SKEL;
    return `<div class="ui-root"><div class="ui-callout warn"><span>⚠️</span><div><b>Spesifikasi UI tidak valid</b><div class="ui-text muted">Menampilkan JSON mentah.</div></div></div><pre class="ui-code">${esc(
      text,
    )}</pre></div>`;
  }
  const ctx: UiCtx = { n: 0, i: 0 };
  const body = Array.isArray(spec) ? spec.map(x => uiNode(x, ctx, 0)).join('') : uiNode(spec, ctx, 0);
  return `<div class="ui-root">${body}</div>`;
}
