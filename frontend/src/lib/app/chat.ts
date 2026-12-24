/* =========================================================
   CHAT: composer, stream jawaban AI, aksi UI engine, mode suara,
   dikte, dan riwayat sesi. Semua state hidup di dalam init() supaya
   bisa dipanggil sekali dari komponen client tanpa global bocor.
   ========================================================= */
import { $, ICON, esc, rs, toast } from './dom';
import { answerApproval, answerAsk, deleteZeroSession, listZeroSessions, rewindSession, sessionHistory, stopTurn, streamChat, uploadFile, type AskAnswer, type HistoryRow, type SessionRow } from '../api/client';
import { MDView } from '../markdown/md-view';
import { MD } from '../markdown/helpers';
import { loader } from '../loader';
import { UI, UI_PROMPT, fmtClock, fmtNum, pad2 } from '../uiEngine/uiEngine';
import { calcEval, calcFmt } from '../calc';

/** Satu lampiran berkas di composer. */
type Attachment = File;

/** Pilihan model LLM: satu profil dari API zero (id '' = profil bawaan config). */
interface Model {
  id: string;
  name: string;
  desc: string;
}

/** Pilihan sebelum daftar profil termuat, atau kalau API zero mati. */
const FALLBACK_MODELS: Model[] = [{ id: '', name: 'Default', desc: 'Profil bawaan config zero' }];
let MODELS: Model[] = FALLBACK_MODELS;

/** Satu pesan tersimpan di sesi (bentuk yang dipakai render ulang). */
/** Lampiran yang tersimpan: path di server + nama asli file. */
export type SavedFile = { path: string; name: string };

export type SavedMsg =
  | { role: 'user'; text: string; files?: SavedFile[] }
  | { role: 'ai'; prompt: string; text: string };

/** Satu sesi obrolan yang disimpan di localStorage. */
export type Session = { id: string; title: string; updated: number; messages: SavedMsg[]; zeroId?: string };

/** Rekaman pesan AI yang sedang dialirkan (objek yang sama disimpan di sesi). */
type AiRec = { role: 'ai'; prompt: string; text: string };

/** API antarmuka yang dipakai modul lain (shell). */
export interface ChatApi {
  newChat(): void;
  openSession(id: string): void;
  deleteSession(id: string): void;
  renderSessions(): void;
  setHdrTitle(): void;
  abortStream(): void;
  closeSidebarIfNarrow(): void;
  demoUi(): void;
}

/** Bagian shell yang dipakai chat (dipasang lebih dulu oleh perakit app). */
export interface ShellHooks {
  setSidebar(on: boolean): void;
  isSidebarOpen(): boolean;
  closeSidebarIfNarrow(): void;
  openPage(): void;
  closePage(): void;
}

