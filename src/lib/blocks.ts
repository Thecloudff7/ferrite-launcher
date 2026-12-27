// Bloques que hacen de logo: uno por loader y una colección para las instancias que no traen
// el suyo. Son dibujos propios hechos texel a texel, no los logos oficiales ni texturas del juego.

const LOADERS = ["vanilla", "forge", "neoforge", "fabric", "quilt"] as const;
/** Los que se reparten entre las instancias, en este orden: los vecinos contrastan. */
export const BLOCKS = [
  "grass", "diamond", "pumpkin", "amethyst", "tnt", "lapis",
  "honey", "cherry", "prismarine", "bookshelf", "melon", "magma",
] as const;

type LoaderKind = (typeof LOADERS)[number];
export type InstanceBlock = (typeof BLOCKS)[number];
export type BlockKind = LoaderKind | InstanceBlock;

/** Bloque que le toca a un loader, por su nombre; lo desconocido va con el de Minecraft. */
export function blockKind(loader: string | null | undefined): LoaderKind {
  const name = (loader ?? "").toLowerCase();
  return LOADERS.find((k) => k === name) ?? "vanilla";
}

/** El primer bloque de la colección que menos se repite en `used`. */
export function freeBlock(used: (string | undefined)[]): InstanceBlock {
  const times = (k: string) => used.filter((u) => u === k).length;
  return BLOCKS.reduce((best, k) => (times(k) < times(best) ? k : best));
}

type Face = "top" | "left" | "right";
type Box = { from: [number, number, number]; to: [number, number, number]; color: (face: Face, u: number, v: number) => string };

