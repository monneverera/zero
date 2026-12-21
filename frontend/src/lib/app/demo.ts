// "Intelijen" demo: deteksi maksud prompt -> pilih komponen UI yang pas.
// Dipakai selama belum ada backend LLM. Kalau nanti backend asli dipasang,
// ganti demoLLM() di chat.ts dengan stream dari fetch('/api/chat').
import { sleep } from './dom';
import { controls } from '../settings/schema';

/** Blok kode ui berisi JSON komponen. */
const uiFence = (o: unknown): string => '```ui\n' + JSON.stringify(o, null, 1) + '\n```';

/** Deretan tombol lanjutan; klik = kirim labelnya sebagai pesan. */
const followUp = (...q: string[]): string => uiFence({ type: 'buttons', items: q.map(x => ({ label: x, send: x })) });

/** Tebak maksud prompt; '' kalau tidak ada pola khusus. */
function intentOf(p: string): string {
  if (/\bui\b|komponen|generative/i.test(p)) return 'showcase';
  if (/kuis|quiz|tebak|soal/i.test(p)) return 'quiz';
  if (/\bform\b|formulir|booking|reservasi|isi data/i.test(p)) return 'form';
  if (/grafik|chart|statistik|dashboard|penjualan|analitik/i.test(p)) return 'dash';
  if (/bandingkan|banding|\bvs\b|perbedaan/i.test(p)) return 'compare';
  if (/langkah|tutorial|rencana|roadmap|tahapan|panduan/i.test(p)) return 'steps';
  if (/cuaca|suhu|prakiraan/i.test(p)) return 'weather';
  return '';
}

const QUIZ = {
  type: 'choice',
  question: 'Planet mana yang paling besar di tata surya?',
  explain: 'Jupiter punya diameter sekitar 11 kali Bumi.',
  options: [
    { label: 'Merkurius' },
    { label: 'Jupiter', correct: true },
    { label: 'Saturnus', explain: 'Saturnus nomor dua terbesar.' },
    { label: 'Mars' },
  ],
};

