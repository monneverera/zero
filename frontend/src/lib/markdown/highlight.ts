/**
 * Syntax highlight (tokenizer regex per bahasa).
 *
 * Disalin dari chat-token-drop.html baris 1324-1383 tanpa perubahan logika.
 * Penyesuaian hanya tipe (TypeScript strict) dan `esc` yang diimpor dari mdUtil
 * (tidak didefinisikan ulang di sini).
 *
 * Catatan: regex tokenizer di-cache dan dipakai ulang (state `lastIndex`
 * di-reset tiap panggilan), jadi highlight() tidak boleh dipanggil bersamaan
 * (re-entrant) untuk bahasa yang sama - pemakaian di engine selalu berurutan.
 */

import { esc } from './helpers';

/* ---------- SYNTAX HIGHLIGHT ---------- */

/** Kata kunci bersama untuk JavaScript/TypeScript. */
export const KW_JS: string = 'async await break case catch class const continue debugger default delete do else export extends finally for from function if import in instanceof let new of return static super switch this throw try typeof var void while with yield null true false undefined NaN Infinity';

/** Konfigurasi tokenizer untuk satu bahasa. */
export type LangSpec = {
  kw: string;
  com: string;              // gaya komentar: 'c' (//, /* */), 'h' (#), 's' (--), 'html' (<!-- -->), '' (tanpa)
  typ?: boolean;            // sorot nama tipe/Kelas
  ci?: boolean;             // case-insensitive
  json?: boolean;
  css?: boolean;
  html?: boolean;
  yaml?: boolean;
};

/** Spesifikasi tokenizer per kunci bahasa (setelah alias). */
export const HL: Record<string, LangSpec> = {
  js:   { kw: KW_JS, com: 'c', typ: true },
  ts:   { kw: KW_JS + ' interface type enum implements namespace declare public private protected readonly as keyof abstract', com: 'c', typ: true },
  py:   { kw: 'and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield self print', com: 'h', typ: true },
  sh:   { kw: 'if then else elif fi for while do done case esac function in return export local echo cd ls cat grep sed awk git npm pip sudo', com: 'h' },
  c:    { kw: 'auto break case char const continue default do double else enum extern float for goto if inline int long register return short signed sizeof static struct switch typedef union unsigned void volatile while class public private protected namespace using template new delete this true false nullptr include define bool string fn let mut impl trait pub use mod match loop where self crate func package import go chan select defer map range var interface type final abstract extends implements throws try catch finally throw override val fun when object data null', com: 'c', typ: true },
  sql:  { kw: 'select from where insert into values update set delete create table alter drop index join left right inner outer on group by order having limit offset as and or not null is in like distinct union all primary key foreign references default unique count sum avg min max', com: 's', ci: true },
  json: { kw: 'true false null', com: '', json: true },
  css:  { kw: '', com: 'c', css: true },
  html: { kw: '', com: 'html', html: true },
  yaml: { kw: 'true false null yes no', com: 'h', yaml: true },
};

/** Alias nama bahasa (dari info string code fence) ke kunci HL. */
export const HL_ALIAS: Record<string, string> = { javascript: 'js', jsx: 'js', mjs: 'js', cjs: 'js', typescript: 'ts', tsx: 'ts', python: 'py', py3: 'py',
  bash: 'sh', shell: 'sh', zsh: 'sh', console: 'sh', jsonc: 'json', xml: 'html', svg: 'html', vue: 'html', scss: 'css', less: 'css',
  yml: 'yaml', cpp: 'c', 'c++': 'c', h: 'c', java: 'c', kotlin: 'c', kt: 'c', go: 'c', golang: 'c', rust: 'c', rs: 'c',
  swift: 'c', cs: 'c', csharp: 'c', php: 'c', dart: 'c', patch: 'diff' };

/** Hasil kompilasi tokenizer: regex gabungan dan kelas CSS per grup tangkapan. */
export type CompiledHighlight = { rx: RegExp; cls: string[] };

