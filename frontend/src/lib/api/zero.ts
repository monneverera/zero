/**
 * Klien API zero (server Rust lokal) untuk route handler Next.
 *
 * Token API tetap di sisi server: alamat & token dibaca dari environment.
 *
 *   ZERO_API_URL    default http://127.0.0.1:7717
 *   ZERO_API_TOKEN  token dari ~/.zero/api_token
 */
import { SSEReader } from './sse';

/** Satu potongan jawaban model (event SSE tanpa nama). */
export interface ZeroText {
  event: 'text';
  data: { text: string };
}

/** Event lain dari API zero, sudah di-parse dari JSON. */
export type ZeroEvent = ZeroText | { event: string; data: Record<string, unknown> };

/** Status sesi dari agent. */
export interface ZeroStatus {
  session: string;
  session_title: string | null;
  profile: string;
  model: string;
  input_tokens: number;
  output_tokens: number;
  cached_tokens: number;
  context_tokens: number;
  context_window: number | null;
  message_count: number;
  memory_on: boolean;
  unrestricted_fs: boolean;
  root: string;
  unverified: boolean;
  plan: boolean;
  mode: string;
  cost_usd: number;
  budget_usd: number | null;
}

/** Satu pertanyaan `clarify` dari model. */
export interface AskQuestion {
  question: string;
  options: string[];
  multi: boolean;
}

/** Pesan tersimpan di sesi zero. */
export interface ZeroMessage {
  role: 'user' | 'assistant';
  text: string;
  tools?: string[];
}

/** Persetujuan tool / pertanyaan yang menunggu jawaban. */
export interface ZeroPending {
  approvals: { id: string; title: string; detail: string; risky: boolean }[];
  ask: { id: string; questions: AskQuestion[] } | null;
}

/** Satu sesi: daftar pesan + status UI. */
export interface ZeroSession {
  id: string;
  title: string | null;
  messages: ZeroMessage[];
  status: ZeroStatus | null;
  busy: boolean;
  queued: number;
  pending: ZeroPending;
}

/** Profil LLM yang terdaftar di config zero. */
export interface ZeroModel {
  id: string;
  name: string;
  model: string;
  base_url: string;
}

/** Daftar profil LLM beserta yang terakhir dipakai. */
export interface ZeroModels {
  profiles: ZeroModel[];
  default: string;
  last: string | null;
}

const base = (): string => (process.env.ZERO_API_URL || 'http://127.0.0.1:7717').replace(/\/+$/, '');
const token = (): string => process.env.ZERO_API_TOKEN || '';

/** Panggil API zero; lempar error berisi pesan server kalau gagal. */
export async function zero<T>(path: string, init: RequestInit = {}): Promise<T> {
  const res = await fetch(base() + path, {
    ...init,
    headers: { authorization: `Bearer ${token()}`, 'content-type': 'application/json', ...(init.headers || {}) },
    cache: 'no-store',
  });
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(`zero ${res.status}: ${body || res.statusText}`);
  }
  return (await res.json()) as T;
}

/**
 * Buka stream SSE satu sesi sebagai async iterator event (teks -> event "text").
 * Berhenti sendiri setelah `idle` (atau `busy:false`), karena server tetap
 * memegang koneksi SSE sesi selama sesi hidup.
 */
export async function* zeroStream(sessionId: string, signal?: AbortSignal): AsyncGenerator<ZeroEvent> {
  const res = await fetch(`${base()}/sessions/${encodeURIComponent(sessionId)}/stream`, {
    headers: { authorization: `Bearer ${token()}` },
    cache: 'no-store',
    signal,
  });
  if (!res.ok || !res.body) throw new Error(`zero stream ${res.status}`);
  const reader = new SSEReader();
  const dec = new TextDecoder();
  const body = res.body as unknown as AsyncIterable<Uint8Array>;
  for await (const chunk of body) {
    for (const ev of reader.push(dec.decode(chunk, { stream: true }))) {
      if (!ev.event) {
        yield { event: 'text', data: { text: ev.data } };
        continue;
      }
      let data: Record<string, unknown> = {};
      try {
        data = ev.data ? (JSON.parse(ev.data) as Record<string, unknown>) : {};
      } catch {
        data = { text: ev.data };
      }
      yield { event: ev.event, data };
      if (ev.event === 'idle' || (ev.event === 'busy' && data.busy === false)) {
        await bodyCancel(res);
        return;
      }
    }
  }
}

/** Tutup body respons tanpa menunggu sisa data. */
async function bodyCancel(res: Response): Promise<void> {
  try {
    await (res.body as ReadableStream | null)?.cancel();
  } catch {
    /* sudah tertutup */
  }
}
