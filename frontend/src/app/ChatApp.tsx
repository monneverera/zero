'use client';

// Titik rakit aplikasi chat: pasang markup shell sekali, lalu inisialisasi
// settings, shell (sidebar + halaman pengaturan), dan chat (composer, stream,
// aksi UI engine, mode suara, dikte, riwayat sesi).
import { useEffect, useRef } from 'react';
import { SHELL_MARKUP } from './shellMarkup';
import { initSettings, playPreview, showTab } from '@/lib/settings/schema';
import { initShell } from '@/lib/app/shell';
import { initChat } from '@/lib/app/chat';

export default function ChatApp() {
  const root = useRef<HTMLDivElement>(null);
  const mounted = useRef(false);

  useEffect(() => {
    // Guard ganda: efek React bisa dijalankan dua kali di dev (StrictMode).
    if (!root.current || mounted.current) return;
    mounted.current = true;

    // Urutan penting: shell dulu (chat butuh openPage/closePage/setSidebar),
    // lalu chat (settings butuh hook demoUi dari chat).
    const shell = initShell(playPreview, tab => showTab(tab || 'tampilan'));
    const chat = initChat(shell);
    initSettings({ demoUi: chat.demoUi });

    return () => {
      // nothing to tear down yet
    };
  }, []);

  return <div ref={root} suppressHydrationWarning dangerouslySetInnerHTML={{ __html: SHELL_MARKUP }} />;
}
