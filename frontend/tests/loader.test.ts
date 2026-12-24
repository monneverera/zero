// Tes modul loader (pembungkus token-loader): style dari registry, resolusi
// opsi ke default style, dan pembatasan nilai. Lingkungan vitest tidak punya
// DOM asli, jadi document dibuat tiruan minimal yang cukup untuk createLoader.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { OPTS, loader, styleIds, type LoaderOptions } from '../src/lib/loader';

type FakeStyle = { props: Record<string, string>; setProperty: (k: string, v: string) => void; removeProperty: (k: string) => void };
type FakeEl = {
  className: string; textContent: string; children: FakeEl[]; attrs: Record<string, string>; dataset: Record<string, string>;
  style: FakeStyle; isConnected: boolean;
  classList: { add: (...c: string[]) => void; remove: (...c: string[]) => void; contains: (c: string) => boolean };
  setAttribute: (k: string, v: string) => void;
  append: (...c: FakeEl[]) => void;
  appendChild: (c: FakeEl) => FakeEl;
  replaceChildren: () => void;
  remove: () => void;
  querySelector: () => null;
};

function fakeEl(): FakeEl {
  const props: Record<string, string> = {};
  const cls = new Set<string>();
  const el: FakeEl = {
    className: '', textContent: '', children: [], attrs: {}, dataset: {}, isConnected: true,
    style: { props, setProperty(k, v) { props[k] = v; }, removeProperty(k) { delete props[k]; } },
    classList: { add: (...c) => c.forEach(x => cls.add(x)), remove: (...c) => c.forEach(x => cls.delete(x)), contains: c => cls.has(c) },
    setAttribute(k, v) { el.attrs[k] = v; },
    append(...c) { el.children.push(...c); },
    appendChild(c) { el.children.push(c); return c; },
    replaceChildren() { el.children = []; },
    remove() { el.isConnected = false; },
    querySelector() { return null; },
  };
  return el;
}

const g = globalThis as unknown as { document?: unknown };

beforeEach(() => {
  g.document = {
    createElement: () => fakeEl(),
    getElementById: () => null,
    head: fakeEl(),
  };
});
afterEach(() => {
  delete g.document;
});

const make = (o: Partial<LoaderOptions> = {}): FakeEl => loader({ ...OPTS, ...o }).el as unknown as FakeEl;

describe('loader', () => {
  it('mendaftarkan style 2D dan 3D', () => {
    const ids = styleIds();
    expect(ids).toContain('dots');
    expect(ids).toContain('cube');
    expect(ids.length).toBe(19);
  });

  it('memberi kelas sesuai style, style tak dikenal jatuh ke dots', () => {
    expect(make({ style: 'orbit' }).className).toContain('tl-s-orbit');
    expect(make({ style: 'cube' }).className).toContain('tl-s-cube');
    expect(make({ style: 'tidak-ada' as LoaderOptions['style'] }).className).toContain('tl-s-dots');
  });

  it('menghormati jumlah elemen dengan batas aman', () => {
    expect(make({ style: 'dots', count: 6 }).children[0].children.length).toBe(6);
    expect(make({ style: 'dots', count: 99 }).children[0].children.length).toBe(16);
    expect(make({ style: 'dots', count: 0 }).children[0].children.length).toBe(1);
  });

  it('memetakan opsi ke custom property', () => {
    const el = make({ speed: 800, thickness: 10, gap: 2, size: 50, color: '#f00', color2: '#0f0' });
    expect(el.style.props['--tl-dur']).toBe('800ms');
    expect(el.style.props['--tl-th']).toBe('10px');
    expect(el.style.props['--tl-gap']).toBe('2px');
    expect(el.style.props['--tl-size']).toBe('50px');
    expect(el.style.props['--tl-c1']).toBe('#f00');
    expect(el.style.props['--tl-c2']).toBe('#0f0');
  });

  it('membatasi nilai di luar rentang', () => {
    const el = make({ count: 99, speed: 1, gap: 999 });
    const o = loader({ ...OPTS, count: 99, speed: 1, gap: 999 }).options;
    expect(o.count).toBe(16);
    expect(o.speed).toBe(100);
    expect(o.gap).toBe(60);
    expect(el.className).toBeTruthy();
  });

  it('menambah label hanya untuk style grafik', () => {
    expect(make({ style: 'dots', label: '' }).children.length).toBe(1);
    const denganLabel = make({ style: 'dots', label: 'Berpikir…' });
    expect(denganLabel.children.length).toBe(2);
    expect(denganLabel.children[1].className).toBe('tl-label');
    expect(denganLabel.children[1].textContent).toBe('Berpikir…');
    // style teks menganimasikan labelnya sendiri, jadi tanpa node label tambahan
    expect(make({ style: 'shimmer', label: 'Berpikir' }).children.length).toBe(1);
  });

  it('memberi aria-label agar dibaca sebagai status', () => {
    const el = make({ label: 'Menyusun' });
    expect(el.attrs.role).toBe('status');
    expect(el.attrs['aria-label']).toBe('Menyusun');
    expect(make({ label: '' }).attrs['aria-label']).toBe('Memuat');
  });

  it('menjaga opsi saat style diganti', () => {
    const l = loader({ ...OPTS, style: 'dots', color: '#f00', label: 'Halo' });
    l.setStyle('bars');
    expect(l.options.style).toBe('bars');
    expect(l.options.color).toBe('#f00');
    expect(l.options.label).toBe('Halo');
  });

  it('jeda dan lanjut mengubah opsi paused', () => {
    const l = loader({ ...OPTS });
    l.pause();
    expect(l.options.paused).toBe(true);
    l.resume();
    expect(l.options.paused).toBe(false);
  });
});
