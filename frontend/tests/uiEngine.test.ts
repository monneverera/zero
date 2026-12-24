// Tes UI engine: rendering blok `ui` dari JSON (komponen baru v2, batas node,
// dan perilaku streaming). Output berupa string HTML, jadi cukup dicek isinya.
import { describe, expect, it } from 'vitest';
import { UI_PROMPT, uiBlockHtml } from '../src/lib/uiEngine/uiEngine';

const ui = (o: unknown, closed = true): string => uiBlockHtml(JSON.stringify(o), closed);

describe('uiBlockHtml', () => {
  it('membungkus komponen dalam ui-root', () => {
    const h = ui({ type: 'text', text: 'Halo' });
    expect(h).toContain('class="ui-root"');
    expect(h).toContain('Halo');
  });

  it('menerima array komponen', () => {
    const h = ui([{ type: 'text', text: 'satu' }, { type: 'divider' }]);
    expect(h).toContain('satu');
    expect(h).toContain('ui-hr');
  });

  it('menampilkan skeleton saat streaming dan JSON belum utuh', () => {
    expect(uiBlockHtml('{"type":"text","te', false)).toContain('ui-skel');
  });

  it('menampilkan callout dan JSON mentah bila fence tertutup tapi JSON rusak', () => {
    const h = uiBlockHtml('{"type": oops}', true);
    expect(h).toContain('Spesifikasi UI tidak valid');
    expect(h).toContain('ui-code');
  });

  it('meng-escape teks dan membuang HTML mentah', () => {
    const h = ui({ type: 'text', text: '<img src=x onerror=alert(1)>' });
    expect(h).not.toContain('<img');
    expect(h).toContain('&lt;img');
  });

  it('membuang URL gambar berbahaya', () => {
    expect(ui({ type: 'image', src: 'javascript:alert(1)' })).not.toContain('javascript:');
  });

  it('merender tautan markdown jadi tombol buka', () => {
    const h = ui({ type: 'text', text: 'Lihat [dokumen](https://example.com/a)' });
    expect(h).toContain('data-act="open"');
    expect(h).toContain('https://example.com/a');
  });

  it('membatasi jumlah node', () => {
    const kids = Array.from({ length: 260 }, (_, k) => ({ type: 'text', text: 'n' + k }));
    const h = ui({ type: 'stack', children: kids });
    expect((h.match(/ui-text/g) || []).length).toBeLessThanOrEqual(200 - 1);
  });

  it('membatasi kedalaman pohon', () => {
    let deep: Record<string, unknown> = { type: 'text', text: 'dalam' };
    for (let k = 0; k < 10; k++) deep = { type: 'stack', children: [deep] };
    expect(ui(deep)).not.toContain('dalam');
  });

  it('merender komponen data baru', () => {
    expect(ui({ type: 'gauge', label: 'Capaian', value: 60, zones: [{ to: 70, tone: 'warn' }] })).toContain('ui-gauge');
    expect(ui({ type: 'rating', label: 'Nilai', value: 4, max: 5 })).toContain('★★★★★');
    expect(ui({ type: 'timeline', items: [{ time: 'Jan', title: 'Mulai' }] })).toContain('ui-tl');
    expect(ui({ type: 'board', columns: [{ title: 'Todo', items: ['A'] }] })).toContain('ui-board');
    expect(ui({ type: 'hero', title: 'Halo dunia', actions: [{ label: 'Lanjut', send: 'x' }] })).toContain('ui-hero');
    expect(ui({ type: 'row', children: [{ type: 'text', text: 'a' }] })).toContain('ui-row');
  });

  it('merender jenis chart tambahan', () => {
    const series = { labels: ['a', 'b', 'c'], series: [{ name: 'S', data: [1, 2, 3] }] };
    expect(ui({ type: 'chart', kind: 'radar', ...series })).toContain('ui-radar');
    expect(ui({ type: 'chart', kind: 'stacked', ...series })).toContain('ui-sbars');
    expect(ui({ type: 'chart', kind: 'gbar', ...series })).toContain('ui-gb');
    expect(ui({ type: 'chart', kind: 'funnel', data: [{ label: 'x', value: 3 }, { label: 'y', value: 1 }] })).toContain('ui-fn');
  });

  it('tabel angka rata kanan dan punya tombol urut', () => {
    const rows = [['a', '1.000'], ['b', '2.500'], ['c', '500']];
    const h = ui({ type: 'table', columns: ['Nama', 'Harga'], rows });
    expect(h).toContain('class="num"');
    expect(h).toContain('data-act="sort"');
    // dua baris saja: tidak perlu tombol urut
    expect(ui({ type: 'table', columns: ['A'], rows: [['x'], ['y']] })).not.toContain('data-act="sort"');
  });

  it('tabel bisa unduh CSV dan cari', () => {
    const h = ui({ type: 'table', columns: ['A'], rows: [['x'], ['y'], ['z']], download: true, search: true });
    expect(h).toContain('data-act="download"');
    expect(h).toContain('ui-tsearch');
  });

  it('kalkulator menghitung nilai awal', () => {
    const h = ui({ type: 'calc', inputs: [{ name: 'x', label: 'X', value: 2 }], outputs: [{ label: 'Dobel', expr: 'x*2' }] });
    expect(h).toContain('ui-calc');
    expect(h).toContain('<b>4</b>');
  });

  it('kalkulator menampilkan strip untuk ekspresi tidak valid', () => {
    const h = ui({ type: 'calc', inputs: [], outputs: [{ label: 'Rusak', expr: 'x+' }] });
    expect(h).toContain('>—<');
  });

  it('menampilkan jam timer dari detik', () => {
    expect(ui({ type: 'timer', seconds: 90 })).toContain('01:30');
    expect(ui({ type: 'timer', seconds: 3700 })).toContain('1:01:40');
  });

  it('countdown butuh tanggal valid', () => {
    expect(ui({ type: 'countdown', to: 'bukan tanggal' })).not.toContain('ui-cd');
    expect(ui({ type: 'countdown', to: '2027-01-01T00:00:00+07:00' })).toContain('ui-cd');
  });

  it('code pakai highlight dan tombol salin', () => {
    const h = ui({ type: 'code', text: 'const a = 1;', lang: 'js' });
    expect(h).toContain('data-act="copy"');
    expect(h).toContain('ui-codebar');
  });

  it('diff dari before/after menghitung tambah dan hapus', () => {
    const h = ui({ type: 'diff', before: 'a\nb', after: 'a\nc' });
    expect(h).toContain('+1');
    expect(h).toContain('−1');
  });

  it('pohon folder memakai details dan menutup sesuai open', () => {
    const h = ui({ type: 'tree', items: [{ label: 'src', children: [{ label: 'a.ts' }] }, { label: 'tutup', open: false, children: [{ label: 'b' }] }] });
    expect(h).toContain('<details open>');
    expect(h).toContain('<details>');
  });

  it('heatmap butuh data', () => {
    expect(ui({ type: 'heatmap' })).not.toContain('ui-heat');
    expect(ui({ type: 'heatmap', rows: ['a'], cols: ['x'], data: [[1]] })).toContain('ui-heat');
  });
});

describe('UI_PROMPT', () => {
  it('menjelaskan komponen baru dan aturan aman', () => {
    expect(UI_PROMPT).toContain('# Cara memakai UI engine');
    expect(UI_PROMPT).toContain('calc');
    expect(UI_PROMPT).toContain('checklist');
    expect(UI_PROMPT).toContain('Jangan mengarang data');
  });
});
