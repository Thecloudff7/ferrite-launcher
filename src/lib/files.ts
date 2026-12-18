import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";

const PACK_EXT = /\.(mrpack|zip)$/i;

export const isPack = (path: string) => PACK_EXT.test(path);
export const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** Nombre legible a partir del archivo: "GT_New_Horizons_2.9.3.zip" → "GT New Horizons 2.9.3". */
export const packName = (path: string) =>
  baseName(path)
    .replace(PACK_EXT, "")
    .replace(/[_+]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 70);

/** Diálogo nativo para elegir un modpack. Devuelve la ruta o `null`. */
export async function pickPack(): Promise<string | null> {
  const res = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "Modpacks (.mrpack, .zip)", extensions: ["mrpack", "zip"] }],
  });
  return typeof res === "string" ? res : null;
}

/** Diálogo nativo para elegir mods o packs (varios a la vez). */
export async function pickContent(mods: boolean): Promise<string[]> {
  const res = await open({
    multiple: true,
    directory: false,
    filters: [mods ? { name: "Mods (.jar)", extensions: ["jar", "zip", "litemod"] } : { name: "Packs (.zip)", extensions: ["zip"] }],
  });
  return Array.isArray(res) ? res : typeof res === "string" ? [res] : [];
}

/**
 * Arrastrar archivos a la ventana. Tauri da la ruta real (el navegador no),
 * así se pueden importar zips enormes sin cargarlos en memoria.
 * Devuelve la función para dejar de escuchar.
 */
export function onFileDrop(h: {
  hover?: (on: boolean) => void;
  drop?: (path: string) => void;
  /** Todas las rutas soltadas (si se da, se usa en vez de `drop`). */
  dropAll?: (paths: string[]) => void;
}): () => void {
  let un: (() => void) | null = null;
  let stopped = false;
  getCurrentWebview()
    .onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") h.hover?.(true);
      else if (p.type === "leave") h.hover?.(false);
      else if (p.type === "drop") {
        h.hover?.(false);
        if (h.dropAll) h.dropAll(p.paths);
        else if (p.paths[0]) h.drop?.(p.paths[0]);
      }
    })
    .then((f) => (stopped ? f() : (un = f)))
    .catch(() => {});
  return () => {
    stopped = true;
    un?.();
  };
}

/** Diálogo nativo para elegir una carpeta. Devuelve la ruta o `null`. */
export async function pickFolder(defaultPath?: string): Promise<string | null> {
  const res = await open({ multiple: false, directory: true, defaultPath: defaultPath || undefined });
  return typeof res === "string" ? res : null;
}
