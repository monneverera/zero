/**
 * Klien chat di browser: bicara dengan route Next (/api/chat), bukan langsung
 * ke API zero, supaya token tetap di server.
 */

/** Satu event NDJSON dari /api/chat. */
export interface ChatEvent {
  event: string;
  data: Record<string, unknown>;
}

/** Pilihan model di composer, dipetakan ke profil LLM zero. */
export interface ModelChoice {
  id: string;
  name: string;
  desc: string;
}

/** Opsi satu giliran chat. */
export interface SendOpts {
  sessionId: string;
  text: string;
  files?: string[];
  profile?: string;
  mode?: string;
  /** System prompt tambahan untuk giliran ini (mis. format UI engine). */
  extra?: string;
  signal?: AbortSignal;
}

/**
 * Kirim pesan dan alirkan event jawaban.
 * Iterator berhenti saat route menutup stream (agent idle / error).
 */
export async function* streamChat(o: SendOpts): AsyncGenerator<ChatEvent> {
  const res = await fetch('/api/chat', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ sessionId: o.sessionId, text: o.text, files: o.files, profile: o.profile, mode: o.mode, extra: o.extra }),
    signal: o.signal,
  });
  if (!res.ok || !res.body) {
    const msg = await res.text().catch(() => '');
    throw new Error(msg || `HTTP ${res.status}`);
  }
  const dec = new TextDecoder();
  let buf = '';
  for await (const chunk of res.body as unknown as AsyncIterable<Uint8Array>) {
    buf += dec.decode(chunk, { stream: true });
    let i: number;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i).trim();
      buf = buf.slice(i + 1);
      if (line) yield JSON.parse(line) as ChatEvent;
    }
  }
  const tail = buf.trim();
  if (tail) yield JSON.parse(tail) as ChatEvent;
}

/** Unggah satu lampiran ke sesi zero; balikan path file di server. */
export async function uploadFile(file: File, dir = 'lampiran'): Promise<string> {
  const q = new URLSearchParams({ name: file.name, dir });
  const res = await fetch(`/api/zero/files?${q}`, {
    method: 'POST',
    headers: { 'content-type': file.type || 'application/octet-stream' },
    body: file,
  });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
  const j = (await res.json()) as { path?: string };
  if (!j.path) throw new Error('server tidak mengembalikan path');
  return j.path;
}

/** Hentikan giliran yang sedang berjalan di sesi zero. */
export async function stopTurn(sessionId: string): Promise<void> {
  await post(`/sessions/${encodeURIComponent(sessionId)}/stop`, {});
}

/** Jawab persetujuan tool: decision = sekali / selalu / tolak. */
export async function answerApproval(sessionId: string, id: string, decision: 'once' | 'always' | 'reject'): Promise<void> {
  await post(`/sessions/${encodeURIComponent(sessionId)}/approve`, { id, decision });
}

/** Jawaban satu pertanyaan `clarify`: opsi terpilih + ketikan sendiri. */
export interface AskAnswer {
  picked: number[];
  text?: string;
}

/** Satu baris daftar sesi dari API zero. */
export interface SessionRow {
  id: string;
  title: string;
  messages?: number;
  updated?: number;
}

/** Daftar sesi yang tersimpan di server zero (terbaru dulu). */
export async function listZeroSessions(): Promise<SessionRow[]> {
  const res = await fetch('/api/zero/sessions', { cache: 'no-store' });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
  return (await res.json()) as SessionRow[];
}

/** Hapus sesi di server zero (riwayat + stream-nya ditutup). */
export async function deleteZeroSession(sessionId: string): Promise<void> {
  const res = await fetch(`/api/zero/sessions/${encodeURIComponent(sessionId)}`, { method: 'DELETE' });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
}

/**
 * Potong riwayat sesi zero sampai `len` pesan yang ditampilkan (regenerate/edit).
 * Pesan sesudah titik itu hilang di server, jadi giliran berikutnya mulai dari situ.
 */
export async function rewindSession(sessionId: string, len: number): Promise<{ len: number }> {
  const res = await fetch(`/api/zero/sessions/${encodeURIComponent(sessionId)}/rewind`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ len }),
  });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
  return (await res.json()) as { len: number };
}

/** Satu pesan riwayat sesi seperti yang ditampilkan UI. */
export interface HistoryRow {
  role: string;
  text: string;
  tools?: string[];
}

/** Riwayat satu sesi dari server (pesan yang ditampilkan saja). */
export async function sessionHistory(sessionId: string): Promise<HistoryRow[]> {
  const res = await fetch(`/api/zero/sessions/${encodeURIComponent(sessionId)}/history`, { cache: 'no-store' });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
  return (await res.json()) as HistoryRow[];
}

/** Jawab pertanyaan `clarify` (satu AskAnswer per pertanyaan). */
export async function answerAsk(sessionId: string, id: string, answers: AskAnswer[]): Promise<void> {
  await post(`/sessions/${encodeURIComponent(sessionId)}/answer`, { id, answers });
}

async function post(path: string, body: unknown): Promise<void> {
  const res = await fetch('/api/zero' + path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!res.ok) throw new Error(await res.text().catch(() => `HTTP ${res.status}`));
}
