import { describe, expect, it } from "vitest";
import { dominant } from "./tint";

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
