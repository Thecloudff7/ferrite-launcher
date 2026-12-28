/** Cuenta clics seguidos: devuelve `true` al llegar a `needed`. Si pasa más de `gap` ms entre dos, vuelve a empezar. */
export function tapCounter(needed: number, gap: number) {
  let count = 0;
  let last = -Infinity;
  return (now: number) => {
    count = now - last > gap ? 1 : count + 1;
    last = now;
    if (count < needed) return false;
    count = 0;
    last = -Infinity;
    return true;
  };
}
