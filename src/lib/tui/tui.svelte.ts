// Modo terminal oculto: teclear «sudo» en cualquier sitio que no sea un campo de texto cambia
// la ventana por una al estilo de una TUI. Se sale con `q` o `:q`. Se recuerda al cerrar el launcher.
import { wordWatcher } from "./word";

class Tui {
  on = $state(localStorage.getItem("tui") === "1");
  #typed = wordWatcher("sudo", 1000);

  /** Una tecla pulsada fuera de los campos de texto. Devuelve `true` si ha entrado en el modo. */
  key(e: KeyboardEvent): boolean {
    if (this.on || !this.#typed(e.key, performance.now())) return false;
    this.set(true);
    return true;
  }

  set(on: boolean) {
    this.on = on;
    localStorage.setItem("tui", on ? "1" : "0");
  }
}

export const tui = new Tui();

/** La tecla va para un campo de texto o hay un diálogo o menú encima. */
export function busyKeyboard(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  return !!t?.closest?.("input:not([type=checkbox], [type=range]), textarea, select") || !!document.querySelector(".backdrop, .menu, .account-menu");
}
