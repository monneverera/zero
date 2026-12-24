/**
 * Diff baris sederhana memakai LCS (subsequence terpanjang).
 * Dipakai komponen `diff` di UI engine. Tiap sisi dibatasi 150 baris supaya
 * tabel LCS tetap kecil.
 *
 *   lineDiff('a\nb', 'a\nc') // [[' ', 'a'], ['-', 'b'], ['+', 'c']]
 */

/** Baris hasil diff: tanda (' ', '-', '+') dan isi baris. */
export type DiffLine = [sign: ' ' | '-' | '+', text: string];

/** Batas baris per sisi (lebih dari ini dipotong). */
export const DIFF_MAX_LINES = 150;

export function lineDiff(a: string, b: string): DiffLine[] {
  const A = a.split('\n').slice(0, DIFF_MAX_LINES);
  const B = b.split('\n').slice(0, DIFF_MAX_LINES);
  const n = A.length;
  const m = B.length;
  const L: Uint16Array[] = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      L[i][j] = A[i] === B[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
    }
  }
  const out: DiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (A[i] === B[j]) {
      out.push([' ', A[i]]);
      i++;
      j++;
    } else if (L[i + 1][j] >= L[i][j + 1]) out.push(['-', A[i++]]);
    else out.push(['+', B[j++]]);
  }
  while (i < n) out.push(['-', A[i++]]);
  while (j < m) out.push(['+', B[j++]]);
  return out;
}
