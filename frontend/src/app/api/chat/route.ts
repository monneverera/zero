/**
 * POST /api/chat: kirim pesan ke sesi zero dan alirkan jawabannya.
 *
 * Body: { sessionId, text, files?, profile?, mode? }
 * Balasan: NDJSON satu event per baris ({ event, data }), berakhir saat agent idle.
 *
 * Alur: kirim pesan -> buka stream sesi -> teruskan event sampai `idle`.
 * Stream ditutup sendiri setelah idle supaya klien tidak menggantung.
 * Urutan ini penting: server baru mengirim event setelah ada giliran, dan
 * event awal tetap diterima lewat replay saat stream tersambung.
 */
import { NextRequest } from 'next/server';
import { zero, zeroStream } from '@/lib/api/zero';

interface Body {
  sessionId?: string;
  text?: string;
  files?: string[];
  profile?: string;
  mode?: string;
  extra?: string;
}

export async function POST(req: NextRequest): Promise<Response> {
  const body = (await req.json().catch(() => ({}))) as Body;
  const sessionId = body.sessionId;
  if (!sessionId) return Response.json({ error: 'sessionId wajib' }, { status: 400 });
  const enc = encodeURIComponent(sessionId);
  const signal = req.signal;
  const out = new TransformStream<Uint8Array, Uint8Array>();
  const writer = out.writable.getWriter();
  const send = (event: string, data: unknown): Promise<void> =>
    writer.write(new TextEncoder().encode(JSON.stringify({ event, data }) + '\n'));

  // Kerjakan di background: respons langsung dikembalikan sebagai stream.
  void (async () => {
    try {
      // Pesan dulu, baru stream: event giliran ini direplay ke klien yang tersambung.
      await zero(`/sessions/${enc}/message`, {
        method: 'POST',
        body: JSON.stringify({ text: body.text || '', files: body.files || [], profile: body.profile, mode: body.mode, extra: body.extra }),
      });
      for await (const ev of zeroStream(sessionId, signal)) {
        await send(ev.event, ev.data);
      }
    } catch (e) {
      await send('error', { message: e instanceof Error ? e.message : String(e) }).catch(() => {});
    } finally {
      await writer.close().catch(() => {});
    }
  })();

  return new Response(out.readable, {
    headers: { 'content-type': 'application/x-ndjson; charset=utf-8', 'cache-control': 'no-cache, no-transform' },
  });
}
