/* =========================================================
   token-loader-3d.js  (add-on: style loader 3D beneran, WebGL mentah)

   Tanpa dependensi (tidak pakai three.js). Satu konteks WebGL dipakai bersama
   semua loader lalu hasilnya disalin ke canvas 2D masing-masing, jadi bisa
   menampilkan puluhan loader sekaligus tanpa kena batas konteks browser.

   Pakai (cukup di-import sekali, otomatis mendaftarkan style):
     import { createLoader } from './token-loader.js';
     import './token-loader-3d.js';
     createLoader(el, { style: 'knot', color: '#10a37f', color2: '#7aa2ff', shading: 'glass' });

   9 style: cube, orb, knot, gyro, helix, crystal, wavegrid, vortex, donut
   Bahan: solid, toon, glass, neon, wire (+ overlay wireframe), gradient, specular,
   rim light, arah cahaya, kamera (fov, zoom), rotasi per sumbu, tilt, parallax pointer,
   wobble (deformasi noise), breathe (denyut skala), bayangan, DPR.
   Jika WebGL tidak tersedia, otomatis jatuh ke spinner arc CSS.
   ========================================================= */
import { registerStyle, registerControls, registerOptions, registerKeep, PRESETS } from './token-loader.js';

const PI = Math.PI, TAU = PI * 2, rad = d => d * PI / 180;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const toNum = (v, d) => { v = +v; return Number.isFinite(v) ? v : d; };

/* ------------------------------------------------------------------
   Matematika (mat4 kolom-mayor)
   ------------------------------------------------------------------ */
const M = {
  ident: () => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
  mul(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
      let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k];
      o[c * 4 + r] = s;
    }
    return o;
  },
  persp(fov, asp, n, f) { const t = 1 / Math.tan(fov / 2); return new Float32Array([t / asp, 0, 0, 0, 0, t, 0, 0, 0, 0, (f + n) / (n - f), -1, 0, 0, 2 * f * n / (n - f), 0]); },
  trans(x, y, z) { const m = M.ident(); m[12] = x; m[13] = y; m[14] = z; return m; },
  scale(x, y, z) { const m = M.ident(); m[0] = x; m[5] = y; m[10] = z; return m; },
  rotX(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]); },
  rotY(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]); },
  rotZ(a) { const c = Math.cos(a), s = Math.sin(a); return new Float32Array([c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]); },
  chain(...ms) { return ms.reduce((a, b) => M.mul(a, b)); },
  /** inverse-transpose dari 3x3 kiri-atas (matriks normal) */
  normal(m) {
    const a00 = m[0], a10 = m[1], a20 = m[2], a01 = m[4], a11 = m[5], a21 = m[6], a02 = m[8], a12 = m[9], a22 = m[10];
    const c00 = a11 * a22 - a12 * a21, c01 = -(a10 * a22 - a12 * a20), c02 = a10 * a21 - a11 * a20;
    const c10 = -(a01 * a22 - a02 * a21), c11 = a00 * a22 - a02 * a20, c12 = -(a00 * a21 - a01 * a20);
    const c20 = a01 * a12 - a02 * a11, c21 = -(a00 * a12 - a02 * a10), c22 = a00 * a11 - a01 * a10;
    let det = a00 * c00 + a01 * c01 + a02 * c02; if (Math.abs(det) < 1e-9) det = 1;
    const i = 1 / det;
    return new Float32Array([c00 * i, c10 * i, c20 * i, c01 * i, c11 * i, c21 * i, c02 * i, c12 * i, c22 * i]);
  },
};
const norm3 = v => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

/* easing versi JS (untuk denyut skala dan gelombang) */
const EASE = {
  linear: x => x,
  smooth: x => x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2,
  'ease-in-out': x => -(Math.cos(PI * x) - 1) / 2,
  spring: x => { const c1 = 1.70158, c3 = c1 + 1; return 1 + c3 * Math.pow(x - 1, 3) + c1 * Math.pow(x - 1, 2); },
  bounce: x => { const n = 7.5625, d = 2.75; if (x < 1 / d) return n * x * x; if (x < 2 / d) return n * (x -= 1.5 / d) * x + .75; if (x < 2.5 / d) return n * (x -= 2.25 / d) * x + .9375; return n * (x -= 2.625 / d) * x + .984375; },
  gravity: x => x * x * x,
  snap: x => x === 0 ? 0 : x === 1 ? 1 : x < .5 ? Math.pow(2, 20 * x - 10) / 2 : (2 - Math.pow(2, -20 * x + 10)) / 2,
};

/* ------------------------------------------------------------------
   Geometri
   ------------------------------------------------------------------ */
function finish(pos, nrm, idx, lines) {
  // pastikan winding menghadap keluar (sekali, berdasarkan segitiga pertama yang valid)
  for (let t = 0; t + 2 < idx.length; t += 3) {
    const a = idx[t] * 3, b = idx[t + 1] * 3, c = idx[t + 2] * 3;
    const u = [pos[b] - pos[a], pos[b + 1] - pos[a + 1], pos[b + 2] - pos[a + 2]], v = [pos[c] - pos[a], pos[c + 1] - pos[a + 1], pos[c + 2] - pos[a + 2]];
    const n = cross(u, v);
    if (Math.hypot(n[0], n[1], n[2]) < 1e-10) continue;
    const d = n[0] * (nrm[a] + nrm[b] + nrm[c]) + n[1] * (nrm[a + 1] + nrm[b + 1] + nrm[c + 1]) + n[2] * (nrm[a + 2] + nrm[b + 2] + nrm[c + 2]);
    if (d < 0) for (let k = 0; k + 2 < idx.length; k += 3) { const tmp = idx[k + 1]; idx[k + 1] = idx[k + 2]; idx[k + 2] = tmp; }
    break;
  }
  let ymin = 1e9, ymax = -1e9;
  for (let i = 1; i < pos.length; i += 3) { if (pos[i] < ymin) ymin = pos[i]; if (pos[i] > ymax) ymax = pos[i]; }
  if (ymax - ymin < 1e-6) ymax = ymin + 1;
  return { pos, nrm, idx: new Uint16Array(idx), lines: new Uint16Array(lines), ymin, ymax };
}

function paramMesh(rows, cols, fn, sr = 1, sc = 1) {
  const vc = (rows + 1) * (cols + 1), pos = new Float32Array(vc * 3), nrm = new Float32Array(vc * 3);
  let k = 0;
  for (let i = 0; i <= rows; i++) for (let j = 0; j <= cols; j++) {
    const r = fn(i / rows, j / cols);
    pos[k] = r[0]; pos[k + 1] = r[1]; pos[k + 2] = r[2]; nrm[k] = r[3]; nrm[k + 1] = r[4]; nrm[k + 2] = r[5]; k += 3;
  }
  const id = (i, j) => i * (cols + 1) + j, idx = [], lines = [];
  for (let i = 0; i < rows; i++) for (let j = 0; j < cols; j++) {
    const a = id(i, j), b = id(i, j + 1), c = id(i + 1, j), d = id(i + 1, j + 1);
    idx.push(a, b, c, b, d, c);
  }
  for (let i = 0; i <= rows; i += sr) for (let j = 0; j < cols; j++) lines.push(id(i, j), id(i, j + 1));
  for (let j = 0; j <= cols; j += sc) for (let i = 0; i < rows; i++) lines.push(id(i, j), id(i + 1, j));
  return finish(pos, nrm, idx, lines);
}

