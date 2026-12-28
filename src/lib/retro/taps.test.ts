import { describe, expect, it } from "vitest";
import { tapCounter } from "./taps";

describe("tapCounter", () => {
  const tapAll = (tap: (now: number) => boolean, times: number[]) => times.map(tap);

  it("salta justo en el séptimo clic y empieza de cero", () => {
    const tap = tapCounter(7, 1000);
    const fourteen = Array.from({ length: 14 }, (_, i) => i * 200);
    expect(tapAll(tap, fourteen).flatMap((hit, i) => (hit ? [i + 1] : []))).toEqual([7, 14]);
  });

  it("una pausa larga reinicia la cuenta", () => {
    const tap = tapCounter(3, 1000);
    expect(tapAll(tap, [0, 100, 1101, 1200])).toEqual([false, false, false, false]);
    expect(tap(1300)).toBe(true);
  });
});
