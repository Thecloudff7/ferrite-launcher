// Paletas de Colección: solo cambian los tokens de acento, nunca el layout.
export type ThemeId = "amber" | "emerald" | "steel" | "graphite";

export const THEMES: { id: ThemeId; name: string; color: string; selection: string }[] = [
  { id: "amber", name: "Ámbar", color: "#e4b66e", selection: "#3b3326" },
  { id: "emerald", name: "Esmeralda", color: "#76d2a4", selection: "#283d34" },
  { id: "steel", name: "Azul acero", color: "#9ebbdc", selection: "#303a48" },
  { id: "graphite", name: "Grafito", color: "#dddeda", selection: "#3a3b3b" },
];

const KEY = "theme";

export function savedTheme(): ThemeId {
  const v = localStorage.getItem(KEY);
  return THEMES.some((t) => t.id === v) ? (v as ThemeId) : "amber";
}

/** Aplica la paleta a toda la app (diálogos incluidos) y la recuerda. */
export function applyTheme(id: ThemeId) {
  document.documentElement.dataset.theme = id;
  localStorage.setItem(KEY, id);
}
