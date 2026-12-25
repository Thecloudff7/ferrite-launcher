// Islas de vóxeles: cada instancia tiene la suya, generada a partir de su id.
// Todo es código (sin imágenes) y con la misma semilla sale siempre la misma isla.

export type Biome = {
  id: string;
  name: string;
  /** Cielo, de arriba abajo. */
  sky: [string, string];
};

type Rgb = [number, number, number];
type Voxels = Map<number, Rgb>;

export const BIOMES: Biome[] = [
  { id: "plains", name: "Pradera", sky: ["#4f9fdc", "#bfe3f2"] },
  { id: "cherry", name: "Cerezos", sky: ["#d9779f", "#fbd9d2"] },
  { id: "snow", name: "Picos nevados", sky: ["#6c8fc4", "#dfeaf6"] },
  { id: "desert", name: "Desierto", sky: ["#e08a4e", "#fbdc9d"] },
  { id: "nether", name: "Nether", sky: ["#3a0d14", "#a5321f"] },
  { id: "end", name: "El End", sky: ["#17102b", "#5a3d86"] },
  { id: "mushroom", name: "Champiñones", sky: ["#5b6fb5", "#e2b7cf"] },
  { id: "badlands", name: "Badlands", sky: ["#3f8f9d", "#f2c58f"] },
  { id: "reef", name: "Arrecife", sky: ["#1f86b5", "#a8ecdf"] },
  { id: "taiga", name: "Taiga", sky: ["#2f5d72", "#e3b98a"] },
];

export function hash(seed: string): number {
  let h = 2166136261;
  for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
  return h;
}

/**
 * Reparte biomas entre las instancias que aún no tienen: cada una prefiere el de su id,
 * pero se le da el menos usado para que la biblioteca no se llene de islas iguales.
 */
export function assignBiomes(ids: string[], known: Record<string, string>): Record<string, string> {
  const valid = new Set(BIOMES.map((b) => b.id));
  const next: Record<string, string> = {};
  for (const id of ids) if (valid.has(known[id])) next[id] = known[id];
  const uses = (b: Biome) => Object.values(next).filter((v) => v === b.id).length;
  for (const id of ids) {
    if (next[id]) continue;
    const start = hash(id) % BIOMES.length;
    const order = BIOMES.map((_, i) => BIOMES[(start + i) % BIOMES.length]);
    next[id] = order.reduce((best, b) => (uses(b) < uses(best) ? b : best)).id;
  }
  return next;
}

function random(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const rgb = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;

const SIZE = 17;
const FLOOR = 12; // margen bajo el nivel 0 para la roca que cuelga
const key = (x: number, y: number, z: number) => (z + FLOOR) * 1024 + y * 32 + x;

type Look = {
  top: string; under: string; rock: string;
  /** Altura máxima del relieve. */
  relief: number;
  fluid?: string; ice?: string; cap?: string; bands?: string[];
  plants: (put: Put, x: number, y: number, z: number, rnd: () => number) => void;
  density: number;
  specks?: string[];
};
type Put = (x: number, y: number, z: number, color: string) => void;

function roundTree(trunk: string, leaves: string[], tall: number) {
  return (put: Put, x: number, y: number, z: number, rnd: () => number) => {
    const h = tall + Math.floor(rnd() * 2);
    for (let i = 1; i <= h; i++) put(x, y, z + i, trunk);
    for (let dz = 0; dz < 3; dz++)
      for (let dx = -1; dx <= 1; dx++)
        for (let dy = -1; dy <= 1; dy++) {
          if (dz === 2 && dx && dy) continue;
          if (dz === 0 && dx && dy && rnd() < 0.5) continue;
          put(x + dx, y + dy, z + h + dz, leaves[Math.floor(rnd() * leaves.length)]);
        }
  };
}

function spruce(trunk: string, leaves: string[], tip: string) {
  return (put: Put, x: number, y: number, z: number, rnd: () => number) => {
    const h = 5 + Math.floor(rnd() * 2);
    for (let i = 1; i <= h; i++) {
      put(x, y, z + i, i < 2 ? trunk : leaves[0]);
      if (i >= 2 && i < h && i % 2 === 0)
        for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1], ...(i === 2 ? [[1, 1], [-1, 1], [1, -1], [-1, -1]] : [])])
          put(x + dx, y + dy, z + i, leaves[1]);
    }
    put(x, y, z + h, tip);
  };
}

