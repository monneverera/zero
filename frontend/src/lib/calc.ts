/**
 * Kalkulator kecil tanpa eval: parser rekursif turun untuk ekspresi aritmetika
 * di komponen `calc`. Operator + - * / % ^, perbandingan, kurung, fungsi daftar
 * putih, dan konstanta pi. Nama selain variabel input atau fungsi daftar putih
 * melempar error (pemanggil menampilkan "—").
 *
 *   calcEval('harga*(1-dp/100)', { harga: 8000000, dp: 20 }) // 6400000
 */

/** Batas panjang ekspresi (karakter) dan jumlah langkah parse. */
const MAX_LEN = 300;
const MAX_STEPS = 500;

/** Fungsi yang boleh dipanggil dari ekspresi. */
const CALC_FN: Record<string, (...a: number[]) => number> = {
  min: Math.min,
  max: Math.max,
  floor: Math.floor,
  ceil: Math.ceil,
  abs: Math.abs,
  sqrt: Math.sqrt,
  pow: Math.pow,
  log: Math.log,
  log10: Math.log10,
  exp: Math.exp,
  sin: Math.sin,
  cos: Math.cos,
  tan: Math.tan,
  round: (x: number, d = 0): number => {
    const p = 10 ** Math.max(0, Math.min(10, d));
    return Math.round(x * p) / p;
  },
  if: (c: number, a: number, b: number): number => (c ? a : b),
};

/** Token satu potong ekspresi: angka, nama, operator, atau tanda kurung/koma. */
const TOKEN_RX = /\d+\.?\d*(?:[eE][+-]?\d+)?|[A-Za-z_]\w*|>=|<=|==|!=|[-+*/%^(),<>]/g;

/**
 * Hitung ekspresi dengan variabel input.
 * Nama variabel dicocokkan persis (case-sensitive); nama fungsi tidak.
 */
export function calcEval(src: unknown, vars: Record<string, number>): number {
  const t = String(src ?? '').slice(0, MAX_LEN).match(TOKEN_RX) || [];
  let p = 0;
  let steps = 0;
  const peek = (): string | undefined => t[p];
  const next = (): string | undefined => t[p++];
  const fail = (): never => {
    throw new Error('calc');
  };
  const has = (o: object, k: string): boolean => Object.prototype.hasOwnProperty.call(o, k);

  function cmp(): number {
    let a = add();
    while (/^(>=|<=|==|!=|<|>)$/.test(peek() || '')) {
      const o = next()!;
      const b = add();
      a =
        o === '>' ? +(+a > +b)
        : o === '<' ? +(+a < +b)
        : o === '>=' ? +(+a >= +b)
        : o === '<=' ? +(+a <= +b)
        : o === '==' ? +(a === b)
        : +(a !== b);
    }
    return a;
  }
  function add(): number {
    let a = mul();
    while (peek() === '+' || peek() === '-') {
      const o = next();
      const b = mul();
      a = o === '+' ? a + b : a - b;
    }
    return a;
  }
  function mul(): number {
    let a = pow();
    while (peek() === '*' || peek() === '/' || peek() === '%') {
      const o = next();
      const b = pow();
      a = o === '*' ? a * b : o === '/' ? a / b : a % b;
    }
    return a;
  }
  function pow(): number {
    const a = unary();
    if (peek() === '^') {
      next();
      // asosiatif kanan: 2^3^2 = 2^(3^2) = 512
      return Math.pow(a, pow());
    }
    return a;
  }
  function unary(): number {
    if (peek() === '-') {
      next();
      return -unary();
    }
    if (peek() === '+') {
      next();
      return unary();
    }
    return atom();
  }
  function atom(): number {
    if (++steps > MAX_STEPS) fail();
    const x = next();
    if (x === undefined) return fail();
    if (x === '(') {
      const v = cmp();
      if (next() !== ')') fail();
      return v;
    }
    if (/^\d/.test(x)) return parseFloat(x);
    if (/^[A-Za-z_]/.test(x)) {
      const lx = x.toLowerCase();
      if (peek() === '(') {
        next();
        const args: number[] = [];
        if (peek() !== ')') {
          do {
            args.push(cmp());
          } while (peek() === ',' && next());
        }
        if (next() !== ')') fail();
        if (!has(CALC_FN, lx)) fail();
        return CALC_FN[lx](...args);
      }
      if (lx === 'pi') return Math.PI;
      if (has(vars, x)) return vars[x];
    }
    return fail();
  }

  const v = cmp();
  if (p !== t.length) fail();
  return v;
}

/** Format hasil kalkulator sesuai opsi output (currency, percent, number). */
export function calcFmt(v: number, o: Record<string, unknown> = {}): string {
  if (!Number.isFinite(v)) return '—';
  const dec = o.decimals != null && o.decimals !== '' ? Math.max(0, Math.min(8, Math.round(+(o.decimals as number)) || 0)) : undefined;
  let s: string;
  if (o.format === 'currency') s = 'Rp ' + v.toLocaleString('id-ID', { maximumFractionDigits: dec ?? 0 });
  else if (o.format === 'percent') s = v.toLocaleString('id-ID', { maximumFractionDigits: dec ?? 1 }) + '%';
  else s = v.toLocaleString('id-ID', { maximumFractionDigits: dec ?? 2 });
  return String(o.prefix || '') + s + (o.unit ? ' ' + String(o.unit) : '');
}
