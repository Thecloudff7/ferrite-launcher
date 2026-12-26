// Logo de cada instancia: el del modpack (o el que se le haya puesto) y, si no tiene,
// el bloque de su loader. Se pide una sola vez por instancia.
import { instancesApi, type Instance } from "$lib/api";
import { blockKind, blockLogo } from "$lib/blocks";
import { lib } from "$lib/library.svelte";

export type Logo = { src: string; own: boolean };

/** El bloque que representa a una instancia sin logo propio. */
export function defaultLogo(loader: string | null | undefined): Logo {
  return { src: blockLogo(blockKind(loader)), own: false };
}

export const loaderOf = (inst: Instance | undefined) => inst?.custom?.loader ?? inst?.loader?.kind;

class Logos {
  #own = $state<Record<string, string | null>>({});
  #asked = new Set<string>();

  /** `null` mientras carga, para no enseñar un bloque que enseguida cambiaría. */
  of(id: string): Logo | null {
    if (!this.#asked.has(id)) {
      this.#asked.add(id);
      instancesApi.icon(id).catch(() => null).then((url) => { if (!(id in this.#own)) this.#own[id] = url; });
    }
    const own = this.#own[id];
    if (own === undefined) return null;
    return own ? { src: own, own: true } : defaultLogo(loaderOf(lib.instances.find((i) => i.id === id)));
  }

  /** El logo de `id` ha cambiado (o se quitó, con `null`). */
  set(id: string, url: string | null) {
    this.#asked.add(id);
    this.#own[id] = url;
  }
}

export const logos = new Logos();
