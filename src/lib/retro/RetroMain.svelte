<script lang="ts">
  // Ventana principal del modo retro: barra de herramientas arriba, instancias por grupos en
  // el centro, acciones a la derecha y barra de estado, con la disposición de Prism Launcher.
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Avatar from "$lib/Avatar.svelte";
  import ContextMenu, { type MenuItem } from "$lib/ContextMenu.svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import { instancesApi as api, statsApi, type Account, type Instance, type StatsItem } from "$lib/api";
  import { duration, instLoader } from "$lib/format";
  import { lib, NO_GROUP } from "$lib/library.svelte";
  import { percent, STAGES } from "$lib/stages";
  import { updater } from "$lib/updater.svelte";
  import RetroCat from "./RetroCat.svelte";
  import RetroIcon, { type RetroIconName } from "./RetroIcon.svelte";
  import RetroPrompt, { type Prompt } from "./RetroPrompt.svelte";
  import { retro } from "./retro.svelte";

  type Page = "console" | "stats" | "settings" | "accounts" | "content" | "backups";
  let {
    accounts,
    accountError,
    onopen,
    onedit,
    oncreate,
    onaccount,
  }: {
    accounts: Account[];
    accountError: string;
    onopen: (page: Page) => void;
    onedit: (inst: Instance) => void;
    oncreate: () => void;
    onaccount: (uuid: string) => void;
  } = $props();

  const active = $derived(accounts.find((a) => a.active));
  const inst = $derived(lib.instances.find((i) => i.id === lib.selectedId));
  const busy = $derived(inst ? lib.progress[inst.id] : undefined);
  const running = $derived(!!inst && !!lib.running[inst.id]);

  // ---- Grupos: los que no tienen van primero, como en Prism ----
  let collapsed = $state<string[]>(readCollapsed());
  const byName = (a: Instance, b: Instance) => a.name.localeCompare(b.name, "es", { numeric: true });
  const groups = $derived(
    ["", ...lib.groupNames]
      .map((g) => ({ id: g, items: lib.instances.filter((i) => (i.group ?? "") === g).sort(byName) }))
      .filter((g) => g.items.length),
  );
  const shown = $derived(groups.filter((g) => !collapsed.includes(g.id)).flatMap((g) => g.items));

  function readCollapsed(): string[] {
    try {
      const v = JSON.parse(localStorage.getItem("retro-collapsed") ?? "[]");
      return Array.isArray(v) ? v : [];
    } catch {
      return [];
    }
  }

  function toggleGroup(id: string) {
    collapsed = collapsed.includes(id) ? collapsed.filter((g) => g !== id) : [...collapsed, id];
    localStorage.setItem("retro-collapsed", JSON.stringify(collapsed));
  }

  // Siempre hay una elegida, como en la biblioteca normal
  $effect(() => {
    if (!inst && groups.length) lib.selectedId = groups[0].items[0].id;
  });

  // ---- Tiempo jugado para la barra de estado ----
  let stats = $state<StatsItem[]>([]);
  const total = $derived(stats.reduce((n, s) => n + s.total_secs, 0));
  const played = $derived(inst ? (stats.find((s) => s.key === (inst.cloud_id ?? inst.id))?.total_secs ?? 0) : 0);
  onMount(() => {
    const load = () => statsApi.get().then((s) => (stats = s.items)).catch(() => {});
    load();
    // El tiempo se guarda justo después de cerrarse el juego
    const un = listen("game-exit", () => setTimeout(load, 600));
    return () => un.then((f) => f());
  });

  const status = $derived.by(() => {
    const act = lib.activity;
    if (act) return `${act.name}: ${act.label}${act.pct !== null ? ` (${act.pct}%)` : ""}`;
    if (updater.phase === "checking") return "Buscando actualizaciones…";
    if (updater.phase === "uptodate") return "Ya tienes la última versión";
    if (updater.phase === "error") return `No se pudo buscar actualizaciones: ${updater.error}`;
    if (!inst) return lib.instances.length ? "Ninguna instancia elegida" : "";
    return `Minecraft ${inst.version} con ${instLoader(inst).full}, ${played ? `jugado ${duration(played)}` : "sin jugar"}`;
  });

  // ---- Diálogos ----
  let prompt = $state<Prompt | null>(null);
  const failure = $derived(lib.error || accountError);
  let seenFailure = $state("");
  $effect(() => {
    if (!failure) seenFailure = "";
  });
  const warning = $derived<Prompt | null>(failure && failure !== seenFailure ? { title: "Error", text: failure } : null);

  function changeGroup(i: Instance) {
    prompt = {
      title: "Cambiar grupo",
      text: "Nombre del grupo (vacío: sin grupo)",
      input: { value: i.group ?? "", options: lib.groupNames },
      action: {
        label: "Aceptar",
        run: (group) => lib.guard(async () => { lib.instances = await api.update(i.id, { group }); }),
      },
    };
  }

  function renameGroup(from: string) {
    prompt = {
      title: "Renombrar grupo",
      text: `Nuevo nombre para «${from}» (vacío: desagrupar)`,
      input: { value: from },
      action: {
        label: "Aceptar",
        run: (to) => lib.guard(async () => { lib.instances = await api.renameGroup(from, to); }),
      },
    };
  }

  function copy(i: Instance) {
    prompt = {
      title: "Copiar instancia",
      text: "Nombre de la copia",
      input: { value: `${i.name} (copia)`, required: true },
      action: {
        label: "Copiar",
        run: (name) => lib.guard(async () => { lib.adopt(await api.copy(i.id, name)); }),
      },
    };
  }

  function remove(i: Instance) {
    prompt = {
      title: "Borrar instancia",
      text: `¿Borrar «${i.name}»?\n\nSe borra también su carpeta, con los mundos y los mods. No se puede deshacer.`,
      action: { label: "Borrar", run: () => lib.remove(i) },
    };
  }

  function launch(i: Instance) {
    if (!active) onopen("accounts");
    else if (!lib.running[i.id]) lib.play(i);
  }

  // ---- Menús ----
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  function dropdown(e: MouseEvent, items: MenuItem[]) {
    // La ventana cierra los menús con cualquier clic: este no debe llegar
    e.stopPropagation();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 1, items };
  }

  function context(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    menu = { x: e.clientX, y: e.clientY, items };
  }

  const sub = (label: string, dir: Parameters<typeof api.openSubfolder>[1]): MenuItem => ({
    label,
    icon: "folder",
    disabled: !inst,
    onclick: () => inst && lib.guard(() => api.openSubfolder(inst.id, dir)),
  });

  const folderItems = (): MenuItem[] => [
    { label: "Carpeta de la instancia", icon: "folder-open", disabled: !inst, onclick: () => inst && lib.openFolder(inst) },
    "sep",
    sub("Mods", "mods"),
    sub("Resource packs", "resourcepacks"),
    sub("Shader packs", "shaderpacks"),
    sub("Mundos", "saves"),
    sub("Capturas", "screenshots"),
    sub("Registros", "logs"),
  ];

  const helpItems = (): MenuItem[] => [
    { label: "Estadísticas", icon: "chart", onclick: () => onopen("stats") },
    { label: "Consola", icon: "terminal", onclick: () => onopen("console") },
    "sep",
    { label: "Volver al Ferrite de siempre", icon: "back", onclick: () => retro.toggle() },
  ];

  const accountItems = (): MenuItem[] => [
    ...accounts.map((a): MenuItem => ({
      label: a.kind === "microsoft" ? a.username : `${a.username} (offline)`,
      icon: "user",
      checked: a.active,
      onclick: () => { if (!a.active) onaccount(a.uuid); },
    })),
    ...(accounts.length ? (["sep"] as const) : []),
    { label: "Gestionar cuentas…", icon: "settings", onclick: () => onopen("accounts") },
  ];

  const instanceItems = (i: Instance): MenuItem[] => [
    { label: "Lanzar", icon: "play", disabled: !!lib.running[i.id], onclick: () => launch(i) },
    { label: "Matar", icon: "stop", disabled: !lib.running[i.id] || !!lib.progress[i.id], onclick: () => lib.kill(i) },
    "sep",
    { label: "Editar…", icon: "edit", onclick: () => onedit(i) },
    { label: "Cambiar grupo…", icon: "layers", onclick: () => changeGroup(i) },
    { label: "Carpeta", icon: "folder-open", onclick: () => lib.openFolder(i) },
    { label: "Mods…", icon: "box", onclick: () => onopen("content") },
    { label: "Copias en la nube…", icon: "cloud", onclick: () => onopen("backups") },
    { label: "Copiar…", icon: "copy", disabled: !!lib.running[i.id], onclick: () => copy(i) },
    { label: "Borrar", icon: "trash", disabled: !!lib.running[i.id], onclick: () => remove(i) },
  ];

  // ---- Teclado: flechas, Intro y buscar escribiendo el principio del nombre ----
  let view = $state<HTMLDivElement>();
  let typed = "";
  let typedAt = 0;

  async function select(i: Instance | undefined) {
    if (!i) return;
    lib.selectedId = i.id;
    await tick();
    view?.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
  }

  function vertical(from: HTMLElement, dir: 1 | -1) {
    const here = from.getBoundingClientRect();
    const mid = here.left + here.width / 2;
    const cells = [...(view?.querySelectorAll<HTMLElement>("[data-id]") ?? [])]
      .map((el) => ({ el, r: el.getBoundingClientRect() }))
      .filter(({ r }) => (dir === 1 ? r.top >= here.bottom - 1 : r.bottom <= here.top + 1))
      .sort((a, b) => dir * (a.r.top - b.r.top) || Math.abs(a.r.left + a.r.width / 2 - mid) - Math.abs(b.r.left + b.r.width / 2 - mid));
    return shown.find((i) => i.id === cells[0]?.el.dataset.id);
  }

  function onkey(e: KeyboardEvent) {
    const cell = (e.target as HTMLElement).closest<HTMLElement>("[data-id]");
    if (!cell || e.ctrlKey || e.metaKey || e.altKey) return;
    const at = shown.findIndex((i) => i.id === cell.dataset.id);
    if (e.key === "ArrowRight") select(shown[at + 1]);
    else if (e.key === "ArrowLeft") select(shown[at - 1]);
    else if (e.key === "ArrowDown") select(vertical(cell, 1));
    else if (e.key === "ArrowUp") select(vertical(cell, -1));
    else if (e.key === "Enter") launch(shown[at]);
    else if (e.key === "Delete") { if (!lib.running[shown[at].id]) remove(shown[at]); }
    else if (e.key.length === 1 && (e.key !== " " || typed)) {
      typed = e.timeStamp - typedAt > 800 ? e.key : typed + e.key;
      typedAt = e.timeStamp;
      select(shown.find((i) => i.name.toLowerCase().startsWith(typed.toLowerCase())));
    } else return;
    e.preventDefault();
  }
