'use client';

// Titik rakit aplikasi chat: pasang markup shell sekali, lalu inisialisasi
// settings, shell (sidebar + halaman pengaturan), dan chat (composer, stream,
// aksi UI engine, mode suara, dikte, riwayat sesi).
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { SHELL_MARKUP } from './shellMarkup';
import { initSettings, playPreview, showTab } from '@/lib/settings/schema';
import { initShell } from '@/lib/app/shell';
import { initChat } from '@/lib/app/chat';
import { init as initGlass, destroy as destroyGlass } from '@/lib/liquid/liquid';
import LiquidPlayground from './LiquidPlayground';

export default function ChatApp() {
  const root = useRef<HTMLDivElement>(null);
  const mounted = useRef(false);
  // Slot playground baru ada setelah markup shell dirender, jadi portal dipasang setelah mount.
  const [playSlot, setPlaySlot] = useState<HTMLElement | null>(null);

  useEffect(() => {
    // Guard ganda: efek React bisa dijalankan dua kali di dev (StrictMode).
    if (!root.current || mounted.current) return;
    mounted.current = true;

    // Urutan penting: shell dulu (chat butuh openPage/closePage/setSidebar),
    // lalu chat (settings butuh hook demoUi dari chat).
    const shell = initShell(playPreview, tab => showTab(tab || 'tampilan'));
    const chat = initChat(shell);
    initSettings({ demoUi: chat.demoUi });
    setPlaySlot(document.getElementById('lgPlay'));
  }, []);

  // Kaca dikelola efek terpisah: init/destroy harus berpasangan, termasuk saat
  // efek dijalankan dua kali di dev (StrictMode).
  useEffect(() => {
    initGlass();
    return () => destroyGlass();
  }, []);

  return (
    <>
      <div ref={root} suppressHydrationWarning dangerouslySetInnerHTML={{ __html: SHELL_MARKUP }} />
      {playSlot && createPortal(<LiquidPlayground />, playSlot)}
    </>
  );
}
