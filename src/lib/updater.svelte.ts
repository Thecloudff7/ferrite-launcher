import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { api } from "$lib/api";

type Phase = "idle" | "checking" | "available" | "downloading" | "ready" | "uptodate" | "error";

/** Estado de las actualizaciones automáticas, compartido entre el aviso y Ajustes. */
class Updater {
  phase = $state<Phase>("idle");
  version = $state("");
  notes = $state("");
  /** 0..1, o `null` si el servidor no dio el tamaño. */
  progress = $state<number | null>(null);
  error = $state("");
  dismissed = $state(false);
  /** Instalado con un gestor de paquetes (AUR): las versiones nuevas llegan por ahí. */
  managed = $state(false);
  #update: Update | null = null;

  /** Busca una versión nueva. Con `silent` no avisa si no hay nada ni si falla (comprobación al arrancar). */
  async check(silent = false) {
    if (this.phase === "checking" || this.phase === "downloading" || this.phase === "ready") return;
    // Con el aviso ya mostrado, las comprobaciones silenciosas no lo pisan ni lo reinician.
    if (silent && this.phase === "available") return;
    this.phase = "checking";
    this.error = "";
    try {
      this.managed = await api.systemPackage();
      if (this.managed) {
        this.phase = "idle";
        return;
      }
      const update = await check();
      if (update) {
        this.#update = update;
        this.version = update.version;
        this.notes = update.body ?? "";
        this.dismissed = false;
        this.phase = "available";
      } else {
        this.phase = silent ? "idle" : "uptodate";
      }
    } catch (e) {
      this.error = String(e);
      this.phase = silent ? "idle" : "error";
    }
  }

  /** Descarga e instala la versión encontrada y reinicia el launcher. */
  async install() {
    if (!this.#update || this.phase === "downloading") return;
    this.phase = "downloading";
    this.progress = 0;
    this.error = "";
    let total = 0;
    let got = 0;
    try {
      await this.#update.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? 0;
        else if (ev.event === "Progress") {
          got += ev.data.chunkLength;
          this.progress = total ? Math.min(got / total, 1) : null;
        }
      });
      this.phase = "ready";
      await relaunch();
    } catch (e) {
      this.error = String(e);
      this.phase = "error";
    }
  }
}

export const updater = new Updater();