</script>

{#snippet tool(icon: RetroIconName, label: string, onclick: (e: MouseEvent) => void, opts: { menu?: boolean; disabled?: boolean; on?: boolean; title?: string } = {})}
  <button class="tool" class:on={opts.on} aria-pressed={opts.on} aria-haspopup={opts.menu ? "menu" : undefined} disabled={opts.disabled} title={opts.title} {onclick}>
    <RetroIcon name={icon} />{label}{#if opts.menu}<span class="drop" aria-hidden="true"></span>{/if}
  </button>
{/snippet}

<div class="retro">
  <div class="toolbar" role="toolbar" aria-label="Barra principal">
    {@render tool("add", "Añadir instancia…", oncreate)}
    <span class="vsep"></span>
    {@render tool("folder", "Carpetas", (e) => dropdown(e, folderItems()), { menu: true })}
    {@render tool("settings", "Ajustes…", () => onopen("settings"))}
    {@render tool("help", "Ayuda", (e) => dropdown(e, helpItems()), { menu: true })}
    {@render tool("update", "Actualizar…", () => updater.check(), {
      disabled: updater.managed || updater.phase === "checking" || updater.phase === "downloading",
      title: updater.managed ? "Se actualiza con tu gestor de paquetes" : undefined,
    })}
    <span class="grow"></span>
    {@render tool("cat", "Miau", () => retro.toggleCat(), { on: retro.cat, title: "Un gatito peludo" })}
    <button class="tool" aria-haspopup="menu" onclick={(e) => dropdown(e, accountItems())}>
      {#if active}<Avatar uuid={active.uuid} size={20} />{:else}<RetroIcon name="user" />{/if}
      <span class="who">{active?.username ?? "Cuentas"}</span><span class="drop" aria-hidden="true"></span>
    </button>
  </div>

  <div class="middle">
    <div class="viewport">
      {#if retro.cat}<RetroCat />{/if}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="view" bind:this={view} onkeydown={onkey}>
        {#each groups as g (g.id)}
          {@const open = !collapsed.includes(g.id)}
          <section>
            <button
              class="group"
              aria-expanded={open}
              onclick={() => toggleGroup(g.id)}
              oncontextmenu={(e) => g.id && context(e, [{ label: "Renombrar grupo…", icon: "edit", onclick: () => renameGroup(g.id) }])}
            >
              <span class="arrow" class:open aria-hidden="true"></span>{g.id || NO_GROUP}<span class="line"></span>
            </button>
            {#if open}
              <div class="items">
                {#each g.items as i (i.id)}
                  {@const p = lib.progress[i.id]}
                  <button
                    class="item"
                    class:on={i.id === inst?.id}
                    data-id={i.id}
                    aria-pressed={i.id === inst?.id}
                    title={i.name}
                    onclick={() => (lib.selectedId = i.id)}
                    ondblclick={() => launch(i)}
                    oncontextmenu={(e) => { lib.selectedId = i.id; context(e, instanceItems(i)); }}
                  >
                    <span class="pic">
                      <InstanceIcon id={i.id} size={48} radius={0} />
                      {#if lib.running[i.id] && !p}<span class="badge-run"><RetroIcon name="launch" size={16} /><span class="sr-only">En juego</span></span>{/if}
                    </span>
                    <span class="caption">{i.name}</span>
                    {#if p}<span class="prog" role="progressbar" aria-label={STAGES[p.stage]} aria-valuenow={percent(p)} aria-valuemin={0} aria-valuemax={100}><i style:width={`${percent(p)}%`}></i></span>{/if}
                  </button>
                {/each}
              </div>
            {/if}
          </section>
        {:else}
          {#if lib.loaded}
            <p class="none">¡Bienvenido!<br />Pulsa «Añadir instancia» para empezar.</p>
          {/if}
        {/each}
      </div>
    </div>

    <div class="sidebar" role="toolbar" aria-orientation="vertical" aria-label="Acciones de la instancia">
      {#if inst}
        <button class="tool face" title="Editar la instancia" onclick={() => onedit(inst)}><InstanceIcon id={inst.id} size={80} radius={0} /></button>
        <button class="tool title" title="Editar la instancia" onclick={() => onedit(inst)}>{inst.name}</button>
      {:else}
        <span class="face"><RetroIcon name="mods" size={64} /></span>
        <span class="title">Sin instancia</span>
      {/if}
      <span class="hsep"></span>
      {@render tool("launch", "Lanzar", () => inst && launch(inst), { disabled: !inst || running })}
      {@render tool("kill", "Matar", () => inst && lib.kill(inst), { disabled: !running || !!busy, title: "Cierra Minecraft a la fuerza; lo no guardado se pierde" })}
      <span class="hsep"></span>
      {@render tool("edit", "Editar…", () => inst && onedit(inst), { disabled: !inst })}
      {@render tool("group", "Cambiar grupo…", () => inst && changeGroup(inst), { disabled: !inst })}
      {@render tool("folder", "Carpeta", () => inst && lib.openFolder(inst), { disabled: !inst })}
      {@render tool("mods", "Mods…", () => onopen("content"), { disabled: !inst })}
      {@render tool("backup", "Nube…", () => onopen("backups"), { disabled: !inst, title: "Copias de mundos en Google Drive" })}
      {@render tool("copy", "Copiar…", () => inst && copy(inst), { disabled: !inst || running })}
      {@render tool("delete", "Borrar", () => inst && remove(inst), { disabled: !inst || running })}
      <span class="hsep"></span>
      {@render tool("console", "Consola", () => { if (inst) lib.consoleId = inst.id; onopen("console"); }, { disabled: !inst })}
    </div>
  </div>

  <div class="statusbar">
    <span class="now" aria-live="polite" title={status}>{status}</span>
    <button class="tool" title="Ver estadísticas" onclick={() => onopen("stats")}>Tiempo total jugado: {total ? duration(total) : "nada aún"}</button>
  </div>
</div>

{#if menu}
  {#key menu}<ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />{/key}
{/if}
{#if warning}
  <RetroPrompt prompt={warning} onclose={() => (seenFailure = failure)} />
{:else if prompt}
  {#key prompt}<RetroPrompt {prompt} onclose={() => (prompt = null)} />{/key}
{/if}

<style>
  .retro { height: 100%; display: flex; flex-direction: column; background: var(--bg); user-select: none; -webkit-user-select: none; }
  .grow { flex: 1; }
  .tool, .tool:hover:not(:disabled) {
    min-height: 0; gap: 6px; padding: 4px 7px; background: transparent; border: 1px solid transparent; box-shadow: none; font-weight: 400;
  }
  .tool:hover:not(:disabled) { background: var(--control-hover); border-color: var(--edge); }
  .tool:active:not(:disabled), .tool.on, .tool.on:hover:not(:disabled) { background: var(--side); border-color: var(--edge); }
  .drop { margin-left: 2px; border: 4px solid transparent; border-top-color: currentColor; border-bottom: 0; }

  .toolbar { flex: none; display: flex; align-items: center; gap: 2px; padding: 3px 5px; border-bottom: 1px solid var(--edge); }
  .vsep { align-self: stretch; width: 1px; margin: 3px 4px; background: var(--line); }
  .who { max-width: 180px; overflow: hidden; text-overflow: ellipsis; }

  .middle { flex: 1; min-height: 0; display: flex; }
  .viewport { position: relative; flex: 1; min-width: 0; background: var(--side); }
  .view { position: relative; height: 100%; overflow-y: auto; padding: 4px 6px 12px; }
  .group, .group:hover:not(:disabled) {
    width: 100%; min-height: 0; justify-content: flex-start; gap: 9px; padding: 7px 4px; background: transparent; border: 0; box-shadow: none; font-weight: 700;
  }
  .arrow { width: 7px; height: 7px; margin-left: 5px; border: solid var(--muted); border-width: 0 2px 2px 0; transform: rotate(-45deg); }
  .arrow.open { transform: translateY(-2px) rotate(45deg); }
  .line { flex: 1; height: 1px; background: #ffffff14; }

  .items { display: flex; flex-wrap: wrap; gap: 5px; padding: 0 5px 6px; }
  .item, .item:hover:not(:disabled) {
    position: relative; width: 100px; min-height: 0; flex-direction: column; justify-content: flex-start; gap: 4px; padding: 5px 4px;
    background: transparent; border: 0; box-shadow: none; font-weight: 400; white-space: normal;
  }
  .item:hover:not(:disabled) { background: #ffffff0d; }
  .item.on, .item.on:hover:not(:disabled) { background: var(--primary); color: var(--primary-ink); }
  .pic { position: relative; display: block; }
  .pic :global(.box), .face :global(.box) { background: transparent; }
  .badge-run { position: absolute; right: -8px; bottom: -4px; display: grid; }
  .caption {
    max-width: 100%; line-height: 1.25; text-align: center; overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical;
  }
  .prog { width: 100%; height: 6px; background: var(--side); border: 1px solid var(--edge); }
  .prog i { display: block; height: 100%; background: var(--accent); }
  .none { padding: 90px 20px; text-align: center; color: var(--muted); font-size: 18px; line-height: 1.6; }

  .sidebar { flex: none; width: 158px; display: flex; flex-direction: column; gap: 1px; padding: 6px 5px; overflow-y: auto; border-left: 1px solid var(--edge); }
  .sidebar > :global(*) { flex: none; }
  .sidebar .tool { justify-content: flex-start; width: 100%; }
  .sidebar .face { display: flex; justify-content: center; align-items: center; padding: 5px; min-height: 92px; }
  .sidebar .title { justify-content: center; padding: 4px; text-align: center; white-space: normal; overflow-wrap: anywhere; }
  .hsep { height: 1px; margin: 4px 3px; background: var(--line); }

  .statusbar { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 26px; padding: 1px 4px 1px 9px; border-top: 1px solid var(--edge); }
  .now { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .statusbar .tool { padding: 2px 6px; }
</style>
