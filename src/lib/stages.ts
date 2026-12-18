import type { LaunchProgress, Stage } from "$lib/api";

export const STAGES: Record<Stage, string> = {
  version: "Descargando el juego",
  java: "Descargando Java",
  loader: "Instalando el loader",
  libraries: "Descargando librerías",
  natives: "Preparando nativos",
  assets: "Descargando assets",
};

/** Orden en el que el backend recorre las fases (ver launcher-core/src/install.rs). */
export const STAGE_ORDER: Stage[] = ["version", "java", "loader", "libraries", "natives", "assets"];

export const STEP_TITLES: Record<Stage, string> = {
  version: "Versión",
  java: "Java",
  loader: "Loader",
  libraries: "Librerías",
  natives: "Nativos",
  assets: "Assets",
};

export function percent(p: LaunchProgress) {
  return p.total ? Math.round((p.done / p.total) * 100) : 0;
}
