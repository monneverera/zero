export type LoaderStyle2D =
  | 'dots' | 'pulse' | 'bars' | 'orbit' | 'arc' | 'blob' | 'shimmer' | 'drop' | 'lines' | 'grid';
/** tersedia setelah `import './token-loader-3d'` */
export type LoaderStyle3D =
  | 'cube' | 'orb' | 'knot' | 'gyro' | 'helix' | 'crystal' | 'wavegrid' | 'vortex' | 'donut';
export type LoaderStyle = LoaderStyle2D | LoaderStyle3D;
export type EasingName = 'smooth' | 'ease-in-out' | 'linear' | 'spring' | 'bounce' | 'gravity' | 'snap';
export type FontName = 'system' | 'serif' | 'mono' | 'rounded';

export interface LoaderOptions {
  style: LoaderStyle;
  /** px, ukuran dasar animasi */
  size: number;
  /** jumlah elemen (titik, batang, garis, ring, ukuran grid) */
  count: number;
  /** px, jarak antar elemen */
  gap: number;
  /** px, tebal garis / ring / batang */
  thickness: number;
  /** 0.05 - 0.98, panjang busur (style arc) */
  length: number;
  /** pengali amplitudo: tinggi lompat, radius, jangkauan, deformasi, tinggi jatuh */
  spread: number;
  /** ms per siklus */
  speed: number;
  easing: EasingName;
  /** 0 - 1, selisih fase antar elemen (pecahan siklus) */
  stagger: number;
  /** 0 - 1 */
  minOpacity: number;
  shape: 'round' | 'square' | 'pill';
  direction: 'normal' | 'reverse' | 'alternate';
  color: string;
  /** kosong = tanpa gradient */
  color2: string;
  glow: number;
  /** kosong = ikut color */
  glowColor: string;
  blur: number;
  label: string;
  labelPos: 'right' | 'left' | 'bottom' | 'top';
  labelSize: number;
  labelWeight: number;
  labelFont: FontName;
  labelColor: string;
  labelAnim: 'none' | 'shimmer' | 'dots' | 'pulse';
  card: boolean;
  cardBg: string;
  cardPadding: number;
  cardRadius: number;
  paused: boolean;
  /** hormati prefers-reduced-motion */
  reduceMotion: boolean;

  /* ---- khusus style 3D (token-loader-3d) ---- */
  shading: 'solid' | 'toon' | 'glass' | 'neon' | 'wire';
  /** overlay garis di atas permukaan */
  wireframe: boolean;
  wireOpacity: number;
  gradient: 'height' | 'normal' | 'none';
  specular: number;
  shininess: number;
  rim: number;
  /** kosong = diturunkan dari color2 */
  rimColor: string;
  ambient: number;
  diffuse: number;
  opacity: number;
  /** pengali kecepatan putar per sumbu (0 = mati) */
  rotX: number; rotY: number; rotZ: number;
  /** derajat */
  tiltX: number; tiltY: number;
  /** model condong mengikuti pointer */
  parallax: boolean;
  /** 0 - 0.6, denyut skala (memakai easing) */
  breathe: number;
  zoom: number;
  /** derajat */
  fov: number;
  /** azimut dan elevasi cahaya, derajat */
  light: number; lightElev: number;
  /** 0 - 1, bayangan lembut di bawah objek */
  shadow: number;
  /** 0 = otomatis (maks 2) */
  dpr: number;
  /** detail geometri */
  segments: number;
  /** 0 - 1, kebulatan sudut kubus */
  roundness: number;
  /** tebal tabung (knot, gyro, donut) */
  tube: number;
  knotP: number; knotQ: number;
  /** sisi flat (crystal) */
  faceted: boolean;
  /** jumlah partikel (vortex) */
  particles: number;
  /** 0 - 1.5, deformasi noise di vertex shader */
  wobble: number;
  wobbleFreq: number;
}

export interface Loader {
  readonly el: HTMLDivElement;
  readonly options: LoaderOptions;
  /** ubah sebagian opsi; DOM hanya dibangun ulang bila struktur berubah */
  update(partial?: Partial<LoaderOptions>): Loader;
  /** ganti style; warna, efek, label, dan kartu dipertahankan */
  setStyle(id: LoaderStyle, extra?: Partial<LoaderOptions>): Loader;
  /** ganti semua opsi sekaligus */
  set(config?: Partial<LoaderOptions>): Loader;
  pause(): Loader;
  resume(): Loader;
  show(): Loader;
  /** fade out; remove=true (default) melepas dari DOM */
  hide(remove?: boolean): Loader;
  destroy(): void;
  /** hanya opsi yang berbeda dari default style */
  toConfig(): Partial<LoaderOptions>;
}

export interface ControlMeta {
  key: keyof LoaderOptions;
  label: string;
  group: 'Bentuk' | 'Gerak' | 'Warna' | 'Efek' | 'Label' | 'Kartu';
  type: 'range' | 'select' | 'check' | 'color' | 'text';
  min?: number; max?: number; step?: number; unit?: string;
  options?: [string, string][];
  optional?: boolean;
  placeholder?: string;
}

export interface StyleMeta {
  name: string;
  desc: string;
  text?: boolean;
  /** true untuk style WebGL 3D */
  d3?: boolean;
  defaults: Partial<LoaderOptions>;
  use: (keyof LoaderOptions)[];
  ranges?: Record<string, { min?: number; max?: number }>;
  labels?: Record<string, string>;
}

export const EASINGS: Record<EasingName, string>;
export const FONTS: Record<FontName, string>;
export const DEFAULTS: LoaderOptions;
export const STYLES: Record<LoaderStyle, StyleMeta>;
export const CONTROLS: ControlMeta[];
export const PRESETS: Record<string, { name: string; config: Partial<LoaderOptions> }>;

export interface Instance {
  update?(opts: LoaderOptions, root: HTMLElement): void;
  start?(): void;
  stop?(): void;
  destroy?(): void;
}
/** Registry untuk add-on (dipakai token-loader-3d; bisa dipakai untuk style buatanmu sendiri). */
export function registerStyle(id: string, meta: StyleMeta, build: (opts: LoaderOptions, gfx: HTMLElement) => Instance | void): void;
export function registerControls(list: ControlMeta[]): void;
export function registerOptions(defaults: Record<string, unknown>, sanitize?: (o: LoaderOptions) => void): void;
export function registerKeep(keys: string[]): void;
export const KEEP: string[];

export function createLoader(target: Element | string | null, options?: Partial<LoaderOptions>): Loader;
export function resolve(partial?: Partial<LoaderOptions>): LoaderOptions;
export function toConfig(opts: Partial<LoaderOptions>): Partial<LoaderOptions>;
export function controlsFor(style: LoaderStyle): ControlMeta[];
export function styleIds(): LoaderStyle[];