/** Cache hasil hlRegex() per kunci bahasa (internal, tidak diekspor). */
const hlCache: Record<string, CompiledHighlight | undefined> = {};

/**
 * Susun (dan cache) regex tokenizer untuk satu kunci bahasa.
 * `key` harus sudah ada di HL - highlight() yang memastikan itu.
 */
export function hlRegex(key: string): CompiledHighlight {
  const cached: CompiledHighlight | undefined = hlCache[key];
  if (cached) return cached;
  const s: LangSpec = HL[key]!;
  const parts: Array<[string, string]> = [];
  const add = (cls: string, rx: RegExp): void => { parts.push([cls, rx.source]); };
  if (s.com === 'c') add('tk-c', /\/\/[^\n]*|\/\*[\s\S]*?\*\//);
  else if (s.com === 'h') add('tk-c', /#[^\n]*/);
  else if (s.com === 's') add('tk-c', /--[^\n]*|\/\*[\s\S]*?\*\//);
  else if (s.com === 'html') add('tk-c', /<!--[\s\S]*?-->/);
  if (s.json) add('tk-p', /"(?:\\.|[^"\\\n])*"(?=\s*:)/);
  add('tk-s', /"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\[\s\S]|[^`\\])*`/);
  if (s.html) { add('tk-k', /<\/?[A-Za-z][\w:-]*|\/?>/); add('tk-f', /\b[A-Za-z_:][\w:.-]*(?==)/); }
  if (s.css) { add('tk-n', /#[\da-fA-F]{3,8}\b/); add('tk-p', /[A-Za-z-]+(?=\s*:)/); }
  if (s.yaml) add('tk-p', /[A-Za-z_][\w.-]*(?=:\s|:$)/);
  if (s.kw) add('tk-k', new RegExp('\\b(?:' + s.kw.trim().split(/\s+/).join('|') + ')\\b'));
  add('tk-n', /\b(?:0x[\da-fA-F]+|\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\b/);
  if (!s.json && !s.html && !s.css) add('tk-f', /\b[A-Za-z_$][\w$]*(?=\()/);
  if (s.typ) add('tk-t', /\b[A-Z][A-Za-z0-9_]*\b/);
  const rx: RegExp = new RegExp(parts.map((p: [string, string]): string => '(' + p[1] + ')').join('|'), 'g' + (s.ci ? 'i' : ''));
  const compiled: CompiledHighlight = { rx, cls: parts.map((p: [string, string]): string => p[0]) };
  hlCache[key] = compiled;
  return compiled;
}

/**
 * Highlight `code` sesuai `lang` dan kembalikan HTML yang sudah di-escape.
 * Bahasa tak dikenal dikembalikan sebagai teks ter-escape biasa.
 */
export function highlight(code: string, lang: string): string {
  const l: string = (lang || '').toLowerCase();
  const key: string = HL_ALIAS[l] || l;
  if (key === 'diff') {
    return code.split('\n').map((line: string): string => {
      const cls: string = line.startsWith('+') ? 'tk-add' : line.startsWith('-') ? 'tk-del' : line.startsWith('@@') ? 'tk-k' : '';
      return cls ? '<span class="' + cls + '">' + esc(line) + '</span>' : esc(line);
    }).join('\n');
  }
  if (!HL[key]) return esc(code);
  const { rx, cls }: CompiledHighlight = hlRegex(key); rx.lastIndex = 0;
  let out: string = '';
  let last: number = 0;
  let m: RegExpExecArray | null = null;
  while ((m = rx.exec(code)) !== null) {
    if (m[0] === '') { rx.lastIndex++; continue; }
    const match: RegExpExecArray = m;
    out += esc(code.slice(last, match.index));
    const groups: Array<string | undefined> = match;
    let g: number = 1; while (g < groups.length && groups[g] === undefined) g++;
    out += '<span class="' + cls[g - 1] + '">' + esc(match[0]) + '</span>';
    last = match.index + match[0].length;
  }
  return out + esc(code.slice(last));
}
