import { describe, expect, it } from 'vitest';
import { calcEval, calcFmt } from '../src/lib/calc';
import { lineDiff } from '../src/lib/diff';

describe('calcEval', () => {
  it('aritmetika dasar dan presedensi', () => {
    expect(calcEval('1+2*3', {})).toBe(7);
    expect(calcEval('(1+2)*3', {})).toBe(9);
    expect(calcEval('10%3', {})).toBe(1);
    expect(calcEval('-4+1', {})).toBe(-3);
  });

  it('pangkat asosiatif kanan', () => {
    expect(calcEval('2^3^2', {})).toBe(512);
    expect(calcEval('2^3', {})).toBe(8);
  });

  it('fungsi daftar putih dan konstanta', () => {
    expect(calcEval('pow(2,3)', {})).toBe(8);
    expect(calcEval('round(3.14159,2)', {})).toBeCloseTo(3.14);
    expect(calcEval('if(x>1,10,20)', { x: 2 })).toBe(10);
    expect(calcEval('if(x>1,10,20)', { x: 0 })).toBe(20);
    expect(calcEval('sqrt(16)', {})).toBe(4);
    expect(calcEval('round(pi,2)', {})).toBeCloseTo(3.14);
  });

  it('variabel input dan perbandingan', () => {
    expect(calcEval('harga*(1-dp/100)', { harga: 15000000, dp: 20 })).toBe(12000000);
    expect(calcEval('a>=b', { a: 2, b: 2 })).toBe(1);
    expect(calcEval('a==b', { a: 2, b: 3 })).toBe(0);
  });

  it('contoh anuitas cicilan dari dokumen', () => {
    const v = calcEval('harga*(1-dp/100)*(bunga/1200)/(1-pow(1+bunga/1200,-tenor))', {
      harga: 15000000, dp: 20, bunga: 10, tenor: 12,
    });
    expect(Math.round(v)).toBe(1054991);
  });

  it('nama berbahaya ditolak', () => {
    for (const bad of ['constructor', 'alert(1)', '__proto__', 'toString', '(1+2']) {
      expect(() => calcEval(bad, {}), bad).toThrow();
    }
  });

  it('properti prototipe tidak terbaca sebagai variabel', () => {
    expect(() => calcEval('constructor', {})).toThrow();
    expect(() => calcEval('toString', {})).toThrow();
    // variabel yang memang didefinisikan pengguna tetap boleh
    expect(calcEval('constructor', { constructor: 5 })).toBe(5);
  });
});

describe('calcFmt', () => {
  it('format angka', () => {
    expect(calcFmt(1054991, { format: 'currency' })).toBe('Rp 1.054.991');
    expect(calcFmt(12.345, { format: 'percent' })).toBe('12,3%');
    expect(calcFmt(1234.5, {})).toBe('1.234,5');
    expect(calcFmt(NaN, {})).toBe('—');
  });
});

describe('lineDiff', () => {
  it('menandai baris sama, dihapus, dan ditambah', () => {
    expect(lineDiff('a\nb', 'a\nc')).toEqual([[' ', 'a'], ['-', 'b'], ['+', 'c']]);
  });

  it('teks identik tanpa perubahan', () => {
    expect(lineDiff('x\ny', 'x\ny')).toEqual([[' ', 'x'], [' ', 'y']]);
  });

  it('membatasi 150 baris per sisi', () => {
    const a = Array.from({ length: 200 }, (_, i) => `a${i}`).join('\n');
    const b = Array.from({ length: 200 }, (_, i) => `b${i}`).join('\n');
    const out = lineDiff(a, b);
    expect(out.filter(l => l[0] === '-').length).toBe(150);
    expect(out.filter(l => l[0] === '+').length).toBe(150);
  });
});
