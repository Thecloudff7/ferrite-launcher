// Estado compartido de la biblioteca: lo usan la cuadrícula, la ficha
// de la instancia, la consola y los avisos.
import { listen } from "@tauri-apps/api/event";
import { instancesApi as api, type GameExit, type GameLog, type Instance, type LaunchProgress } from "$lib/api";
import { STAGES, percent } from "$lib/stages";

export const NO_GROUP = "Sin grupo";
export const ALL = "__all";
export const FAVORITES = "__fav";
const MAX_LOG_LINES = 2000;

/** Mundo: la elegida a pantalla completa y las demás en una tira. */
export type Layout = "world" | "grid" | "list";
// Clave nueva: la de antes ("layout") se guardaba sin que existiera la vista Mundo
const LAYOUT_KEY = "view";
const savedLayout = (): Layout => {
  const v = localStorage.getItem(LAYOUT_KEY);
  return v === "grid" || v === "list" ? v : "world";
};

class Library {
  instances = $state<Instance[]>([]);
  /** La lista ya se ha leído: vacía significa que no hay instancias. */
  loaded = $state(false);
  error = $state("");
  /** Último aviso; se muestra unos segundos. */
  status = $state("Preparado");

  selectedId = $state<string | null>(null);
  group = $state<string>(ALL);
  query = $state("");
  layout = $state<Layout>(savedLayout());

  progress = $state<Record<string, LaunchProgress>>({});
  running = $state<Record<string, boolean>>({});
  logs = $state<Record<string, string[]>>({});
  /** Instancia cuyo registro enseña la consola. */
  consoleId = $state<string | null>(null);
  /** Sube en cada lanzamiento para que la ventana lleve la consola al frente. */
  launches = $state(0);

  get selected(): Instance | undefined {
    return this.instances.find((i) => i.id === this.selectedId) ?? this.visible[0] ?? this.instances[0];
  }

  get consoleInstance(): Instance | undefined {
    return this.instances.find((i) => i.id === this.consoleId) ?? this.selected;
  }

  get groupNames(): string[] {
    return [...new Set(this.instances.map((i) => i.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  }

  /** Grupos del filtro; "Sin grupo" al final si hace falta. */
  get filterGroups(): string[] {
    return this.instances.some((i) => !i.group) ? [...this.groupNames, NO_GROUP] : this.groupNames;
  }

  inGroup(inst: Instance, group: string) {
    if (group === ALL) return true;
    if (group === FAVORITES) return !!inst.favorite;
    return (inst.group ?? NO_GROUP) === group;
  }

  count(group: string) {
    return this.instances.filter((i) => this.inGroup(i, group)).length;
  }

  get visible(): Instance[] {
    const q = this.query.trim().toLowerCase();
    return this.instances.filter(
      (i) => this.inGroup(i, this.group) && (!q || `${i.name} ${i.version} ${loaderText(i)}`.toLowerCase().includes(q)),
    );
  }

  /** Actividad en curso (preparando o jugando) para el aviso flotante. */
  get activity(): { id: string; name: string; label: string; pct: number | null } | null {
    const id = Object.keys(this.progress)[0] ?? Object.keys(this.running).find((k) => this.running[k]);
    const inst = this.instances.find((i) => i.id === id);
    if (!inst || !id) return null;
    const p = this.progress[id];
    return { id, name: inst.name, label: p ? STAGES[p.stage] : "Jugando", pct: p ? percent(p) : null };
  }

  setLayout(l: Layout) {
    this.layout = l;
    localStorage.setItem(LAYOUT_KEY, l);
  }

  async guard(task: () => Promise<void>) {
    this.error = "";
    try {
      await task();
    } catch (e) {
      this.error = String(e);
      this.status = "Error";
    }
  }

  async refresh() {
    await this.guard(async () => {
      this.instances = await api.list();
      this.loaded = true;
    });
  }

  /** Sustituye la lista y selecciona la instancia nueva, si la hay. */
  adopt(list: Instance[]) {
    const before = new Set(this.instances.map((i) => i.id));
    this.instances = list;
    const fresh = list.find((i) => !before.has(i.id));
    if (fresh) {
      this.selectedId = fresh.id;
      this.group = ALL;
      this.query = "";
    }
    return fresh;
  }

  async duplicate(inst: Instance) {
    await this.guard(async () => {
      this.adopt(await api.copy(inst.id, `${inst.name} (copia)`));
      this.status = "Instancia duplicada";
    });
  }

  async remove(inst: Instance) {
    await this.guard(async () => {
      this.instances = await api.remove(inst.id);
      if (this.selectedId === inst.id) this.selectedId = null;
      this.status = `«${inst.name}» borrada`;
    });
  }

  async toggleFavorite(inst: Instance) {
    await this.guard(async () => {
      this.instances = await api.update(inst.id, { favorite: !inst.favorite });
    });
  }

  async openFolder(inst: Instance) {
    await this.guard(() => api.openFolder(inst.id));
  }

  async play(inst: Instance) {
    this.selectedId = inst.id;
    this.consoleId = inst.id;
    this.logs[inst.id] = [];
    this.running[inst.id] = true;
    this.launches++;
    await this.guard(async () => {
      try {
        await api.launch(inst.id);
      } catch (e) {
        this.running[inst.id] = false;
        throw e;
      } finally {
        delete this.progress[inst.id];
      }
    });
  }

  async kill(inst: Instance) {
    await this.guard(async () => {
      await api.kill(inst.id);
      this.status = `Cerrando ${inst.name}…`;
    });
  }

  pushLog(id: string, line: string) {
    const list = this.logs[id] ?? (this.logs[id] = []);
    list.push(line);
    if (list.length > MAX_LOG_LINES) list.splice(0, list.length - MAX_LOG_LINES);
  }

  /** Escucha los eventos del motor. Devuelve la función para dejar de escuchar. */
  listen() {
    const unlisten = [
      listen<LaunchProgress>("launch-progress", (e) => {
        this.progress[e.payload.instance_id] = e.payload;
      }),
      listen<GameLog>("game-log", (e) => {
        const id = e.payload.instance_id;
        this.pushLog(id, e.payload.line);
      }),
      listen<GameExit>("game-exit", (e) => {
        const { instance_id, code } = e.payload;
        this.running[instance_id] = false;
        delete this.progress[instance_id];
        this.pushLog(instance_id, `[launcher] El juego se cerró (código ${code ?? "?"})`);
        this.status = code === 0 || code === null ? "Juego cerrado" : `El juego terminó con código ${code}`;
        api.list().then((l) => (this.instances = l));
      }),
    ];
    return () => unlisten.forEach((p) => p.then((f) => f()));
  }
}

function loaderText(i: Instance) {
  if (i.custom) return i.custom.loader ?? "";
  return i.loader?.kind ?? "vanilla";
}

export const lib = new Library();
