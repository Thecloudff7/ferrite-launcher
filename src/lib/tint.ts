// Color dominante de un logo, para pintar su fondo.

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

const SIDE = 24;

export function tintOf(img: HTMLImageElement): string | null {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  try {
    ctx.drawImage(img, 0, 0, SIDE, SIDE);
    const c = dominant(ctx.getImageData(0, 0, SIDE, SIDE).data);
    return c && `rgb(${c.join(" ")})`;
  } catch {
    return null; // imagen de otra web: el navegador no deja leer sus píxeles
  }
}
