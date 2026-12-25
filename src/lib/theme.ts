// Paletas de Estantería: cambian el fondo de la aplicación y el acento. El color de
// cada instancia no depende de la paleta (ver tint.svelte.ts).
export type ThemeId = "oxide" | "garnet" | "basalt";

export const THEMES: { id: ThemeId; name: string; color: string; ground: string }[] = [
  { id: "oxide", name: "Óxido", color: "#ff8552", ground: "#10272d" },
  { id: "garnet", name: "Granate", color: "#f3bd4e", ground: "#2b1119" },
  { id: "basalt", name: "Basalto", color: "#efece4", ground: "#1c1c1e" },
];

const KEY = "theme";

export function savedTheme(): ThemeId {
  const v = localStorage.getItem(KEY);
  return THEMES.some((t) => t.id === v) ? (v as ThemeId) : "oxide";
}

/** Aplica la paleta a toda la app (diálogos incluidos) y la recuerda. */
export function applyTheme(id: ThemeId) {
  document.documentElement.dataset.theme = id;
  localStorage.setItem(KEY, id);
}
