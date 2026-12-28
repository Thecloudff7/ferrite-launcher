// Qué isla tiene cada instancia. Se recuerda en este PC: bioma y semilla.
import { BIOMES, assignBiomes, hash } from "$lib/island";

export type Island = { biome: string; seed: string };

const KEY = "islands";

function saved(): Record<string, Island> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return v && typeof v === "object" ? v : {};
  } catch {
    return {};
  }
}

export function randomIsland(after?: string): Island {
  const at = BIOMES.findIndex((b) => b.id === after);
  const biome = BIOMES[after ? (at + 1) % BIOMES.length : Math.floor(Math.random() * BIOMES.length)];
  return { biome: biome.id, seed: Math.random().toString(36).slice(2, 10) };
}

class Islands {
  #map = $state<Record<string, Island>>(saved());

  of(id: string): Island {
    return this.#map[id] ?? { biome: BIOMES[hash(id) % BIOMES.length].id, seed: id };
  }

  /** Da isla a las instancias nuevas y olvida las borradas. */
  sync(ids: string[]) {
    const known = Object.fromEntries(Object.entries(this.#map).map(([id, i]) => [id, i?.biome]));
    if (ids.length === Object.keys(known).length && ids.every((id) => known[id])) return;
    const biomes = assignBiomes(ids, known);
    this.#save(Object.fromEntries(ids.map((id) => [id, { biome: biomes[id], seed: this.#map[id]?.seed ?? id }])));
  }

  set(id: string, island: Island) {
    this.#save({ ...this.#map, [id]: island });
  }

  /** Otra isla: siguiente bioma y terreno nuevo. */
  reroll(id: string) {
    this.set(id, randomIsland(this.of(id).biome));
  }

  #save(map: Record<string, Island>) {
    this.#map = map;
    localStorage.setItem(KEY, JSON.stringify(map));
  }
}

export const islands = new Islands();
