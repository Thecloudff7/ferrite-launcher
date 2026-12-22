/** Cada cuánto se busca una versión nueva con el launcher abierto. */
export const CHECK_INTERVAL_MS = 45 * 60 * 1000;
/** Al volver el foco no se repite la comprobación si la última es más reciente que esto. */
export const FOCUS_MIN_GAP_MS = 10 * 60 * 1000;

export interface UpdateWatchDeps {
  /** Comprobación silenciosa (no avisa si no hay nada ni si falla). */
  check: () => void | Promise<void>;
  intervalMs?: number;
  minGapMs?: number;
  now?: () => number;
  setInterval?: (fn: () => void, ms: number) => unknown;
  clearInterval?: (id: unknown) => void;
  /** Se llama con un callback que debe ejecutarse al recuperar el foco o volver a ser visible la ventana. */
  onFocus?: (fn: () => void) => () => void;
}

/**
 * Comprueba actualizaciones al arrancar, de forma periódica y al volver a la ventana.
 * Devuelve la función que lo detiene.
 */
export function startUpdateWatch(deps: UpdateWatchDeps): () => void {
  const now = deps.now ?? Date.now;
  const intervalMs = deps.intervalMs ?? CHECK_INTERVAL_MS;
  const minGapMs = deps.minGapMs ?? FOCUS_MIN_GAP_MS;
  const setIv = deps.setInterval ?? ((fn, ms) => globalThis.setInterval(fn, ms));
  const clearIv = deps.clearInterval ?? ((id) => globalThis.clearInterval(id as number));
  const onFocus = deps.onFocus ?? defaultOnFocus;

  let last = now();
  const run = () => {
    last = now();
    void Promise.resolve(deps.check()).catch(() => {});
  };

  run();
  const timer = setIv(run, intervalMs);
  const off = onFocus(() => {
    if (now() - last >= minGapMs) run();
  });
  return () => {
    clearIv(timer);
    off();
  };
}

function defaultOnFocus(fn: () => void): () => void {
  const onVisible = () => {
    if (document.visibilityState === "visible") fn();
  };
  window.addEventListener("focus", fn);
  document.addEventListener("visibilitychange", onVisible);
  return () => {
    window.removeEventListener("focus", fn);
    document.removeEventListener("visibilitychange", onVisible);
  };
}