function sphereGeo(seg) {
  const rows = seg, cols = seg * 2;
  return paramMesh(rows, cols, (u, v) => {
    const t = u * PI, p = v * TAU, x = Math.sin(t) * Math.cos(p), y = Math.cos(t), z = Math.sin(t) * Math.sin(p);
    return [x, y, z, x, y, z];
  }, Math.max(1, Math.round(rows / 8)), Math.max(1, Math.round(cols / 16)));
}

function torusGeo(tube, seg) {
  const r = tube, R = 1 - r, rows = Math.max(8, seg), cols = Math.max(16, seg * 2);
  return paramMesh(rows, cols, (u, v) => {
    const a = u * TAU, b = v * TAU, cx = R + r * Math.cos(a);
    return [cx * Math.cos(b), r * Math.sin(a), cx * Math.sin(b), Math.cos(a) * Math.cos(b), Math.sin(a), Math.cos(a) * Math.sin(b)];
  }, Math.max(1, Math.round(rows / 6)), Math.max(1, Math.round(cols / 24)));
}

function knotGeo(p, q, tube, seg) {
  const rows = clamp(seg * 4, 40, 240), cols = Math.max(6, Math.round(seg / 3)), rt = tube * 0.5;
  const C = v => { const u = v * p * TAU, qp = q / p * u, cs = Math.cos(qp); return [(2 + cs) * .5 * Math.cos(u), (2 + cs) * Math.sin(u) * .5, Math.sin(qp) * .5]; };
  const s = 1 / (1.5 + rt);
  return paramMesh(rows, cols, (u, v) => {
    const P1 = C(u), P2 = C(u + 1e-4);
    const T = [P2[0] - P1[0], P2[1] - P1[1], P2[2] - P1[2]], Nn = [P2[0] + P1[0], P2[1] + P1[1], P2[2] + P1[2]];
    const B = norm3(cross(T, Nn)), N = norm3(cross(B, T)), a = v * TAU;
    const cx = -Math.cos(a), cy = Math.sin(a);
    const nx = cx * N[0] + cy * B[0], ny = cx * N[1] + cy * B[1], nz = cx * N[2] + cy * B[2];
    return [(P1[0] + rt * nx) * s, (P1[1] + rt * ny) * s, (P1[2] + rt * nz) * s, nx, ny, nz];
  }, Math.max(1, Math.round(rows / 28)), 2);
}

function coords(seg, r) {
  if (r < 0.02) { const a = []; for (let k = 0; k <= seg; k++) a.push(-1 + 2 * k / seg); return { a, li: [0, seg] }; }
  const e = Math.max(2, Math.round(seg / 3)), m = Math.max(1, seg - 2 * e), a = [];
  for (let k = 0; k <= e; k++) a.push(-1 + r * k / e);
  for (let k = 1; k < m; k++) a.push(-1 + r + (2 - 2 * r) * k / m);
  for (let k = 0; k <= e; k++) a.push(1 - r + r * k / e);
  const n = a.length - 1; return { a, li: [0, e, n - e, n] };
}

function cubeGeo(seg, r) {
  const { a: cs, li } = coords(seg, r), n1 = cs.length, FACES = [
    [[1, 0, 0], [0, 1, 0], [0, 0, 1]], [[0, 1, 0], [0, 0, 1], [1, 0, 0]], [[0, 0, 1], [1, 0, 0], [0, 1, 0]],
    [[-1, 0, 0], [0, 0, 1], [0, 1, 0]], [[0, -1, 0], [1, 0, 0], [0, 0, 1]], [[0, 0, -1], [0, 1, 0], [1, 0, 0]]];
  const pos = new Float32Array(6 * n1 * n1 * 3), nrm = new Float32Array(pos.length), idx = [], lines = [];
  let k = 0, base = 0;
  for (const [n, t1, t2] of FACES) {
    for (let i = 0; i < n1; i++) for (let j = 0; j < n1; j++) {
      const p = [n[0] + cs[i] * t1[0] + cs[j] * t2[0], n[1] + cs[i] * t1[1] + cs[j] * t2[1], n[2] + cs[i] * t1[2] + cs[j] * t2[2]];
      let nn = n, q = p;
      if (r >= 0.02) {
        const lim = 1 - r, inner = p.map(c => clamp(c, -lim, lim)), d = [p[0] - inner[0], p[1] - inner[1], p[2] - inner[2]], l = Math.hypot(d[0], d[1], d[2]);
        if (l > 1e-6) { nn = [d[0] / l, d[1] / l, d[2] / l]; q = [inner[0] + nn[0] * r, inner[1] + nn[1] * r, inner[2] + nn[2] * r]; }
      }
      pos[k] = q[0]; pos[k + 1] = q[1]; pos[k + 2] = q[2]; nrm[k] = nn[0]; nrm[k + 1] = nn[1]; nrm[k + 2] = nn[2]; k += 3;
    }
    const id = (i, j) => base + i * n1 + j;
    for (let i = 0; i < n1 - 1; i++) for (let j = 0; j < n1 - 1; j++) {
      const a = id(i, j), b = id(i, j + 1), c = id(i + 1, j), d = id(i + 1, j + 1);
      idx.push(a, b, c, b, d, c);
    }
    for (const i of li) for (let j = 0; j < n1 - 1; j++) lines.push(id(i, j), id(i, j + 1));
    for (const j of li) for (let i = 0; i < n1 - 1; i++) lines.push(id(i, j), id(i + 1, j));
    base += n1 * n1;
  }
  return finish(pos, nrm, idx, lines);
}

function icoGeo(detail, faceted) {
  const t = (1 + Math.sqrt(5)) / 2;
  let V = [[-1, t, 0], [1, t, 0], [-1, -t, 0], [1, -t, 0], [0, -1, t], [0, 1, t], [0, -1, -t], [0, 1, -t], [t, 0, -1], [t, 0, 1], [-t, 0, -1], [-t, 0, 1]].map(norm3);
  let F = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
  for (let d = 0; d < detail; d++) {
    const cache = new Map(), mid = (a, b) => {
      const key = a < b ? a + '_' + b : b + '_' + a;
      if (!cache.has(key)) { const m = norm3([(V[a][0] + V[b][0]) / 2, (V[a][1] + V[b][1]) / 2, (V[a][2] + V[b][2]) / 2]); V.push(m); cache.set(key, V.length - 1); }
      return cache.get(key);
    };
    const NF = [];
    for (const [a, b, c] of F) { const ab = mid(a, b), bc = mid(b, c), ca = mid(c, a); NF.push([a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]); }
    F = NF;
  }
  const pos = new Float32Array(F.length * 9), nrm = new Float32Array(F.length * 9), idx = [], lines = [];
  F.forEach((f, i) => {
    const P = f.map(k => V[k]), fn = norm3(cross([P[1][0] - P[0][0], P[1][1] - P[0][1], P[1][2] - P[0][2]], [P[2][0] - P[0][0], P[2][1] - P[0][1], P[2][2] - P[0][2]]));
    P.forEach((p, j) => {
      const o = i * 9 + j * 3, n = faceted ? fn : p;
      pos[o] = p[0]; pos[o + 1] = p[1]; pos[o + 2] = p[2]; nrm[o] = n[0]; nrm[o + 1] = n[1]; nrm[o + 2] = n[2];
    });
    const b = i * 3; idx.push(b, b + 1, b + 2); lines.push(b, b + 1, b + 1, b + 2, b + 2, b);
  });
  return finish(pos, nrm, idx, lines);
}

