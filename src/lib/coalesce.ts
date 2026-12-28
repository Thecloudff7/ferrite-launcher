/**
 * Evita que `task` se ejecute dos veces a la vez sin perder peticiones: si se pide mientras
 * hay una en marcha, se repite una vez al terminar para recoger los cambios nuevos.
 */
export function coalesce(task: () => Promise<void>): () => Promise<void> {
  let current: Promise<void> | null = null;
  let again = false;

  async function run() {
    try {
      do {
        again = false;
        await task();
      } while (again);
    } finally {
      current = null;
    }
  }

  return () => {
    if (current) {
      again = true;
      return current;
    }
    return (current = run());
  };
}