/** Azar fijo por texel, de 0 a 1. */
function rnd(a: number, b: number, c = 0) {
  let h = Math.imul(a + 11, 374761393) ^ Math.imul(b + 7, 668265263) ^ Math.imul(c + 3, 1274126177);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
const SALT: Record<Face, number> = { top: 1, left: 2, right: 3 };
const pick = (colors: string[], face: Face, u: number, v: number) => colors[Math.floor(rnd(u, v, SALT[face]) * colors.length)];

const GRASS = ["#6fb540", "#79c247", "#66a83a", "#84cc50"];
const DIRT = ["#8a6040", "#7b5437", "#966b49", "#6d4a30", "#8a6040"];
const IRON = ["#6b7078", "#747a83", "#646971", "#6f757d"];
const FUR = ["#ee8a32", "#f39440", "#e67f28"];
const CREAM = ["#f6e7d2", "#fbefdd"];
const PATCHES = [["#9b3df0", "#a951f7"], ["#3f9df5", "#56abfb"], ["#dc4fd8", "#e666e2"], ["#6a52ea", "#7a63f3"]];

const iron = (face: Face, u: number, v: number) => pick(IRON, face, u, v);
const fur = (face: Face, u: number, v: number) => pick(FUR, face, u, v);

function foxFace(u: number, v: number) {
  if (v >= 6 && v <= 7) {
    if (u === 3 || u === 12) return "#1d1714";
    if (u === 2 || u === 13) return "#ffffff";
  }
  if (v >= 9 && v <= 10 && u >= 7 && u <= 8) return "#1d1714";
  const cheek = Math.min(u, 15 - u) < 4 ? v > 9 : v > 7;
  return cheek ? pick(CREAM, "left", u, v) : fur("left", u, v);
}

const cube = (color: Box["color"]): Box[] => [{ from: [0, 0, 0], to: [16, 16, 16], color }];

const grass = cube((f, u, v) => (f === "top" || v < 3 + Math.floor(rnd(u, 0, SALT[f]) * 3) ? pick(GRASS, f, u, v) : pick(DIRT, f, u, v)));

const STONE = ["#7d7f83", "#74767a", "#86888c", "#6c6e72"];
/** Piedra con vetas: manchas en rombo repartidas por la cara, con un brillo dentro. */
const VEINS = [[3, 3], [11, 2], [7, 7], [2, 11], [12, 11], [7, 14]];
const ore = (colors: string[], shine: string) => cube((f, u, v) => {
  const s = f === "right" ? 15 - u : f === "top" ? (u + 5) % 16 : u;
  const d = Math.min(...VEINS.map(([a, b]) => Math.abs(s - a) + Math.abs(v - b)));
  return d === 0 ? shine : d <= 2 ? pick(colors, f, u, v) : pick(STONE, f, u, v);
});

/** Cara tallada de la calabaza: ojos en triángulo y boca con dientes. */
function carved(u: number, v: number) {
  const s = Math.min(u, 15 - u);
  if (v >= 4 && v <= 6 && s >= 5 - (v - 4) && s <= 5) return true;
  if (v === 10) return s >= 2 && s !== 5;
  return (v === 11 && s >= 3) || (v === 12 && s >= 4 && s !== 6);
}

const BOOKS = ["#b5423a", "#3f6fb5", "#4f9a4b", "#c79a3a", "#8a4fa8", "#d8cdb4"];
const PLANKS = ["#b08a52", "#a78049", "#b99259"];

// u y v cuentan texeles desde la esquina de arriba a la izquierda de cada cara
const MODELS: Record<BlockKind, Box[]> = {
  vanilla: grass,
  grass,
  diamond: ore(["#4fdcd6", "#38c4c4", "#74ebe4"], "#e2fffd"),
  pumpkin: [
    { from: [0, 0, 0], to: [16, 16, 16], color: (f, u, v) => {
      if (f === "left" && carved(u, v)) return v === 12 || v === 6 ? "#ffd75a" : "#4a2208";
      if (f === "top" && Math.hypot(u - 7.5, v - 7.5) < 3) return pick(["#7f8f35", "#8c9c3d"], f, u, v);
      return u % 4 === 3 ? "#c4650f" : pick(["#e88420", "#ef8f2b", "#e07a18"], f, u, v);
    } },
    { from: [7, 7, 16], to: [9, 9, 19], color: (f, u, v) => pick(["#6f7f2c", "#7f8f35"], f, u, v) },
  ],
  amethyst: cube((f, u, v) => {
    const facet = (u + 2 * v + Math.floor(rnd(u >> 2, v >> 2, SALT[f]) * 5)) % 7;
    return facet === 0 ? "#d9b6ff" : facet < 3 ? "#a873e8" : pick(["#8652cc", "#9360d8", "#7a48bd"], f, u, v);
  }),
  tnt: cube((f, u, v) => {
    if (f === "top") return u % 4 > 0 && v % 4 > 0 ? (u % 4 === 2 && v % 4 === 2 ? "#3a3a3a" : "#d8d2c8") : "#a52a20";
    if (v >= 5 && v <= 10) {
      // T N T, en letras de 3 × 4 texeles
      const letters = ["11101001011100", "01001101001000", "01001011001000", "01001001001000"];
      const on = v >= 6 && v <= 9 && letters[v - 6][u - 1] === "1";
      return on ? "#2b2625" : pick(["#ece6dc", "#f4efe6"], f, u, v);
    }
    return u % 4 === 3 ? "#a52a20" : pick(["#d8402f", "#e14a38", "#cf3828"], f, u, v);
  }),
  lapis: cube((f, u, v) => {
    if (u === 0 || v === 0 || u === 15 || v === 15) return "#1c3f9c";
    return rnd(u, v, SALT[f]) > 0.93 ? "#8fb0ff" : pick(["#2a5bd0", "#2450bd", "#3468e0"], f, u, v);
  }),
  honey: cube((f, u, v) => {
    if (u === 0 || v === 0 || u === 15 || v === 15) return "#e08d12";
    if (u > 3 && u < 12 && v > 3 && v < 12) return pick(["#f7b52b", "#f9bd3a"], f, u, v);
    return pick(["#ffd257", "#ffcb47"], f, u, v);
  }),
  cherry: cube((f, u, v) => pick(["#f3a6cb", "#f7b9d6", "#ea8fbb", "#fbd0e3", "#e07fae"], f, u, v)),
  prismarine: cube((f, u, v) => {
    const row = Math.floor(v / 4);
    return v % 4 === 3 || (u + row * 4) % 8 === 7 ? "#2b6a62" : pick(["#5fb3a1", "#55a595", "#6cc0ac", "#4c9a90"], f, u, v);
  }),
  bookshelf: cube((f, u, v) => {
    if (f === "top" || v % 8 === 0 || v === 15 || u === 0 || u === 15) return f === "top" && v % 4 === 3 ? "#8b683a" : pick(PLANKS, f, u, v);
    const book = Math.floor(u / 2) + (v > 8 ? 9 : 0);
    if (v % 8 === 1 && rnd(book, 5, SALT[f]) > 0.5) return "#3a2816";
    return BOOKS[Math.floor(rnd(book, 2, SALT[f]) * BOOKS.length)];
  }),
  melon: cube((f, u, v) => {
    const stripe = f === "top" ? Math.floor(Math.hypot(u - 7.5, v - 7.5)) % 4 === 3 : (u + Math.floor(rnd(v, 1, SALT[f]) * 2)) % 5 < 2;
    return stripe ? pick(["#4d7a1c", "#578722"], f, u, v) : pick(["#93bd35", "#a0c93f", "#89b22e"], f, u, v);
  }),
  magma: cube((f, u, v) => {
    const crack = Math.abs(Math.sin(u * 0.9 + SALT[f]) * 3 + Math.cos(v * 0.8) * 3 + (rnd(u, v, SALT[f]) - 0.5));
    return crack < 0.6 ? "#ffc23d" : crack < 1.4 ? "#f0691c" : pick(["#5c2015", "#4b1a12", "#6b281a"], f, u, v);
  }),
  forge: [
    { from: [1, 2, 0], to: [15, 14, 4], color: iron },
    { from: [4, 4, 4], to: [12, 12, 6], color: iron },
    { from: [5, 6, 6], to: [11, 10, 10], color: iron },
    { from: [0, 3, 10], to: [16, 13, 16], color: (f, u, v) => (f === "top" && u > 1 && u < 14 && v > 1 && v < 8 ? pick(["#8d939c", "#979da6"], f, u, v) : iron(f, u, v)) },
  ],
  neoforge: [
    { from: [0, 0, 0], to: [16, 16, 14], color: (f, u, v) => (f === "left" ? foxFace(u, v) : f === "right" && v > 11 ? pick(CREAM, f, u, v) : fur(f, u, v)) },
    { from: [1, 11, 14], to: [5, 13, 18], color: (f, u, v) => (f === "left" && u > 0 && u < 3 && v > 0 ? "#3a2a22" : fur(f, u, v)) },
    { from: [11, 11, 14], to: [15, 13, 18], color: (f, u, v) => (f === "left" && u > 0 && u < 3 && v > 0 ? "#3a2a22" : fur(f, u, v)) },
  ],
  fabric: [{
    from: [0, 0, 0], to: [16, 16, 16],
    // Hilos que pasan por encima y por debajo de dos en dos
    color: (f, u, v) => {
      const over = (Math.floor(u / 2) + Math.floor(v / 2)) % 2 === 0;
      const edge = over ? v % 2 === 1 : u % 2 === 1;
      return over ? (edge ? "#d9c8a6" : "#efe2c6") : edge ? "#bda983" : "#d3c19c";
    },
  }],
  quilt: [{
    from: [0, 0, 0], to: [16, 16, 16],
    color: (f, u, v) => {
      const patch = PATCHES[(Math.floor(u / 8) + 2 * Math.floor(v / 8) + SALT[f]) % 4];
      const a = u % 8, b = v % 8;
      const stitch = ((a === 0 || a === 7) && b % 2 === 1) || ((b === 0 || b === 7) && a % 2 === 1);
      return stitch ? "#f1e6ff" : pick(patch, f, u, v);
    },
  }],
};

const LIGHT: Record<Face, number> = { top: 1, left: 0.84, right: 0.64 };

/** Oscurece un color `#rrggbb`. */
const shade = (hex: string, light: number) =>
  `rgb(${[1, 3, 5].map((i) => Math.round(parseInt(hex.slice(i, i + 2), 16) * light)).join(" ")})`;

function draw(kind: BlockKind, size: number): string {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const boxes = MODELS[kind];

  // Proyección isométrica 2:1; `T` es lo que sube un texel de alto
  const T = 1.12;
  const px = (x: number, y: number) => x - y;
  const py = (x: number, y: number, z: number) => (x + y) / 2 - z * T;
  const x0 = Math.min(...boxes.map((b) => px(b.from[0], b.to[1])));
  const x1 = Math.max(...boxes.map((b) => px(b.to[0], b.from[1])));
  const y0 = Math.min(...boxes.map((b) => py(b.from[0], b.from[1], b.to[2])));
  const y1 = Math.max(...boxes.map((b) => py(b.to[0], b.to[1], b.from[2])));
  const s = (size - 4) / Math.max(x1 - x0, y1 - y0);
  const ox = (size - (x0 + x1) * s) / 2;
  const oy = (size - (y0 + y1) * s) / 2;

  ctx.lineJoin = "round";
  ctx.lineWidth = 1;
  const quad = (color: string, light: number, points: [number, number, number][]) => {
    const path = new Path2D();
    for (const [x, y, z] of points) path.lineTo(ox + px(x, y) * s, oy + py(x, y, z) * s);
    path.closePath();
    ctx.fillStyle = ctx.strokeStyle = shade(color, light);
    ctx.fill(path);
    ctx.stroke(path); // tapa las juntas entre texeles vecinos
  };

  for (const { from, to, color } of boxes) {
    const [w, d, h] = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    for (let v = 0; v < h; v++) {
      const z = to[2] - v;
      for (let u = 0; u < w; u++) {
        const x = from[0] + u;
        quad(color("left", u, v), LIGHT.left, [[x, to[1], z], [x + 1, to[1], z], [x + 1, to[1], z - 1], [x, to[1], z - 1]]);
      }
      for (let u = 0; u < d; u++) {
        const y = to[1] - u;
        quad(color("right", u, v), LIGHT.right, [[to[0], y, z], [to[0], y - 1, z], [to[0], y - 1, z - 1], [to[0], y, z - 1]]);
      }
    }
    for (let v = 0; v < d; v++)
      for (let u = 0; u < w; u++) {
        const x = from[0] + u, y = from[1] + v, z = to[2];
        quad(color("top", u, v), LIGHT.top, [[x, y, z], [x + 1, y, z], [x + 1, y + 1, z], [x, y + 1, z]]);
      }
  }
  return canvas.toDataURL();
}

const done = new Map<BlockKind, string>();

/** Imagen del bloque como data URL. Se dibuja una vez por tipo. */
export function blockLogo(kind: BlockKind): string {
  let url = done.get(kind);
  if (url === undefined) done.set(kind, (url = draw(kind, 512)));
  return url;
}
