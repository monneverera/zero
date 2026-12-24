'use client';

// Playground kaca cair penuh (mode A): layar WebGL2 dari liquid-glass.js.
// Tidak punya panel kontrol sendiri; semua kustomisasi (kedua mode sekaligus)
// ada di Pengaturan > Appearance, yang mengubah playground lewat attachPlayground.
import { useEffect, useRef } from 'react';
import { createLiquidUI } from '@/lib/liquid/liquid-glass';
import { attachPlayground } from '@/lib/liquid/liquid';

export default function LiquidPlayground() {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!host.current) return;
    const ui = createLiquidUI(host.current, {
      tabs: [
        { label: 'Beranda', icon: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z' },
        { label: 'Cari', icon: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4 4' },
        { label: 'Profil', icon: 'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 21c1-8 15-8 16 0' },
      ],
      onEvent: (type, detail) => { if (type === 'press' || type === 'menu') console.debug('liquid:', type, detail); },
    });
    // Tanpa WebGL2 createLiquidUI mengembalikan undefined: tidak ada yang bisa diatur.
    if (!ui) return;
    attachPlayground(ui);
    // Pane Appearance bisa tersembunyi saat playground dipasang: begitu terlihat,
    // kirim resize supaya modul bangun dan menggambar ulang.
    let seen = false;
    const io = new IntersectionObserver(entries => {
      if (entries.some(e => e.isIntersecting) && !seen) {
        seen = true;
        window.dispatchEvent(new Event('resize'));
      }
    });
    io.observe(host.current);
    return () => {
      io.disconnect();
      attachPlayground(null);
      ui.destroy();
    };
  }, []);

  return <div className="lg-pg"><div className="lg-pg-stage" ref={host} /></div>;
}
