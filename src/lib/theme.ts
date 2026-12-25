// Paletas de Ferrite: cambian superficies y acento (los colores están en src/app.css), nunca el layout.
export type ThemeId = "amber" | "steel" | "graphite";

export const THEMES: { id: ThemeId; name: string }[] = [
  { id: "amber", name: "Ámbar" },
  { id: "steel", name: "Azul acero" },
  { id: "graphite", name: "Grafito" },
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
