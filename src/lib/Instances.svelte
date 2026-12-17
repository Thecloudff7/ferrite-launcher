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
          <kbd class="pixel">CTRL K</kbd>
        </label>
        <button class="primary" onclick={() => (creating = true)}><Icon name="plus" stroke={2.5} />Nueva instancia</button>
      </header>

      {#if error}<p class="error">{error}</p>{/if}

      {#if instances.length === 0}
        <div class="empty">
          <PixelIcon seed="vacío" size={64} radius={2} />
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
                <PixelIcon seed={inst.id} size={44} radius={2} />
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
          <PixelIcon seed={current.id} size={88} radius={2} />
          <div class="ttl">
            <h2>{current.name}</h2>
            <div class="line">
              <span class="mono ver">{current.version}</span>
              <span class={`badge ${instLoader(current).cls}`}>{instLoader(current).full}</span>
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
        <div class="facts">
          <div class="label">Detalles</div>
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
  .list { flex: 1; min-width: 0; overflow-y: auto; padding: 24px 28px 40px; display: flex; flex-direction: column; gap: 18px; }

  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .title { margin-right: auto; display: flex; align-items: baseline; gap: 10px; }
  .tcount { font-family: var(--font-mono); font-size: 14px; color: var(--faint); }
  .search {
    display: flex; align-items: center; gap: 8px; height: 40px; width: 230px; padding: 0 10px 0 12px;
    border-radius: var(--r); background: #0b0e0d; border: 1px solid #2a3430; color: var(--muted);
    box-shadow: inset 0 2px 0 rgba(0, 0, 0, 0.35);
  }
  .search:focus-within { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .search input { flex: 1; min-width: 0; border: 0; background: transparent; padding: 0; height: 100%; color: var(--text); box-shadow: none; }
  kbd { font-size: 9px; color: var(--muted); border: 1px solid var(--border); border-bottom-width: 2px; padding: 2px 4px 1px; }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 64px 0; text-align: center; }
  .empty p { margin: 0 0 8px; }

  .group { display: flex; align-items: center; gap: 4px; min-height: 32px; margin-top: 4px; }
  .toggle { height: 32px; padding: 0 6px 0 0; border: 0; background: transparent; gap: 10px; color: var(--muted); box-shadow: none; }
  .toggle:hover:not(:disabled) { background: transparent; color: var(--text); }
  .chev { display: grid; transition: transform 0.15s; }
  .chev.open { transform: rotate(90deg); }
  .gname { font-weight: 600; font-size: 14px; color: var(--text); }
  .gcount { font-family: var(--font-mono); font-size: 12px; color: var(--muted); }
  .gtools { display: flex; opacity: 0; transition: opacity 0.12s; }
  .gtools .icon { width: 30px; height: 30px; }
  .group:hover .gtools, .gtools:focus-within { opacity: 1; }
  .rule { flex: 1; height: 2px; margin-left: 6px; background: repeating-linear-gradient(90deg, #26302b 0 4px, transparent 4px 8px); }
  .rename { display: flex; gap: 8px; flex: 1; }
  .rename input { flex: 1; max-width: 320px; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px; }
  .card {
    height: auto; justify-content: flex-start; gap: 12px; padding: 10px; border-radius: var(--r); text-align: left;
    background: var(--surface); border: 1px solid #232b27; min-width: 0; box-shadow: none;
  }
  .card:active:not(:disabled) { transform: none; }
  .card:hover:not(:disabled) { background: var(--surface-2); border-color: #36423c; }
  .card.selected, .card.selected:hover:not(:disabled) {
    background: var(--surface-2); border-color: var(--accent); box-shadow: inset 3px 0 0 var(--accent);
  }
  .meta { display: flex; flex-direction: column; gap: 5px; min-width: 0; flex: 1; }
  .name { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .line { display: flex; align-items: center; gap: 6px; font-size: 12px; min-width: 0; }
  .ver { color: var(--text-2); }
  .when { font-size: 12px; color: var(--muted); }
  .bar.mini { height: 4px; margin: 5px 0 4px; }

  .details {
    flex: 0 0 320px; overflow-y: auto; padding: 24px 22px; display: flex; flex-direction: column; gap: 20px;
    background: var(--side); border-left: 1px solid var(--line);
  }
  .head { display: flex; flex-direction: column; gap: 16px; padding-bottom: 20px; border-bottom: 1px solid var(--line); }
  .head :global(.tile) { box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.08), var(--hard-shadow); }
  .ttl { display: flex; flex-direction: column; gap: 6px; }
  .ttl h2 { font-size: 20px; overflow-wrap: anywhere; }
  .stats { margin: 0; display: grid; grid-template-columns: repeat(3, 1fr); border: 1px solid #232b27; background: #0b0e0d; }
  .stats div { padding: 8px 10px; min-width: 0; }
  .stats div + div { border-left: 1px solid #232b27; }
  .stats dt { font-family: var(--font-pixel); font-size: 9px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--faint); }
  .stats dd { margin: 4px 0 0; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .stats dd.small { font-size: 12px; font-family: var(--font-ui); padding-top: 2px; }

  .play.big {
    height: 54px; font-family: var(--font-pixel); font-weight: 400; font-size: 18px; letter-spacing: 0.08em;
    text-transform: uppercase; border-width: 2px; box-shadow: var(--bevel-accent), var(--hard-shadow);
  }
  .play.big:active:not(:disabled) { transform: translate(2px, 2px); box-shadow: var(--bevel-accent), 2px 2px 0 rgba(0, 0, 0, 0.45); }
  .play:disabled { opacity: 0.55; }
  .hint { margin: -6px 0 0; font-size: 12px; color: var(--muted); }
  .link { height: auto; padding: 0; border: 0; background: none; color: var(--accent); font-size: 12px; }
  .link:hover:not(:disabled) { background: none; color: var(--accent-hover); }

  .actions { display: grid; grid-template-columns: repeat(4, 1fr); gap: 4px; }
  .actions button { height: 52px; flex-direction: column; gap: 4px; padding: 0; font-size: 11px; color: var(--text-2); }
  .actions .danger { color: var(--danger); }

  .facts { display: flex; flex-direction: column; gap: 8px; font-size: 13px; }
  .facts > div:not(.label) { display: flex; justify-content: space-between; gap: 12px; align-items: baseline; }
  .facts > div:not(.label)::after { content: none; }
  .facts > div > span:first-child { color: var(--muted); }
  .facts > div > span:last-child { text-align: right; overflow-wrap: anywhere; }
  .logbtn { justify-content: flex-start; padding: 0 8px; margin: 4px -8px 0; }

  @media (max-width: 1020px) {
    .details { flex-basis: 280px; }
  }
</style>