function vortexPoints(n) {
  let s = 1337; const rnd = () => { s |= 0; s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const a = new Float32Array(n * 4);
  for (let i = 0; i < n; i++) { a[i * 4] = rnd() * TAU; a[i * 4 + 1] = .72 + rnd() * .28; a[i * 4 + 2] = Math.pow(rnd(), .8); a[i * 4 + 3] = rnd(); }
  return a;
}

/* ------------------------------------------------------------------
   Shader
   ------------------------------------------------------------------ */
const VS_MESH = `
attribute vec3 aPos; attribute vec3 aNrm;
uniform mat4 uMVP, uModel; uniform mat3 uNM;
uniform float uT, uWob, uWobF, uInfl;
varying vec3 vN, vW, vP;
void main(){
  vec3 p = aPos, n = aNrm;
  if (uWob > 0.0) {
    vec3 q = p * uWobF; float s = (q.x + q.y + q.z) * 0.7 + uT * 0.6;
    float d = sin(q.x + uT * 1.1) + sin(q.y * 1.3 - uT * 0.9) + sin(q.z * 0.9 + uT * 1.3) + sin(s);
    vec3 g = vec3(cos(q.x + uT * 1.1) + 0.7 * cos(s), 1.3 * cos(q.y * 1.3 - uT * 0.9) + 0.7 * cos(s), 0.9 * cos(q.z * 0.9 + uT * 1.3) + 0.7 * cos(s)) * uWobF;
    float a = uWob * 0.07;
    p += n * d * a;
    n = normalize(n - a * (g - dot(g, n) * n));
  }
  p += n * uInfl;
  vP = p; vN = normalize(uNM * n);
  vec4 w = uModel * vec4(p, 1.0); vW = w.xyz;
  gl_Position = uMVP * vec4(p, 1.0);
}`;
const FS_MESH = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec3 vN, vW, vP;
uniform vec3 uCA, uCB, uCam, uLight, uRimC;
uniform float uGradMode, uGMin, uGMax, uAmb, uDif, uSpec, uShine, uRim, uAlpha, uMode;
void main(){
  vec3 N = normalize(vN), V = normalize(uCam - vW), L = normalize(uLight);
  float g = 0.0;
  if (uGradMode > 1.5) g = clamp(N.y * 0.5 + 0.5, 0.0, 1.0);
  else if (uGradMode > 0.5) g = clamp((vP.y - uGMin) / (uGMax - uGMin), 0.0, 1.0);
  vec3 base = mix(uCA, uCB, g);
  float ndl = max(dot(N, L), 0.0);
  float fres = pow(1.0 - max(dot(N, V), 0.0), 2.5);
  vec3 H = normalize(L + V);
  float sp = pow(max(dot(N, H), 0.0), uShine) * uSpec;
  vec3 col; float a = uAlpha;
  if (uMode < 0.5) {
    col = base * (uAmb + uDif * ndl) + vec3(sp) + uRimC * fres * uRim;
  } else if (uMode < 1.5) {
    float d = floor(ndl * 3.0 + 0.5) / 3.0;
    col = base * (uAmb + uDif * d) + vec3(step(0.6, sp / max(uSpec, 0.001)) * uSpec) + uRimC * step(0.55, fres) * uRim * 0.8;
  } else if (uMode < 2.5) {
    col = base * (uAmb * 0.6 + ndl * 0.45) + uRimC * fres * uRim * 1.3 + vec3(sp);
    a = uAlpha * clamp(0.16 + fres * 1.5 + sp * 0.8, 0.0, 1.0);
  } else if (uMode < 3.5) {
    col = base * (0.6 + 0.4 * ndl) + uRimC * fres * uRim * 1.6 + vec3(sp * 0.5);
  } else {
    col = base * 1.1;
  }
  gl_FragColor = vec4(col * a, a);
}`;
const VS_PTS = `
attribute vec4 aS;
uniform mat4 uMVP; uniform float uT, uSize, uDpr, uDist, uH, uR;
varying float vA, vG;
void main(){
  float h = aS.z, r = (0.12 + 0.88 * h) * aS.y * uR;
  r *= 1.0 + 0.06 * sin(uT * 2.0 + aS.w * 6.2831);
  float ang = aS.x + uT * (1.7 - 1.2 * h) * (0.6 + aS.w * 0.4);
  vec3 p = vec3(cos(ang) * r, (h - 0.5) * 2.0 * uH, sin(ang) * r);
  gl_Position = uMVP * vec4(p, 1.0);
  gl_PointSize = max(1.0, uSize * uDpr * (0.6 + aS.w * 0.9) * uDist / gl_Position.w);
  vG = h; vA = 0.35 + 0.65 * aS.w;
}`;
const FS_PTS = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying float vA, vG; uniform vec3 uCA, uCB; uniform float uAlpha;
void main(){
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  float a = smoothstep(0.5, 0.1, d) * vA * uAlpha;
  gl_FragColor = vec4(mix(uCA, uCB, vG) * a, a);
}`;

/* ------------------------------------------------------------------
   Konteks WebGL bersama
   ------------------------------------------------------------------ */
let GL;            // undefined = belum dicoba, false = tidak tersedia, object = siap

function compile(gl, vs, fs, attrs, unis) {
  const mk = (t, src) => { const s = gl.createShader(t); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) { console.warn('[token-loader-3d]', gl.getShaderInfoLog(s)); return null; } return s; };
  const v = mk(gl.VERTEX_SHADER, vs), f = mk(gl.FRAGMENT_SHADER, fs);
  if (!v || !f) return null;
  const p = gl.createProgram(); gl.attachShader(p, v); gl.attachShader(p, f); gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) { console.warn('[token-loader-3d]', gl.getProgramInfoLog(p)); return null; }
  const a = {}, u = {};
  attrs.forEach(n => { a[n] = gl.getAttribLocation(p, n); });
  unis.forEach(n => { u[n] = gl.getUniformLocation(p, n); });
  return { p, a, u };
}

function gl3d() {
  if (GL !== undefined) return GL;
  try {
    const canvas = document.createElement('canvas'); canvas.width = canvas.height = 128;
    const gl = canvas.getContext('webgl', { alpha: true, antialias: true, premultipliedAlpha: true, preserveDrawingBuffer: false, powerPreference: 'low-power' });
    if (!gl) return (GL = false);
    const mesh = compile(gl, VS_MESH, FS_MESH, ['aPos', 'aNrm'],
      ['uMVP', 'uModel', 'uNM', 'uT', 'uWob', 'uWobF', 'uInfl', 'uCA', 'uCB', 'uCam', 'uLight', 'uRimC', 'uGradMode', 'uGMin', 'uGMax', 'uAmb', 'uDif', 'uSpec', 'uShine', 'uRim', 'uAlpha', 'uMode']);
    const pts = compile(gl, VS_PTS, FS_PTS, ['aS'], ['uMVP', 'uT', 'uSize', 'uDpr', 'uDist', 'uH', 'uR', 'uCA', 'uCB', 'uAlpha']);
    if (!mesh || !pts) return (GL = false);
    const G = { gl, canvas, mesh, pts, meshes: new Map(), w: 128, h: 128 };
    canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); if (GL === G) GL = undefined; });
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);
    return (GL = G);
  } catch (e) { return (GL = false); }
}

