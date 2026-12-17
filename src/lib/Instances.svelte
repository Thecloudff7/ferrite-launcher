<script lang="ts" module>
  export type Activity = { id: string; name: string; label: string; pct: number | null };
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import InstanceEditor from "$lib/InstanceEditor.svelte";
  import NewInstance from "$lib/NewInstance.svelte";
  import LaunchView from "$lib/LaunchView.svelte";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { STAGES, percent } from "$lib/stages";
  import { ago, date, gb, instLoader } from "$lib/format";
  import {
    instancesApi as api,
    type GameExit,
    type GameLog,
    type Instance,
    type LaunchProgress,
  } from "$lib/api";

  let {
    hasAccount,
    refreshKey = 0,
    logRequest = null,
    onactivity,
    oncount,
    onaccounts,
  }: {
    hasAccount: boolean;
    refreshKey?: number;
    logRequest?: { id: string; n: number } | null;
    onactivity?: (a: Activity | null) => void;
    oncount?: (n: number) => void;
    onaccounts?: () => void;
  } = $props();

  const NO_GROUP = "Sin grupo";
  const MAX_LOG_LINES = 2000;

  let instances = $state<Instance[]>([]);
  let error = $state("");
  let filter = $state("");
  let searchBox = $state<HTMLInputElement>();

  // Estado de lanzamiento por instancia
  let progress = $state<Record<string, LaunchProgress>>({});
  let running = $state<Record<string, boolean>>({});
  let logs = $state<Record<string, string[]>>({});
  let selected = $state<string | null>(null);
  let logFor = $state<string | null>(null);

  // Diálogos y grupos
  let creating = $state(false);
  let editing = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let renameTo = $state("");
  let collapsed = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("collapsedGroups") ?? "{}"));
  $effect(() => localStorage.setItem("collapsedGroups", JSON.stringify(collapsed)));

  const visible = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? instances.filter((i) => `${i.name} ${i.version} ${instLoader(i).full}`.toLowerCase().includes(q)) : instances;
  });

  const groups = $derived.by(() => {
    const map = new Map<string, Instance[]>();
    for (const inst of visible) {
      const g = inst.group ?? NO_GROUP;
      map.set(g, [...(map.get(g) ?? []), inst]);
    }
    // Grupos con nombre primero, en orden alfabético; "Sin grupo" al final
    return [...map.entries()].sort(([a], [b]) =>
      a === NO_GROUP ? 1 : b === NO_GROUP ? -1 : a.localeCompare(b),
    );
  });
  const groupNames = $derived(
    [...new Set(instances.map((i) => i.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b)),
  );

  const current = $derived(instances.find((i) => i.id === selected) ?? instances[0]);
  const logInstance = $derived(instances.find((i) => i.id === logFor));
  const editInstance = $derived(instances.find((i) => i.id === editing));

  // Avisar a la página de lo que está pasando (para la barra lateral)
  $effect(() => oncount?.(instances.length));
  $effect(() => {
    const id = Object.keys(progress)[0] ?? Object.keys(running).find((k) => running[k]);
    const inst = instances.find((i) => i.id === id);
    const p = id ? progress[id] : undefined;
    onactivity?.(
      inst ? { id: inst.id, name: inst.name, label: p ? STAGES[p.stage] : "Jugando", pct: p ? percent(p) : null } : null,
    );
  });
  $effect(() => {
    if (logRequest) untrack(() => (logFor = logRequest!.id));
  });

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    }
  }

  async function saveGroupName(from: string) {
    await guard(async () => {
      instances = await api.renameGroup(from, renameTo);
      if (collapsed[from]) collapsed[renameTo] = true;
      renaming = null;
    });
  }

  // Borrado en dos clics (los diálogos nativos no van igual en todos los sistemas)
  let confirmDelete = $state<string | null>(null);

  async function remove(inst: Instance) {
    if (confirmDelete !== inst.id) {
      confirmDelete = inst.id;
      setTimeout(() => confirmDelete === inst.id && (confirmDelete = null), 4000);
      return;
    }
    confirmDelete = null;
    await guard(async () => {
      instances = await api.remove(inst.id);
      if (selected === inst.id) selected = null;
    });
  }

  async function duplicate(inst: Instance) {
    await guard(async () => {
      const before = new Set(instances.map((i) => i.id));
      instances = await api.copy(inst.id, `${inst.name} (copia)`);
      selected = instances.find((i) => !before.has(i.id))?.id ?? selected;
    });
  }

  async function play(inst: Instance) {
    selected = inst.id;
    logFor = inst.id;
    logs[inst.id] = [];
    running[inst.id] = true;
    await guard(async () => {
      try {
        await api.launch(inst.id);
      } catch (e) {
        running[inst.id] = false;
        throw e;
      } finally {
        delete progress[inst.id];
      }
    });
  }

  function pushLog(id: string, line: string) {
    const list = logs[id] ?? (logs[id] = []);
    list.push(line);
    if (list.length > MAX_LOG_LINES) list.splice(0, list.length - MAX_LOG_LINES);
  }

  // Recargar cuando otra pestaña (Modpacks) crea una instancia
  $effect(() => {
    refreshKey;
    guard(async () => {
      instances = await api.list();
    });
  });

  function onkey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && searchBox?.offsetParent) {
      e.preventDefault();
      searchBox.focus();
    }
  }

  onMount(() => {
    const unlisten = [
      listen<LaunchProgress>("launch-progress", (e) => {
        progress[e.payload.instance_id] = e.payload;
      }),
      listen<GameLog>("game-log", (e) => pushLog(e.payload.instance_id, e.payload.line)),
      listen<GameExit>("game-exit", (e) => {
        const { instance_id, code } = e.payload;
        running[instance_id] = false;
        pushLog(instance_id, `[launcher] El juego se cerró (código ${code ?? "?"})`);
        api.list().then((l) => (instances = l));
      }),
    ];
    return () => unlisten.forEach((p) => p.then((f) => f()));
  });