const LOOKS: Record<string, Look> = {
  plains: { top: "#78b944", under: "#8f6440", rock: "#80848a", relief: 3, fluid: "#3f8fe0", density: 0.05, specks: ["#f3d34a", "#e8574a", "#f4f1e6"], plants: roundTree("#7a5633", ["#4c9436", "#58a43e", "#438730"], 2) },
  cherry: { top: "#86bf58", under: "#8b6148", rock: "#85868f", relief: 4, fluid: "#58a8e6", density: 0.06, specks: ["#f7b7cf", "#f9cfe0"], plants: roundTree("#54333c", ["#f3a5c4", "#f8bdd4", "#ea90b4"], 3) },
  snow: { top: "#f2f7fb", under: "#c6d6e6", rock: "#7c8a9c", relief: 7, ice: "#a5d0f3", density: 0.05, plants: spruce("#5a4332", ["#2f6152", "#417a66"], "#f5fafc") },
  desert: { top: "#ecd59a", under: "#dcbb78", rock: "#b98e58", relief: 3, density: 0.045, specks: ["#b08a4c"], plants: (put, x, y, z, rnd) => {
    const h = 2 + Math.floor(rnd() * 3);
    for (let i = 1; i <= h; i++) put(x, y, z + i, i % 2 ? "#4f8f3c" : "#5b9e46");
    if (h > 3) { put(x + 1, y, z + 2, "#4f8f3c"); put(x + 1, y, z + 3, "#5b9e46"); }
  } },
  nether: { top: "#a8293a", under: "#742a30", rock: "#54242b", relief: 5, fluid: "#ff9022", density: 0.05, specks: ["#ffcf57", "#d13a3a"], plants: (put, x, y, z, rnd) => {
    const h = 3 + Math.floor(rnd() * 3);
    for (let i = 1; i <= h; i++) put(x, y, z + i, "#6b2340");
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      put(x + dx, y + dy, z + h, rnd() < 0.18 ? "#ffd27a" : "#c8202f");
      if (!(dx && dy)) put(x + dx, y + dy, z + h + 1, "#db2f38");
    }
  } },
  end: { top: "#e6e8ab", under: "#d2d391", rock: "#a9a874", relief: 3, density: 0.045, plants: (put, x, y, z, rnd) => {
    if (rnd() < 0.35) { for (let i = 1; i <= 7; i++) put(x, y, z + i, i === 7 ? "#e79af7" : i % 2 ? "#241a38" : "#30234a"); return; }
    const h = 3 + Math.floor(rnd() * 2);
    for (let i = 1; i <= h; i++) put(x, y, z + i, "#8d5f98");
    put(x + 1, y, z + 2, "#8d5f98"); put(x + 1, y, z + 3, "#c99ad3"); put(x, y, z + h, "#d3a7dc");
  } },
  mushroom: { top: "#93818f", under: "#7f5e47", rock: "#7d7f88", relief: 4, fluid: "#4d93d9", density: 0.045, specks: ["#d0453d", "#b78a68"], plants: (put, x, y, z, rnd) => {
    const h = 3 + Math.floor(rnd() * 2);
    for (let i = 1; i <= h; i++) put(x, y, z + i, "#e8e0cf");
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      put(x + dx, y + dy, z + h, "#c93b34");
      if (!(dx && dy)) put(x + dx, y + dy, z + h + 1, rnd() < 0.3 ? "#f6eee4" : "#d8463d");
    }
  } },
  badlands: { top: "#c9682f", under: "#b35a34", rock: "#8c4a34", relief: 8, bands: ["#b5562f", "#d89a62", "#9c4430", "#e3b98c", "#b5562f", "#7d3a2e"], density: 0.03, plants: (put, x, y, z, rnd) => {
    for (let i = 1; i <= 2 + rnd() * 2; i++) put(x, y, z + i, "#64923f");
  } },
  reef: { top: "#f0dfa8", under: "#dcc588", rock: "#8f8f86", relief: 2, fluid: "#2fc0d2", density: 0.055, specks: ["#ff7f9b", "#ffb14a", "#b07bea"], plants: (put, x, y, z) => {
    for (let i = 1; i <= 4; i++) put(x, y, z + i, "#93683f");
    for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      put(x + dx, y + dy, z + 5, "#43a558");
      put(x + dx * 2, y + dy * 2, z + 4, "#389149");
    }
    put(x, y, z + 5, "#4fb765");
  } },
  taiga: { top: "#6f9a4a", under: "#7a5539", rock: "#747a80", relief: 6, fluid: "#3a78b4", density: 0.1, specks: ["#d1782f"], plants: spruce("#573d29", ["#2f6b45", "#3a7d50"], "#478f5d") },
};

