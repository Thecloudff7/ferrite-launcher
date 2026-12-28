import { describe, expect, it } from "vitest";
import { complete, parse } from "./commands";
import { wordWatcher } from "./word";

describe("wordWatcher", () => {
  const type = (keys: string[], step = 100) => {
    const watch = wordWatcher("sudo", 1000);
    return keys.map((k, i) => watch(k, i * step));
  };

  it("salta con la última letra, aunque haya otras antes o se use Mayús", () => {
    expect(type(["a", "s", "u", "d", "o"])).toEqual([false, false, false, false, true]);
    expect(type(["Shift", "S", "u", "Shift", "D", "o"]).at(-1)).toBe(true);
  });

  it("no salta con otra palabra ni con pausas largas", () => {
    expect(type([..."suido"])).not.toContain(true);
    expect(type([..."sudo"], 1500)).not.toContain(true);
  });
});

describe("órdenes", () => {
  it("acepta el nombre, un alias, un principio único y tildes", () => {
    expect(parse("grupo Mis mods ")).toEqual({ name: "grupo", arg: "Mis mods" });
    expect(parse("q")).toEqual({ name: "salir", arg: "" });
    expect(parse("ju")).toEqual({ name: "jugar", arg: "" });
    expect(parse("Estadísticas")).toEqual({ name: "estadisticas", arg: "" });
  });

  it("«cuenta» no choca con «cuentas»", () => {
    expect(parse("cuenta Steve")).toEqual({ name: "cuenta", arg: "Steve" });
    expect(parse("cuentas")).toEqual({ name: "cuentas", arg: "" });
  });

  it("avisa si no existe o si hay varias", () => {
    expect(parse("  ")).toBeNull();
    expect(parse("co")).toEqual({ error: "¿Cuál? copias, copiar" });
    expect(parse("constructor")).toHaveProperty("error");
    expect(complete("cu")).toEqual(["cuentas", "cuenta"]);
  });
});