function fit(G, w, h) {
  if (G.canvas.width < w || G.canvas.height < h) {
    G.canvas.width = Math.max(G.canvas.width, w); G.canvas.height = Math.max(G.canvas.height, h);
  }
}

function getMesh(G, key, make, points) {
  let m = G.meshes.get(key);
  if (m) { G.meshes.delete(key); G.meshes.set(key, m); return m; }
  const gl = G.gl, buf = (type, data) => { const b = gl.createBuffer(); gl.bindBuffer(type, b); gl.bufferData(type, data, gl.STATIC_DRAW); return b; };
  const g = make();
  if (points) m = { points: true, bp: buf(gl.ARRAY_BUFFER, g), n: g.length / 4 };
  else m = { bp: buf(gl.ARRAY_BUFFER, g.pos), bn: buf(gl.ARRAY_BUFFER, g.nrm), bi: buf(gl.ELEMENT_ARRAY_BUFFER, g.idx), bl: buf(gl.ELEMENT_ARRAY_BUFFER, g.lines), ni: g.idx.length, nl: g.lines.length, ymin: g.ymin, ymax: g.ymax };
  G.meshes.set(key, m);
  if (G.meshes.size > 48) {                      // buang yang paling lama tidak dipakai
    const [k0, m0] = G.meshes.entries().next().value;
    ['bp', 'bn', 'bi', 'bl'].forEach(b => m0[b] && gl.deleteBuffer(m0[b]));
    G.meshes.delete(k0);
  }
  return m;
}

/* warna CSS apa pun -> [r,g,b] 0..1 */
const colCache = new Map(); let cc;
function rgb(c, fb = [0.06, 0.64, 0.5]) {
  if (!c) return fb;
  let v = colCache.get(c); if (v) return v;
  try {
    cc = cc || document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    cc.canvas.width = cc.canvas.height = 1; cc.clearRect(0, 0, 1, 1);
    cc.fillStyle = '#000'; cc.fillStyle = c; cc.fillRect(0, 0, 1, 1);
    const d = cc.getImageData(0, 0, 1, 1).data; v = [d[0] / 255, d[1] / 255, d[2] / 255];
  } catch (e) { v = fb; }
  colCache.set(c, v); return v;
}

/* ------------------------------------------------------------------
   Render satu loader
   ------------------------------------------------------------------ */
const MODE = { solid: 0, toon: 1, glass: 2, neon: 3, wire: 0 };
const GRAD = { none: 0, height: 1, normal: 2 };

function renderIt(it) {
  const G = gl3d(); if (!G) return;
  const o = it.o, gl = G.gl, W = it.pw, H = it.ph;
  fit(G, W, H);
  gl.viewport(0, 0, W, H); gl.enable(gl.SCISSOR_TEST); gl.scissor(0, 0, W, H);
  gl.clearColor(0, 0, 0, 0); gl.clearDepth(1); gl.depthMask(true);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

  const fov = rad(o.fov), dist = 1 / (Math.tan(fov / 2) * 0.72);
  const az = rad(o.light), el = rad(o.lightElev);
  const ca = rgb(o.color), cb = o.color2 ? rgb(o.color2) : ca;
  const phase = it.clock / (o.speed / 1000);
  const S = {
    G, gl, o, it, phase,
    vp: M.mul(M.persp(fov, 1, 0.1, 30), M.trans(0, 0, -dist)),
    cam: [0, 0, dist], dist,
    light: [Math.cos(el) * Math.sin(az), Math.sin(el), Math.cos(el) * Math.cos(az)],
    ca, cb, rimc: o.rimColor ? rgb(o.rimColor) : [Math.min(1, cb[0] * 0.5 + 0.5), Math.min(1, cb[1] * 0.5 + 0.5), Math.min(1, cb[2] * 0.5 + 0.5)],
    gmode: GRAD[o.gradient] ?? 1,
    ang() { return o.direction === 'alternate' ? Math.sin(phase * PI) * PI : phase * TAU * (o.direction === 'reverse' ? -1 : 1); },
    br(off = 0) { const p = (((phase + off) % 1) + 1) % 1, tri = 1 - Math.abs(2 * p - 1); return 1 + o.breathe * (2 * (EASE[o.easing] || EASE.smooth)(tri) - 1); },
    base() { return M.mul(M.rotX(rad(o.tiltX) + it.py * 0.45), M.rotY(rad(o.tiltY) + it.px * 0.6)); },
    spin(a) { return M.chain(S.base(), M.rotY(a * o.rotY), M.rotX(a * o.rotX), M.rotZ(a * o.rotZ)); },
    get(key, make, points) { return getMesh(G, key, make, points); },
    mesh(m, model, ex = {}) { drawMesh(S, m, model, ex); },
  };
  ST[it.def.id](it, S);

  const ctx = it.ctx;
  ctx.clearRect(0, 0, W, H);
  ctx.drawImage(G.canvas, 0, G.canvas.height - H, W, H, 0, 0, W, H);
}

function drawMesh(S, m, model, ex) {
  const { G, gl, o, it } = S, P = G.mesh, U = P.u;
  gl.useProgram(P.p);
  gl.bindBuffer(gl.ARRAY_BUFFER, m.bp); gl.enableVertexAttribArray(P.a.aPos); gl.vertexAttribPointer(P.a.aPos, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, m.bn); gl.enableVertexAttribArray(P.a.aNrm); gl.vertexAttribPointer(P.a.aNrm, 3, gl.FLOAT, false, 0, 0);
  gl.uniformMatrix4fv(U.uMVP, false, M.mul(S.vp, model)); gl.uniformMatrix4fv(U.uModel, false, model); gl.uniformMatrix3fv(U.uNM, false, M.normal(model));
  const a = ex.tint || S.ca, b = ex.tint || S.cb;
  gl.uniform3fv(U.uCA, a); gl.uniform3fv(U.uCB, b); gl.uniform3fv(U.uCam, S.cam); gl.uniform3fv(U.uLight, S.light); gl.uniform3fv(U.uRimC, S.rimc);
  gl.uniform1f(U.uGradMode, ex.tint ? 0 : S.gmode); gl.uniform1f(U.uGMin, m.ymin); gl.uniform1f(U.uGMax, m.ymax);
  gl.uniform1f(U.uAmb, o.ambient); gl.uniform1f(U.uDif, o.diffuse); gl.uniform1f(U.uSpec, o.specular); gl.uniform1f(U.uShine, o.shininess); gl.uniform1f(U.uRim, o.rim);
  gl.uniform1f(U.uT, S.phase * TAU); gl.uniform1f(U.uWob, ex.noWobble ? 0 : o.wobble); gl.uniform1f(U.uWobF, o.wobbleFreq);
  const mode = ex.mode != null ? ex.mode : MODE[o.shading];
  if (o.shading !== 'wire' || ex.mode != null) {
    gl.uniform1f(U.uInfl, 0); gl.uniform1f(U.uMode, mode); gl.uniform1f(U.uAlpha, o.opacity * (ex.alpha != null ? ex.alpha : 1));
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.bi);
    if (mode === 2) {                           // kaca: gambar sisi belakang lalu depan, tanpa tulis depth
      gl.enable(gl.CULL_FACE); gl.depthMask(false);
      gl.cullFace(gl.FRONT); gl.drawElements(gl.TRIANGLES, m.ni, gl.UNSIGNED_SHORT, 0);
      gl.cullFace(gl.BACK); gl.drawElements(gl.TRIANGLES, m.ni, gl.UNSIGNED_SHORT, 0);
      gl.disable(gl.CULL_FACE); gl.depthMask(true);
    } else gl.drawElements(gl.TRIANGLES, m.ni, gl.UNSIGNED_SHORT, 0);
  }
  if ((o.shading === 'wire' || o.wireframe) && ex.mode == null) {
    gl.uniform1f(U.uMode, 4); gl.uniform1f(U.uAlpha, o.wireOpacity * o.opacity); gl.uniform1f(U.uInfl, 0.004);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.bl); gl.drawElements(gl.LINES, m.nl, gl.UNSIGNED_SHORT, 0);
  }
}

