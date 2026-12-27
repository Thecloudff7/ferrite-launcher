// Lo que hay que saber de un logo para pintarlo en grande: su color, si llena todo el
// cuadro y, si va suelto, cuánto margen transparente trae.

/** Media de los píxeles RGBA dando más peso a los vivos; `null` si no hay nada que se vea. */
export function dominant(data: ArrayLike<number>): [number, number, number] | null {
  let r = 0, g = 0, b = 0, total = 0;
  for (let i = 0; i < data.length; i += 4) {
    const max = Math.max(data[i], data[i + 1], data[i + 2]);
    const min = Math.min(data[i], data[i + 1], data[i + 2]);
    const weight = (data[i + 3] / 255) * (0.04 + ((max - min) / 255) ** 1.5);
    r += data[i] * weight; g += data[i + 1] * weight; b += data[i + 2] * weight;
    total += weight;
  }
  return total > 0 ? [Math.round(r / total), Math.round(g / total), Math.round(b / total)] : null;
}

export type Shape = {
  /** Es una imagen llena hasta los bordes, no un dibujo suelto. */
  full: boolean;
  /** Aumento con el que lo que se ve ocupa todo el cuadro. */
  zoom: number;
  /** Lo que hay que moverlo para centrarlo, en % del cuadro y ya con el aumento. */
  x: number;
  y: number;
};

const VISIBLE = 110;
const MAX_ZOOM = 2.5;

/** Forma de un cuadro RGBA de `side` × `side` en el que la imagen ocupa `w` × `h`, centrada. */
export function shapeOf(data: ArrayLike<number>, side: number, w = side, h = side): Shape {
  const left = Math.round((side - w) / 2), top = Math.round((side - h) / 2);
  const right = left + Math.round(w) - 1, bottom = top + Math.round(h) - 1;
  const seen = (x: number, y: number) => data[(y * side + x) * 4 + 3] > VISIBLE;

  let x0 = side, x1 = -1, y0 = side, y1 = -1;
  let edge = 0, solid = 0;
  for (let y = top; y <= bottom; y++)
    for (let x = left; x <= right; x++) {
      const on = seen(x, y);
      if (x === left || x === right || y === top || y === bottom) { edge++; if (on) solid++; }
      if (!on) continue;
      x0 = Math.min(x0, x); x1 = Math.max(x1, x);
      y0 = Math.min(y0, y); y1 = Math.max(y1, y);
    }
  if (x1 < 0) return { full: false, zoom: 1, x: 0, y: 0 };

  // Las esquinas redondeadas no cuentan como hueco; un logo alargado se recortaría demasiado
  const full = solid / edge > 0.8 && Math.max(w / h, h / w) < 1.8;
  const zoom = Math.min(MAX_ZOOM, side / Math.max(x1 - x0 + 1, y1 - y0 + 1));
  const shift = (a: number, b: number) => (0.5 - (a + b + 1) / 2 / side) * zoom * 100;
  return { full, zoom, x: shift(x0, x1), y: shift(y0, y1) };
}

export type Look = Shape & { tint: string | null };

const SIDE = 64;

/** `null` si es una imagen de otra web: el navegador no deja leer sus píxeles. */
export function lookOf(img: HTMLImageElement): Look | null {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx || !img.naturalWidth || !img.naturalHeight) return null;
  const k = SIDE / Math.max(img.naturalWidth, img.naturalHeight);
  const w = Math.max(1, Math.round(img.naturalWidth * k)), h = Math.max(1, Math.round(img.naturalHeight * k));
  try {
    ctx.drawImage(img, Math.round((SIDE - w) / 2), Math.round((SIDE - h) / 2), w, h);
    const { data } = ctx.getImageData(0, 0, SIDE, SIDE);
    const c = dominant(data);
    return { ...shapeOf(data, SIDE, w, h), tint: c && `rgb(${c.join(" ")})` };
  } catch {
    return null;
  }
}
