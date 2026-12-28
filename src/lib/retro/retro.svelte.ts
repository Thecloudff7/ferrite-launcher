// Modo retro oculto: siete clics seguidos en el logo cambian la ventana por una al estilo
// de Prism Launcher, y otros siete la devuelven. Se recuerda al cerrar el launcher.
import { tapCounter } from "./taps";

class Retro {
  on = $state(localStorage.getItem("retro") === "1");
  /** El gato del fondo, como el de Prism. */
  cat = $state(localStorage.getItem("retro-cat") === "1");
  #tap = tapCounter(7, 1000);

  /** Un clic en el logo. Devuelve `true` si ha cambiado el modo. */
  tap(): boolean {
    if (!this.#tap(performance.now())) return false;
    this.toggle();
    return true;
  }

  toggle() {
    this.on = !this.on;
    localStorage.setItem("retro", this.on ? "1" : "0");
  }

  toggleCat() {
    this.cat = !this.cat;
    localStorage.setItem("retro-cat", this.cat ? "1" : "0");
  }
}

export const retro = new Retro();
