// Logo de cada instancia: el del modpack (o el que se le haya puesto) y, si no tiene, un
// bloque distinto para cada una. Se pide una sola vez por instancia.
import { instancesApi } from "$lib/api";
import { BLOCKS, blockKind, blockLogo, freeBlock, type BlockKind, type InstanceBlock } from "$lib/blocks";
import { lib } from "$lib/library.svelte";

export type Logo = { src: string; own: boolean };

const blockOf = (kind: BlockKind): Logo => ({ src: blockLogo(kind), own: false });

/** El bloque que representa a un loader, para lo que aún no es una instancia. */
export const defaultLogo = (loader: string | null | undefined) => blockOf(blockKind(loader));

/** Lo que se espera a que aparezca el logo del modpack antes de enseñar un bloque. */
const PATIENCE = 1200;

class Logos {
  #own = $state<Record<string, string | null>>({});
  #asked = new Set<string>();
  /** Instancias a las que se les ha cambiado el icono: ya no vale lo que se estuviera buscando. */
  #changed = new Set<string>();
  /** Bloque de cada instancia sin logo. Se guarda para que no cambie de un día a otro. */
  #blocks: Record<string, string> = readBlocks();

  /** `null` mientras carga, para no enseñar un bloque que enseguida cambiaría. */
  of(id: string): Logo | null {
    if (!this.#asked.has(id)) {
      this.#asked.add(id);
      this.#load(id);
    }
    const own = this.#own[id];
    if (own === undefined) return null;
    return own ? { src: own, own: true } : this.#block(id);
  }

  /** El bloque que le tocará a la próxima instancia sin logo. */
  next(): Logo {
    return blockOf(this.#free());
  }

  /** El logo de `id` ha cambiado (o se quitó, con `null`). */
  set(id: string, url: string | null) {
    this.#asked.add(id);
    this.#changed.add(id);
    this.#own[id] = url;
  }

  async #load(id: string) {
    const put = (url: string | null) => { if (!this.#changed.has(id)) this.#own[id] = url; };
    const url = await instancesApi.icon(id).catch(() => null);
    if (url) return put(url);
    const timer = setTimeout(() => put(null), PATIENCE);
    const found = await instancesApi.findIcon(id).catch(() => null);
    clearTimeout(timer);
    put(found);
  }

  /** El menos repetido entre las instancias que hay ahora mismo sin logo. */
  #free(): InstanceBlock {
    return freeBlock(lib.instances.filter((i) => this.#own[i.id] === null).map((i) => this.#blocks[i.id]));
  }

  #block(id: string): Logo {
    let kind = BLOCKS.find((k) => k === this.#blocks[id]);
    if (!kind) {
      this.#blocks[id] = kind = this.#free();
      localStorage.setItem("blocks", JSON.stringify(this.#blocks));
    }
    return blockOf(kind);
  }
}

function readBlocks(): Record<string, string> {
  try {
    return JSON.parse(localStorage.getItem("blocks") ?? "{}") ?? {};
  } catch {
    return {};
  }
}

export const logos = new Logos();
