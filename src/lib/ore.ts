// Icono por defecto de una instancia: un bloque de mena de 16×16 dibujado a partir
// de la semilla (el id), así que siempre sale el mismo para la misma instancia.

/** Piedra: de más oscuro a más claro. */
const STONES = [
  ["#5c5a58", "#6b6967", "#787673", "#868480"], // piedra
  ["#34353b", "#3e4047", "#494b53", "#565860"], // pizarra profunda
  ["#4d2524", "#5e2d2b", "#6f3634", "#7f423e"], // roca del Nether
  ["#a89f74", "#b8af83", "#c7be93", "#d5cda5"], // piedra del End
  ["#3b3a40", "#48474c", "#575659", "#67666a"], // basalto
  ["#7a4f38", "#8a5b41", "#99694c", "#a87859"], // terracota
];

/** Mena: sombra, tono y brillo. */
const ORES = [
  ["#a8714f", "#d9a27c", "#f4d3b8"], // hierro
  ["#a24a2c", "#df7a4a", "#6fc3a0"], // cobre
  ["#c48a1e", "#f3c53a", "#fff0a0"], // oro
  ["#1f3f9c", "#3565d8", "#8db0ff"], // lapislázuli
  ["#8e1210", "#e0302a", "#ff8a7d"], // redstone
  ["#0e8a43", "#26cf6c", "#a4f7c0"], // esmeralda
  ["#1c98a0", "#4fdfe0", "#d2fffb"], // diamante
  ["#6b45ab", "#a177e3", "#dcc6ff"], // amatista
];

const NUGGETS = [
  [" bo ", "obos", " ss "],
  ["bo ", "oos", " s "],
  [" b  ", "oobo", "soos", " ss "],
  ["bos", "os "],
  ["  bo", " oos", "bos ", "ss  "],
];

const SIZE = 16;
const cache = new Map<string, string>();

function random(seed: string) {
  let h = 2166136261;
  for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
  return () => {
    h = (h + 0x6d2b79f5) >>> 0;
    let t = Math.imul(h ^ (h >>> 15), 1 | h);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Bloque de mena como data URL de 16×16; se escala con `image-rendering: pixelated`. */
export function oreIcon(seed: string): string {
  const hit = cache.get(seed);
  if (hit) return hit;

  const rnd = random(seed);
  const pick = <T,>(list: T[]) => list[Math.floor(rnd() * list.length)];
  const stone = pick(STONES);
  const [shade, tone, shine] = pick(ORES);

  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIZE;
  const ctx = canvas.getContext("2d")!;
  const dot = (x: number, y: number, color: string, w = 1) => {
    ctx.fillStyle = color;
    ctx.fillRect(x, y, w, 1);
  };

  // Vetas horizontales cortas, como la textura de la piedra
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; ) {
      const w = 1 + Math.floor(rnd() * 4);
      dot(x, y, stone[Math.min(3, Math.floor(rnd() * 2.2 + rnd() * 2))], w);
      x += w;
    }
  }

  // Pepitas (o = mena, s = sombra, b = brillo), una por zona para que no se pisen
  const color: Record<string, string> = { o: tone, s: shade, b: shine };
  const zones = [[0, 0], [5, 1], [11, 0], [1, 5], [6, 6], [11, 5], [0, 11], [6, 11], [11, 11]];
  const skip = Math.floor(rnd() * zones.length);
  zones.forEach(([zx, zy], i) => {
    if (i === skip || rnd() < 0.22) return;
    const nugget = pick(NUGGETS);
    const flip = rnd() > 0.5;
    const x0 = zx + Math.floor(rnd() * 2);
    const y0 = zy + Math.floor(rnd() * 2);
    nugget.forEach((row, y) => {
      [...(flip ? [...row].reverse().join("") : row)].forEach((c, x) => {
        if (color[c]) dot(x0 + x, y0 + y, color[c]);
      });
    });
  });

  const url = canvas.toDataURL();
  cache.set(seed, url);
  return url;
}