function build(seed: string, biome: string): Voxels {
  const look = LOOKS[biome] ?? LOOKS.plains;
  const n = hash(`${seed}:${biome}`);
  const rnd = random(n);
  const vox: Voxels = new Map();
  const shades = new Map<string, Rgb>();
  const put: Put = (x, y, z, color) => {
    if (x < 0 || y < 0 || x > 31 || y > 31) return;
    let c = shades.get(color);
    if (!c) shades.set(color, (c = rgb(color)));
    const k = 0.95 + rnd() * 0.1;
    vox.set(key(x, y, z), [c[0] * k, c[1] * k, c[2] * k]);
  };

  // Ruido suave: unas pocas ondas con fase aleatoria
  const waves = Array.from({ length: 5 }, () => [rnd() * 0.5 + 0.15, rnd() * 0.5 + 0.15, rnd() * 6.3, rnd() * 6.3]);
  const noise = (x: number, y: number) => waves.reduce((s, [a, b, p, q]) => s + Math.sin(x * a + p) * Math.cos(y * b + q), 0) / 5;
  const mid = (SIZE - 1) / 2;
  const peak = [mid + (rnd() - 0.7) * 5, mid + (rnd() - 0.7) * 5];
  const pond = [mid + 2 + rnd() * 2.5, mid + 1 + rnd() * 2.5];

  const off = 3; // hueco para que las copas no se corten
  const spots: [number, number, number][] = [];
  for (let x = 0; x < SIZE; x++)
    for (let y = 0; y < SIZE; y++) {
      const d = Math.hypot(x - mid, y - mid) / (mid + 0.6) + noise(x * 1.7, y * 1.7) * 0.22;
      if (d > 0.97) continue;
      const near = Math.max(0, 1 - Math.hypot(x - peak[0], y - peak[1]) / (SIZE * 0.42));
      const h = Math.max(1, Math.round(1.4 + noise(x, y) * 1.6 + near * near * look.relief * 1.25));
      const wet = (look.fluid || look.ice) && Math.hypot(x - pond[0], y - pond[1]) + noise(x * 2, y * 2) * 2 < 3.4 && h < 4;
      const X = x + off, Y = y + off;
      const depth = Math.round((1 - d) * 8 + 1 + rnd() * 1.6);
      for (let z = -depth; z <= -2; z++) put(X, Y, z, look.rock);
      if (depth < 2) put(X, Y, -1, look.under);
      if (wet) {
        put(X, Y, -1, look.under);
        put(X, Y, 0, look.fluid ?? look.ice!);
        continue;
      }
      for (let z = -1; z < h; z++) put(X, Y, z, look.bands ? look.bands[(z + 6) % look.bands.length] : z > h - 3 ? look.under : look.rock);
      put(X, Y, h, look.top);
      if (d < 0.78) spots.push([X, Y, h]);
    }

  // Plantas separadas entre sí; al menos una por isla
  const placed: [number, number][] = [];
  const target = Math.max(3, Math.round(spots.length * look.density));
  for (let tries = 0; tries < 200 && placed.length < target && spots.length; tries++) {
    const [x, y, z] = spots[Math.floor(rnd() * spots.length)];
    if (placed.some(([a, b]) => Math.abs(a - x) < 3 && Math.abs(b - y) < 3)) continue;
    placed.push([x, y]);
    look.plants(put, x, y, z, rnd);
  }
  if (look.specks)
    for (const [x, y, z] of spots) if (rnd() < 0.05 && !vox.has(key(x, y, z + 1))) put(x, y, z, look.specks[Math.floor(rnd() * look.specks.length)]);
  return vox;
}

