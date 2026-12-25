// Paletas: cambian el acento y el tono de las superficies (ver app.css), nunca el layout.
export type ThemeId = "amber" | "steel" | "graphite";

export const THEMES: { id: ThemeId; name: string; color: string; selection: string }[] = [
  { id: "amber", name: "Ámbar", color: "#f4b860", selection: "#222a3f" },
  { id: "steel", name: "Azul acero", color: "#8cc4ff", selection: "#1d3040" },
  { id: "graphite", name: "Grafito", color: "#e6e6e3", selection: "#2b2c2f" },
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
