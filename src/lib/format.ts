import type { Instance, LoaderSpec } from "$lib/api";

/** "Hace 2 h", "Ayer"… a partir de segundos Unix. */
export function ago(secs: number | null): string {
  if (!secs) return "Nunca";
  const d = Date.now() / 1000 - secs;
  if (d < 60) return "Ahora mismo";
  if (d < 3600) return `Hace ${Math.floor(d / 60)} min`;
  if (d < 86400) return `Hace ${Math.floor(d / 3600)} h`;
  const days = Math.floor(d / 86400);
  if (days === 1) return "Ayer";
  if (days < 7) return `Hace ${days} días`;
  if (days < 30) return `Hace ${Math.floor(days / 7)} sem.`;
  return new Date(secs * 1000).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

export function date(secs: number): string {
  return new Date(secs * 1000).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

export function gb(mb: number): string {
  return `${(Math.round((mb / 1024) * 2) / 2).toLocaleString("es-ES")} GB`;
}

export function compact(n: number): string {
  if (n >= 1e6) return `${(n / 1e6).toLocaleString("es-ES", { maximumFractionDigits: 1 })} M`;
  if (n >= 1e3) return `${Math.round(n / 1e3)} k`;
  return String(Math.round(n));
}

const KIND_NAMES = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" } as const;

export function loaderName(l: LoaderSpec | null): string {
  return l ? KIND_NAMES[l.kind] : "Vanilla";
}

export function loaderClass(l: LoaderSpec | null): string {
  return l ? l.kind : "vanilla";
}

/** Loader de una instancia, también de las importadas con perfil propio. */
export function instLoader(inst: Instance): { name: string; full: string; cls: string } {
  if (inst.custom) {
    const name = inst.custom.loader ?? "Personalizado";
    const full = inst.custom.loader_version ? `${name} ${inst.custom.loader_version}` : name;
    return { name, full, cls: inst.custom.loader?.toLowerCase() ?? "vanilla" };
  }
  const name = loaderName(inst.loader);
  return { name, full: inst.loader ? `${name} ${inst.loader.version}` : name, cls: loaderClass(inst.loader) };
}

/** "12,3 MB", "850 KB", "1,2 GB". */
export function bytes(n: number): string {
  const opts = { maximumFractionDigits: 1 };
  if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toLocaleString("es-ES", opts)} GB`;
  if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toLocaleString("es-ES", opts)} MB`;
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

/** "2 h 15 min", "45 min", "30 s". Segundos de entrada. */
export function duration(secs: number): string {
  if (secs < 60) return `${Math.round(secs)} s`;
  const m = Math.round(secs / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  const r = m % 60;
  if (h >= 100) return `${h.toLocaleString("es-ES")} h`;
  return r ? `${h} h ${r} min` : `${h} h`;
}