/** Hasil inisialisasi: API untuk modul shell. */
export function initChat(shell: ShellHooks): ChatApi {
  const { setSidebar, isSidebarOpen, closeSidebarIfNarrow, closePage } = shell;
  const scroller = $<HTMLElement>('#scroller')!;
  const thread = $<HTMLElement>('#thread')!;
  const cwrap = $<HTMLElement>('#cwrap')!;
  const input = $<HTMLTextAreaElement>('#input')!;
  const sendBtn = $<HTMLButtonElement>('#sendBtn')!;
  const composer = $<HTMLFormElement>('#composer')!;
  const askPop = $<HTMLElement>('#askPop')!;
  const attachRow = $<HTMLElement>('#attachRow')!;
  const fileInput = $<HTMLInputElement>('#fileInput')!;
  const wide = matchMedia('(min-width: 900px)');
  const page = $<HTMLElement>('#settingsPage')!;

  let model: Model = MODELS[0];
  let attachments: Attachment[] = [];
  let streaming = false;
  let ctrl: AbortController | null = null;
  let focused = false;
  let menuOpen = false;
  let dictating = false;

  /* ---- visualiser mikrofon (canvas) ----
     Satu stream mikrofon dipakai bersama mode suara dan dikte.
     getUserMedia + AnalyserNode + canvas 2D, tanpa library. */
  interface VizState { kind: 'voice' | 'dict'; vals: number[]; hist: number[] }
  interface VizCanvas extends HTMLCanvasElement { _viz?: VizState }
  const MIC = {
    stream: null as MediaStream | null,
    ctx: null as AudioContext | null,
    an: null as AnalyserNode | null,
    data: null as Uint8Array<ArrayBuffer> | null,
    req: 0,
    vis: new Set<VizCanvas>(),
    FMIN: 20,
    FMAX: 20000,
  };
  type AudioWindow = Window & { webkitAudioContext?: typeof AudioContext };
  const vizCv = $<VizCanvas>('#viz')!;
  const dictViz = $<VizCanvas>('#dictViz')!;

  async function micOpen(): Promise<AnalyserNode> {
    if (MIC.an) return MIC.an;
    if (!navigator.mediaDevices?.getUserMedia) throw new Error('unsupported');
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
    const AC = window.AudioContext || (window as AudioWindow).webkitAudioContext!;
    const ctx = new AC();
    if (ctx.state === 'suspended') await ctx.resume();
    const an = ctx.createAnalyser();
    an.fftSize = 1024;
    an.smoothingTimeConstant = 0.7;
    ctx.createMediaStreamSource(stream).connect(an); // tidak ke destination -> tanpa feedback
    Object.assign(MIC, { stream, ctx, an, data: new Uint8Array(new ArrayBuffer(an.frequencyBinCount)) });
    visKick();
    return an;
  }
  function micClose(): void {
    cancelAnimationFrame(MIC.req);
    MIC.req = 0;
    MIC.vis.forEach(cv => {
      const v = cv._viz;
      if (v) { v.vals.length = 0; v.hist.length = 0; }
    });
    MIC.stream?.getTracks().forEach(t => t.stop());
    MIC.ctx?.close().catch(() => {});
    MIC.stream = MIC.ctx = MIC.an = MIC.data = null;
  }
  function visKick(): void { if (MIC.an && MIC.vis.size && !MIC.req) MIC.req = requestAnimationFrame(visLoop); }
  function visAdd(cv: VizCanvas, kind: VizState['kind']): void {
    cv._viz = { kind, vals: [], hist: [] };
    MIC.vis.add(cv);
    visKick();
  }
  function visRemove(cv: VizCanvas): void {
    MIC.vis.delete(cv);
    if (!MIC.vis.size) { cancelAnimationFrame(MIC.req); MIC.req = 0; }
  }
  function visLoop(): void {
    MIC.req = 0;
    if (!MIC.an || !MIC.vis.size || !MIC.data) return;
    MIC.an.getByteFrequencyData(MIC.data);
    MIC.vis.forEach(cv => drawViz(cv));
    MIC.req = requestAnimationFrame(visLoop);
  }
  /** Energi satu pita frekuensi log (20 Hz - 20 kHz), t = 0..1. */
  function bandEnergy(t: number): number {
    if (!MIC.ctx || !MIC.an || !MIC.data) return 0;
    const binHz = MIC.ctx.sampleRate / MIC.an.fftSize, bins = MIC.an.frequencyBinCount;
    const f0 = MIC.FMIN * Math.pow(MIC.FMAX / MIC.FMIN, t);
    const f1 = MIC.FMIN * Math.pow(MIC.FMAX / MIC.FMIN, Math.min(1, t + 0.04));
    const b0 = Math.max(0, Math.floor(f0 / binHz)), b1 = Math.min(bins - 1, Math.max(b0, Math.ceil(f1 / binHz) - 1));
    let s = 0;
    for (let b = b0; b <= b1; b++) if (MIC.data[b] > s) s = MIC.data[b];
    return s / 255;
  }
  function drawViz(cv: VizCanvas): void {
    const v = cv._viz!;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(cv.clientWidth * dpr)), h = Math.max(1, Math.round(cv.clientHeight * dpr));
    if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; v.vals.length = 0; v.hist.length = 0; }
    const g = cv.getContext('2d')!;
    g.clearRect(0, 0, w, h);
    if (!MIC.an) return;
    if (v.kind === 'dict') drawWave(g, v, w, h, dpr, cv); else drawBars(g, v, w, h, dpr);
  }
  /** Mode suara: 7 batang putih mirror, tengah = 20 Hz, tepi = 20 kHz. */
  function drawBars(g: CanvasRenderingContext2D, v: VizState, w: number, h: number, dpr: number): void {
    const n = 7, mid = (n - 1) / 2, slot = w / n, bw = Math.min(slot * 0.42, h * 0.5), hh = h / 2 - 10 * dpr;
    g.fillStyle = '#fff';
    for (let i = 0; i < n; i++) {
      const s = bandEnergy(Math.abs(i - mid) / mid);
      const val = (v.vals[i] = Math.max(s, (v.vals[i] || 0) * 0.84));
      const half = Math.max(bw / 2, val * hh);
      const x = i * slot + (slot - bw) / 2;
      g.globalAlpha = 0.35 + val * 0.65;
      g.beginPath();
      if (g.roundRect) g.roundRect(x, h / 2 - half, bw, half * 2, bw / 2); else g.rect(x, h / 2 - half, bw, half * 2);
      g.fill();
    }
    g.globalAlpha = 1;
  }
  /** Dikte: waveform bergulir ala perekam (histori amplitudo, bergerak ke kiri). */
  function drawWave(g: CanvasRenderingContext2D, v: VizState, w: number, h: number, dpr: number, cv: CanvasImageSource & Element): void {
    if (!MIC.ctx || !MIC.an || !MIC.data) return;
    const step = 5 * dpr, bw = 3 * dpr, max = Math.max(8, Math.ceil(w / step));
    let sum = 0, cnt = 0;
    const binHz = MIC.ctx.sampleRate / MIC.an.fftSize;
    const hi = Math.min(MIC.data.length, Math.ceil(4000 / binHz)); // batasi < 4 kHz: rentang suara manusia
    for (let b = 1; b < hi; b++) { sum += MIC.data[b]; cnt++; }
    const lvl = Math.min(1, (sum / cnt / 255) * 2.2);
    v.hist.push(Math.max(lvl, v.hist[v.hist.length - 1] * 0.55 || 0));
    if (v.hist.length > max) v.hist.splice(0, v.hist.length - max);
    const mid = h / 2, hh = h / 2 - 3 * dpr;
    g.fillStyle = getComputedStyle(cv as Element).color || '#fff';
    for (let i = 0; i < v.hist.length; i++) {
      const val = v.hist[v.hist.length - 1 - i];
      const x = w - (i + 1) * step, bh = Math.max(dpr, val * hh);
      g.globalAlpha = 0.25 + Math.min(1, (i / 6 + 1) * 0.5) * val;
      g.beginPath();
      if (g.roundRect) g.roundRect(x, mid - bh, bw, bh * 2, bw / 2); else g.rect(x, mid - bh, bw, bh * 2);
      g.fill();
    }
    g.globalAlpha = 1;
  }

  /* ---- sambutan singkat ---- */
  function showWelcome(): void {
    thread.innerHTML = '<section class="welcome" id="welcome"><h1>Halo, ada yang bisa dibantu?</h1></section>';
  }

  /* ---- composer: expand / collapse ---- */
  function autosize(): void {
    input.style.height = 'auto';
    input.style.height = Math.min(input.scrollHeight, 168) + 'px';
  }
  /** Tutup semua menu pembuka (model + mode keamanan). */
  function closeMenus(): void {
    if (!menuOpen) return;
    setMenu(false);
    setModeMenu(false);
  }
  function sync(): void {
    const has = input.value.trim().length > 0 || attachments.length > 0;
    cwrap.classList.toggle('is-expanded', focused || has || menuOpen || dictating);
    sendBtn.classList.toggle('is-voice', !has && !streaming);
    sendBtn.classList.toggle('is-stop', streaming);
    sendBtn.setAttribute('aria-label', streaming ? 'Hentikan' : has ? 'Kirim' : 'Mode suara');
  }

  cwrap.addEventListener('focusin', () => { focused = true; sync(); });
  cwrap.addEventListener('focusout', () => setTimeout(() => { focused = cwrap.contains(document.activeElement); sync(); }, 0));
  // jaga fokus textarea (dan keyboard) saat tap tombol di composer
  cwrap.addEventListener('mousedown', e => { if (!(e.target as Element).closest('textarea')) e.preventDefault(); });
  composer.addEventListener('click', e => { if (!(e.target as Element).closest('button, textarea, input')) input.focus(); });
  input.addEventListener('input', () => { autosize(); sync(); });
  input.addEventListener('keydown', e => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && matchMedia('(pointer:fine)').matches) {
      e.preventDefault();
      sendMessage();
    }
  });
  document.addEventListener('pointerdown', e => { if (menuOpen && !cwrap.contains(e.target as Node)) closeMenus(); });
  document.addEventListener('keydown', e => {
    if (e.key !== 'Escape') return;
    if (menuOpen) closeMenus();
    else if ($('#voice')?.classList.contains('open')) closeVoice();
    else if (page.classList.contains('open')) closePage();
    else if (isSidebarOpen() && !wide.matches) setSidebar(false);
  });

  /* keyboard HP: angkat composer sesuai tinggi keyboard */
  if (window.visualViewport) {
    const vv = window.visualViewport;
    const upd = (): void => { rs().setProperty('--kb', Math.max(0, window.innerHeight - vv.height - vv.offsetTop) + 'px'); };
    vv.addEventListener('resize', upd);
    vv.addEventListener('scroll', upd);
    upd();
  }

  /* Padding bawah thread mengikuti tinggi composer asli (bukan angka tetap),
     supaya pesan terakhir tidak berhenti jauh di atas composer. */
  const dockEl = $<HTMLElement>('.dock')!;
  const setDockH = (): void => rs().setProperty('--dock-h', dockEl.offsetHeight + 'px');
  new ResizeObserver(setDockH).observe(dockEl);
  setDockH();

  /* ---- model selector ---- */
  const modelMenu = $<HTMLElement>('#modelMenu')!;
  const modelBtn = $<HTMLElement>('#modelBtn')!;
  function renderMenu(): void {
    modelMenu.innerHTML = MODELS.map(m => `
    <button type="button" role="menuitem" data-id="${esc(m.id)}" class="${m.id === model.id ? 'sel' : ''}">
      <span class="mi"><b>${esc(m.name)}</b><span>${esc(m.desc)}</span></span>
      <span class="ck">${ICON.check}</span>
    </button>`).join('');
    modelMenu.querySelectorAll('button').forEach(b => {
      b.onclick = () => {
        model = MODELS.find(m => m.id === b.dataset.id) ?? MODELS[0];
        $('#modelLabel')!.textContent = model.name;
        renderMenu();
        setMenu(false);
        input.focus();
      };
    });
  }
  /** Muat profil LLM dari API zero; gagal (API mati) -> coba lagi sebentar lagi. */
  async function loadModels(attempt = 0): Promise<void> {
    try {
      const res = await fetch('/api/zero/models');
      if (!res.ok) throw new Error(String(res.status));
      const j = (await res.json()) as { profiles?: { id: string; name: string; model: string }[]; default?: string; last?: string };
      if (!j.profiles?.length) return;
      MODELS = j.profiles.map(p => ({ id: p.id, name: p.name, desc: p.model }));
      const pick = j.last || j.default;
      model = MODELS.find(m => m.id === pick) ?? MODELS[0];
      $('#modelLabel')!.textContent = model.name;
      renderMenu();
    } catch {
      // API zero mungkin baru dinyalakan: ulang beberapa kali sebelum menyerah.
      if (attempt < 5) setTimeout(() => void loadModels(attempt + 1), 3000);
    }
  }
  function setMenu(on: boolean): void {
    menuOpen = on;
    modelMenu.classList.toggle('open', on);
    if (on) {
      modeMenu.classList.remove('open');
      modeBtn.setAttribute('aria-expanded', 'false');
    }
    modelBtn.setAttribute('aria-expanded', String(on));
    sync();
  }
  modelBtn.onclick = () => setMenu(!menuOpen);
  renderMenu();

  /* ---- mode keamanan (persetujuan tool) ---- */
  const MODES = [
    { id: 'manual', name: 'Manual', desc: 'Setiap aksi yang mengubah sesuatu ditanya dulu' },
    { id: 'smart', name: 'Seimbang', desc: 'Edit file di folder kerja dan perintah aman jalan sendiri' },
    { id: 'yolo', name: 'Longgar', desc: 'Semua jalan sendiri kecuali aksi berisiko' },
  ];
  // Diingat di localStorage supaya mode tidak kembali ke default saat dibuka ulang.
  const MKEY = 'tdc-mode-v1';
  let security = MODES.find(m => m.id === localStorage.getItem(MKEY))?.id ?? 'smart';
  const modeMenu = $<HTMLElement>('#modeMenu')!;
  const modeBtn = $<HTMLElement>('#modeBtn')!;
  function renderModeMenu(): void {
    modeMenu.innerHTML = MODES.map(m => `
    <button type="button" role="menuitem" data-id="${m.id}" class="${m.id === security ? 'sel' : ''}">
      <span class="mi"><b>${m.name}</b><span>${m.desc}</span></span>
      <span class="ck">${ICON.check}</span>
    </button>`).join('');
    modeMenu.querySelectorAll('button').forEach(b => {
      b.onclick = () => {
        security = b.dataset.id ?? 'smart';
        try { localStorage.setItem(MKEY, security); } catch { /* storage penuh: abaikan */ }
        $('#modeLabel')!.textContent = MODES.find(m => m.id === security)!.name;
        renderModeMenu();
        setModeMenu(false);
        input.focus();
      };
    });
  }
  function setModeMenu(on: boolean): void {
    menuOpen = on;
    modeMenu.classList.toggle('open', on);
    if (on) {
      modelMenu.classList.remove('open');
      modelBtn.setAttribute('aria-expanded', 'false');
    }
    modeBtn.setAttribute('aria-expanded', String(on));
    sync();
  }
  modeBtn.onclick = () => setModeMenu(!menuOpen);
  $('#modeLabel')!.textContent = MODES.find(m => m.id === security)!.name;
  renderModeMenu();

  /* ---- lampiran ---- */
  $<HTMLElement>('#attachBtn')!.onclick = () => fileInput.click();
  fileInput.addEventListener('change', () => {
    if (fileInput.files) attachments.push(...Array.from(fileInput.files));
    fileInput.value = '';
    renderAttach();
  });
  function renderAttach(): void {
    attachRow.innerHTML = '';
    attachRow.classList.toggle('has', attachments.length > 0);
    attachments.forEach((f, i) => {
      const c = document.createElement('span');
      c.className = 'achip';
      if (f.type.startsWith('image/')) {
        const im = document.createElement('img');
        im.src = URL.createObjectURL(f);
        c.appendChild(im);
      }
      const n = document.createElement('span');
      n.textContent = f.name;
      c.appendChild(n);
      const x = document.createElement('button');
      x.type = 'button';
      x.innerHTML = ICON.x;
      x.setAttribute('aria-label', 'Hapus lampiran');
      x.onclick = () => { attachments.splice(i, 1); renderAttach(); };
      c.appendChild(x);
      attachRow.appendChild(c);
    });
    sync();
  }

  /* ---- dikte (Web Speech API, kalau browser mendukung) ---- */
  interface SpeechRecognitionLike {
    lang: string;
    interimResults: boolean;
    continuous: boolean;
    onresult: ((e: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
    onerror: ((e: { error: string }) => void) | null;
    onend: (() => void) | null;
    start(): void;
    stop(): void;
  }
  type SpeechCtor = new () => SpeechRecognitionLike;
  const w = window as Window & { SpeechRecognition?: SpeechCtor; webkitSpeechRecognition?: SpeechCtor };
  const SR = w.SpeechRecognition || w.webkitSpeechRecognition;
  const dictBtn = $<HTMLElement>('#dictBtn')!;
  let rec: SpeechRecognitionLike | null = null;
  let baseText = '';
  dictBtn.onclick = () => {
    if (!SR) { toast('Dikte tidak didukung di browser ini'); return; }
    if (dictating) { rec?.stop(); return; }
    rec = new SR();
    rec.lang = 'id-ID';
    rec.interimResults = true;
    rec.continuous = true;
    baseText = input.value;
    rec.onresult = e => {
      let t = '';
      for (let i = 0; i < e.results.length; i++) t += e.results[i][0].transcript;
      input.value = (baseText ? baseText + ' ' : '') + t;
      autosize();
      sync();
    };
    rec.onerror = ev => {
      // Kode error Web Speech API -> pesan yang bisa ditindaklanjuti.
      const MSG: Record<string, string> = {
        network: 'Dikte butuh koneksi ke layanan pengenal suara (cek internet/VPN)',
        'not-allowed': 'Izin mikrofon ditolak',
        'service-not-allowed': 'Layanan dikte diblokir browser',
        'audio-capture': 'Mikrofon tidak ditemukan',
        'no-speech': 'Tidak ada suara terdengar',
        'language-not-supported': 'Bahasa id-ID tidak didukung',
      };
      toast(MSG[ev.error] || 'Dikte gagal: ' + ev.error);
    };
    rec.onend = () => {
      dictating = false;
      dictBtn.classList.remove('rec');
      dictViz.classList.remove('on');
      visRemove(dictViz);
      stopMicIfIdle();
      sync();
    };
    try {
      rec.start();
      dictating = true;
      dictBtn.classList.add('rec');
      dictViz.classList.add('on');
      void startMic(dictViz); // spektrum kecil saat mendikte
      sync();
    } catch {
      toast('Tidak bisa memulai dikte');
    }
  };

  /* ---- mode suara (tampilan demo) ---- */
  const voice = $<HTMLElement>('#voice')!;
  const STATES: [string, string][] = [['listen', 'Mendengarkan…'], ['think', 'Berpikir…'], ['speak', 'Berbicara…']];
  const vMute = $<HTMLButtonElement>('#vMute')!;
  let vi = 0;
  function setVoiceState(i: number): void {
    vi = i;
    voice.dataset.state = STATES[i][0];
    $('#voiceStatus')!.textContent = voice.classList.contains('muted') ? 'Mikrofon dibisukan' : STATES[i][1];
  }
  async function startMic(cv: VizCanvas): Promise<void> {
    try {
      await micOpen();
      visAdd(cv, cv === vizCv ? 'voice' : 'dict');
    } catch (e) {
      if (cv === vizCv) $('#voiceStatus')!.textContent = (e as DOMException)?.name === 'NotAllowedError' ? 'Izin mikrofon ditolak' : 'Mikrofon tidak tersedia';
      else toast('Izin mikrofon ditolak');
    }
  }
  function stopMicIfIdle(): void {
    if (voice.classList.contains('open') && !voice.classList.contains('muted')) return;
    if (dictating) return;
    micClose();
  }
  function openVoice(): void {
    voice.classList.add('open');
    voice.setAttribute('aria-hidden', 'false');
    setVoiceState(0);
    if (!voice.classList.contains('muted')) void startMic(vizCv);
  }
  function closeVoice(): void {
    voice.classList.remove('open');
    voice.setAttribute('aria-hidden', 'true');
    visRemove(vizCv); // kanvas mode suara tidak perlu didata saat tersembunyi
    stopMicIfIdle();
  }
  $<HTMLElement>('#vClose')!.onclick = closeVoice;
  vMute.onclick = () => {
    const muted = voice.classList.toggle('muted');
    vMute.setAttribute('aria-label', muted ? 'Nyalakan mikrofon' : 'Bisukan mikrofon');
    if (muted) { visRemove(vizCv); stopMicIfIdle(); } else void startMic(vizCv);
    setVoiceState(vi);
  };

  /* ---- riwayat sesi ----
     Daftar obrolan berasal dari server zero (GET /sessions). Index lokal
     (localStorage) hanya memetakan sesi zero -> pesan yang sudah dirender. */
  const SKEY = 'tdc-sessions-v1';
  let sessions: Session[] = [];
  let remote: SessionRow[] = [];
  let cur: Session | null = null;

  function loadSessions(): void {
    try {
      sessions = JSON.parse(localStorage.getItem(SKEY) || '[]') as Session[];
    } catch {
      sessions = [];
    }
  }
  function persist(): void {
    try { localStorage.setItem(SKEY, JSON.stringify(sessions)); } catch { /* storage penuh: abaikan */ }
  }
  function titleFrom(t: string): string {
    t = t.replace(/\s+/g, ' ').trim();
    return !t ? 'Obrolan baru' : t.length > 40 ? t.slice(0, 40) + '…' : t;
  }
  function setHdrTitle(): void {
    $('#hdrTitle')!.textContent = cur ? cur.title : 'Obrolan baru';
  }
  /** Muat daftar sesi dari backend lalu gambar ulang panel samping. */
  async function refreshSessions(): Promise<void> {
    try {
      remote = await listZeroSessions();
    } catch {
      remote = [];
    }
    renderSessions();
  }
  function renderSessions(): void {
    const list = $<HTMLElement>('#sList')!;
    list.innerHTML = '';
    if (!remote.length) { list.innerHTML = '<div class="s-empty">Belum ada obrolan.</div>'; return; }
    remote.forEach(s => {
      const row = document.createElement('div');
      row.className = 's-item' + (cur?.zeroId === s.id ? ' active' : '');
      const main = document.createElement('button');
      main.className = 's-main';
      main.textContent = s.title || 'Obrolan';
      main.title = `${s.title || 'Obrolan'}${s.messages ? ` · ${s.messages} pesan` : ''}`;
      main.onclick = () => void openSession(s.id);
      const del = document.createElement('button');
      del.className = 's-del';
      del.innerHTML = ICON.x;
      del.setAttribute('aria-label', 'Hapus obrolan');
      del.onclick = e => { e.stopPropagation(); void deleteSession(s.id); };
      row.append(main, del);
      list.appendChild(row);
    });
  }
  /** Hapus obrolan di backend dan index lokalnya. */
  async function deleteSession(zeroId: string): Promise<void> {
    if (streaming && cur?.zeroId === zeroId) abortStream();
    try {
      await deleteZeroSession(zeroId);
    } catch {
      toast('Gagal menghapus obrolan');
      return;
    }
    sessions = sessions.filter(s => s.zeroId !== zeroId);
    persist();
    if (cur?.zeroId === zeroId) newChat();
    await refreshSessions();
  }
  function abortStream(): void { if (streaming) stopNow(); }
  /**
   * Gabungkan entri assistant berurutan dalam satu giliran user menjadi satu.
   * Teks disambung (entri kosong dilewati), tool digabung unik, urutan dipertahankan.
   * Entri kosong di akhir giliran (mis. giliran yang menunggu pertanyaan) dibuang.
   */
  function mergeTurns(rows: HistoryRow[]): HistoryRow[] {
    const out: HistoryRow[] = [];
    let turn: HistoryRow | null = null;
    const flush = (): void => {
      if (turn && (turn.text.trim() || turn.tools?.length)) out.push(turn);
      turn = null;
    };
    rows.forEach(r => {
      if (r.role === 'user') {
        flush();
        out.push(r);
        turn = { role: 'assistant', text: '', tools: [] };
        return;
      }
      turn = turn || { role: 'assistant', text: '', tools: [] };
      if (r.text) turn.text = turn.text ? `${turn.text}\n\n${r.text}` : r.text;
      (r.tools || []).forEach(t => { turn!.tools = turn!.tools || []; if (!turn!.tools.includes(t)) turn!.tools.push(t); });
    });
    flush();
    return out;
  }
  /** Buka obrolan dari daftar backend: ambil riwayatnya lalu render. */
  async function openSession(zeroId: string): Promise<void> {
    abortStream();
    const local = sessions.find(x => x.zeroId === zeroId);
    let s = local;
    if (!s) {
      const row = remote.find(r => r.id === zeroId);
      s = { id: Date.now().toString(36), title: row?.title || 'Obrolan', updated: row?.updated || Date.now(), messages: [], zeroId };
      sessions.push(s);
      persist();
    }
    cur = s;
    closePage();
    setHdrTitle();
    renderSessions();
    closeSidebarIfNarrow();
    thread.innerHTML = '';
    // Riwayat dari backend lebih akurat daripada index lokal.
    try {
      // Satu giliran bisa tersimpan sebagai beberapa entri assistant (teks kosong
      // berisi tool, lalu hasil parsial, lalu jawaban final). Gabungkan entri
      // berurutan milik satu pesan user supaya tampil sebagai satu balasan.
      const hist = mergeTurns(await sessionHistory(zeroId));
      hist.forEach((h, i) => {
        if (h.role === 'user') addUser(h.text, [], i);
        else addAI(h.text, null, i, h.tools || []);
      });
      // Sinkronkan index lokal supaya regenerate/edit punya titik acuan yang sama.
      s.messages = hist.map(h => (h.role === 'user' ? { role: 'user', text: h.text } : { role: 'ai', prompt: '', text: h.text }));
      persist();
    } catch {
      // Backend mati: tampilkan apa yang tersimpan lokal.
      s.messages.forEach((m, i) => m.role === 'user'
        ? addUser(m.text, [], i)
        : addAI(m.text, m, i));
    }
    reindex();
    scroller.scrollTop = scroller.scrollHeight;
  }
  function newChat(): void {
    abortStream();
    cur = null;
    closePage();
    showWelcome();
    setHdrTitle();
    renderSessions();
    closeSidebarIfNarrow();
    scroller.scrollTop = 0;
  }
  $<HTMLElement>('#sbNew')!.onclick = newChat;

  /** Tombol "Coba demo UI" di halaman pengaturan. */
  function demoUi(): void {
    newChat();
    input.value = 'demo ui';
    autosize();
    sendMessage();
  }

  /* ---- stream jawaban AI ---- */
  /** Sesi zero untuk obrolan ini; dibuat sekali lalu dipakai ulang. */
  async function zeroSession(sess: Session | null): Promise<string> {
    if (sess?.zeroId) return sess.zeroId;
    const res = await fetch('/api/zero/sessions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
    if (!res.ok) throw new Error(await res.text().catch(() => 'gagal membuat sesi'));
    const j = (await res.json()) as { id: string };
    if (sess) { sess.zeroId = j.id; persist(); }
    void refreshSessions();
    return j.id;
  }

  /** Jalankan satu giliran ke API zero dan tulis jawabannya ke msgEl. */
  async function runStream(msgEl: HTMLElement, prompt: string, sess: Session | null): Promise<string> {
    const textEl = $<HTMLElement>('.ai-text', msgEl)!;
    textEl.replaceChildren();
    msgEl.classList.remove('done');
    const view = new MDView(textEl, scroller);
    // Loader selama belum ada token (style & opsi dari Pengaturan > Loader).
    const spin = loader();
    textEl.appendChild(spin.el);
    let buf = '';
    let first = true;
    ctrl = new AbortController();
    streaming = true;
    sync();
    try {
      const sid = await zeroSession(sess);
      const stream = streamChat({
        sessionId: sid,
        text: prompt,
        profile: model.id || undefined,
        mode: security,
        // Aktifkan generative UI: model diberi tahu format blok ```ui.
        extra: MD.ui ? UI_PROMPT : undefined,
        signal: ctrl.signal,
      });
      for await (const ev of stream) {
        switch (ev.event) {
          case 'text': {
            const t = String(ev.data.text ?? '');
            if (!t) break;
            if (first) { first = false; spin.destroy(); }
            buf += t;
            view.set(buf);
            break;
          }
          case 'thought':
            addStep(msgEl, 'thought', String(ev.data.text ?? ''), false);
            break;
          case 'notice':
            addStep(msgEl, 'notice', String(ev.data.text ?? ''), false);
            break;
          case 'tool':
            addStep(msgEl, 'tool', String(ev.data.name ?? ''), true);
            break;
          case 'tool_result':
            addStep(msgEl, 'result', String(ev.data.preview ?? ''), false);
            break;
          case 'approval': {
            fixed(msgEl);
            await askApproval(msgEl, sid, ev.data as { id: string; title: string; detail: string; risky?: boolean });
            // Stop ditekan saat kartu menunggu: jangan lanjut ke kartu/stream berikutnya.
            if (ctrl?.signal.aborted) return buf;
            break;
          }
          case 'ask':
            fixed(msgEl);
            await askQuestion(msgEl, sid, ev.data as { id: string; questions: { question: string; options: string[]; multi: boolean }[] });
            if (ctrl?.signal.aborted) return buf;
            break;
          case 'error':
            throw new Error(String(ev.data.message ?? 'error'));
        }
      }
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') toast('Dihentikan');
      else toast((e as Error)?.message || 'Stream terputus');
    } finally {
      spin.destroy();
      if (!buf) {
        const note = document.createElement('p');
        note.className = 'ai-meta';
        note.textContent = ctrl?.signal.aborted ? 'Dihentikan.' : 'Tidak ada jawaban.';
        textEl.appendChild(note);
      }
      streaming = false;
      ctrl = null;
      msgEl.classList.add('done');
      sync();
      if (sess) {
        sess.updated = Date.now();
        persist();
      }
      if (buf) void view.finalize(); // setelah animasi selesai -> render statis (highlight + rumus)
      void refreshSessions();
    }
    return buf;
  }

  /**
   * Blok "Proses" terlipat di dalam balon AI: chain of thought, tool, hasil,
   * dan kartu izin/pertanyaan masuk ke sini. Dibuka otomatis kalau ada
   * persetujuan yang menunggu, selain itu tetap tertutup.
   */
  function proc(msgEl: HTMLElement): HTMLElement {
    const body = $<HTMLElement>('.ai-body', msgEl)!;
    let det = $<HTMLElement>('.ai-steps', body);
    if (det) return $<HTMLElement>('.steps', det)!;
    det = document.createElement('details');
    det.className = 'ai-steps';
    det.innerHTML = '<summary><span class="sp"></span> Proses <span class="cnt"></span></summary><div class="steps"></div>';
    body.insertBefore(det, $<HTMLElement>('.ai-text', body));
    return $<HTMLElement>('.steps', det)!;
  }
  function procCount(msgEl: HTMLElement): void {
    const det = $<HTMLElement>('.ai-steps', msgEl);
    // Kartu izin/pertanyaan memakai .card-in, bukan .step, tapi tetap dihitung.
    const n = det ? det.querySelectorAll('.steps > .step, .steps > .card-in').length : 0;
    const cnt = det?.querySelector<HTMLElement>('.cnt');
    if (cnt) cnt.textContent = n ? String(n) : '';
    if (det && n) det.classList.add('has');
  }
  /** Satu baris langkah di blok Proses: thought (miring), tool (spinner), result, notice. */
  function addStep(msgEl: HTMLElement, kind: 'thought' | 'tool' | 'result' | 'notice', text: string, run: boolean): void {
    if (!text) return;
    const steps = proc(msgEl);
    // Hasil tool menempel ke baris tool terakhir supaya tidak jadi dua baris.
    const last = steps.lastElementChild;
    if (kind === 'result' && last?.classList.contains('step-tool')) {
      const out = document.createElement('pre');
      out.textContent = text.slice(0, 2000);
      last.appendChild(out);
      last.classList.remove('run');
    } else {
      const d = document.createElement('div');
      d.className = `step step-${kind}` + (run ? ' run' : '');
      if (kind === 'tool') d.innerHTML = '<span class="ico">🔧</span> ';
      d.appendChild(document.createTextNode(text.slice(0, 2000)));
      steps.appendChild(d);
    }
    procCount(msgEl);
    if (kind === 'tool' || kind === 'thought') scroller.scrollTop = scroller.scrollHeight;
  }
  /** Giliran butuh jawaban user: buka blok Proses supaya kartunya terlihat. */
  function fixed(msgEl: HTMLElement): void {
    proc(msgEl);
    const det = $<HTMLDetailsElement>('.ai-steps', msgEl);
    if (det) det.open = true;
    $<HTMLElement>('.steps .step-tool.run', msgEl)?.classList.remove('run');
  }

  /**
   * Kartu yang menunggu jawaban user (izin tool / pertanyaan clarify).
   * Disimpan di `cardWaiter` supaya tombol stop bisa menutupnya: tanpa itu
   * runStream tetap menunggu promise ini walau stream sudah dibatalkan.
   */
  let cardWaiter: { done: () => void; close: () => void } | null = null;

  /** Tutup kartu/popup yang sedang menunggu (dipanggil saat stop). */
  function closeCard(): void {
    const w = cardWaiter;
    if (!w) return;
    cardWaiter = null;
    w.close();
    w.done();
  }

  /**
   * Tool minta izin: popup di atas composer (sama seperti clarify), jadi tetap
   * terlihat walau blok Proses dilipat. Ringkasan jawaban dicatat di blok Proses.
   */
  function askApproval(msgEl: HTMLElement, sid: string, a: { id: string; title: string; detail: string; risky?: boolean }): Promise<void> {
    return new Promise(done => {
      const box = askPop;
      cardWaiter = {
        done,
        close: () => {
          box.querySelectorAll<HTMLButtonElement>('button, input').forEach(x => { x.disabled = true; });
          box.hidden = true;
          box.textContent = '';
          const st = document.createElement('div');
          st.className = 'step step-notice';
          st.textContent = '✓ Dihentikan: tidak ada jawaban dikirim';
          proc(msgEl).appendChild(st);
          procCount(msgEl);
        },
      };
      box.textContent = '';
      box.hidden = false;

      // Judul + peringatan (kalau tool berisiko) + detail perintah/kode.
      const head = document.createElement('div');
      head.className = 'ask-stage approve' + (a.risky ? ' risky' : '');
      head.innerHTML = `<b class="ask-title">Izin menjalankan tool</b><pre class="approve-detail"></pre>`;
      $<HTMLElement>('.ask-title', head)!.textContent = a.risky ? '⚠ Izin menjalankan tool berisiko' : 'Izin menjalankan tool';
      $<HTMLPreElement>('.approve-detail', head)!.textContent = a.title + (a.detail ? '\n\n' + a.detail : '');
      box.appendChild(head);

      const nav = document.createElement('div');
      nav.className = 'ask-nav approve-nav';
      nav.innerHTML = `<button type="button" data-d="reject">Tolak</button><button type="button" class="appr-always" data-d="always">Selalu izinkan</button><button type="button" class="appr-once" data-d="once">Izinkan sekali</button>`;
      box.appendChild(nav);

      nav.querySelectorAll<HTMLButtonElement>('button').forEach(b => {
        b.onclick = async () => {
          cardWaiter = null;
          box.querySelectorAll<HTMLButtonElement>('button').forEach(x => (x.disabled = true));
          let label = 'Gagal dijawab';
          try {
            const d = (b.dataset.d as 'once' | 'always' | 'reject') || 'reject';
            await answerApproval(sid, a.id, d);
            label = d === 'reject' ? 'Tool ditolak' : d === 'always' ? 'Tool diizinkan (selalu)' : 'Tool diizinkan';
          } catch {
            toast('Gagal menjawab persetujuan');
          }
          box.hidden = true;
          box.textContent = '';
          // Ringkasan tetap tercatat di blok Proses supaya riwayatnya terlihat.
          const st = document.createElement('div');
          st.className = 'step step-notice';
          st.textContent = `✓ ${label}: ${a.title}`;
          proc(msgEl).appendChild(st);
          procCount(msgEl);
          done();
        };
      });
    });
  }

  /**
   * Model bertanya (clarify): popup di atas composer dengan alur bertahap
   * (Sequential Question Flow). Satu pertanyaan aktif per waktu, urutan
   * vertikal: progress → pertanyaan → chip pilihan → input manual → navigasi.
   * Jawaban tiap pertanyaan disimpan, jadi bisa kembali dan diubah.
   */
  function askQuestion(msgEl: HTMLElement, sid: string, a: { id: string; questions: { question: string; options: string[]; multi: boolean }[] }): Promise<void> {
    return new Promise(done => {
      const box = askPop;
      cardWaiter = {
        done,
        close: () => {
          box.hidden = true;
          box.textContent = '';
          const st = document.createElement('div');
          st.className = 'step step-notice';
          st.textContent = '✓ Dihentikan: pertanyaan tidak dijawab';
          proc(msgEl).appendChild(st);
          procCount(msgEl);
        },
      };
      box.textContent = '';
      box.hidden = false;

      const picked: number[][] = a.questions.map(() => []);
      const typed: string[] = a.questions.map(() => '');
      let at = 0;

      /** Ringkas jawaban satu pertanyaan (chip terpilih + ketikan). */
      const answerOf = (i: number): string => {
        const parts = picked[i].map(k => a.questions[i].options[k] ?? String(k));
        if (typed[i].trim()) parts.push(typed[i].trim());
        return parts.join(', ');
      };

      // 1) Progress ringkas: "Pertanyaan 1 dari 3".
      const progress = document.createElement('div');
      progress.className = 'ask-progress';
      box.appendChild(progress);

      // 2) Pertanyaan aktif (elemen tetap, isinya diganti tiap langkah).
      const stage = document.createElement('div');
      stage.className = 'ask-stage';
      stage.innerHTML = '<b class="ask-title"></b><div class="ask-opts"></div><input class="ask-input" type="text">';
      box.appendChild(stage);

      // 3) Navigasi.
      const nav = document.createElement('div');
      nav.className = 'ask-nav';
      nav.innerHTML = `<button type="button" class="ask-back">Sebelumnya</button><button type="button" class="ask-next">Berikutnya</button><button type="button" class="ui-ask-send">Kirim Jawaban</button>`;
      box.appendChild(nav);
      const back = $<HTMLButtonElement>('.ask-back', nav)!;
      const next = $<HTMLButtonElement>('.ask-next', nav)!;
      const send = $<HTMLButtonElement>('.ui-ask-send', nav)!;
      back.onclick = () => go(at - 1);
      next.onclick = () => go(at + 1);

      function go(i: number): void {
        at = Math.max(0, Math.min(a.questions.length - 1, i));
        render();
      }

      function render(): void {
        const q = a.questions[at];
        progress.textContent = `Pertanyaan ${at + 1} dari ${a.questions.length}`;

        // Elemen dipakai ulang (tidak dihapus) supaya popup tidak mengempis
        // sesaat sebelum digambar ulang.
        const h = stage.querySelector<HTMLElement>('.ask-title')!;
        h.textContent = q.question;
        const opts = stage.querySelector<HTMLElement>('.ask-opts')!;
        opts.textContent = '';
        opts.hidden = !q.options.length;

        // Chip pilihan (multi-pilih boleh lebih dari satu).
        const qi = at;
        q.options.forEach((o, oi) => {
          const b = document.createElement('button');
          b.type = 'button';
          b.textContent = o;
          b.classList.toggle('sel', picked[at].includes(oi));
          b.onclick = () => {
            if (q.multi) {
              const k = picked[at].indexOf(oi);
              if (k >= 0) picked[at].splice(k, 1);
              else picked[at].push(oi);
              b.classList.toggle('sel');
            } else {
              picked[at] = [oi];
              opts.querySelectorAll('button').forEach(x => x.classList.remove('sel'));
              b.classList.add('sel');
              // Pilihan tunggal: otomatis lanjut (jeda pendek supaya pilihan terlihat).
              if (at < a.questions.length - 1) setTimeout(() => { if (at === qi) go(at + 1); }, 220);
            }
          };
          opts.appendChild(b);
        });

        // Input manual di bawah pilihan.
        const t = stage.querySelector<HTMLInputElement>('.ask-input')!;
        t.placeholder = q.options.length ? 'Atau ketik jawaban sendiri…' : 'Jawaban…';
        t.value = typed[at];
        t.oninput = () => { typed[at] = t.value; };
        t.onkeydown = e => {
          if (e.key !== 'Enter' || e.shiftKey) return;
          e.preventDefault();
          if (at === a.questions.length - 1) send.click();
          else go(at + 1);
        };

        const last = at === a.questions.length - 1;
        // Sebelumnya selalu di kiri (nonaktif di pertanyaan pertama), Berikutnya di kanan.
        back.disabled = at === 0;
        next.hidden = last;
        send.hidden = !last;
        // Fade halus lewat WAAPI: tanpa reflow paksa dan tanpa transform,
        // jadi tidak ada pantulan/geseran yang terasa "jedug".
        stage.animate?.([{ opacity: 0.45 }, { opacity: 1 }], { duration: 200, easing: 'cubic-bezier(.2,0,0,1)' });
        t.focus({ preventScroll: true });
      }

      send.onclick = async () => {
        cardWaiter = null;
        send.disabled = true;
        const answers: AskAnswer[] = picked.map((p, i) => ({ picked: p, text: typed[i].trim() }));
        box.hidden = true;
        box.textContent = '';
        try {
          await answerAsk(sid, a.id, answers);
        } catch {
          toast('Gagal mengirim jawaban');
        }
        // Ringkasan jawaban tetap tercatat di blok Proses.
        const st = document.createElement('div');
        st.className = 'step step-notice';
        st.textContent = `✓ Dijawab: ${a.questions.map((q, i) => `${q.question} → ${answerOf(i) || '-'}`).join(' · ')}`;
        proc(msgEl).appendChild(st);
        procCount(msgEl);
        done();
      };

      render();
    });
  }

  /** URL pratinjau file lampiran lewat proxy API zero. */
  const fileUrl = (path: string): string => `/api/zero/files?path=${encodeURIComponent(path)}`;

  /** Teks pesan tanpa baris penanda `[lampiran] path` (itu sudah tampil sebagai chip). */
  function stripFiles(text: string): string {
    const bersih = text
      .split('\n')
      .filter(l => !l.trim().startsWith('[lampiran]'))
      .join('\n')
      .replace(/\n{3,}/g, '\n\n')
      .trim();
    return bersih === '(lampiran)' ? '' : bersih;
  }

  /** Chip lampiran: gambar tampil sebagai thumbnail yang bisa diklik, file lain sebagai ikon + nama. */
  function fileChip(f: SavedFile): HTMLElement {
    const c = document.createElement('span');
    c.className = 'achip';
    const url = fileUrl(f.path);
    const isImg = /\.(png|jpe?g|gif|webp|svg)$/i.test(f.name);
    if (isImg) {
      const a = document.createElement('a');
      a.href = url;
      a.target = '_blank';
      a.rel = 'noopener';
      const im = document.createElement('img');
      im.src = url;
      im.alt = f.name;
      im.loading = 'lazy';
      a.appendChild(im);
      c.appendChild(a);
    } else {
      const ic = document.createElement('span');
      ic.className = 'achip-ico';
      ic.textContent = '📄';
      c.appendChild(ic);
    }
    const n = document.createElement('a');
    n.href = url;
    n.target = '_blank';
    n.rel = 'noopener';
    n.className = 'achip-name';
    n.textContent = f.name;
    c.appendChild(n);
    return c;
  }

  /** Nomor ulang data-idx semua pesan sesuai urutan sekarang (dipanggil setelah thread berubah). */
  function reindex(): void {
    [...thread.querySelectorAll<HTMLElement>('.msg')].forEach((m, i) => { m.dataset.idx = String(i); });
  }

  /** Pesan user di thread. idx = posisinya di riwayat (untuk edit). */
  function addUser(text: string, files: SavedFile[], idx: number): void {
    const m = document.createElement('div');
    m.className = 'msg user';
    m.dataset.idx = String(idx);
    const b = document.createElement('div');
    b.className = 'bubble';
    if (files.length) {
      const row = document.createElement('div');
      row.className = 'achips';
      files.forEach(f => row.appendChild(fileChip(f)));
      b.appendChild(row);
    }
    const body = stripFiles(text);
    if (body) b.appendChild(document.createTextNode(body));
    const acts = document.createElement('div');
    acts.className = 'u-actions';
    const ed = document.createElement('button');
    ed.type = 'button';
    ed.dataset.a = 'edit';
    ed.setAttribute('aria-label', 'Edit pesan');
    ed.innerHTML = ICON.edit;
    ed.onclick = () => { if (!streaming) editAt(idx); };
    acts.appendChild(ed);
    b.appendChild(acts);
    m.appendChild(b);
    thread.appendChild(m);
  }

  /**
   * Balon AI. rec = rekaman lokal (bisa null kalau dipulihkan dari backend);
   * idx = posisi pesan ini di riwayat; tools = nama tool yang tercatat di sesi.
   */
  function addAI(text: string, rec: AiRec | null, idx: number, tools: string[] = []): HTMLElement {
    const m = document.createElement('div');
    m.className = 'msg ai';
    m.dataset.idx = String(idx);
    m.innerHTML = `<div class="avatar">${ICON.spark}</div>
    <div class="ai-body"><div class="ai-text"></div>
      <div class="ai-actions"><button type="button" data-a="copy" aria-label="Salin">${ICON.copy}</button><button type="button" data-a="redo" aria-label="Ulangi">${ICON.redo}</button></div></div>`;
    $<HTMLElement>('[data-a=copy]', m)!.onclick = async () => {
      try {
        await navigator.clipboard.writeText($<HTMLElement>('.ai-text', m)!.textContent || '');
        toast('Tersalin');
      } catch {
        toast('Gagal menyalin');
      }
    };
    $<HTMLElement>('[data-a=redo]', m)!.onclick = () => { if (!streaming) void regenerateAt(idx); };
    if (text) new MDView($<HTMLElement>('.ai-text', m)!, scroller).renderFinal(text);
    tools.forEach(t => addStep(m, 'tool', t, false));
    m.classList.add('done');
    m.style.animation = 'none';
    thread.appendChild(m);
    return m;
  }

  /**
   * Buang pesan mulai index `from` (di tampilan dan di sesi zero).
   * Server memetakan index tampilan ini ke posisi mentahnya sendiri.
   */
  async function rewindTo(from: number): Promise<void> {
    const nodes = [...thread.querySelectorAll<HTMLElement>('.msg')];
    if (cur?.zeroId) {
      await rewindSession(cur.zeroId, from);
      // Sinkronkan index lokal dengan hasil potongan di server supaya tidak bergeser.
      if (cur) {
        try {
          const hist = await sessionHistory(cur.zeroId);
          cur.messages = hist.map(h => (h.role === 'user'
            ? { role: 'user', text: h.text }
            : { role: 'ai', prompt: '', text: h.text }));
        } catch {
          cur.messages = cur.messages.slice(0, from);
        }
      }
    } else if (cur) {
      cur.messages = cur.messages.slice(0, from);
    }
    nodes.slice(from).forEach(n => n.remove());
    reindex();
    if (cur) {
      cur.updated = Date.now();
      persist();
    }
  }

  /** Regenerate: buang balasan ini (dan sesudahnya), lalu jalankan ulang prompt user sebelumnya. */
  async function regenerateAt(idx: number): Promise<void> {
    if (streaming) return;
    const nodes = [...thread.querySelectorAll<HTMLElement>('.msg')];
    if (!nodes[idx]) return;
    // Prompt dari pesan user tepat sebelumnya; DOM bisa kosong kalau balon dipulihkan.
    const prev = cur?.messages[idx - 1];
    const prompt = (prev?.role === 'user' ? prev.text : nodes[idx - 1]?.querySelector('.bubble')?.textContent || '').trim();
    if (!prompt) { toast('Tidak ada pesan untuk diulang'); return; }
    // Potong mulai pesan user-nya, bukan balasannya, supaya prompt tidak tersimpan dua kali.
    const cut = prev?.role === 'user' ? idx - 1 : idx;
    try {
      await rewindTo(cut);
    } catch {
      toast('Gagal memotong riwayat di server');
      return;
    }
    await sendTurn(prompt);
  }

  /** Teks asli bubble user (tanpa tombol aksi). */
  function bubbleText(b: HTMLElement): string {
    return [...b.childNodes]
      .filter(n => n.nodeType === Node.TEXT_NODE)
      .map(n => n.textContent || '')
      .join('')
      .trim();
  }

  /** Edit pesan user yang sudah terkirim: ganti teksnya, potong sesudahnya, kirim ulang. */
  function editAt(idx: number): void {
    if (streaming) return;
    const nodes = [...thread.querySelectorAll<HTMLElement>('.msg')];
    const node = nodes[idx];
    if (!node) return;
    const bubble = node.querySelector<HTMLElement>('.bubble')!;
    const old = bubbleText(bubble);
    bubble.replaceChildren();
    const ta = document.createElement('textarea');
    ta.className = 'edit-box';
    ta.value = old;
    ta.rows = Math.min(8, Math.max(1, old.split('\n').length));
    const acts = document.createElement('div');
    acts.className = 'u-actions';
    const ok = document.createElement('button');
    ok.type = 'button';
    ok.textContent = 'Simpan & kirim';
    const no = document.createElement('button');
    no.type = 'button';
    no.textContent = 'Batal';
    acts.append(ok, no);
    bubble.append(ta, acts);
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
    const cancel = (): void => { bubble.replaceChildren(document.createTextNode(old)); };
    no.onclick = cancel;
    ta.onkeydown = e => {
      if (e.key === 'Escape') cancel();
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); ok.click(); }
    };
    ok.onclick = () => {
      const text = ta.value.trim();
      if (!text) { cancel(); return; }
      ok.disabled = true;
      void (async () => {
        try {
          await rewindTo(idx);
        } catch {
          ok.disabled = false;
          toast('Gagal memotong riwayat di server');
          return;
        }
        await sendTurn(text);
      })();
    };
  }

  /**
   * Kirim satu giliran: tampilkan pesan user + balon AI, alirkan jawaban,
   * simpan ke index lokal. Dipakai sendMessage, regenerate, dan edit.
   */
  async function sendTurn(text: string, files: SavedFile[] = []): Promise<void> {
    $('#welcome')?.remove();
    if (!cur) {
      cur = { id: Date.now().toString(36), title: titleFrom(text), updated: Date.now(), messages: [] };
      sessions.push(cur);
      setHdrTitle();
    }
    const urec: SavedMsg = files.length ? { role: 'user', text, files } : { role: 'user', text };
    const arec: AiRec = { role: 'ai', prompt: text, text: '' };
    const ui = cur.messages.length;
    cur.messages.push(urec, arec);
    cur.updated = Date.now();
    persist();
    addUser(text, files, ui);
    const ai = addAI('', arec, ui + 1);
    reindex();
    scroller.scrollTop = scroller.scrollHeight;
    arec.text = await runStream(ai, text, cur);
    // runStream menyimpan index saat stream selesai, sebelum teks final diisi ke arec.
    persist();
    renderSessions();
  }

  function sendMessage(): void {
    if (streaming) return;
    const text = input.value.trim();
    if (!text && !attachments.length) return;
    const pending = attachments;
    input.value = '';
    attachments = [];
    renderAttach();
    autosize();
    if (matchMedia('(pointer:coarse)').matches) input.blur(); // HP: tutup keyboard biar jawaban kelihatan
    sync();
    void (async () => {
      // Lampiran diunggah dulu; model menerima pathnya sebagai penanda file,
      // sedangkan chat menampilkan chip pratinjau (bukan path mentah).
      const files: SavedFile[] = [];
      for (const f of pending) {
        try {
          files.push({ path: await uploadFile(f), name: f.name });
        } catch {
          toast(`Gagal mengunggah ${f.name}`);
        }
      }
      const full = files.length ? `${text || '(lampiran)'}\n\n${files.map(f => '[lampiran] ' + f.path).join('\n')}` : text;
      await sendTurn(full || '(lampiran)', files);
    })();
  }

  composer.addEventListener('submit', e => {
    e.preventDefault();
    if (streaming) { stopNow(); return; } // tombol berubah jadi stop saat streaming
    if (sendBtn.classList.contains('is-voice')) { openVoice(); return; } // composer kosong -> mode suara
    sendMessage();
  });

  /** Hentikan giliran: putus stream lokal, tutup kartu yang menunggu, minta server membatalkan turn. */
  function stopNow(): void {
    if (cur?.zeroId) void stopTurn(cur.zeroId).catch(() => toast('Gagal menghentikan'));
    ctrl?.abort();
    // Tanpa ini runStream tetap menunggu jawaban kartu izin/pertanyaan.
    closeCard();
  }

  /* ---- klik di dalam jawaban: salin kode, lompat ke catatan kaki ---- */
  thread.addEventListener('click', e => {
    const t = e.target as Element;
    const cb = t.closest('[data-copy]');
    if (cb) {
      const pre = cb.closest('.cb')?.querySelector('pre');
      if (pre) navigator.clipboard.writeText(pre.textContent || '').then(() => {
        const lab = cb.querySelector('.mt') || cb;
        const old = lab.textContent;
        lab.textContent = 'Tersalin';
        setTimeout(() => { lab.textContent = old; }, 1400);
      }).catch(() => toast('Gagal menyalin'));
      return;
    }
    const a = t.closest('a[href^="#"]');
    if (a) {
      e.preventDefault();
      const target = document.getElementById((a.getAttribute('href') || '').slice(1));
      if (target) target.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  });

  /* ---- UI engine: aksi tombol, tab, kuis, form ---- */
  function uiSend(text: string, force?: boolean): void {
    if (streaming) { toast('Tunggu jawaban selesai'); return; }
    input.value = text;
    autosize();
    sync();
    if (UI.autoSend || force) sendMessage(); else input.focus();
  }

  /* ---- UI engine v2: kalkulator, timer, hitung mundur, checklist, tabel ---- */
  function calcUpdate(box: HTMLElement): void {
    const vars: Record<string, number> = {};
    box.querySelectorAll<HTMLInputElement>('[data-var]').forEach(inp => {
      const v = parseFloat(inp.value);
      const x = Number.isFinite(v) ? v : 0;
      vars[inp.dataset.var ?? ''] = x;
      const o = inp.previousElementSibling?.querySelector('output');
      if (o) o.textContent = fmtNum(x) + (inp.dataset.unit ? ' ' + inp.dataset.unit : '');
    });
    box.querySelectorAll<HTMLElement>('.ui-co').forEach(co => {
      let r: number;
      try { r = calcEval(co.dataset.expr, vars); } catch { r = NaN; }
      const b = co.querySelector('b');
      if (b) b.textContent = calcFmt(r, { format: co.dataset.fmt, decimals: co.dataset.dec, prefix: co.dataset.prefix, unit: co.dataset.unit });
    });
  }

  function timerPaint(el: HTMLElement, left: number): void {
    const tt = el.querySelector('.tt'), bar = el.querySelector<HTMLElement>('.tmb'), total = +(el.dataset.total ?? 1);
    if (tt) tt.textContent = fmtClock(left);
    if (bar) bar.style.width = Math.max(0, Math.min(100, (left / total) * 100)).toFixed(1) + '%';
  }

  function timerStop(el: HTMLElement, left: number, finished: boolean): void {
    el.classList.remove('run');
    delete el.dataset.end;
    el.dataset.left = String(Math.max(0, left));
    const b = el.querySelector<HTMLElement>('[data-val=toggle]');
    if (b) b.textContent = finished ? 'Mulai lagi' : 'Lanjut';
    timerPaint(el, Math.max(0, left));
    if (finished) {
      el.classList.add('fin');
      el.dataset.left = el.dataset.total;
      toast('Timer selesai');
    }
  }

  function uiTick(): void {
    const now = Date.now();
    thread.querySelectorAll<HTMLElement>('.ui-cd:not(.over)').forEach(el => {
      const ms = +(el.dataset.to ?? 0) - now;
      const cg = el.querySelector('.cg');
      if (ms <= 0) {
        el.classList.add('over');
        if (cg) cg.innerHTML = `<div class="cdone">${esc(el.dataset.done || '')}</div>`;
        return;
      }
      const s = Math.floor(ms / 1000);
      const set = (u: string, v: string): void => {
        const b = el.querySelector(`[data-u="${u}"]`);
        if (b && b.textContent !== v) b.textContent = v;
      };
      set('d', String(Math.floor(s / 86400)));
      set('h', pad2(Math.floor((s % 86400) / 3600)));
      set('m', pad2(Math.floor((s % 3600) / 60)));
      set('s', pad2(s % 60));
    });
    thread.querySelectorAll<HTMLElement>('.ui-tm.run').forEach(el => {
      const left = (+(el.dataset.end ?? 0) - now) / 1000;
      if (left <= 0) timerStop(el, 0, true); else timerPaint(el, left);
    });
  }

  window.setInterval(uiTick, 1000);
  // Setiap blok ui baru masuk, gambar ulang timer/countdown sekali.
  let tickQ = 0;
  new MutationObserver(() => {
    if (!tickQ) tickQ = requestAnimationFrame(() => { tickQ = 0; uiTick(); });
  }).observe(thread, { childList: true, subtree: true });

  thread.addEventListener('click', e => {
    const target = e.target as Element;
    const tab = target.closest<HTMLElement>('.ui-tab');
    if (tab) {
      const box = tab.closest('.ui-tabs')!;
      const idx = tab.dataset.i;
      box.querySelectorAll(':scope > .ui-tabbar > .ui-tab, :scope > .ui-panel').forEach(x => x.classList.toggle('on', (x as HTMLElement).dataset.i === idx));
      return;
    }
    const el = target.closest<HTMLElement>('[data-act]');
    if (!el || !thread.contains(el)) return;
    const act = el.dataset.act;
    const val = el.dataset.val || '';
    if (act === 'send') uiSend(val);
    else if (act === 'fill') { input.value = val; autosize(); sync(); input.focus(); }
    else if (act === 'copy') navigator.clipboard.writeText(val).then(() => toast('Tersalin')).catch(() => toast('Gagal menyalin'));
    else if (act === 'open') { if (val && val !== '#') window.open(val, '_blank', 'noopener,noreferrer'); }
    else if (act === 'download') {
      // Simpan teks jadi berkas (CSV diberi BOM supaya Excel mengenali UTF-8).
      const name = (el.dataset.name || 'berkas.txt').replace(/[^\w.-]/g, '_').slice(0, 80) || 'berkas.txt';
      const url = URL.createObjectURL(new Blob([/\.csv$/i.test(name) ? '\ufeff' + val : val], { type: 'text/plain;charset=utf-8' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = name;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 2000);
    }
    else if (act === 'sort') {
      // Urutkan baris tabel: angka bila semua sel kolom itu numerik, selain itu bandingkan teks.
      const tb = el.closest('table');
      const tbody = tb?.tBodies[0];
      if (!tb || !tbody) return;
      const c = +(el.dataset.c ?? 0);
      const dir = el.dataset.dir === 'asc' ? 'desc' : 'asc';
      tb.querySelectorAll<HTMLElement>('.ui-sort').forEach(b => { b.dataset.dir = ''; });
      el.dataset.dir = dir;
      const rows = [...tbody.rows];
      const numCol = rows.length > 0 && rows.every(r => r.cells[c]?.classList.contains('num'));
      const v = (r: HTMLTableRowElement): string => r.cells[c]?.dataset.v || '';
      rows.sort((a, b) => {
        const x = v(a), y = v(b);
        const d = numCol ? (+x || 0) - (+y || 0) : x.localeCompare(y, 'id');
        return dir === 'asc' ? d : -d;
      });
      rows.forEach(r => tbody.appendChild(r));
    }
    else if (act === 'tm') {
      const box = el.closest<HTMLElement>('.ui-tm');
      if (!box) return;
      if (val === 'reset') {
        box.classList.remove('run', 'fin');
        delete box.dataset.end;
        box.dataset.left = box.dataset.total;
        const t = box.querySelector<HTMLElement>('[data-val=toggle]');
        if (t) t.textContent = 'Mulai';
        timerPaint(box, +(box.dataset.total ?? 0));
      } else if (box.classList.contains('run')) {
        timerStop(box, (+(box.dataset.end ?? 0) - Date.now()) / 1000, false);
      } else {
        box.classList.remove('fin');
        box.dataset.end = String(Date.now() + +(box.dataset.left ?? 0) * 1000);
        box.classList.add('run');
        const t = box.querySelector<HTMLElement>('[data-val=toggle]');
        if (t) t.textContent = 'Jeda';
      }
    }
    else if (act === 'ckl') {
      // Kirim ringkasan checklist: {done} dan {todo} diganti label item.
      const box = el.closest('.ui-ckl');
      if (!box) return;
      const d: string[] = [], t: string[] = [];
      box.querySelectorAll<HTMLInputElement>('.ui-ck input').forEach(x => (x.checked ? d : t).push(x.dataset.l ?? ''));
      uiSend((val || 'Selesai: {done}. Belum: {todo}.').replace(/\{done\}/g, d.join(', ') || '-').replace(/\{todo\}/g, t.join(', ') || '-'), true);
    }
    else if (act === 'toggle') {
      if (el.closest('.ui-choice.done')) return;
      el.classList.toggle('sel');
      el.setAttribute('aria-pressed', String(el.classList.contains('sel')));
    }
    else if (act === 'multi') {
      const box = el.closest<HTMLElement>('.ui-choice');
      if (!box || box.classList.contains('done')) return;
      if (streaming) { toast('Tunggu jawaban selesai'); return; }
      const sel = [...box.querySelectorAll<HTMLElement>('.ui-opt.sel')].map(b => b.dataset.val ?? '');
      if (!sel.length) { toast('Pilih minimal satu'); return; }
      box.classList.add('done');
      box.querySelectorAll<HTMLButtonElement>('.ui-opt, .ui-btn').forEach(b => { b.disabled = true; });
      uiSend((box.dataset.prefix ? box.dataset.prefix + ' ' : '') + sel.join(', '), true);
    }
    else if (act === 'pick') {
      const box = el.closest<HTMLElement>('.ui-choice');
      if (!box || box.classList.contains('done')) return;
      if (box.dataset.mode === 'quiz') {
        box.classList.add('done');
        const ok = el.dataset.correct === '1';
        box.querySelectorAll<HTMLButtonElement>('.ui-opt').forEach(b => {
          if (b.dataset.correct === '1') b.classList.add('right');
          b.disabled = true;
        });
        if (!ok) el.classList.add('wrong');
        const ex = box.querySelector<HTMLElement>('.ui-explain')!;
        ex.textContent = (ok ? 'Benar! ' : 'Kurang tepat. ') + (el.dataset.explain || box.dataset.explain || '');
        ex.hidden = false;
      } else uiSend(val);
    }
  });

  thread.addEventListener('input', e => {
    const r = e.target as HTMLInputElement;
    if (r.type === 'range' && r.closest('.ui-form')) {
      const o = r.parentElement?.querySelector('output');
      if (o) o.textContent = r.value;
    }
    const calc = r.closest?.<HTMLElement>('.ui-calc');
    if (calc) calcUpdate(calc);
    // Cari di tabel: sembunyikan baris yang tidak memuat kata kunci.
    if (r.classList?.contains('ui-tsearch')) {
      const q = r.value.trim().toLowerCase();
      r.closest('.ui-tblw')?.querySelectorAll<HTMLTableRowElement>('tbody tr').forEach(tr => {
        tr.hidden = !!q && !tr.textContent?.toLowerCase().includes(q);
      });
    }
  });

  thread.addEventListener('change', e => {
    const box = (e.target as Element).closest?.('.ui-ckl');
    if (!box) return;
    // Progres checklist: isi bar dan hitungan selesai/total.
    const all = box.querySelectorAll('.ui-ck input'), on = box.querySelectorAll('.ui-ck input:checked');
    const bar = box.querySelector<HTMLElement>('.ckb');
    if (bar) bar.style.width = (all.length ? (on.length / all.length) * 100 : 0).toFixed(0) + '%';
    const cnt = box.querySelector('.ckc');
    if (cnt) cnt.textContent = on.length + '/' + all.length;
  });

  thread.addEventListener('submit', e => {
    const f = (e.target as Element).closest<HTMLFormElement>('.ui-form');
    if (!f) return;
    e.preventDefault();
    if (streaming) { toast('Tunggu jawaban selesai'); return; }
    const fd = new FormData(f);
    const vals: Record<string, string> = {};
    const lines: string[] = [];
    f.querySelectorAll<HTMLElement>('.ui-f').forEach(w => {
      const name = w.dataset.name;
      if (!name) return;
      const cb = w.dataset.multi ? null : w.querySelector<HTMLInputElement>('input[type=checkbox]');
      const v = cb ? (cb.checked ? 'ya' : 'tidak') : w.dataset.multi ? fd.getAll(name).join(', ') : String(fd.get(name) ?? '').trim();
      vals[name] = v;
      lines.push((w.dataset.label || name) + ': ' + (v || '-'));
    });
    const tpl = f.dataset.template;
    const msg = tpl
      ? tpl.replace(/\{([\w-]+)\}/g, (_m, k: string) => (vals[k] !== undefined && vals[k] !== '' ? vals[k] : '-'))
      : lines.join('\n');
    f.classList.add('sent');
    const fs = f.querySelector('fieldset');
    if (fs) fs.disabled = true;
    uiSend(msg, true);
  });

  /* ---- init ---- */
  loadSessions();
  void refreshSessions();
  showWelcome();
  setHdrTitle();
  sync();
  if (wide.matches) setSidebar(true);
  void loadModels();

  return { newChat, openSession, deleteSession, renderSessions, setHdrTitle, abortStream, closeSidebarIfNarrow, demoUi };
}
