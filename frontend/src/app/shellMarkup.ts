// Markup statis shell chat: header, thread, sidebar, halaman pengaturan,
// composer, mode suara, dan toast. Dipasang sekali oleh ChatApp;
// modul perilaku mencari elemennya lewat id.
export const SHELL_MARKUP = `<!-- HEADER (transparan) -->
<header class="topbar">
  <div class="title" id="hdrTitle">Obrolan baru</div>
</header>

<!-- THREAD -->
<main id="scroller"><div class="thread" id="thread"></div></main>

<!-- SATU tombol sidebar: menempel di layar, ikonnya berganti sesuai keadaan.
     Saat panel terbuka tombolnya duduk di header panel; saat tertutup di tepi layar. -->
<button class="iconbtn flat sb-toggle" data-glass id="sidebarBtn" aria-label="Tutup panel samping" aria-controls="sidebar" aria-expanded="true">
  <svg class="i i-menu" viewBox="0 0 24 24"><line x1="4" y1="7" x2="20" y2="7"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="17" x2="20" y2="17"/></svg>
  <svg class="i i-panel" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="3"/><line x1="9" y1="4" x2="9" y2="20"/></svg>
</button>

<!-- SIDEBAR -->
<div class="sb-scrim" id="sbScrim"></div>
<aside class="sidebar" id="sidebar" aria-label="Panel samping">
  <div class="sb-head">
    <span class="brand">Chat</span>
  </div>
  <button class="s-new" id="sbNew">
    <svg class="i" viewBox="0 0 24 24"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>
    <span>Obrolan baru</span>
  </button>
  <div class="s-label">Riwayat</div>
  <nav class="s-list" id="sList"></nav>
  <div class="s-foot" id="sbFoot">
    <!-- Menu muncul di atas kartu profil saat tombol setelan diklik -->
    <div class="sb-menu" id="sbMenu" role="menu" aria-hidden="true" aria-label="Menu pengaturan">
      <div class="sb-menu-head">
        <span class="pc-av sm" id="sbMenuAv">R</span>
        <div class="sb-menu-txt">
          <span class="sb-menu-hi">Welcome,</span>
          <b id="sbMenuName">Remon</b>
        </div>
      </div>
      <button type="button" class="sb-mi" role="menuitem" data-tab="tampilan">
        <svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><circle cx="7.5" cy="11" r="1.2"/><circle cx="11" cy="7" r="1.2"/><circle cx="15.5" cy="8.5" r="1.2"/><path d="M12 3a9 9 0 0 0 0 18c1.1 0 1.7-.8 1.7-1.7 0-.5-.2-.9-.5-1.2-.3-.3-.5-.7-.5-1.1 0-.9.8-1.7 1.7-1.7H16a5 5 0 0 0 5-5c0-4.4-4-8-9-8z"/></svg>
        <span>Appearance</span>
      </button>
      <button type="button" class="sb-mi" role="menuitem" data-tab="profil">
        <svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/></svg>
        <span>Profil</span>
      </button>
      <button type="button" class="sb-mi" role="menuitem" data-tab="loader">
        <svg class="i" viewBox="0 0 24 24"><path d="M12 3a9 9 0 1 0 9 9"/><path d="M12 7a5 5 0 1 0 5 5"/></svg>
        <span>Loader</span>
      </button>
      <button type="button" class="sb-mi" role="menuitem" id="sbTheme">
        <svg class="i" viewBox="0 0 24 24"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>
        <span>Tema terang</span>
      </button>
      <button type="button" class="sb-mi" role="menuitem" id="sbAll">
        <svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
        <span>Semua pengaturan</span>
      </button>
    </div>

    <!-- Kartu profil: kiri foto + nama, kanan tombol setelan -->
    <div class="prof-card">
      <button type="button" class="pc-main" id="sbProfile" aria-label="Buka profil">
        <span class="pc-av" id="sbAv">R</span>
        <span class="pc-txt"><b id="sbName">Remon</b><small id="sbSub">Token Drop Chat</small></span>
      </button>
      <button type="button" class="pc-gear" id="sbGear" aria-label="Menu pengaturan" aria-expanded="false" aria-controls="sbMenu">
        <svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
      </button>
    </div>
  </div>
</aside>

<!-- PAGE PENGATURAN -->
<section class="page" id="settingsPage" aria-hidden="true" aria-label="Pengaturan">
  <div class="page-head">
    <button class="iconbtn flat" data-glass id="pageBack" aria-label="Kembali">
      <svg class="i" viewBox="0 0 24 24"><line x1="19" y1="12" x2="5" y2="12"/><polyline points="12 19 5 12 12 5"/></svg>
    </button>
    <h2>Pengaturan</h2>
  </div>
  <nav class="page-tabs" id="pageTabs" role="tablist">
    <button type="button" role="tab" data-tab="profil" aria-selected="false">Profil</button>
    <button type="button" role="tab" data-tab="tampilan" aria-selected="true">Tampilan</button>
    <button type="button" role="tab" data-tab="loader" aria-selected="false">Loader</button>
    <button type="button" role="tab" data-tab="appearance" aria-selected="false">Appearance</button>
  </nav>
  <div class="page-scroll">
    <div class="page-inner" data-pane="profil" hidden>
      <h3>Profil</h3>
      <p class="sub">Nama dan identitas kamu di chat ini. Disimpan di perangkat ini.</p>
      <div class="prof">
        <div class="prof-av" id="profAv">R</div>
        <div class="prof-info">
          <b id="profName">Remon</b>
          <span id="profBio">Belum ada bio.</span>
        </div>
      </div>
      <div id="profPanel"></div>
    </div>

    <div class="page-inner" data-pane="tampilan">
      <h3>Tampilan</h3>
      <p class="sub">Atur gaya animasi token, tema, dan tampilan teks pesan.</p>

      <div class="pv-sticky">
        <div class="pv ai-text" id="pv"></div>
        <div class="presets">
          <button class="chip" id="pvPlay">▶ Putar ulang</button>
          <button class="chip" data-preset="default">Default</button>
          <button class="chip" data-preset="berat">Berat</button>
          <button class="chip" data-preset="halus">Halus</button>
          <button class="chip" data-preset="hujan">Hujan</button>
          <button class="chip" data-preset="meteor">Meteor</button>
          <button class="chip" data-preset="salju">Salju</button>
          <button class="chip" data-preset="pop">Pop</button>
          <button class="chip" data-preset="huruf">Huruf</button>
        </div>
      </div>

      <div id="panel"></div>

      <div class="p-foot">
        <button class="chip" id="copyCss">Salin CSS + config</button>
        <button class="chip" id="resetAll">Reset semua</button>
        <button class="chip" id="copyUiPrompt">Salin prompt UI engine</button>
        <button class="chip" id="demoUi">Coba demo UI</button>
      </div>
    </div>

    <div class="page-inner" data-pane="loader" hidden>
      <h3>Loader</h3>
      <p class="sub">Indikator sebelum token pertama. Pilih style lalu atur warnanya.</p>
      <div class="pv-sticky">
        <div class="pv ld-preview" id="ldPreview"></div>
        <div class="presets" id="ldPresets"></div>
      </div>
      <div id="ldPanel"></div>
      <div class="p-foot">
        <button class="chip" id="ldCopy">Salin CSS + config</button>
        <button class="chip" id="ldReset">Reset loader</button>
      </div>
    </div>

    <div class="page-inner" data-pane="appearance" hidden>
      <h3>Appearance</h3>
      <p class="sub">Kaca liquid untuk composer, menu, popup, dan tombol. Pembiasan penuh hanya di browser berbasis Chromium; browser lain memakai kaca buram.</p>
      <!-- Pratinjau hidup: elemen di sini ikut [data-glass], jadi slider di bawah langsung mengubahnya. -->
      <div class="lg-pv" id="lgPv" aria-label="Pratinjau kaca liquid">
        <div class="lg-pv-card" data-glass>
          <b>Preview kaca</b>
          <span>Geser slider di bawah untuk melihat efeknya.</span>
        </div>
        <button class="lg-pv-btn" data-glass='{"press":true}' type="button">Tekan saya</button>
      </div>
      <div id="lgPanel"></div>
      <h3 style="margin-top:22px">Playground penuh</h3>
      <p class="sub">Layar kaca WebGL lengkap dari modul resmi: slider, tab, switch, menu meleleh, dan tetesan yang bisa diseret. Semua kontrol di sini langsung mengubah playground.</p>
      <div id="lgPlay"></div>
      <div class="p-foot">
        <button class="chip" id="lgCopy">Salin config</button>
        <button class="chip" id="lgReset">Reset kaca</button>
      </div>
    </div>
  </div>
</section>

<!-- COMPOSER -->
<div class="dock">
  <div class="cwrap" id="cwrap">
    <div class="menu" data-glass id="modelMenu" role="menu"></div>
    <div class="menu" data-glass id="modeMenu" role="menu"></div>
    <!-- Pertanyaan clarify mengambang di atas composer, terpisah dari kartu thread. -->
    <div class="ask-pop" data-glass id="askPop" role="dialog" aria-live="polite" hidden></div>

    <form class="composer" data-glass id="composer" autocomplete="off">
      <div class="attach-row" id="attachRow"></div>

      <div class="main-row">
        <textarea id="input" rows="1" placeholder="Tanya apa saja…" enterkeyhint="send"></textarea>
        <button type="button" class="xbtn mic-btn" id="dictBtn" aria-label="Dikte">
          <svg class="i" viewBox="0 0 24 24"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/></svg>
        </button>
        <button type="submit" class="send is-voice" id="sendBtn" aria-label="Mode suara">
          <svg class="i ic-send" viewBox="0 0 24 24"><path d="M12 19V5"/><path d="M5 12l7-7 7 7"/></svg>
          <svg class="i ic-stop" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor"/></svg>
          <svg class="i ic-voice" viewBox="0 0 24 24"><line x1="4" y1="10" x2="4" y2="14"/><line x1="8" y1="6" x2="8" y2="18"/><line x1="12" y1="3" x2="12" y2="21"/><line x1="16" y1="7" x2="16" y2="17"/><line x1="20" y1="10" x2="20" y2="14"/></svg>
        </button>
      </div>

      <div class="extras"><div class="extras-inner">
        <div class="grp">
          <button type="button" class="xbtn" id="attachBtn" style="--i:0" aria-label="Lampirkan file">
            <svg class="i" viewBox="0 0 24 24"><path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg>
          </button>
          <button type="button" class="xbtn" id="modelBtn" style="--i:1" aria-haspopup="menu" aria-expanded="false">
            <span id="modelLabel">Seimbang</span>
            <svg class="i chev" viewBox="0 0 24 24"><polyline points="6 15 12 9 18 15"/></svg>
          </button>
          <button type="button" class="xbtn" id="modeBtn" style="--i:2" aria-haspopup="menu" aria-expanded="false" aria-label="Mode keamanan">
            <span id="modeLabel">Seimbang</span>
            <svg class="i chev" viewBox="0 0 24 24"><polyline points="6 15 12 9 18 15"/></svg>
          </button>
        </div>
      </div></div>

      <input type="file" id="fileInput" multiple hidden>
      <canvas id="dictViz"></canvas>
    </form>
  </div>
</div>

<!-- VOICE MODE -->
<div class="voice" id="voice" data-state="listen" aria-hidden="true">
  <canvas id="viz" aria-label="Visualiser suara"></canvas>
  <div id="voiceStatus">Mendengarkan…</div>
  <div class="vbtns">
    <button class="iconbtn" id="vMute" aria-label="Bisukan mikrofon">
      <svg class="i" viewBox="0 0 24 24"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/></svg>
    </button>
    <button class="iconbtn danger" id="vClose" aria-label="Tutup mode suara">
      <svg class="i" viewBox="0 0 24 24"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
    </button>
  </div>
</div>

<div class="toast" id="toast"></div>`;
