import { describe, expect, it } from "vitest";
import { dominant, shapeOf } from "./tint";

describe("dominant", () => {
  it("manda el color vivo aunque haya más gris", () => {
    const [r, g, b] = dominant([128, 128, 128, 255, 128, 128, 128, 255, 220, 20, 20, 255])!;
    expect(r).toBeGreaterThan(200);
    expect(g).toBeLessThan(50);
    expect(b).toBeLessThan(50);
  });

  it("no cuenta lo transparente", () => {
    expect(dominant([255, 0, 0, 0, 0, 0, 255, 255])).toEqual([0, 0, 255]);
    expect(dominant([255, 0, 0, 0])).toBeNull();
  });
});

describe("shapeOf", () => {
  /** Cuadro de 10 × 10 con lo visible entre (x0, y0) y (x1, y1), ambos incluidos. */
  const square = (x0: number, y0: number, x1: number, y1: number) => {
    const data = new Array(400).fill(0);
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) data[(y * 10 + x) * 4 + 3] = 255;
    return data;
  };

  it("una imagen opaca llena el cuadro", () => {
    expect(shapeOf(square(0, 0, 9, 9), 10)).toEqual({ full: true, zoom: 1, x: 0, y: 0 });
  });

  it("una apaisada que llega a sus bordes también, salvo que sea muy alargada", () => {
    expect(shapeOf(square(0, 1, 9, 8), 10, 10, 8).full).toBe(true);
    expect(shapeOf(square(0, 3, 9, 6), 10, 10, 4).full).toBe(false);
  });

  it("a un logo suelto le quita el margen y lo centra", () => {
    expect(shapeOf(square(0, 0, 4, 4), 10)).toEqual({ full: false, zoom: 2, x: 50, y: 50 });
    const centered = shapeOf(square(2, 3, 7, 6), 10);
    expect(centered.full).toBe(false);
    expect(centered.zoom).toBeCloseTo(10 / 6);
    expect(centered.x).toBeCloseTo(0);
  });

  it("no aumenta sin límite ni falla si no se ve nada", () => {
    expect(shapeOf(square(5, 5, 5, 5), 10).zoom).toBe(2.5);
    expect(shapeOf(new Array(400).fill(0), 10)).toEqual({ full: false, zoom: 1, x: 0, y: 0 });
  });
});