/** Dibuja la isla centrada y ajustada al lienzo. */
export function drawIsland(canvas: HTMLCanvasElement, seed: string, biome: string, width: number, height: number, ratio = 1) {
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const vox = build(seed, biome);
  const cells = [...vox].map(([k, c]) => ({ x: k % 32, y: Math.floor((k % 1024) / 32), z: Math.floor(k / 1024) - FLOOR, c }));
  cells.sort((a, b) => a.x + a.y - (b.x + b.y) || a.z - b.z);

  // Proyección isométrica 2:1; `t` es la altura de un cubo
  const t = 1.12;
  const px = (x: number, y: number) => x - y;
  const py = (x: number, y: number, z: number) => (x + y) / 2 - z * t;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (const v of cells) {
    x0 = Math.min(x0, px(v.x, v.y) - 1); x1 = Math.max(x1, px(v.x, v.y) + 1);
    y0 = Math.min(y0, py(v.x, v.y, v.z + 1)); y1 = Math.max(y1, py(v.x, v.y, v.z) + 1);
  }
  const s = Math.min(canvas.width / (x1 - x0), canvas.height / (y1 - y0));
  const ox = (canvas.width - (x1 - x0) * s) / 2 - x0 * s;
  const oy = (canvas.height - (y1 - y0) * s) / 2 - y0 * s;
  const has = (x: number, y: number, z: number) => vox.has(key(x, y, z));

  ctx.lineJoin = "round";
  ctx.lineWidth = Math.max(0.5, s * 0.06);
  const face = (c: Rgb, light: number, points: number[]) => {
    ctx.fillStyle = ctx.strokeStyle = `rgb(${c.map((v) => Math.min(255, Math.round(v * light))).join(" ")})`;
    ctx.beginPath();
    for (let i = 0; i < points.length; i += 2) ctx.lineTo(ox + points[i] * s, oy + points[i + 1] * s);
    ctx.closePath();
    ctx.fill();
    ctx.stroke(); // tapa las juntas entre caras vecinas
  };

  for (const { x, y, z, c } of cells) {
    const X = px(x, y), T = py(x, y, z + 1), B = T + t;
    if (!has(x, y + 1, z)) face(c, has(x, y + 1, z + 1) ? 0.7 : 0.82, [X - 1, T + 0.5, X, T + 1, X, B + 1, X - 1, B + 0.5]);
    if (!has(x + 1, y, z)) face(c, has(x + 1, y, z + 1) ? 0.52 : 0.62, [X, T + 1, X + 1, T + 0.5, X + 1, B + 0.5, X, B + 1]);
    if (!has(x, y, z + 1)) {
      // El sol entra por la izquierda: lo que tenga algo más alto a ese lado queda en sombra
      let shade = 1.04;
      for (let k = 1; k < 7; k++) if (has(x - k, y, z + k) || has(x - k, y, z + k + 1)) { shade = 0.78; break; }
      face(c, shade, [X, T, X + 1, T + 0.5, X, T + 1, X - 1, T + 0.5]);
    }
  }
}
