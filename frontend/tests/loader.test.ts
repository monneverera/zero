// Tes modul loader: kelas style, jumlah elemen, dan pemetaan opsi ke CSS var.
// Lingkungan vitest tidak punya DOM, jadi document dibuat tiruan minimal.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { OPTS, loader, type LoaderOptions } from '../src/lib/loader';

type FakeEl = {
  className: string; textContent: string; children: FakeEl[]; attrs: Record<string, string>; dataset: Record<string, string>;
  style: { props: Record<string, string>; setProperty: (k: string, v: string) => void };
  setAttribute: (k: string, v: string) => void;
  appendChild: (c: FakeEl) => FakeEl;
};

function fakeEl(): FakeEl {
  const el: FakeEl = {
    className: '', textContent: '', children: [], attrs: {}, dataset: {},
    style: { props: {}, setProperty(k, v) { el.style.props[k] = v; } },
    setAttribute(k, v) { el.attrs[k] = v; },
    appendChild(c) { el.children.push(c); return c; },
  };
  return el;
}

const g = globalThis as unknown as { document?: unknown };

beforeEach(() => {
  g.document = { createElement: () => fakeEl() };
});
afterEach(() => {
  delete g.document;
});

const make = (o: Partial<LoaderOptions> = {}): FakeEl => loader({ ...OPTS, ...o }) as unknown as FakeEl;

describe('loader', () => {
  it('memberi kelas sesuai style', () => {
    expect(make({ style: 'orbit' }).className).toBe('ld ld-orbit');
    expect(make({ style: 'ring' }).className).toBe('ld ld-ring');
  });

  it('menghormati jumlah elemen dengan batas aman', () => {
    expect(make({ style: 'wave', count: 6 }).children.length).toBe(6);
    expect(make({ style: 'dots', count: 99 }).children.length).toBe(12);
    expect(make({ style: 'dots', count: 0 }).children.length).toBe(1);
  });

  it('memetakan opsi ke custom property', () => {
    const el = make({ speed: 800, weight: 10, gap: 2, scale: 1.5, opacity: 0.6, tilt: 20, color: '#f00', color2: '#0f0' });
    expect(el.style.props['--ld-speed']).toBe('800ms');
    expect(el.style.props['--ld-weight']).toBe('10px');
    expect(el.style.props['--ld-gap']).toBe('2px');
    expect(el.style.props['--ld-scale']).toBe('1.5');
    expect(el.style.props['--ld-opacity']).toBe('0.6');
    expect(el.style.props['--ld-tilt']).toBe('20deg');
    expect(el.style.props['--ld-color']).toBe('#f00');
    expect(el.style.props['--ld-color2']).toBe('#0f0');
  });

  it('tidak menimpa warna saat kosong (ikut warna teks)', () => {
    const el = make({ color: '', color2: '' });
    expect(el.style.props['--ld-color']).toBeUndefined();
    expect(el.style.props['--ld-color2']).toBeUndefined();
  });

  it('menambah label hanya jika diisi', () => {
    expect(make({ label: '' }).children.length).toBe(3);
    const denganLabel = make({ label: 'Berpikir…' });
    expect(denganLabel.children.length).toBe(4);
    expect(denganLabel.children[3].className).toBe('ld-label');
    expect(denganLabel.children[3].textContent).toBe('Berpikir…');
  });

  it('memberi enam bidang untuk kubus 3D', () => {
    const el = make({ style: 'cube' });
    expect(el.children.length).toBe(3);
    expect(el.children[0].children.length).toBe(6);
    // style lain tidak menambah bidang
    expect(make({ style: 'dots' }).children[0].children.length).toBe(0);
  });

  it('memetakan opsi 3D ke CSS var dan sumbu', () => {
    const el = make({ style: 'coin', persp: 300, depth: 20, axis: 'xy' });
    expect(el.style.props['--ld-persp']).toBe('300px');
    expect(el.style.props['--ld-depth']).toBe('20px');
    expect(el.dataset.axis).toBe('xy');
  });

  it('memberi aria-label agar dibaca sebagai status', () => {
    const el = make();
    expect(el.attrs.role).toBe('status');
    expect(el.attrs['aria-label']).toBe('Menyusun jawaban');
  });
});
