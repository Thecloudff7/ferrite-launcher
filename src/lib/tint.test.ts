import { describe, expect, it, vi } from "vitest";

vi.mock("$lib/library.svelte", () => ({ lib: { instances: [] } }));
const { dyeOf, pickTint } = await import("./tint.svelte");

const pixels = (...c: number[][]) => c.flat();
const rgb = (s: string) => s.match(/\d+/g)!.map(Number);

describe("pickTint", () => {
  it("elige el color con más presencia, no la media", () => {
    const [r, g, b] = rgb(pickTint(pixels([200, 30, 20, 255], [210, 35, 25, 255], [30, 60, 200, 255]))!.bg);
    expect(r).toBeGreaterThan(g * 2);
    expect(r).toBeGreaterThan(b * 2);
  });
  it("ignora los píxeles transparentes", () => {
    expect(pickTint(pixels([255, 0, 0, 0]))).toBeNull();
  });
  it("da un gris para iconos sin color, ni negro ni blanco puros", () => {
    for (const v of [0, 255]) {
      const c = rgb(pickTint(pixels([v, v, v, 255]))!.bg);
      expect(Math.max(...c) - Math.min(...c)).toBeLessThan(25);
      expect(c[0]).toBeGreaterThan(60);
      expect(c[0]).toBeLessThan(230);
    }
  });
  it("pone tinta oscura sobre claros y clara sobre oscuros", () => {
    expect(pickTint(pixels([250, 220, 60, 255]))!.ink).toBe("#17120e");
    expect(pickTint(pixels([40, 30, 140, 255]))!.ink).toBe("#fff8ec");
  });
});

it("la misma semilla da siempre el mismo tinte", () => {
  expect(dyeOf("abc")).toEqual(dyeOf("abc"));
});
