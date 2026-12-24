// Deklarasi tipe untuk liquid-glass.js (modul resmi, JS tanpa tipe).
// Opsi mengikuti `defaults` di modul: semuanya opsional.

export type GlassOptions = {
  blur?: number; tint?: number; hue?: number; sat?: number;
  ior?: number; thick?: number; bevel?: number; prof?: number; gap?: number;
  disp?: number; spec?: number; light?: number; shadow?: number;
  solid?: string; grow?: number;
  press?: boolean; mass?: number; stiff?: number; damp?: number; squish?: number;
  pull?: boolean; pullAmount?: number;
};

export type GlassHandle = {
  update: (next: GlassOptions) => void;
  destroy: () => void;
};

export const defaults: GlassOptions;

export function liquidGlass(options?: GlassOptions, selector?: string): GlassHandle | null;

/** Jadikan `knob` kaca selama `trigger` ditekan atau digeser. Mengembalikan fungsi pembersih. */
export function holdGlass(knob: HTMLElement, trigger?: HTMLElement): () => void;

/** Layar kaca penuh (WebGL2) dari modul resmi: playground UI lengkap. */
export function createLiquidUI(
  host: HTMLElement,
  options?: {
    tabs?: { label: string; icon: string }[];
    menu?: [string, string][];
    settings?: Record<string, unknown>;
    background?: string;
    testDrop?: boolean;
    onEvent?: (type: string, detail: unknown) => void;
  },
): {
  set: (next?: Record<string, unknown>) => void;
  background: (src?: string) => void;
  readonly settings: Record<string, number>;
  destroy: () => void;
} | undefined;
