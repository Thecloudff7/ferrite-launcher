// Paletas: cambian el acento y el tono de las superficies (ver app.css), nunca el layout.
export type ThemeId = "world" | "grass" | "amber" | "steel" | "graphite";

export const THEMES: { id: ThemeId; name: string; color: string; selection: string }[] = [
  { id: "world", name: "Según la instancia", color: "#5fae3c", selection: "#1c3f6b" },
  { id: "grass", name: "Hierba y tierra", color: "#5fae3c", selection: "#32271f" },
  { id: "amber", name: "Noche ámbar", color: "#f4b860", selection: "#222a3f" },
  { id: "steel", name: "Azul acero", color: "#8cc4ff", selection: "#1d3040" },
  { id: "graphite", name: "Grafito", color: "#e6e6e3", selection: "#2b2c2f" },
];

const KEY = "colors";

export function savedTheme(): ThemeId {
  // Las claves de antes guardaban su valor por defecto aunque nadie lo eligiera: ese no cuenta
  const before = (key: string, byDefault: string) => {
    const v = localStorage.getItem(key);
    return v === byDefault ? "world" : v;
  };
  const v = localStorage.getItem(KEY) ?? before("palette", "grass") ?? before("theme", "amber");
  return THEMES.some((t) => t.id === v) ? (v as ThemeId) : "world";
}

/** Aplica la paleta a toda la app (diálogos incluidos) y la recuerda. */
export function applyTheme(id: ThemeId) {
  document.documentElement.dataset.theme = id;
  localStorage.setItem(KEY, id);
}
