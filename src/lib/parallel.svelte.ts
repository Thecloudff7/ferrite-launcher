// Cuántos mods de CurseForge se bajan a la vez en el navegador interno. Se recuerda al cerrar
// el launcher.
const KEY = "manual-parallel";
export const PARALLEL_OPTIONS = [1, 2, 3, 4];

class Parallel {
  #value = $state(PARALLEL_OPTIONS.find((n) => String(n) === localStorage.getItem(KEY)) ?? 1);

  get value() {
    return this.#value;
  }

  set value(n: number) {
    this.#value = n;
    localStorage.setItem(KEY, String(n));
  }
}

export const parallel = new Parallel();
