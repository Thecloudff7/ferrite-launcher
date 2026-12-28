/** Avisa al teclear `word` seguida: devuelve `true` con la última letra. Una pausa de más de `gap` ms la olvida. */
export function wordWatcher(word: string, gap: number) {
  let typed = "";
  let last = -Infinity;
  return (key: string, now: number) => {
    // Mayús, flechas y demás no son letras y no cortan la palabra
    if (key.length !== 1) return false;
    typed = ((now - last > gap ? "" : typed) + key.toLowerCase()).slice(-word.length);
    last = now;
    if (typed !== word) return false;
    typed = "";
    return true;
  };
}