/* ------------------------------------------------------------------
   Adegan tiap style
   ------------------------------------------------------------------ */
const ST = {
  cube(it, S) {
    const o = it.o, k = 0.56 * o.zoom * S.br();
    const m = S.get(`cube:${o.segments}:${o.roundness.toFixed(2)}`, () => cubeGeo(o.segments, o.roundness));
    S.mesh(m, M.mul(S.spin(S.ang()), M.scale(k, k, k)));
  },
  orb(it, S) {
    const o = it.o, k = 0.8 * o.zoom * S.br();
    const m = S.get(`sph:${o.segments}`, () => sphereGeo(o.segments));
    S.mesh(m, M.mul(S.spin(S.ang()), M.scale(k, k, k)));
  },
  knot(it, S) {
    const o = it.o, k = 0.9 * o.zoom * S.br();
    const m = S.get(`knot:${o.knotP}:${o.knotQ}:${o.tube.toFixed(2)}:${o.segments}`, () => knotGeo(o.knotP, o.knotQ, o.tube, o.segments));
    S.mesh(m, M.mul(S.spin(S.ang()), M.scale(k, k, k)));
  },
  donut(it, S) {
    const o = it.o, k = 0.88 * o.zoom * S.br();
    const m = S.get(`tor:${o.tube.toFixed(2)}:${o.segments}`, () => torusGeo(o.tube, o.segments));
    S.mesh(m, M.mul(S.spin(S.ang()), M.scale(k, k, k)));
  },
  gyro(it, S) {
    const o = it.o, a = S.ang(), n = o.count, b = S.br();
    const m = S.get(`tor:${o.tube.toFixed(2)}:${o.segments}`, () => torusGeo(o.tube, o.segments));
    const mult = [o.rotX, o.rotY, o.rotZ], base = S.base();
    for (let i = 0; i < n; i++) {
      const ax = i % 3, ai = a * (1 + i * 0.35) * (i % 2 ? -1 : 1) * mult[ax], k = (1 - i * 0.17) * 0.92 * o.zoom * b;
      const R = ax === 0 ? M.rotX(ai) : ax === 1 ? M.rotY(ai) : M.rotZ(ai);
      S.mesh(m, M.chain(base, M.rotY(i * PI / 4), R, M.scale(k, k, k)));
    }
    const core = S.get('sph:14', () => sphereGeo(14)), kc = 0.17 * o.zoom * (1 + 0.25 * Math.sin(S.phase * TAU));
    S.mesh(core, M.mul(base, M.scale(kc, kc, kc)), { mode: 3, noWobble: true });
  },
  helix(it, S) {
    const o = it.o, a = S.ang(), n = o.count, b = S.br();
    const bead = S.get(`sph:${Math.max(8, Math.round(o.segments / 2))}`, () => sphereGeo(Math.max(8, Math.round(o.segments / 2)))), rung = S.get('cube:6:1.00', () => cubeGeo(6, 1));
    const R = 0.52 * o.spread, Hh = 0.92, rb = (0.05 + o.thickness * 0.012) * o.zoom * b, rr = rb * 0.34, turns = 1.6;
    const g = M.mul(S.base(), M.rotY(a * o.rotY));
    for (let i = 0; i < n; i++) {
      const t = n < 2 ? .5 : i / (n - 1), y = (t - .5) * 2 * Hh * o.zoom, th = t * turns * TAU;
      const c = [S.ca[0] + (S.cb[0] - S.ca[0]) * t, S.ca[1] + (S.cb[1] - S.ca[1]) * t, S.ca[2] + (S.cb[2] - S.ca[2]) * t];
      for (const s of [0, PI]) {
        const x = Math.cos(th + s) * R * o.zoom, z = Math.sin(th + s) * R * o.zoom;
        S.mesh(bead, M.chain(g, M.trans(x, y, z), M.scale(rb, rb, rb)), { tint: c, noWobble: true });
      }
      S.mesh(rung, M.chain(g, M.trans(0, y, 0), M.rotY(-th), M.scale(R * o.zoom, rr, rr)), { tint: c, noWobble: true, alpha: 0.75 });
    }
  },
  crystal(it, S) {
    const o = it.o, a = S.ang(), b = S.br(), detail = clamp(o.segments - 1, 0, 3), k = 0.86 * o.zoom * b;
    const m = S.get(`ico:${detail}:${o.faceted}`, () => icoGeo(detail, o.faceted)), core = S.get('ico:0:true', () => icoGeo(0, true));
    S.mesh(m, M.mul(S.spin(a), M.scale(k, k, k)));
    const kc = 0.3 * o.zoom * (1 + 0.12 * Math.sin(S.phase * TAU * 2));
    S.mesh(core, M.chain(S.base(), M.rotY(-a * 1.6), M.rotX(a * 0.9), M.scale(kc, kc, kc)), { mode: 3, tint: S.cb, noWobble: true });
  },
  wavegrid(it, S) {
    const o = it.o, n = clamp(o.count, 2, 9), a = S.ang(), cs = 0.8 / n, step = 2 / n, ease = EASE[o.easing] || EASE.smooth;
    const m = S.get(`cube:4:${o.roundness.toFixed(2)}`, () => cubeGeo(4, o.roundness)), g = M.mul(S.base(), M.rotY(a * o.rotY));
    for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) {
      const x = (i - (n - 1) / 2) * step, z = (j - (n - 1) / 2) * step, d = Math.hypot(i - (n - 1) / 2, j - (n - 1) / 2) / n;
      const p = (((S.phase - d * o.stagger * 3.2) % 1) + 1) % 1, h = ease(1 - Math.abs(2 * p - 1));
      const hh = cs * (0.35 + 2.6 * Math.max(0, h) * o.spread), ys = -0.45 * o.zoom + hh * o.zoom;
      const t = clamp(h, 0, 1), c = [S.ca[0] + (S.cb[0] - S.ca[0]) * t, S.ca[1] + (S.cb[1] - S.ca[1]) * t, S.ca[2] + (S.cb[2] - S.ca[2]) * t];
      S.mesh(m, M.chain(g, M.trans(x * o.zoom, ys, z * o.zoom), M.scale(cs * o.zoom, hh * o.zoom, cs * o.zoom)), { tint: c, noWobble: true });
    }
  },
  vortex(it, S) {
    const { G, gl, o } = S, P = G.pts, U = P.u, n = o.particles;
    const m = S.get(`pts:${n}`, () => vortexPoints(n), true), a = S.ang();
    gl.useProgram(P.p); gl.bindBuffer(gl.ARRAY_BUFFER, m.bp);
    gl.enableVertexAttribArray(P.a.aS); gl.vertexAttribPointer(P.a.aS, 4, gl.FLOAT, false, 0, 0);
    const k = o.zoom * S.br(), model = M.chain(S.base(), M.rotY(a * o.rotY), M.scale(k, k, k));
    gl.uniformMatrix4fv(U.uMVP, false, M.mul(S.vp, model));
    gl.uniform1f(U.uT, S.phase * TAU * 0.5); gl.uniform1f(U.uSize, o.thickness); gl.uniform1f(U.uDpr, it.dpr); gl.uniform1f(U.uDist, S.dist);
    gl.uniform1f(U.uH, 0.85); gl.uniform1f(U.uR, 0.95 * o.spread); gl.uniform3fv(U.uCA, S.ca); gl.uniform3fv(U.uCB, S.cb); gl.uniform1f(U.uAlpha, o.opacity);
    gl.depthMask(false); gl.drawArrays(gl.POINTS, 0, m.n); gl.depthMask(true);
  },
};

