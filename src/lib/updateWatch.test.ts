import { describe, expect, it, vi } from "vitest";
import { startUpdateWatch } from "./updateWatch";

function setup(opts: { check?: () => void | Promise<void> } = {}) {
  let t = 0;
  let tick: (() => void) | null = null;
  let focus: (() => void) | null = null;
  const check = vi.fn(opts.check ?? (() => {}));
  const clear = vi.fn();
  const offFocus = vi.fn();
  const stop = startUpdateWatch({
    check,
    intervalMs: 1000,
    minGapMs: 300,
    now: () => t,
    setInterval: (fn) => ((tick = fn), 1),
    clearInterval: clear,
    onFocus: (fn) => ((focus = fn), offFocus),
  });
  return { check, clear, offFocus, stop, advance: (ms: number) => (t += ms), tick: () => tick!(), focus: () => focus!() };
}

describe("startUpdateWatch", () => {
  it("comprueba al arrancar", () => {
    expect(setup().check).toHaveBeenCalledTimes(1);
  });

  it("repite en cada intervalo", () => {
    const s = setup();
    s.advance(1000);
    s.tick();
    s.advance(1000);
    s.tick();
    expect(s.check).toHaveBeenCalledTimes(3);
  });

  it("al recuperar el foco comprueba si pasó el mínimo", () => {
    const s = setup();
    s.advance(400);
    s.focus();
    expect(s.check).toHaveBeenCalledTimes(2);
  });

  it("al recuperar el foco no repite si la última comprobación es reciente", () => {
    const s = setup();
    s.advance(100);
    s.focus();
    expect(s.check).toHaveBeenCalledTimes(1);
  });

  it("el foco reinicia el contador del mínimo", () => {
    const s = setup();
    s.advance(400);
    s.focus();
    s.advance(100);
    s.focus();
    expect(s.check).toHaveBeenCalledTimes(2);
  });

  it("un fallo de la comprobación no rompe el ciclo", async () => {
    const s = setup({ check: () => Promise.reject(new Error("sin red")) });
    await Promise.resolve();
    s.advance(1000);
    s.tick();
    expect(s.check).toHaveBeenCalledTimes(2);
  });

  it("stop libera el temporizador y el listener", () => {
    const s = setup();
    s.stop();
    expect(s.clear).toHaveBeenCalledWith(1);
    expect(s.offFocus).toHaveBeenCalled();
  });
});