</script>

<svelte:window onkeydown={onkey} />

{#snippet playButton(inst: Instance, big: boolean)}
  {@const p = progress[inst.id]}
  <button
    class="primary play"
    class:big
    onclick={() => play(inst)}
    disabled={running[inst.id] || !hasAccount}
    title={hasAccount ? "" : "Añade una cuenta primero"}
  >
    {#if running[inst.id]}
      <Icon name="spinner" size={18} />{p ? `Preparando… ${percent(p)}%` : "Jugando"}
    {:else}
      <Icon name="play" size={18} />Jugar
    {/if}
  </button>
{/snippet}

{#if logInstance}
  <LaunchView
    instance={logInstance}
    progress={progress[logInstance.id]}
    running={!!running[logInstance.id]}
    lines={logs[logInstance.id] ?? []}
    onback={() => (logFor = null)}
    onfolder={() => guard(() => api.openFolder(logInstance.id))}
  >
    {#if !running[logInstance.id]}{@render playButton(logInstance, false)}{/if}
  </LaunchView>
{:else}
  <div class="layout">
    <section class="list">
      <header class="top">
        <div class="title">
          <h1>Instancias</h1>
          <span class="tcount">{instances.length}</span>
        </div>
        <label class="search">
          <Icon name="search" />
          <span class="sr-only">Buscar instancia</span>
          <input bind:this={searchBox} bind:value={filter} placeholder="Buscar…" />
          <kbd>Ctrl K</kbd>
        </label>
        <button class="primary" onclick={() => (creating = true)}><Icon name="plus" stroke={2.5} />Nueva instancia</button>
      </header>

      {#if error}<p class="error">{error}</p>{/if}

      {#if instances.length === 0}
        <div class="empty">
          <PixelIcon seed="vacío" size={64} radius={0} />
          <h2>Aún no hay instancias</h2>
          <p class="muted">Crea una desde cero o instala un modpack.</p>
          <button class="primary" onclick={() => (creating = true)}><Icon name="plus" stroke={2.5} />Nueva instancia</button>
        </div>
      {:else if visible.length === 0}
        <p class="muted">Nada coincide con «{filter}».</p>
      {/if}

      {#each groups as [group, list] (group)}
        <div class="group">
          {#if renaming === group}
            <form class="rename" onsubmit={(e) => { e.preventDefault(); saveGroupName(group); }}>
              <!-- svelte-ignore a11y_autofocus -->
              <input bind:value={renameTo} placeholder="Vacío = desagrupar" autofocus />
              <button type="submit" class="primary">Guardar</button>
              <button type="button" onclick={() => (renaming = null)}>Cancelar</button>
            </form>
          {:else}
            <button class="toggle" aria-expanded={!collapsed[group]} onclick={() => (collapsed[group] = !collapsed[group])}>
              <span class="chev" class:open={!collapsed[group]}><Icon name="chevron" size={14} stroke={2.5} /></span>
              <span class="gname">{group}</span>
              <span class="gcount">{list.length}</span>
            </button>
            {#if group !== NO_GROUP}
              <span class="gtools">
                <button class="ghost icon" aria-label={`Renombrar ${group}`} title="Renombrar" onclick={() => { renaming = group; renameTo = group; }}>
                  <Icon name="edit" />
                </button>
                <button class="ghost icon" aria-label={`Desagrupar ${group}`} title="Desagrupar" onclick={() => guard(async () => { instances = await api.renameGroup(group, ""); })}>
                  <Icon name="ungroup" />
                </button>
              </span>
            {/if}
            <span class="rule"></span>
          {/if}
        </div>

        {#if !collapsed[group]}
          <div class="grid">
            {#each list as inst (inst.id)}
              {@const p = progress[inst.id]}
              <button class="card" class:selected={current?.id === inst.id} onclick={() => (selected = inst.id)} ondblclick={() => hasAccount && !running[inst.id] && play(inst)}>
                <span class="slot ic"><PixelIcon seed={inst.id} size={40} radius={0} /></span>
                <span class="meta">
                  <span class="name">{inst.name}</span>
                  <span class="line">
                    <span class="mono ver">{inst.version}</span>
                    <span class={`badge ${instLoader(inst).cls}`}>{instLoader(inst).name}</span>
                  </span>
                  {#if p}
                    <span class="bar mini"><div style:width={`${percent(p)}%`}></div></span>
                  {:else if running[inst.id]}
                    <span class="when ok">Jugando</span>
                  {:else}
                    <span class="when">{ago(inst.last_played)}</span>
                  {/if}
                </span>
              </button>
            {/each}
          </div>
        {/if}
      {/each}
    </section>

    {#if current}
      <aside class="details">
        <div class="head">
          <div class="idrow">
          <span class="slot big-ic"><PixelIcon seed={current.id} size={68} radius={0} /></span>
          <div class="ttl">
            <h2>{current.name}</h2>
            <div class="line">
              <span class="mono ver">{current.version}</span>
              <span class={`badge ${instLoader(current).cls}`}>{instLoader(current).full}</span>
            </div>
          </div>
          </div>
          <dl class="stats">
            <div><dt>Ram</dt><dd class="mono">{gb(current.settings.max_memory_mb)}</dd></div>
            <div><dt>Java</dt><dd class="mono">{current.settings.java_path ? "Propio" : "Auto"}</dd></div>
            <div><dt>Jugada</dt><dd class="mono small">{ago(current.last_played)}</dd></div>
          </dl>
          {@render playButton(current, true)}
          {#if !hasAccount}
            <p class="hint">Necesitas una cuenta para jugar. <button class="link" onclick={() => onaccounts?.()}>Añadir cuenta</button></p>
          {/if}
          <div class="actions">
            <button onclick={() => guard(() => api.openFolder(current.id))}><Icon name="folder" size={17} />Carpeta</button>
            <button onclick={() => (editing = current.id)}><Icon name="edit" size={17} />Editar</button>
            <button onclick={() => duplicate(current)}><Icon name="copy" size={17} />Duplicar</button>
            <button class="danger" class:armed={confirmDelete === current.id} onclick={() => remove(current)} disabled={running[current.id]}>
              <Icon name="trash" size={17} />{confirmDelete === current.id ? "¿Seguro?" : "Borrar"}
            </button>
          </div>
        </div>
        <div class="facts tooltip">
          <div class="tname">{current.name}</div>
          <div><span>Grupo</span><span>{current.group ?? NO_GROUP}</span></div>
          <div><span>Memoria</span><span class="mono">{gb(current.settings.min_memory_mb)} – {gb(current.settings.max_memory_mb)}</span></div>
          <div><span>Creada</span><span>{date(current.created_at)}</span></div>
          {#if current.settings.extra_jvm_args.length}
            <div><span>Args JVM</span><span class="mono">{current.settings.extra_jvm_args.length}</span></div>
          {/if}
          {#if logs[current.id]?.length}
            <button class="ghost logbtn" onclick={() => (logFor = current.id)}><Icon name="terminal" />Ver log de la última partida</button>
          {/if}
        </div>
      </aside>
    {/if}
  </div>
{/if}

{#if creating}
  <NewInstance {groupNames} oncreated={(l) => { const before = new Set(instances.map((i) => i.id)); instances = l; selected = l.find((i) => !before.has(i.id))?.id ?? selected; }} onclose={() => (creating = false)} />
{/if}

{#if editInstance}
  <InstanceEditor instance={editInstance} {groupNames} onsaved={(l) => (instances = l)} onclose={() => (editing = null)} />
{/if}

<style>
  .layout { display: flex; height: 100%; }
  .list { flex: 1; min-width: 0; overflow-y: auto; padding: 20px 24px 40px; display: flex; flex-direction: column; gap: 14px; }

  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .title { margin-right: auto; display: flex; align-items: baseline; gap: 10px; }
  .title h1 { font-size: 26px; }
  .tcount { font-family: var(--font-mono); font-size: 14px; color: var(--faint); }
  .search {
    display: flex; align-items: center; gap: 8px; height: 40px; width: 250px; padding: 0 10px 0 12px;
    background: var(--field); border: 2px solid #000; color: var(--faint); box-shadow: var(--sunken);
  }
  .search:focus-within { box-shadow: var(--sunken), 0 0 0 2px var(--select); }
  .search input { flex: 1; min-width: 0; border: 0; background: transparent; padding: 0; height: 100%; color: var(--text); box-shadow: none; }
  .search input:focus { box-shadow: none; }
  kbd { font-family: var(--font-mono); font-size: 11px; color: var(--faint); }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 64px 0; text-align: center; }
  .empty p { margin: 0 0 8px; }

  .group { display: flex; align-items: center; gap: 4px; min-height: 30px; margin-top: 4px; }
  .toggle {
    height: 30px; padding: 0 6px 0 0; border: 0; background: transparent; gap: 8px; color: var(--text-2); box-shadow: none;
    font-family: var(--font-pixel); font-weight: 500; font-size: 16px;
  }
  .toggle:hover:not(:disabled) { background: transparent; color: #fff; }
  .toggle:active:not(:disabled) { box-shadow: none; }
  .chev { display: grid; transition: transform 0.15s; }
  .chev.open { transform: rotate(90deg); }
  .gname { color: inherit; }
  .gcount { color: var(--faint); }
  .gtools { display: flex; opacity: 0; transition: opacity 0.12s; }
  .gtools .icon { width: 30px; height: 30px; }
  .group:hover .gtools, .gtools:focus-within { opacity: 1; }
  .rule { flex: 1; height: 2px; margin-left: 6px; background: #000; box-shadow: 0 2px 0 #2e2e30; }
  .rename { display: flex; gap: 8px; flex: 1; }
  .rename input { flex: 1; max-width: 320px; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 6px; }
  .card {
    height: auto; justify-content: flex-start; gap: 12px; padding: 6px 10px 6px 6px; text-align: left; font-weight: 400;
    background: var(--surface); border: 2px solid #000; min-width: 0; box-shadow: none;
  }
  .card:hover:not(:disabled) { background: #2a2a2c; }
  .card:active:not(:disabled) { box-shadow: none; }
  .card.selected, .card.selected:hover:not(:disabled) { background: #34342f; border-color: var(--select); }
  .ic { width: 52px; height: 52px; flex: none; display: grid; place-items: center; }
  .meta { display: flex; flex-direction: column; gap: 4px; min-width: 0; flex: 1; }
  .name { font-weight: 700; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .line { display: flex; align-items: center; gap: 8px; font-size: 12px; min-width: 0; }
  .ver { color: var(--muted); }
  .when { font-size: 12px; color: var(--faint); }
  .bar.mini { height: 10px; margin: 2px 0; }

  .details {
    flex: 0 0 320px; overflow-y: auto; padding: 22px 20px; display: flex; flex-direction: column; gap: 16px;
    background: #262628; border-left: 2px solid #000; box-shadow: inset 2px 0 0 #3a3a3c;
  }
  .head { display: flex; flex-direction: column; gap: 14px; }
  .idrow { display: flex; align-items: center; gap: 14px; }
  .big-ic { width: 84px; height: 84px; flex: none; display: grid; place-items: center; }
  .ttl { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .ttl h2 { font-size: 22px; line-height: 1.1; overflow-wrap: anywhere; }
  .stats { margin: 0; display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
  .stats div { padding: 8px 10px; min-width: 0; background: var(--slot); box-shadow: var(--sunken); }
  .stats dt { font-size: 11px; color: var(--faint); }
  .stats dd { margin: 3px 0 0; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .stats dd.small { font-size: 12px; font-family: var(--font-ui); padding-top: 2px; }

  .play.big { height: 56px; font-size: 22px; letter-spacing: 0.04em; }
  .play:disabled { opacity: 0.55; }
  .hint { margin: -4px 0 0; font-size: 12px; color: var(--muted); }
  .link { height: auto; padding: 0; border: 0; background: none; box-shadow: none; color: var(--accent-text); font-size: 12px; }
  .link:hover:not(:disabled) { background: none; color: #c3f59f; }

  .actions { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
  .actions button { height: 52px; flex-direction: column; gap: 4px; padding: 0; font-size: 12px; font-weight: 600; color: var(--text-2); }
  .actions .danger { color: var(--danger); }

  .facts { display: flex; flex-direction: column; gap: 6px; padding: 12px 14px; font-size: 13px; }
  .tname { font-family: var(--font-pixel); font-size: 16px; color: var(--select); }
  .facts > div:not(.tname) { display: flex; justify-content: space-between; gap: 12px; align-items: baseline; }
  .facts > div > span:first-child { color: #a8a8a8; }
  .facts > div > span:last-child { text-align: right; overflow-wrap: anywhere; }
  .logbtn { justify-content: flex-start; padding: 0 6px; margin: 4px -6px 0; color: #8c8cff; }
  .logbtn:hover:not(:disabled) { background: transparent; color: #b0b0ff; }

  @media (max-width: 1020px) {
    .details { flex-basis: 280px; }
  }
</style>