/* ------------------------------------------------------------------
   Loop bersama, pointer, instance
   ------------------------------------------------------------------ */
const active = new Set(); let raf = 0, last = 0;
const PTR = { x: 0, y: 0 }; let ptrOn = false;
function ensurePtr() {
  if (ptrOn || typeof addEventListener === 'undefined') return; ptrOn = true;
  addEventListener('pointermove', e => { PTR.x = clamp(e.clientX / innerWidth * 2 - 1, -1, 1); PTR.y = clamp(e.clientY / innerHeight * 2 - 1, -1, 1); }, { passive: true });
}

function loop(ts) {
  raf = 0;
  const dt = Math.min(0.1, (ts - last) / 1000 || 0.016); last = ts;
  for (const it of active) {
    if (!it.canvas.isConnected) { if (++it.away > 240) active.delete(it); continue; }
    it.away = 0;
    if (!it.visible) continue;
    if (it.o.parallax) { it.px += (PTR.x - it.px) * 0.08; it.py += (PTR.y - it.py) * 0.08; } else { it.px *= 0.9; it.py *= 0.9; }
    const moving = !it.o.paused && !it.freeze;
    if (moving) it.clock += dt; else if (!it.dirty) continue;
    it.dirty = false;
    try { renderIt(it); } catch (e) { console.warn('[token-loader-3d]', e); active.delete(it); }
  }
  if (active.size) raf = requestAnimationFrame(loop);
}
function wake() { if (!raf && active.size && typeof requestAnimationFrame !== 'undefined') { last = performance.now(); raf = requestAnimationFrame(loop); } }

let cssDone = false;
function injectCss3d() {
  if (cssDone || typeof document === 'undefined') return; cssDone = true;
  if (document.getElementById('tl-3d-css')) return;
  const s = document.createElement('style'); s.id = 'tl-3d-css';
  s.textContent = `.tl-3d{position:relative;display:block;width:var(--tl-size);height:var(--tl-size)}
.tl-cv{position:absolute;inset:0;width:100%;height:100%;display:block}
.tl-shadow{position:absolute;left:14%;right:14%;bottom:-3%;height:11%;border-radius:50%;background:radial-gradient(closest-side,rgba(0,0,0,var(--tl-sh,0)),transparent);filter:blur(3px);pointer-events:none}
.tl-3dfb{position:relative;width:var(--tl-size);height:var(--tl-size)}`;
  document.head.appendChild(s);
}

function make3D(def) {
  return function build(o, gfx) {
    injectCss3d();
    if (!gl3d()) {                               // tanpa WebGL: spinner arc CSS
      gfx.classList.add('tl-3dfb');
      const a = document.createElement('span'); a.className = 'tl-trk';
      const b = document.createElement('span'); b.className = 'tl-a tl-arcr';
      gfx.append(a, b); return null;
    }
    gfx.classList.add('tl-3d');
    const shadow = document.createElement('span'); shadow.className = 'tl-shadow';
    const canvas = document.createElement('canvas'); canvas.className = 'tl-cv';
    gfx.append(shadow, canvas);
    const it = { o, def, canvas, ctx: canvas.getContext('2d'), clock: Math.random() * 0.5, px: 0, py: 0, visible: true, dirty: true, away: 0, pw: 0, ph: 0, dpr: 1, freeze: false };
    let io = null;
    if (typeof IntersectionObserver !== 'undefined') {
      io = new IntersectionObserver(es => { it.visible = es[es.length - 1].isIntersecting; it.dirty = true; });
      io.observe(canvas);
    }
    const api = {
      update(opts, root) {
        it.o = opts;
        const dpr = opts.dpr > 0 ? opts.dpr : Math.min(window.devicePixelRatio || 1, 2), px = Math.max(8, Math.round(opts.size * dpr));
        if (px !== it.pw || dpr !== it.dpr) { it.dpr = dpr; it.pw = it.ph = px; canvas.width = canvas.height = px; }
        gfx.style.setProperty('--tl-sh', String(opts.shadow * 0.45));
        it.freeze = !!(root && root.classList.contains('tl-rm'));
        if (opts.parallax) ensurePtr();
        it.dirty = true; api.start();
      },
      start() { active.add(it); wake(); },
      stop() { active.delete(it); },
      destroy() { active.delete(it); if (io) io.disconnect(); },
    };
    return api;
  };
}

/* ------------------------------------------------------------------
   Opsi, kontrol, dan registrasi style
   ------------------------------------------------------------------ */
