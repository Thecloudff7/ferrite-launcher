import { describe, expect, it, vi } from "vitest";
import { coalesce } from "./coalesce";

function setup() {
  const pending: { resolve: () => void; reject: (e: Error) => void }[] = [];
  const task = vi.fn(() => new Promise<void>((resolve, reject) => pending.push({ resolve, reject })));
  return { task, pending, run: coalesce(task) };
}
const settle = () => new Promise((r) => setTimeout(r));

describe("coalesce", () => {
  it("repite una sola vez lo pedido mientras estaba en marcha", async () => {
    const { task, pending, run } = setup();
    const all = [run(), run(), run()];
    expect(task).toHaveBeenCalledTimes(1);
    pending[0].resolve();
    await settle();
    expect(task).toHaveBeenCalledTimes(2);
    pending[1].resolve();
    await Promise.all(all);
    expect(task).toHaveBeenCalledTimes(2);
  });

  it("se puede volver a pedir al terminar, también tras un error", async () => {
    const { task, pending, run } = setup();
    const first = run();
    pending[0].reject(new Error("sin red"));
    await expect(first).rejects.toThrow("sin red");
    const second = run();
    pending[1].resolve();
    await second;
    expect(task).toHaveBeenCalledTimes(2);
  });
});
