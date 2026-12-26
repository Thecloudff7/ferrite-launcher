import { describe, expect, it } from "vitest";
import { blockKind } from "./blocks";

describe("blockKind", () => {
  it("reconoce los loaders por su nombre, venga como venga escrito", () => {
    expect(blockKind("forge")).toBe("forge");
    expect(blockKind("NeoForge")).toBe("neoforge");
    expect(blockKind("Fabric")).toBe("fabric");
    expect(blockKind("quilt")).toBe("quilt");
  });

  it("sin loader, o con uno que no conoce, usa el de Minecraft", () => {
    for (const l of [null, undefined, "", "vanilla", "LiteLoader"]) expect(blockKind(l)).toBe("vanilla");
  });
});