const D3 = {
  shading: 'solid', wireframe: false, wireOpacity: 0.6, gradient: 'height',
  specular: 0.6, shininess: 40, rim: 0.6, rimColor: '', ambient: 0.35, diffuse: 0.85, opacity: 1,
  rotX: 0.5, rotY: 1, rotZ: 0, tiltX: 15, tiltY: 0, parallax: false, breathe: 0.06,
  zoom: 1, fov: 38, light: 45, lightElev: 35, shadow: 0, dpr: 0,
  segments: 24, roundness: 0.3, tube: 0.3, knotP: 2, knotQ: 3, faceted: true, particles: 900,
  wobble: 0, wobbleFreq: 1.6,
};
registerOptions(D3, o => {
  if (!['solid', 'toon', 'glass', 'neon', 'wire'].includes(o.shading)) o.shading = 'solid';
  if (!['height', 'normal', 'none'].includes(o.gradient)) o.gradient = 'height';
  const cl = (k, a, b, d) => { o[k] = clamp(toNum(o[k], d), a, b); };
  cl('wireOpacity', 0, 1, 0.6); cl('specular', 0, 3, 0.6); cl('shininess', 1, 256, 40); cl('rim', 0, 3, 0.6); cl('ambient', 0, 1.5, 0.35); cl('diffuse', 0, 2, 0.85);
  cl('opacity', 0.05, 1, 1); cl('rotX', -6, 6, 0); cl('rotY', -6, 6, 1); cl('rotZ', -6, 6, 0); cl('tiltX', -180, 180, 0); cl('tiltY', -180, 180, 0);
  cl('breathe', 0, 0.6, 0.06); cl('zoom', 0.3, 2, 1); cl('fov', 10, 100, 38); cl('light', -720, 720, 45); cl('lightElev', -80, 89, 35); cl('shadow', 0, 1, 0); cl('dpr', 0, 4, 0);
  o.segments = Math.round(clamp(toNum(o.segments, 24), 3, 64)); cl('roundness', 0, 1, 0.3); cl('tube', 0.03, 0.6, 0.3);
  o.knotP = Math.round(clamp(toNum(o.knotP, 2), 1, 9)); o.knotQ = Math.round(clamp(toNum(o.knotQ, 3), 1, 9));
  o.particles = Math.round(clamp(toNum(o.particles, 900), 50, 6000)); cl('wobble', 0, 1.5, 0); cl('wobbleFreq', 0.2, 8, 1.6);
  o.wireframe = !!o.wireframe; o.parallax = !!o.parallax; o.faceted = !!o.faceted;
  if (o.rimColor && typeof o.rimColor !== 'string') o.rimColor = '';
});
registerKeep(['light', 'lightElev', 'parallax']);

const num = (key, label, group, min, max, step, unit) => ({ key, label, group, type: 'range', min, max, step, unit });
registerControls([
  { key: 'shading', label: 'Bahan', group: 'Bahan 3D', type: 'select', options: [['solid', 'Solid'], ['toon', 'Toon'], ['glass', 'Kaca'], ['neon', 'Neon'], ['wire', 'Kawat (wireframe)']] },
  { key: 'wireframe', label: 'Overlay wireframe', group: 'Bahan 3D', type: 'check' },
  num('wireOpacity', 'Opasitas wireframe', 'Bahan 3D', 0.05, 1, 0.05),
  { key: 'gradient', label: 'Arah gradient', group: 'Bahan 3D', type: 'select', options: [['height', 'Tinggi'], ['normal', 'Permukaan'], ['none', 'Tanpa']] },
  num('specular', 'Kilap (specular)', 'Bahan 3D', 0, 2, 0.05), num('shininess', 'Ketajaman kilap', 'Bahan 3D', 4, 128, 1),
  num('rim', 'Rim light', 'Bahan 3D', 0, 2, 0.05), { key: 'rimColor', label: 'Warna rim', group: 'Bahan 3D', type: 'color', optional: true },
  num('ambient', 'Cahaya ambient', 'Bahan 3D', 0, 1, 0.05), num('diffuse', 'Cahaya diffuse', 'Bahan 3D', 0, 1.5, 0.05), num('opacity', 'Opasitas objek', 'Bahan 3D', 0.1, 1, 0.05),

  num('rotX', 'Putar sumbu X', 'Rotasi 3D', -3, 3, 0.1), num('rotY', 'Putar sumbu Y', 'Rotasi 3D', -3, 3, 0.1), num('rotZ', 'Putar sumbu Z', 'Rotasi 3D', -3, 3, 0.1),
  num('tiltX', 'Miring X', 'Rotasi 3D', -90, 90, 1, '°'), num('tiltY', 'Miring Y', 'Rotasi 3D', -90, 90, 1, '°'),
  { key: 'parallax', label: 'Ikuti pointer (parallax)', group: 'Rotasi 3D', type: 'check' },
  num('breathe', 'Denyut skala', 'Rotasi 3D', 0, 0.5, 0.01),

  num('zoom', 'Zoom', 'Kamera & cahaya', 0.4, 1.6, 0.05), num('fov', 'Perspektif (FOV)', 'Kamera & cahaya', 15, 90, 1, '°'),
  num('light', 'Arah cahaya', 'Kamera & cahaya', 0, 360, 1, '°'), num('lightElev', 'Tinggi cahaya', 'Kamera & cahaya', -30, 85, 1, '°'),
  num('shadow', 'Bayangan bawah', 'Kamera & cahaya', 0, 1, 0.05),

  num('segments', 'Detail (segmen)', 'Bentuk', 3, 64, 1), num('roundness', 'Kebulatan sudut', 'Bentuk', 0, 1, 0.01), num('tube', 'Tebal tabung', 'Bentuk', 0.03, 0.6, 0.01),
  num('knotP', 'Lilitan P', 'Bentuk', 1, 7, 1), num('knotQ', 'Lilitan Q', 'Bentuk', 1, 7, 1),
  { key: 'faceted', label: 'Sisi berfaset (flat)', group: 'Bentuk', type: 'check' },
  num('particles', 'Jumlah partikel', 'Bentuk', 100, 4000, 50),

  num('wobble', 'Deformasi noise', 'Deformasi', 0, 1, 0.01), num('wobbleFreq', 'Frekuensi noise', 'Deformasi', 0.5, 5, 0.1),
]);

const COMMON = ['size', 'speed', 'easing', 'direction', 'shading', 'wireframe', 'wireOpacity', 'gradient', 'specular', 'shininess', 'rim', 'rimColor', 'ambient', 'diffuse', 'opacity',
  'rotX', 'rotY', 'rotZ', 'tiltX', 'tiltY', 'parallax', 'breathe', 'zoom', 'fov', 'light', 'lightElev', 'shadow', 'wobble', 'wobbleFreq'];
const SIZE = { size: { min: 32, max: 240 } };
const def3 = (extra, d) => ({ color2: '#38c8d8', size: 72, ...d });