const UIDEMO: Record<string, () => string> = {
  showcase: () => [
    'Ini **UI engine**: AI cukup menulis blok kode berlabel **ui** berisi JSON, lalu otomatis jadi komponen interaktif. Coba klik tab, tombol, dan kuisnya.',
    '',
    uiFence({ type: 'tabs', tabs: [
      { label: 'Statistik', children: [
        { type: 'stats', items: [{ label: 'Pengguna aktif', value: '12,4 rb', delta: '+8%' }, { label: 'Latensi', value: '182 ms', delta: '-14%', trend: 'up' }, { label: 'Error rate', value: '0,3%', delta: '+0,1%', trend: 'down' }] },
        { type: 'chart', kind: 'bar', title: 'Pesanan per hari', data: [{ label: 'Sen', value: 42 }, { label: 'Sel', value: 58 }, { label: 'Rab', value: 51 }, { label: 'Kam', value: 76 }, { label: 'Jum', value: 88 }] } ] },
      { label: 'Grafik', children: [
        { type: 'chart', kind: 'donut', title: 'Sumber trafik', data: [{ label: 'Organik', value: 48 }, { label: 'Sosial', value: 27 }, { label: 'Langsung', value: 15 }, { label: 'Lainnya', value: 10 }] },
        { type: 'chart', kind: 'area', title: 'Pertumbuhan', labels: ['Jan', 'Feb', 'Mar', 'Apr', 'Mei'], series: [{ name: 'Pengguna', data: [20, 34, 41, 63, 80] }] } ] },
      { label: 'Komponen', children: [
        { type: 'list', items: [{ icon: '📦', title: 'Pesanan #1042', desc: 'Dikirim hari ini', badge: 'Dikirim', send: 'Lacak pesanan #1042' }, { icon: '🧾', title: 'Tagihan Desember', desc: 'Jatuh tempo 25 Des', badge: 'Belum bayar' }] },
        { type: 'progress', label: 'Unggahan berkas', value: 68 },
        { type: 'callout', tone: 'tip', title: 'Tips', text: 'Tombol bisa **mengirim pesan**, mengisi composer, menyalin, atau membuka tautan.' },
        { type: 'accordion', items: [{ title: 'Apakah aman?', text: 'Semua teks di-escape dan URL difilter, tidak ada HTML atau skrip mentah.' }] } ] },
      { label: 'Kuis', children: [QUIZ] } ] }),
    '',
    followUp('Buat form reservasi', 'Rencana belajar Rust', 'Bandingkan React vs Vue', 'Cuaca hari ini'),
  ].join('\n'),

  quiz: () => ['Siap, coba jawab kuis singkat ini:', '', uiFence(QUIZ), '', followUp('Tampilkan dashboard', 'Demo UI')].join('\n'),

  form: () => ['Isi form di bawah, isinya akan dikirim sebagai pesan.', '', uiFence({ type: 'form', title: '🍽️ Pesan meja', fields: [
    { name: 'nama', label: 'Nama', placeholder: 'Nama lengkap', required: true },
    { name: 'tamu', label: 'Jumlah tamu', type: 'range', min: 1, max: 12, value: 2 },
    { name: 'tanggal', label: 'Tanggal', type: 'date', required: true },
    { name: 'area', label: 'Area', type: 'radio', options: ['Indoor', 'Outdoor', 'VIP'] },
    { name: 'catatan', label: 'Catatan', type: 'textarea', placeholder: 'Alergi, perayaan, dll' },
    { name: 'wa', label: 'Kirim konfirmasi lewat WhatsApp', type: 'checkbox', value: true }],
    submit: 'Pesan sekarang', template: 'Konfirmasi: {nama}, {tamu} orang, {tanggal}, area {area}. Catatan: {catatan}.' })].join('\n'),

  dash: () => ['Ringkasan performa minggu ini (data demo):', '', uiFence({ type: 'stack', children: [
    { type: 'stats', items: [{ label: 'Pendapatan', value: 'Rp 48,2 jt', delta: '+12%' }, { label: 'Pesanan', value: '1.284', delta: '+5%' }, { label: 'Pelanggan baru', value: '326', delta: '-3%' }] },
    { type: 'card', icon: '📈', title: 'Penjualan mingguan', children: [{ type: 'chart', kind: 'line', unit: ' jt', labels: ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'],
      series: [{ name: 'Minggu ini', data: [12, 18, 15, 22, 28, 35, 30] }, { name: 'Minggu lalu', data: [10, 14, 16, 18, 21, 26, 24] }] }] },
    { type: 'card', icon: '🧭', title: 'Kanal penjualan', children: [{ type: 'chart', kind: 'donut', data: [{ label: 'Online', value: 52 }, { label: 'Toko', value: 33 }, { label: 'Reseller', value: 15 }] }] },
    { type: 'callout', tone: 'tip', title: 'Insight', text: 'Akhir pekan menyumbang **38%** pendapatan. Pertimbangkan promo hari Kamis.' }] }), '',
    followUp('Bandingkan React vs Vue', 'Buat kuis')].join('\n'),

  compare: () => ['Perbandingan singkat **React** vs **Vue**:', '', uiFence({ type: 'stack', children: [
    { type: 'table', columns: ['Aspek', 'React', 'Vue'], rows: [['Kurva belajar', 'Sedang', 'Landai'], ['Ekosistem', 'Sangat besar', 'Besar'], ['Ukuran bundle', 'Sedang', 'Kecil'], ['Cocok untuk', 'Aplikasi skala besar', 'Prototipe cepat']] },
    { type: 'chart', kind: 'hbar', title: 'Skor komunitas (demo)', unit: '/100', data: [{ label: 'React', value: 92 }, { label: 'Vue', value: 78 }] },
    { type: 'callout', tone: 'tip', title: 'Saran', text: 'Pilih **Vue** untuk mulai cepat, **React** kalau butuh ekosistem luas.' }] }), '',
    followUp('Rencana belajar Rust', 'Tampilkan dashboard')].join('\n'),

  steps: () => ['Rencana belajar 4 minggu:', '', uiFence({ type: 'stack', children: [
    { type: 'progress', label: 'Progres belajar', value: 1, max: 4 },
    { type: 'steps', items: [{ title: 'Minggu 1: Dasar', desc: 'Variabel, tipe data, ownership', done: true }, { title: 'Minggu 2: Struct dan enum', desc: 'Pattern matching, Option, Result' }, { title: 'Minggu 3: Trait dan generics', desc: 'Abstraksi tanpa biaya runtime' }, { title: 'Minggu 4: Proyek kecil', desc: 'CLI sederhana dengan clap' }] },
    { type: 'buttons', items: [{ label: 'Detailkan minggu 2', send: 'Detailkan minggu 2', variant: 'primary' }, { label: 'Salin rencana', copy: 'Minggu 1 Dasar; Minggu 2 Struct dan enum; Minggu 3 Trait dan generics; Minggu 4 Proyek kecil', variant: 'ghost' }] }] })].join('\n'),

  weather: () => ['Prakiraan hari ini (data demo, bukan data nyata):', '', uiFence({ type: 'card', icon: '⛅', title: 'Cuaca hari ini', subtitle: 'Berawan, hujan ringan sore hari', children: [
    { type: 'stats', items: [{ label: 'Suhu', value: '29°C' }, { label: 'Kelembapan', value: '78%' }, { label: 'Angin', value: '12 km/j' }] },
    { type: 'chart', kind: 'bar', title: 'Suhu per jam', unit: '°', data: [{ label: '06', value: 24 }, { label: '09', value: 27 }, { label: '12', value: 31 }, { label: '15', value: 30 }, { label: '18', value: 27 }, { label: '21', value: 25 }] },
    { type: 'tags', items: ['Bawa payung', { label: 'Saran outfit', send: 'Saran outfit untuk cuaca ini' }] }] })].join('\n'),
};

