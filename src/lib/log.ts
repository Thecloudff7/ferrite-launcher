// Lectura de las líneas del registro del juego: la usan la consola y el modo terminal.
export type Level = "info" | "warn" | "error" | "launcher";

export function level(line: string): Level {
  if (line.startsWith("[launcher]")) return "launcher";
  if (/\/(ERROR|FATAL)\]|\bERROR\b|Exception|^\s+at /.test(line)) return "error";
  if (/\/WARN\]|\bWARN(ING)?\b/.test(line)) return "warn";
  return "info";
}

/** "[12:00:01] [Render thread/INFO]: mensaje" → prefijo atenuado + mensaje. */
export function split(line: string): [string, string] {
  const m = /^(\[[^\]]*\]\s*\[[^\]]*\]:?)\s?(.*)$/.exec(line);
  return m ? [m[1], m[2]] : ["", line];
}
