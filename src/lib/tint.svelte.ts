// Color de cada instancia: sale de su icono o, si no trae, de una paleta de tintes.
// Lo usan los lomos de la estantería y las cabeceras de Mods, Copias, Consola y Estadísticas.
import { lib } from "$lib/library.svelte";

export type Tint = { bg: string; ink: string };
type Rgb = [number, number, number];

const DYES = [
  "#e3a21a", "#c4452f", "#2f7f5c", "#3b6fb8", "#dd8fa8", "#7b4f9d", "#93b43c", "#7cc7c0",
  "#dccfb2", "#ae3159", "#ee8433", "#5d6e93", "#a9c6e6",
];
const DARK = "#17120e";
const LIGHT = "#fff8ec";

const parse = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;

function luminance(c: Rgb) {
  const [r, g, b] = c.map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Rgb, b: Rgb) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Fondo con la tinta (clara u oscura) que mejor se lee encima. */
function withInk(c: Rgb): Tint {
  const ink = contrast(c, parse(DARK)) >= contrast(c, parse(LIGHT)) ? DARK : LIGHT;
  return { bg: `rgb(${c.join(" ")})`, ink };
}

const DYE_TINTS = DYES.map((d) => withInk(parse(d)));

function hash(seed: string) {
  let h = 2166136261;
  for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
  return h;
}

// Reparte los tintes sin repetir hasta agotarlos: dos lomos seguidos del mismo color no se distinguen.
// Por antigüedad, para que crear una instancia no cambie el color de las que ya estaban.
const assigned = $derived.by(() => {
  const out: Record<string, Tint> = {};
  const used = new Set<number>();
  for (const { id } of [...lib.instances].sort((a, b) => a.created_at - b.created_at)) {
    if (used.size === DYES.length) used.clear();
    let n = hash(id) % DYES.length;
    while (used.has(n)) n = (n + 1) % DYES.length;
    used.add(n);
    out[id] = DYE_TINTS[n];
  }
  return out;
});

const fromIcon = $state<Record<string, Tint | null>>({});

/** Tinte de una instancia, o de cualquier otra semilla (mods, cuentas, modpacks). */
export function tintOf(id: string): Tint {
  return fromIcon[id] ?? dyeOf(id);
}

/** Tinte de la paleta, sin mirar el icono. */
export function dyeOf(id: string): Tint {
  return assigned[id] ?? DYE_TINTS[hash(id) % DYES.length];
}

/** Variables CSS que lee la clase `.tinted` (ver app.css). */
export function tintVars(id: string | undefined): string {
  if (!id) return "";
  const t = tintOf(id);
  return `--tint: ${t.bg}; --ink: ${t.ink}`;
}

/** Recalcula el tinte cuando se carga o cambia el icono; `null` = icono por defecto. */
export async function readIconTint(id: string, url: string | null) {
  fromIcon[id] = url ? await dominant(url).catch(() => null) : null;
}

const SIDE = 24;
const BINS = 18;

async function dominant(url: string): Promise<Tint | null> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.drawImage(img, 0, 0, SIDE, SIDE);
  return pickTint(ctx.getImageData(0, 0, SIDE, SIDE).data);
}

/** Tono con más presencia de unos píxeles RGBA, ajustado para que sirva de fondo. `null` si son transparentes. */
export function pickTint(px: ArrayLike<number>): Tint | null {
  const bins = Array.from({ length: BINS }, () => ({ w: 0, h: 0, s: 0, l: 0 }));
  let opaque = 0;
  let light = 0;
  let colour = 0;
  for (let i = 0; i < px.length; i += 4) {
    if (px[i + 3] < 128) continue;
    const [h, s, l] = toHsl(px[i], px[i + 1], px[i + 2]);
    opaque++;
    light += l;
    const w = s * (1 - Math.abs(2 * l - 1));
    colour += w;
    const b = bins[Math.min(BINS - 1, Math.floor(h * BINS))];
    b.w += w; b.h += h * w; b.s += s * w; b.l += l * w;
  }
  if (!opaque) return null;
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  // Icono en blanco y negro: un gris de su misma luz
  if (colour / opaque < 0.04) return withInk(toRgb(0.1, 0.06, clamp(light / opaque, 0.3, 0.8)));
  const top = bins.reduce((a, b) => (b.w > a.w ? b : a));
  return withInk(toRgb(top.h / top.w, clamp(top.s / top.w, 0.35, 0.72), clamp(top.l / top.w, 0.36, 0.66)));
}

function toHsl(r: number, g: number, b: number): Rgb {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (!d) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}

function toRgb(h: number, s: number, l: number): Rgb {
  const f = (n: number) => {
    const k = (n + h * 12) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}
