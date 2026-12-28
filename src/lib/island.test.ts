import { describe, expect, it } from "vitest";
import { BIOMES, assignBiomes } from "./island";

const ids = (n: number) => Array.from({ length: n }, (_, i) => `instancia-${i}`);

describe("assignBiomes", () => {
  it("no repite bioma mientras queden libres", () => {
    const got = assignBiomes(ids(BIOMES.length), {});
    expect(new Set(Object.values(got)).size).toBe(BIOMES.length);
  });

  it("respeta los ya asignados y olvida las instancias borradas", () => {
    const got = assignBiomes(["a", "b"], { a: "nether", borrada: "end" });
    expect(got.a).toBe("nether");
    expect(got.b).not.toBe("nether");
    expect(got).not.toHaveProperty("borrada");
  });

  it("cambia un bioma que ya no existe", () => {
    const got = assignBiomes(["a"], { a: "inventado" });
    expect(BIOMES.map((b) => b.id)).toContain(got.a);
  });

  it("reparte por igual cuando hay más instancias que biomas", () => {
    const got = Object.values(assignBiomes(ids(BIOMES.length * 2), {}));
    for (const b of BIOMES) expect(got.filter((v) => v === b.id)).toHaveLength(2);
  });
});
