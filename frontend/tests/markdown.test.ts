import { describe, expect, it } from 'vitest';
import { parseBlocks, type Ctx } from '../src/lib/markdown/blocks';
import { renderInline } from '../src/lib/markdown/inline';
import { mdVNodes } from '../src/lib/markdown/md-view';

const ctx = (): Ctx => ({ uid: 't', final: false, refs: {}, fn: {}, fnOrder: [] });

describe('parseBlocks', () => {
  it('heading ATX dan setext', () => {
    expect(parseBlocks(['# Satu', '## Dua'], ctx())).toEqual([
      { t: 'h', level: 1, text: 'Satu' },
      { t: 'h', level: 2, text: 'Dua' },
    ]);
    expect(parseBlocks(['Judul', '====='], ctx())).toEqual([{ t: 'h', level: 1, text: 'Judul' }]);
  });

  it('paragraf multi-baris digabung dengan newline', () => {
    expect(parseBlocks(['baris satu', 'baris dua'], ctx())).toEqual([{ t: 'p', text: 'baris satu\nbaris dua' }]);
  });

  it('code fence terbuka di akhir tetap jadi blok code (mode streaming)', () => {
    expect(parseBlocks(['```js', 'const a = 1;'], ctx())).toEqual([
      { t: 'code', lang: 'js', text: 'const a = 1;', closed: false },
    ]);
  });

  it('code fence tertutup', () => {
    expect(parseBlocks(['```', 'x', '```'], ctx())).toEqual([{ t: 'code', lang: '', text: 'x', closed: true }]);
  });

  it('list tidak berurutan dan berurutan', () => {
    const ul = parseBlocks(['- a', '- b'], ctx());
    expect(ul[0].t).toBe('list');
    expect(ul[0]).toMatchObject({ t: 'list', ordered: false, items: [{}, {}] });
    const ol = parseBlocks(['3. a', '4. b'], ctx());
    expect(ol[0]).toMatchObject({ t: 'list', ordered: true, start: 3 });
  });

  it('task list mendeteksi checkbox', () => {
    const out = parseBlocks(['- [x] sudah', '- [ ] belum'], ctx()) as Array<{ t: string; items: Array<{ checked: boolean | null }> }>;
    expect(out[0].items.map(i => i.checked)).toEqual([true, false]);
  });

  it('tabel dengan perataan', () => {
    expect(parseBlocks(['| a | b | c |', '|:--|:-:|--:|', '| 1 | 2 | 3 |'], ctx())).toEqual([
      { t: 'table', head: ['a', 'b', 'c'], aligns: ['left', 'center', 'right'], rows: [['1', '2', '3']] },
    ]);
  });

  it('blockquote dan hr', () => {
    expect(parseBlocks(['> kutip', '---'], ctx())).toEqual([
      { t: 'bq', blocks: [{ t: 'p', text: 'kutip' }] },
      { t: 'hr' },
    ]);
  });

  it('referensi link disimpan di ctx', () => {
    const c = ctx();
    parseBlocks(['[ref]: https://contoh.com "Judul"'], c);
    expect(c.refs.ref).toEqual({ href: 'https://contoh.com', title: 'Judul' });
  });

  it('rumus blok $$ dan \\[', () => {
    expect(parseBlocks(['$$', 'x^2', '$$'], ctx())).toEqual([{ t: 'math', tex: 'x^2' }]);
    expect(parseBlocks(['\\[', 'y', '\\]'], ctx())).toEqual([{ t: 'math', tex: 'y' }]);
  });
});

describe('renderInline', () => {
  it('tebal, miring, coret, kode', () => {
    const vs = renderInline('**tebal** *miring* ~~coret~~ `kode`', ctx());
    expect(vs.map(v => v.tag ?? '#')).toEqual(['strong', '#', 'em', '#', 'del', '#', 'code']);
  });

  it('link dan gambar aman', () => {
    const vs = renderInline('[a](https://x.com) ![b](https://y.com/i.png)', ctx());
    expect(vs[0]).toMatchObject({ tag: 'a', attrs: { href: 'https://x.com' } });
    expect(vs[2]).toMatchObject({ tag: 'img', attrs: { src: 'https://y.com/i.png' } });
  });

  it('javascript: diblokir', () => {
    const vs = renderInline('[a](javascript:alert(1))', ctx());
    expect(vs[0].attrs?.href).toBe('#');
  });

  it('autolink dan URL telanjang', () => {
    expect(renderInline('<https://a.com>', ctx())[0]).toMatchObject({ tag: 'a', attrs: { href: 'https://a.com' } });
    expect(renderInline('lihat www.a.com ya', ctx()).some(v => v.tag === 'a')).toBe(true);
  });

  it('entity di-decode', () => {
    expect(renderInline('a &amp; b &copy;', ctx())[0].text).toBe('a & b ©');
  });

  it('hard break dua spasi', () => {
    expect(renderInline('a  \nb', ctx()).map(v => v.tag ?? '#')).toEqual(['#', 'br', '#']);
  });
});

describe('mdVNodes', () => {
  it('menghasilkan struktur blok lengkap', () => {
    const vs = mdVNodes('# Judul\n\n- a\n- b\n\n```js\nconst a = 1;\n```', 'u1', false);
    expect(vs.map(v => v.tag)).toEqual(['h1', 'ul', 'div']);
  });

  it('catatan kaki dirender bila dipakai', () => {
    const vs = mdVNodes('teks[^1]\n\n[^1]: catatan', 'u1', false);
    const foot = vs.find(v => v.cls === 'footnotes');
    expect(foot).toBeTruthy();
    expect(JSON.stringify(foot)).toContain('fn-u1-1');
  });

  it('highlight hanya saat final', () => {
    const src = '```js\nconst a = 1;\n```';
    const live = JSON.stringify(mdVNodes(src, 'u1', false));
    const final = JSON.stringify(mdVNodes(src, 'u1', true));
    expect(live).not.toContain('tk-');
    expect(final).toContain('tk-');
  });
});
