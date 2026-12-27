import { describe, expect, it } from "vitest";
import { BLOCKS, blockKind, freeBlock } from "./blocks";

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

describe("freeBlock", () => {
  it("no repite hasta gastar la colección", () => {
    const used: string[] = [];
    for (const _ of BLOCKS) used.push(freeBlock(used));
    expect(new Set(used).size).toBe(BLOCKS.length);
    expect(freeBlock(used)).toBe(BLOCKS[0]);
  });

  it("aprovecha los que quedan libres", () => {
    expect(freeBlock(["grass", "pumpkin", undefined])).toBe("diamond");
  });
});
