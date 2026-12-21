/**
 * Proxy semua endpoint API zero: /api/zero/<path> -> <ZERO_API_URL>/<path>.
 *
 * Browser tidak pernah tahu token zero; route ini yang menambahkan header
 * Authorization di server. Streaming SSE diteruskan apa adanya.
 */
import { NextRequest } from 'next/server';

const base = (): string => (process.env.ZERO_API_URL || 'http://127.0.0.1:7717').replace(/\/+$/, '');

async function forward(req: NextRequest, path: string[]): Promise<Response> {
  const url = `${base()}/${path.map(encodeURIComponent).join('/')}${req.nextUrl.search}`;
  const init: RequestInit = {
    method: req.method,
    headers: {
      authorization: `Bearer ${process.env.ZERO_API_TOKEN || ''}`,
      'content-type': req.headers.get('content-type') || 'application/json',
    },
    cache: 'no-store',
  };
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    init.body = await req.arrayBuffer();
  }
  let res: Response;
  try {
    res = await fetch(url, init);
  } catch {
    return Response.json({ error: 'API zero tidak berjalan. Jalankan: zero api' }, { status: 502 });
  }
  // SSE harus diteruskan streaming tanpa buffering.
  const head: Record<string, string> = { 'content-type': res.headers.get('content-type') || 'application/json' };
  if (head['content-type'].includes('text/event-stream')) head['cache-control'] = 'no-cache, no-transform';
  return new Response(res.body, { status: res.status, headers: head });
}

export async function GET(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return forward(req, (await ctx.params).path);
}
export async function POST(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return forward(req, (await ctx.params).path);
}
export async function DELETE(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return forward(req, (await ctx.params).path);
}
