import { describe, expect, it } from 'vitest';
import { SSEReader, jsonData } from '../src/lib/api/sse';

describe('SSEReader', () => {
  it('mengurai satu event lengkap', () => {
    const r = new SSEReader();
    expect(r.push('event: idle\ndata: {}\n\n')).toEqual([{ event: 'idle', data: '{}' }]);
  });

  it('menyimpan sisa event yang terpotong di tengah', () => {
    const r = new SSEReader();
    expect(r.push('event: text\ndata: ha')).toEqual([]);
    expect(r.push('lo\n\n')).toEqual([{ event: 'text', data: 'halo' }]);
  });

  it('menggabung beberapa baris data dengan newline', () => {
    const r = new SSEReader();
    expect(r.push('event: x\ndata: a\ndata: b\n\n')).toEqual([{ event: 'x', data: 'a\nb' }]);
  });

  it('membuang komentar keep-alive dan mendukung CRLF', () => {
    const r = new SSEReader();
    expect(r.push(': ping\r\nevent: busy\r\ndata: {"busy":false}\r\n\r\n')).toEqual([
      { event: 'busy', data: '{"busy":false}' },
    ]);
  });

  it('mengembalikan beberapa event sekaligus', () => {
    const r = new SSEReader();
    const evs = r.push('event: a\ndata: 1\n\nevent: b\ndata: 2\n\n');
    expect(evs.map(e => e.event)).toEqual(['a', 'b']);
  });

  it('jsonData mem-parse data JSON', () => {
    expect(jsonData<{ ok: boolean }>({ event: 'turn_end', data: '{"ok":true}' })).toEqual({ ok: true });
    expect(() => jsonData({ event: 'x', data: 'bukan json' })).toThrow();
  });
});
