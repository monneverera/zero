/**
 * Parser Server-Sent Events dari potongan byte mentah.
 *
 * const s = new SSEReader();
 * for (const ev of s.push(chunk)) { ... }   // ev = { event, data }
 *
 * Satu event bisa terpecah di tengah potongan, jadi sisa baris disimpan
 * sampai potongan berikutnya. `data:` ganda digabung dengan baris baru.
 */

/** Satu event SSE yang sudah utuh. */
export interface SSEEvent {
  /** Nama event (`event: nama`); kosong untuk pesan biasa. */
  event: string;
  /** Isi gabungan semua baris `data:`. */
  data: string;
}

export class SSEReader {
  private buf = '';

  /** Masukkan potongan teks; kembalikan event yang sudah lengkap. */
  push(chunk: string): SSEEvent[] {
    this.buf += chunk;
    const out: SSEEvent[] = [];
    for (;;) {
      const m = this.buf.match(/\r?\n\r?\n/);
      if (!m || m.index === undefined) break;
      const block = this.buf.slice(0, m.index);
      this.buf = this.buf.slice(m.index + m[0].length);
      const ev = parseBlock(block);
      if (ev) out.push(ev);
    }
    return out;
  }
}

/** Satu blok event (tanpa baris kosong penutup) -> event, atau null kalau kosong. */
function parseBlock(block: string): SSEEvent | null {
  let event = '';
  const data: string[] = [];
  for (const line of block.split(/\r?\n/)) {
    if (!line || line.startsWith(':')) continue; // komentar / keep-alive
    const i = line.indexOf(':');
    const field = i < 0 ? line : line.slice(0, i);
    const value = i < 0 ? '' : line.slice(i + 1).replace(/^ /, '');
    if (field === 'event') event = value;
    else if (field === 'data') data.push(value);
  }
  if (!event && !data.length) return null;
  return { event, data: data.join('\n') };
}

/** Ubah data event menjadi JSON; error kalau tidak valid. */
export function jsonData<T = unknown>(ev: SSEEvent): T {
  return JSON.parse(ev.data) as T;
}