/** Susun jawaban demo untuk satu prompt. */
function buildReply(prompt: string): string {
  const q = prompt.replace(/\s+/g, ' ').slice(0, 90);
  const it = intentOf(prompt);
  if (it && UIDEMO[it]) return UIDEMO[it]();
  if (/markdown|\bmd\b|tabel|kode|code|contoh|format|rumus|latex/i.test(prompt)) return [
    '# Demo Markdown',
    '',
    'Ini **tebal**, *miring*, ***keduanya***, ~~coret~~, `kode inline`, dan [tautan](https://example.com "judul"). Autolink: https://example.com',
    '',
    '## Daftar',
    '',
    '- Poin pertama',
    '  - Poin bersarang',
    '  - Satu lagi',
    '- Poin kedua',
    '',
    '1. Langkah satu',
    '2. Langkah dua',
    '',
    '- [x] Tugas selesai',
    '- [ ] Tugas belum',
    '',
    '> Kutipan: setiap token jatuh, lalu napak.',
    '',
    '## Kode',
    '',
    '```js',
    'const sapa = (nama) => {',
    '  // sapa pengguna',
    '  return `Halo, ${nama}!`;',
    '};',
    'console.log(sapa("Remon"), 42);',
    '```',
    '',
    '## Tabel',
    '',
    '| Fitur | Status | Catatan |',
    '|:------|:------:|--------:|',
    '| Tabel | siap | rata kiri, tengah, kanan |',
    '| Kode | siap | dengan highlight |',
    '',
    'Rumus inline $E = mc^2$ dan blok:',
    '',
    '$$',
    '\\int_0^1 x^2\\,dx = \\frac{1}{3}',
    '$$',
    '',
    '---',
    '',
    'Catatan kaki[^1].',
    '',
    '[^1]: Ini isi catatan kaki.',
  ].join('\n');
  return [
    'Siap! Kamu bilang:',
    '',
    '> ' + q,
    '',
    'Setiap token yang masuk **jatuh** dari ukuran besar, mengecil, lalu *napak* ke latar dengan blur yang perlahan hilang.',
    '',
    '- Ubah gayanya di **Pengaturan > Tampilan**',
    '- Ketik `contoh markdown` untuk melihat semua format yang didukung',
    '',
    'Kalau sudah punya backend, ganti `demoLLM()` dengan stream asli dan tiap token akan dianimasikan otomatis.',
    '',
    followUp('Demo UI', 'Tampilkan dashboard', 'Buat kuis', 'Contoh markdown'),
  ].join('\n');
}

/**
 * Stream demo: potong jawaban per token (kata + spasi di depannya).
 * JSON UI dialirkan lebih cepat (8 ms) supaya komponen cepat utuh.
 */
export async function* demoLLM(prompt: string, signal: AbortSignal): AsyncGenerator<string> {
  let inUi = false;
  for (const tok of buildReply(prompt).match(/\s*\S+/g) || []) {
    await sleep(inUi ? 8 : Number(controls.speed.get()));
    if (signal.aborted) return;
    if (!inUi && /```ui/.test(tok)) inUi = true;
    else if (inUi && /^\s*```/.test(tok)) {
      yield tok;
      inUi = false;
      continue;
    }
    yield tok;
  }
}

/* Contoh stream asli (ganti demoLLM dengan ini):
async function* realLLM(prompt, signal) {
  const res = await fetch('/api/chat', { method: 'POST', body: JSON.stringify({ prompt, model: model.id }), signal });
  const r = res.body.getReader(), d = new TextDecoder();
  for (;;) { const { done, value } = await r.read(); if (done) return; yield d.decode(value); }
} */
