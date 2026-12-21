/* =========================================================
   SIDEBAR + PAGE PENGATURAN
   ========================================================= */
import { $ } from './dom';

/** API shell: dipakai komponen lain dan handler chat. */
export interface ShellApi {
  setSidebar(on: boolean): void;
  isSidebarOpen(): boolean;
  closeSidebarIfNarrow(): void;
  openPage(): void;
  closePage(): void;
  /** Buka halaman pengaturan langsung di tab tertentu (mis. 'tampilan', 'loader', 'profil'). */
  openTab(name: string): void;
}

/**
 * Pasang perilaku sidebar dan halaman pengaturan.
 * `playPreview` dipanggil saat halaman pengaturan dibuka (lihat settings/schema).
 */
export function initShell(playPreview: () => void, onPageOpen: (tab: string) => void = () => {}): ShellApi {
  const sidebar = $<HTMLElement>('#sidebar')!;
  const sbScrim = $<HTMLElement>('#sbScrim')!;
  const page = $<HTMLElement>('#settingsPage')!;
  const wide = matchMedia('(min-width: 900px)');

  const toggle = $<HTMLButtonElement>('#sidebarBtn')!;
  function setSidebar(on: boolean): void {
    sidebar.classList.toggle('open', on);
    document.body.classList.toggle('sb-open', on);
    sbScrim.classList.toggle('open', on && !wide.matches);
    // Tombol yang sama: di dalam sidebar saat terbuka, di tepi layar saat tertutup.
    toggle.setAttribute('aria-label', on ? 'Tutup panel samping' : 'Buka panel samping');
    toggle.setAttribute('aria-expanded', String(on));
  }
  wide.addEventListener('change', () => setSidebar(sidebar.classList.contains('open')));
  const isSidebarOpen = (): boolean => sidebar.classList.contains('open');
  const closeSidebarIfNarrow = (): void => { if (!wide.matches) setSidebar(false); };

  toggle.onclick = () => setSidebar(!isSidebarOpen());
  sbScrim.onclick = () => setSidebar(false);

  /** Tab aktif yang diminta; dibaca lewat onPageOpen saat halaman dibuka. */
  let pendingTab = '';

  function openPage(): void {
    page.classList.add('open');
    page.setAttribute('aria-hidden', 'false');
    if (pendingTab) {
      onPageOpen(pendingTab);
      pendingTab = '';
    } else {
      onPageOpen('');
    }
    playPreview();
  }
  function closePage(): void {
    page.classList.remove('open');
    page.setAttribute('aria-hidden', 'true');
  }
  $<HTMLElement>('#pageBack')!.onclick = closePage;

  function openTab(name: string): void {
    pendingTab = name;
    openPage();
    closeSidebarIfNarrow();
  }

  /* ---- kartu profil + menu di bawah sidebar ---- */
  const gear = $<HTMLButtonElement>('#sbGear')!;
  const menu = $<HTMLElement>('#sbMenu')!;
  function setMenu(on: boolean): void {
    if (on) labelTema();
    menu.classList.toggle('open', on);
    menu.setAttribute('aria-hidden', String(!on));
    gear.setAttribute('aria-expanded', String(on));
  }
  gear.onclick = (e: Event) => { e.stopPropagation(); setMenu(!menu.classList.contains('open')); };
  $<HTMLElement>('#sbProfile')!.onclick = () => openTab('profil');
  // Klik di luar menu / Escape menutupnya.
  document.addEventListener('click', (e: Event) => {
    if (!menu.classList.contains('open')) return;
    // contains(): klik pada ikon di dalam tombol tetap dianggap "di dalam".
    const t = e.target as Node;
    if (!menu.contains(t) && !gear.contains(t)) setMenu(false);
  });
  document.addEventListener('keydown', (e: KeyboardEvent) => { if (e.key === 'Escape') setMenu(false); });
  // Setiap tombol menu membuka tab-nya lalu menutup menu + sidebar.
  menu.querySelectorAll<HTMLElement>('[data-tab]').forEach(b => {
    b.onclick = () => { setMenu(false); openTab(b.dataset.tab || 'tampilan'); };
  });
  $<HTMLElement>('#sbAll')!.onclick = () => { setMenu(false); openTab('tampilan'); };
  // Tema cepat dari menu.
  const themeBtn = $<HTMLElement>('#sbTheme')!;
  const isLight = (): boolean => document.documentElement.dataset.theme === 'light';
  const labelTema = (): void => { themeBtn.querySelector('span')!.textContent = isLight() ? 'Tema gelap' : 'Tema terang'; };
  themeBtn.onclick = () => {
    const next = isLight() ? 'dark' : 'light';
    document.documentElement.dataset.theme = next;
    // Beri tahu halaman pengaturan supaya kontrol Tema tetap sinkron.
    document.dispatchEvent(new CustomEvent('tdc-theme', { detail: next }));
    labelTema();
    setMenu(false);
  };

  // Nama & avatar kartu mengikuti profil yang disimpan (event dari settings/schema).
  function syncProfile(): void {
    let p: { name?: string; avatar?: string } = {};
    try { p = JSON.parse(localStorage.getItem('tdc-profile-v1') || '{}'); } catch { /* data rusak: pakai default */ }
    const nama = p.name || 'Remon';
    const inisial = p.avatar || nama.slice(0, 1).toUpperCase();
    ['#sbAv', '#sbMenuAv'].forEach(sel => { const el = document.querySelector(sel); if (el) el.textContent = inisial; });
    ['#sbName', '#sbMenuName'].forEach(sel => { const el = document.querySelector(sel); if (el) el.textContent = nama; });
  }
  document.addEventListener('tdc-profile', syncProfile);
  syncProfile();

  return { setSidebar, isSidebarOpen, closeSidebarIfNarrow, openPage, closePage, openTab };
}
