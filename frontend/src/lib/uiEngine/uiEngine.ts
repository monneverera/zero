// UI engine (generative UI): AI menulis blok kode berlabel "ui" berisi JSON,
// lalu dirender jadi komponen interaktif. Semua teks di-escape, URL difilter,
// tidak ada HTML/skrip mentah, maksimal 200 node dan kedalaman 6.

import { esc, safeUrl } from '../markdown/helpers';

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

const fmtNum = (v: unknown): string => {
  const x = +v!;
  return Number.isFinite(x) ? x.toLocaleString('id-ID', { maximumFractionDigits: 2 }) : String(v);
};

/** Objek JSON sebarang (hasil parse blok ui). */
type J = Record<string, unknown>;

const obj = (v: unknown): J | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as J) : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown): string => String(v ?? '');
const toBtn = (b: unknown): J | null => (typeof b === 'string' ? { label: b } : obj(b));

function actAttr(b: J): string {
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

function chartHtml(n: J): string {
  const kind = str(n.kind || 'bar').toLowerCase();
  const unit = n.unit ? esc(str(n.unit)) : '';
  const col = (k: number) => `var(--ch${(k % 6) + 1})`;
  const rows = () =>
    arr(n.data)
      .slice(0, 40)
      .map(d => ({ label: str(obj(d)?.label), value: num(obj(d)?.value) }));
  let body = '';

  if (kind === 'line' || kind === 'area') {
    let series = arr(n.series)
      .slice(0, 6)
      .map(s => ({ name: str(obj(s)?.name || ''), data: arr(obj(s)?.data).slice(0, 60).map(num) }));
    let labels = arr(n.labels).map(str);
    if (!series.length && Array.isArray(n.data)) {
      const r = rows();
      series = [{ name: '', data: r.map(d => d.value) }];
      labels = r.map(d => d.label);
    }
    series = series.filter(s => s.data.length);
    if (!series.length) return '';
    const len = Math.max(...series.map(s => s.data.length));
    const all = series.flatMap(s => s.data);
    const lo = Math.min(0, ...all);
    let hi = Math.max(...all);
    if (hi === lo) hi = lo + 1;
    const X = (i: number) => (len < 2 ? 50 : 4 + (i / (len - 1)) * 92);
    const Y = (v: number) => 92 - ((v - lo) / (hi - lo)) * 84;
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
                (s.name ? s.name + ': ' : '') + fmtNum(v) + str(n.unit || ''),
              )}"></span>`,
          )
          .join(''),
      )
      .join('');
    const xl = labels.length ? `<div class="ui-xl">${labels.slice(0, len).map(l => `<span>${ih(l)}</span>`).join('')}</div>` : '';
    const leg = series.some(s => s.name)
      ? `<div class="ui-leg">${series.map((s, k) => `<span><i style="background:${col(k)}"></i>${ih(s.name)}</span>`).join('')}</div>`
      : '';
    body = `<div class="ui-lc"><svg viewBox="0 0 100 100" preserveAspectRatio="none">${grid}${paths}</svg>${dots}</div>${xl}${leg}`;
  } else if (kind === 'pie' || kind === 'donut') {
    const data = rows()
      .map(d => ({ ...d, value: Math.max(0, d.value) }))
      .filter(d => d.value > 0);
    const total = data.reduce((a, d) => a + d.value, 0);
    if (!total) return '';
    const r2 = kind === 'donut' ? 0.62 : 0;
    const P = (r: number, a: number) => `${(r * Math.cos(a)).toFixed(4)} ${(r * Math.sin(a)).toFixed(4)}`;
    let a0 = -Math.PI / 2;
    const slices = data
      .map((d, k) => {
        const f = d.value / total;
        const a1 = a0 + f * 2 * Math.PI;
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
          d.label + ': ' + fmtNum(d.value) + str(n.unit || ''),
        )}</title></path>`;
      })
      .join('');
    const leg = data
      .map((d, k) => `<li><i style="background:${col(k)}"></i><span>${ih(d.label)}</span><b>${((d.value / total) * 100).toFixed(0)}%</b></li>`)
      .join('');
    body = `<div class="ui-pie"><svg viewBox="-1.02 -1.02 2.04 2.04">${slices}</svg><ul class="ui-leg-l">${leg}</ul></div>`;
  } else {
    const data = rows().map(d => ({ ...d, value: Math.max(0, d.value) }));
    if (!data.length) return '';
    const max = Math.max(...data.map(d => d.value)) || 1;
    if (kind === 'hbar') {
      body = data
        .map(
          (d, k) =>
            `<div class="ui-hb"><span>${ih(d.label)}</span><div class="ui-ht"><div class="ui-hf" style="width:${(
              (d.value / max) *
              100
            ).toFixed(1)}%;background:${col(k)};--d:${k * 60}ms"></div></div><span class="ui-hv">${fmtNum(d.value)}${unit}</span></div>`,
        )
        .join('');
    } else {
      body = `<div class="ui-bars">${data
        .map(
          (d, k) =>
            `<div class="ui-bar" title="${ea(d.label + ': ' + fmtNum(d.value) + str(n.unit || ''))}"><span class="ui-bv">${fmtNum(
              d.value,
            )}${unit}</span><div class="ui-bt"><div class="ui-bf" style="height:${((d.value / max) * 100).toFixed(
              1,
            )}%;--c:${col(k)};--d:${k * 50}ms"></div></div><span class="ui-bl">${ih(d.label)}</span></div>`,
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
  const type = str(f.type || 'text').toLowerCase();
  const label = f.label || name;
  const req = f.required ? ' required' : '';
  const ph = f.placeholder ? ` placeholder="${ea(f.placeholder)}"` : '';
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
  } else if (type === 'checkbox') {
    return `<div class="ui-f" data-name="${name}" data-label="${ea(label)}"><label class="ui-chk"><input type="checkbox" name="${name}"${
      f.value ? ' checked' : ''
    }><span>${ih(label)}</span></label></div>`;
  } else if (type === 'range') {
    const mn = num(f.min);
    const mx = f.max != null ? num(f.max) : 100;
    const st = num(f.step) || 1;
    const v = val !== '' ? num(val) : mn;
    ctl = `<div class="ui-rg"><input type="range" name="${name}" min="${mn}" max="${mx}" step="${st}" value="${v}"><output>${v}</output></div>`;
  } else {
    const t = ['text', 'number', 'date', 'time', 'email', 'tel'].includes(type) ? type : 'text';
    const mm =
      t === 'number' ? (f.min != null ? ` min="${num(f.min)}"` : '') + (f.max != null ? ` max="${num(f.max)}"` : '') : '';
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
  let n: J | null = typeof raw === 'string' ? { type: 'text', text: raw } : obj(raw);
  if (!n) return '';
  if (ctx.n >= 200 || d > 6) return '';
  ctx.n++;
  const kids = (a: unknown) => uiKids(a, ctx, d);
  const sty = `style="--i:${Math.min(ctx.i++, 14)}"`;
  const type = str(n.type || 'text');

  switch (type) {
    case 'text': {
      const st = ['title', 'subtitle', 'muted'].includes(str(n.style)) ? str(n.style) : '';
      return `<div class="ui-n ui-text ${st}" ${sty}>${ih(n.text)}</div>`;
    }
    case 'stack': return `<div class="ui-n ui-stack" ${sty}>${kids(n.children)}</div>`;
    case 'grid': {
      const cols = Math.max(1, Math.min(4, num(n.cols) || 2));
      return `<div class="ui-n ui-grid" style="--cols:${cols};--i:${Math.min(ctx.i++, 14)}">${kids(n.children)}</div>`;
    }
    case 'divider': return `<hr class="ui-n ui-hr" ${sty}>`;
    case 'card': {
      return `<div class="ui-n ui-card" ${sty}>${
        n.title || n.icon ? `<div class="ui-cht">${n.icon ? `<span class="ui-ico">${esc(str(n.icon))}</span>` : ''}<b>${ih(n.title)}</b></div>` : ''
      }${n.subtitle ? `<div class="ui-text muted">${ih(n.subtitle)}</div>` : ''}${n.text ? `<div class="ui-text">${ih(n.text)}</div>` : ''}${kids(
        n.children,
      )}${btnsHtml(n.actions)}</div>`;
    }
    case 'stats': {
      const its = arr(n.items).slice(0, 8).map(obj).filter((x): x is J => !!x);
      return `<div class="ui-n ui-stats" ${sty}>${its
        .map(
          x =>
            `<div class="ui-stat"><span class="ui-sl">${ih(x.label)}</span><b class="ui-sv">${ih(x.value)}</b>${
              x.delta ? `<span class="ui-sd ${str(x.trend) === 'down' ? 'down' : 'up'}">${ih(x.delta)}</span>` : ''
            }</div>`,
        )
        .join('')}</div>`;
    }
    case 'chart': return `<div class="ui-n ui-chart" ${sty}>${chartHtml(n)}</div>`;
    case 'table': {
      const cols = arr(n.columns).slice(0, 10);
      const rows = arr(n.rows).slice(0, 60);
      return `<div class="ui-n ui-tw" ${sty}><table class="ui-table"><thead><tr>${cols.map(c => `<th>${ih(c)}</th>`).join('')}</tr></thead><tbody>${rows
        .map(r => `<tr>${arr(r).slice(0, 10).map(c => `<td>${ih(c)}</td>`).join('')}</tr>`)
        .join('')}</tbody></table></div>`;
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
          const act = it.send != null || it.fill != null || it.copy != null || it.href;
          return `<li>${act ? `<button type="button" class="ui-li" ${actAttr(it)}>${inner}</button>` : `<div class="ui-li">${inner}</div>`}</li>`;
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
      }</span><div>${n.title ? `<b>${ih(n.title)}</b>` : ''}${n.text ? `<div>${ih(n.text)}</div>` : ''}${kids(n.children)}</div></div>`;
    }
    case 'tabs': {
      const tabs = arr(n.tabs).slice(0, 8).map(obj).filter((x): x is J => !!x);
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
      const its = arr(n.items).slice(0, 20).map(obj).filter((x): x is J => !!x);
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
      const quiz = opts.some(o => o.correct);
      return `<div class="ui-n ui-choice" ${sty} data-mode="${quiz ? 'quiz' : 'ask'}" data-explain="${ea(n.explain || '')}">${
        n.question ? `<div class="ui-q">${ih(n.question)}</div>` : ''
      }<div class="ui-opts">${opts
        .map(
          (o, k) =>
            `<button type="button" class="ui-opt" data-act="pick" data-correct="${o.correct ? 1 : 0}" data-val="${ea(
              o.value ?? o.label,
            )}" data-explain="${ea(o.explain || '')}"><span class="ui-ok">${String.fromCharCode(65 + k)}</span><span>${ih(o.label)}</span></button>`,
        )
        .join('')}</div><div class="ui-explain" hidden></div></div>`;
    }
    case 'form': {
      const fields = arr(n.fields).slice(0, 14).map(fieldHtml).join('');
      const sub = obj(n.submit) ? obj(n.submit)!.label : n.submit;
      return `<form class="ui-n ui-form" ${sty} data-template="${ea(n.template || '')}"><fieldset>${
        n.title ? `<div class="ui-ft">${ih(n.title)}</div>` : ''
      }${fields}<div class="ui-btns"><button type="submit" class="ui-btn primary">${ih(sub || 'Kirim')}</button></div></fieldset></form>`;
    }
    case 'kv': {
      const its = arr(n.items).slice(0, 30).map(obj).filter((x): x is J => !!x);
      return `<dl class="ui-n ui-kv" ${sty}>${its.map(x => `<dt>${ih(x.k ?? x.key)}</dt><dd>${ih(x.v ?? x.value)}</dd>`).join('')}</dl>`;
    }
    case 'tags': {
      const its = arr(n.items)
        .slice(0, 30)
        .map(x => (obj(x) ? obj(x)! : { label: x }));
      return `<div class="ui-n ui-tags" ${sty}>${its
        .map(x =>
          x.send != null || x.fill != null || x.copy != null || x.href
            ? `<button type="button" class="ui-tag" ${actAttr(x)}>${ih(x.label)}</button>`
            : `<span class="ui-tag">${ih(x.label)}</span>`,
        )
        .join('')}</div>`;
    }
    case 'image': {
      const src = safeUrl(str(n.src), true);
      if (!src || src === '#') return '';
      return `<figure class="ui-n ui-fig" ${sty}><img src="${ea(src)}" alt="${ea(n.alt || '')}" loading="lazy" referrerpolicy="no-referrer">${
        n.caption ? `<figcaption>${ih(n.caption)}</figcaption>` : ''
      }</figure>`;
    }
    case 'code': return `<pre class="ui-n ui-code" ${sty}>${esc(str(n.text))}</pre>`;
  }
  return '';
}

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

// Salin ke system prompt LLM supaya AI tahu cara memakai UI engine.
export const UI_PROMPT: string = [
  'Kamu bisa menampilkan komponen UI interaktif. Tulis blok kode berlabel ui berisi JSON VALID (tanpa komentar, tanpa koma sisa):',
  '```ui',
  '{ "type": "stack", "children": [ ...komponen... ] }',
  '```',
  'Blok ui boleh berupa satu komponen, atau array komponen. Teks biasa tetap ditulis sebagai markdown di luar blok. Pakai UI hanya bila membantu (data, perbandingan, langkah, kuis, form, pilihan), jangan berlebihan. Maksimal 200 node, kedalaman 6.',
  '',
  'Komponen (field "type"):',
  '- text: {text, style?: "title"|"subtitle"|"muted"}  (teks mendukung **tebal**, *miring*, `kode`)',
  '- stack: {children[]}   grid: {cols: 1-4, children[]}   divider',
  '- card: {title?, subtitle?, icon? (emoji), text?, children[], actions?: [tombol]}',
  '- stats: {items: [{label, value, delta?, trend?: "up"|"down"}]}',
  '- chart: {kind: "bar"|"hbar"|"line"|"area"|"pie"|"donut", title?, unit?, data: [{label, value}]}',
  '         untuk line/area multi-seri: {labels: [..], series: [{name, data: [angka]}]}',
  '- table: {columns: [..], rows: [[..]]}',
  '- list: {items: [{title, desc?, icon?, badge?, send?|fill?|href?}]}',
  '- steps: {items: [{title, desc?, done?}]}   progress: {label, value, max?: 100}',
  '- callout: {tone?: "info"|"success"|"warn"|"error"|"tip", title?, text?, children?}',
  '- tabs: {tabs: [{label, children[]}]}   accordion: {items: [{title, text?, children?, open?}]}',
  '- buttons: {items: [{label, send?|fill?|copy?|href?, variant?: "primary"|"ghost", icon?}]}',
  '- choice: {question, options: [{label, correct?, explain?, value?}], explain?}',
  '         ada option correct=true -> mode kuis (jawaban dikoreksi); tidak ada -> pilihan yang dikirim sebagai pesan',
  '- form: {title?, fields: [{name, label, type?: "text"|"number"|"date"|"time"|"email"|"tel"|"textarea"|"select"|"radio"|"checkbox"|"range", options?, placeholder?, value?, min?, max?, step?, required?}], submit?: "Kirim", template?: "Teks pesan dengan {name}"}',
  '- kv: {items: [{k, v}]}   tags: {items: ["a", {label, send}]}   image: {src, alt?, caption?}   code: {text}',
  '',
  'Aksi tombol: send = kirim teks itu sebagai pesan pengguna, fill = isi kolom ketik saja, copy = salin ke clipboard, href = buka tautan.',
  'Saat pengguna mengirim form, hasilnya masuk sebagai pesan baru (pakai "template" agar rapi).',
].join('\n');