const DEFS = {
  cube: { name: 'Cube', desc: 'Kubus sudut bulat yang berputar', use: [...COMMON, 'segments', 'roundness'],
    defaults: def3(0, { size: 64, speed: 4000, easing: 'smooth', rotX: 0.6, rotY: 1, tiltX: 18, roundness: 0.28, segments: 12, breathe: 0.06, shadow: 0.25, specular: 0.55, rim: 0.5 }),
    ranges: { ...SIZE, segments: { min: 4, max: 32 } } },
  orb: { name: 'Orb', desc: 'Bola cair yang berubah bentuk', use: [...COMMON, 'segments'],
    defaults: def3(0, { size: 72, speed: 6000, easing: 'ease-in-out', rotX: 0.2, rotY: 0.4, tiltX: 0, wobble: 0.6, wobbleFreq: 1.5, segments: 40, breathe: 0.05, specular: 0.9, shininess: 60, rim: 0.9, shadow: 0.2, gradient: 'normal' }),
    ranges: { ...SIZE, segments: { min: 12, max: 64 } } },
  knot: { name: 'Knot', desc: 'Simpul torus knot, bisa diatur lilitannya', use: [...COMMON, 'segments', 'tube', 'knotP', 'knotQ'],
    defaults: def3(0, { size: 72, speed: 5000, easing: 'linear', rotX: 0.5, rotY: 1, tiltX: 10, segments: 28, tube: 0.3, knotP: 2, knotQ: 3, specular: 0.9, shininess: 70, breathe: 0.03, shadow: 0.2 }),
    ranges: { ...SIZE, segments: { min: 8, max: 60 }, tube: { min: 0.1, max: 0.6 } } },
  gyro: { name: 'Gyro', desc: 'Cincin giroskop berputar di tiap sumbu', use: [...COMMON, 'count', 'segments', 'tube'],
    defaults: def3(0, { size: 72, speed: 3600, easing: 'linear', count: 3, tube: 0.07, segments: 20, shading: 'neon', rim: 1.2, specular: 0.3, rotX: 1, rotY: 1, rotZ: 1, tiltX: 0, breathe: 0.04 }),
    ranges: { ...SIZE, count: { min: 1, max: 5 }, segments: { min: 8, max: 40 }, tube: { min: 0.03, max: 0.25 } } },
  helix: { name: 'Helix', desc: 'Heliks DNA dari bola dan palang', use: ['size', 'speed', 'easing', 'direction', 'shading', 'specular', 'shininess', 'rim', 'rimColor', 'ambient', 'diffuse', 'opacity', 'rotY', 'tiltX', 'tiltY', 'parallax', 'breathe', 'zoom', 'fov', 'light', 'lightElev', 'shadow', 'count', 'spread', 'thickness', 'segments'],
    defaults: def3(0, { size: 76, speed: 5200, easing: 'linear', count: 12, spread: 1, thickness: 4, rotY: 1, rotX: 0, tiltX: 14, segments: 18, breathe: 0.03, specular: 0.7, shadow: 0.15 }),
    ranges: { ...SIZE, count: { min: 4, max: 24 }, segments: { min: 8, max: 32 }, thickness: { min: 1, max: 10 }, spread: { min: 0.5, max: 1.4 } }, labels: { spread: 'Lebar heliks', thickness: 'Ukuran bola' } },
  crystal: { name: 'Crystal', desc: 'Kristal berfaset dengan inti bercahaya', use: [...COMMON, 'segments', 'faceted'],
    defaults: def3(0, { size: 72, speed: 6000, easing: 'ease-in-out', segments: 2, faceted: true, wireframe: true, wireOpacity: 0.55, shading: 'glass', rim: 1.1, rotX: 0.4, rotY: 1, tiltX: 12, breathe: 0.05, specular: 0.8, shadow: 0.15 }),
    ranges: { ...SIZE, segments: { min: 1, max: 4 } }, labels: { segments: 'Detail (1-4)' } },
  wavegrid: { name: 'Wave Grid', desc: 'Kubus berombak seperti kota digital', use: ['size', 'speed', 'easing', 'direction', 'shading', 'specular', 'shininess', 'rim', 'rimColor', 'ambient', 'diffuse', 'opacity', 'rotY', 'tiltX', 'tiltY', 'parallax', 'zoom', 'fov', 'light', 'lightElev', 'shadow', 'count', 'spread', 'stagger', 'roundness'],
    defaults: def3(0, { size: 76, speed: 2200, easing: 'ease-in-out', count: 5, spread: 1, stagger: 0.18, roundness: 0.15, tiltX: 38, rotY: 0.12, rotX: 0, specular: 0.4, rim: 0.4, shadow: 0.1 }),
    ranges: { ...SIZE, count: { min: 2, max: 9 }, spread: { min: 0.3, max: 1.6 } }, labels: { spread: 'Tinggi gelombang', stagger: 'Jeda gelombang' } },
  vortex: { name: 'Vortex', desc: 'Pusaran partikel bercahaya', use: ['size', 'speed', 'easing', 'direction', 'opacity', 'rotY', 'tiltX', 'tiltY', 'parallax', 'breathe', 'zoom', 'fov', 'shadow', 'particles', 'thickness', 'spread'],
    defaults: def3(0, { size: 80, speed: 5200, easing: 'linear', particles: 1200, thickness: 3, spread: 1, rotY: 1, tiltX: 22, breathe: 0.04, shadow: 0 }),
    ranges: { ...SIZE, thickness: { min: 1, max: 12 }, spread: { min: 0.5, max: 1.3 } }, labels: { spread: 'Lebar pusaran', thickness: 'Ukuran partikel' } },
  donut: { name: 'Donut', desc: 'Torus mengilap yang berputar', use: [...COMMON, 'segments', 'tube'],
    defaults: def3(0, { size: 72, speed: 4200, easing: 'smooth', tube: 0.36, segments: 28, rotX: 0.7, rotY: 1, tiltX: 10, specular: 0.8, shininess: 50, rim: 0.5, breathe: 0.05, shadow: 0.2 }),
    ranges: { ...SIZE, segments: { min: 8, max: 56 }, tube: { min: 0.1, max: 0.6 } } },
};
// tanda "d3" memberi tahu inti agar tidak membangun ulang DOM tiap count/shape/warna berubah
for (const id in DEFS) registerStyle(id, { ...DEFS[id], d3: true }, make3D({ id }));

Object.assign(PRESETS, {
  'cube-glass': { name: '3D: Cube kaca', config: { style: 'cube', shading: 'glass', color: '#7aa2ff', color2: '#c084fc', rim: 1.2, wireframe: true, wireOpacity: 0.4, roundness: 0.2, shadow: 0.2 } },
  'neon-knot': { name: '3D: Neon knot', config: { style: 'knot', shading: 'neon', color: '#00f0ff', color2: '#ff2bd6', glow: 10, tube: 0.22, knotP: 3, knotQ: 4, speed: 4200 } },
  'lava-orb': { name: '3D: Lava orb', config: { style: 'orb', color: '#ff6b2b', color2: '#ffd479', wobble: 0.9, wobbleFreq: 1.9, rim: 1.1, glow: 8, speed: 4200 } },
  'gyro-gold': { name: '3D: Gyro emas', config: { style: 'gyro', shading: 'solid', color: '#f5a524', color2: '#fff1b8', count: 4, tube: 0.06, specular: 1.4, shininess: 90, speed: 3000 } },
  dna: { name: '3D: DNA', config: { style: 'helix', color: '#10a37f', color2: '#7aa2ff', count: 14, speed: 4600 } },
  'crystal-wire': { name: '3D: Crystal kawat', config: { style: 'crystal', shading: 'glass', color: '#38c8d8', color2: '#b583ff', wireframe: true, wireOpacity: 0.7, segments: 2, glow: 6 } },
  'city-wave': { name: '3D: Kota digital', config: { style: 'wavegrid', color: '#10a37f', color2: '#f5a524', count: 6, roundness: 0.1, tiltX: 42 } },
  'galaxy-vortex': { name: '3D: Galaksi', config: { style: 'vortex', color: '#b583ff', color2: '#38c8d8', particles: 2200, thickness: 3, glow: 6, speed: 6500, tiltX: 30 } },
  'toon-donut': { name: '3D: Donut toon', config: { style: 'donut', shading: 'toon', color: '#ff6b8a', color2: '#ffd479', tube: 0.4, specular: 1, shadow: 0.3 } },
  'mono-cube': { name: '3D: Cube kawat', config: { style: 'cube', shading: 'wire', color: '#ececec', color2: '', segments: 8, roundness: 0, wireOpacity: 0.9, breathe: 0.1 } },
});
