<script lang="ts">
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { percent, STAGES } from "$lib/stages";
  import { ago, gb, instLoader } from "$lib/format";
  import { instancesApi as api, type Instance } from "$lib/api";
  import { lib, ALL, FAVORITES, NO_GROUP } from "$lib/library.svelte";
  import ContextMenu, { type MenuItem } from "$lib/ContextMenu.svelte";

  let {
    hasAccount,
    onedit,
    onmods,
    oncreate,
    onaccounts,
  }: {
    hasAccount: boolean;
    onedit: (inst: Instance, section?: string) => void;
    onmods: (inst: Instance) => void;
    oncreate: () => void;
    onaccounts: () => void;
  } = $props();

  type SortKey = "name" | "version" | "loader" | "group";
  let sort = $state<SortKey | null>(null);
  let descending = $state(false);
  let renaming = $state(false);
  let renameTo = $state("");

  const title = $derived(lib.group === ALL ? "Mi biblioteca" : lib.group === FAVORITES ? "Favoritas" : lib.group);
  const isRealGroup = $derived(lib.group !== ALL && lib.group !== FAVORITES && lib.group !== NO_GROUP);

  const sections = $derived.by(() => {
    const list = lib.visible;
    if (lib.group !== ALL) return [[title, list] as const];
    return lib.sidebarGroups
      .map((g) => [g, list.filter((i) => (i.group ?? NO_GROUP) === g)] as const)
      .filter(([, items]) => items.length);
  });

  const sortValue = (i: Instance, k: SortKey) =>
    k === "name" ? i.name : k === "version" ? i.version : k === "loader" ? instLoader(i).name : (i.group ?? NO_GROUP);
  const rows = $derived.by(() => {
    const list = [...lib.visible];
    if (sort) {
      const k = sort;
      list.sort((a, b) => sortValue(a, k).localeCompare(sortValue(b, k), "es", { numeric: true }) * (descending ? -1 : 1));
    }
    return list;
  });

  function sortBy(k: SortKey) {
    descending = sort === k ? !descending : false;
    sort = k;
  }

  async function saveGroupName(ev: SubmitEvent) {
    ev.preventDefault();
    const from = lib.group;
    await lib.guard(async () => {
      lib.instances = await api.renameGroup(from, renameTo);
      lib.group = renameTo.trim() || ALL;
      renaming = false;
    });
  }

  // ---- Menú contextual (clic derecho) ----
  let menu = $state<{ x: number; y: number; inst: Instance } | null>(null);
  let confirmDelete = $state(false);

  function openMenu(e: MouseEvent, inst: Instance) {
    e.preventDefault();
    e.stopPropagation();
    lib.selectedId = inst.id;
    confirmDelete = false;
    menu = { x: e.clientX, y: e.clientY, inst };
  }

  const menuItems = $derived.by((): MenuItem[] => {
    if (!menu) return [];
    const inst = menu.inst;
    const running = !!lib.running[inst.id];
    const busy = !!lib.progress[inst.id];
    const groups = lib.groupNames;
    const setGroup = (g: string) =>
      lib.guard(async () => {
        lib.instances = await api.update(inst.id, { group: g });
        lib.status = g ? `«${inst.name}» movida a «${g}»` : `«${inst.name}» sin grupo`;
      });
    return [
      running && !busy
        ? { label: "Matar el juego", icon: "stop", danger: true, onclick: () => lib.kill(inst) }
        : { label: "Lanzar", icon: "play", disabled: !hasAccount || running, onclick: () => lib.play(inst) },
      { label: "Editar…", icon: "edit", onclick: () => onedit(inst) },
      { label: "Mods", icon: "box", onclick: () => onmods(inst) },
      "sep",
      { label: inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas", icon: "star", onclick: () => lib.toggleFavorite(inst) },
      {
        label: "Cambiar grupo",
        icon: "folder",
        children: [
          { label: NO_GROUP, icon: "ungroup", checked: !inst.group, onclick: () => setGroup("") },
          ...groups.map((g): MenuItem => ({ label: g, icon: "folder", checked: inst.group === g, onclick: () => setGroup(g) })),
          "sep",
          { label: "Nuevo grupo…", icon: "plus", onclick: () => onedit(inst, "version") },
        ],
      },
      "sep",
      { label: "Carpeta de la instancia", icon: "folder-open", onclick: () => lib.openFolder(inst) },
      { label: "Copiar instancia", icon: "copy", disabled: running, onclick: () => lib.duplicate(inst) },
      "sep",
      confirmDelete
        ? { label: "Pulsa otra vez para borrar", icon: "trash", danger: true, disabled: running, onclick: () => lib.remove(inst) }
        : { label: "Borrar", icon: "trash", danger: true, disabled: running, keep: true, onclick: () => (confirmDelete = true) },
    ];
  });

  const current = $derived(lib.selected);
  const p = $derived(current ? lib.progress[current.id] : undefined);
  const isRunning = $derived(current ? !!lib.running[current.id] : false);
</script>

<div class="view">
  <section class="library" aria-label="Biblioteca">
    <div class="library-top">
      {#if renaming}
        <form class="rename" onsubmit={saveGroupName}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={renameTo} placeholder="Vacío = desagrupar" aria-label="Nuevo nombre del grupo" autofocus />
          <button type="submit" class="primary">Guardar</button>
          <button type="button" onclick={() => (renaming = false)}>Cancelar</button>
        </form>
      {:else}
        <h1>{title}</h1>
        {#if isRealGroup}
          <button class="ghost icon" aria-label="Renombrar grupo" title="Renombrar grupo" onclick={() => { renaming = true; renameTo = lib.group; }}><Icon name="edit" /></button>
        {/if}
      {/if}
      <span class="grow"></span>
      <div class="viewtools" role="group" aria-label="Vista">
        <button class="ghost icon" class:on={lib.layout === "grid"} aria-pressed={lib.layout === "grid"} aria-label="Cuadrícula" onclick={() => lib.setLayout("grid")}><Icon name="grid" /></button>
        <button class="ghost icon" class:on={lib.layout === "list"} aria-pressed={lib.layout === "list"} aria-label="Lista" onclick={() => lib.setLayout("list")}><Icon name="list" /></button>
      </div>
    </div>

    {#if lib.error}<p class="message error" role="alert"><Icon name="alert" />{lib.error}</p>{/if}

    {#if lib.instances.length === 0}
      <div class="empty">
        <p>Aún no hay instancias.</p>
        <p>Crea una desde cero o importa un modpack.</p>
        <button class="primary" onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
      </div>
    {:else if lib.visible.length === 0}
      <p class="empty">No hay instancias que coincidan.</p>
    {:else if lib.layout === "grid"}
      {#each sections as [name, items] (name)}
        <section class="collection">
          <h2 class="collection-header">{name} <span>{items.length} {items.length === 1 ? "instancia" : "instancias"}</span></h2>
          <div class="tiles">
            {#each items as inst (inst.id)}
              {@const busy = lib.progress[inst.id]}
              <button
                class="tile"
                class:on={current?.id === inst.id}
                aria-pressed={current?.id === inst.id}
                title={inst.name}
                onclick={() => (lib.selectedId = inst.id)}
                oncontextmenu={(e) => openMenu(e, inst)}
                ondblclick={() => hasAccount && !lib.running[inst.id] && lib.play(inst)}
              >
                {#if inst.favorite}<span class="fav" aria-label="Favorita"><Icon name="star" size={12} /></span>{/if}
                {#if lib.running[inst.id] && !busy}<span class="live" title="En juego"></span>{/if}
                <InstanceIcon id={inst.id} size={54} radius={5} />
                <span class="tile-name">{inst.name}</span>
                {#if busy}
                  <span class="bar mini"><div style:width={`${percent(busy)}%`}></div></span>
                {:else}
                  <span class="version">{inst.version}</span>
                {/if}
              </button>
            {/each}
          </div>
        </section>
      {/each}
    {:else}
      <div class="list-table">
        <div class="list-header">
          {#each [["name", "Instancia"], ["version", "Versión"], ["loader", "Loader"], ["group", "Grupo"]] as [k, label] (k)}
            <button aria-label={`Ordenar por ${label.toLowerCase()}`} onclick={() => sortBy(k as SortKey)}>
              {label}{#if sort === k}<Icon name={descending ? "chevron-down" : "chevron-up"} size={12} />{/if}
            </button>
          {/each}
        </div>
        {#each rows as inst (inst.id)}
          <button
            class="list-row"
            class:on={current?.id === inst.id}
            aria-pressed={current?.id === inst.id}
            onclick={() => (lib.selectedId = inst.id)}
            oncontextmenu={(e) => openMenu(e, inst)}
            ondblclick={() => hasAccount && !lib.running[inst.id] && lib.play(inst)}
          >
            <span class="row-name">
              <InstanceIcon id={inst.id} size={29} radius={3} />
              <span>{inst.name}</span>
              {#if inst.favorite}<span class="fav-inline"><Icon name="star" size={12} /></span>{/if}
            </span>
            <span class="col">{inst.version}</span>
            <span class="col">{instLoader(inst).name}</span>
            <span class="col">{inst.group ?? NO_GROUP}</span>
          </button>
        {/each}
      </div>
    {/if}
  </section>

  {#if current}
    <div class="launchstrip">
      <InstanceIcon id={current.id} size={46} radius={5} />
      <div class="selected-info">
        <h2>{current.name}</h2>
        {#if p}
          <span class="secondary">{STAGES[p.stage]} · {percent(p)}%</span>
          <span class="bar"><div style:width={`${percent(p)}%`}></div></span>
        {:else}
          <span class="secondary">
            Minecraft {current.version} · {instLoader(current).full} · {gb(current.settings.max_memory_mb)} · {isRunning ? "En juego" : `Jugada: ${ago(current.last_played).toLowerCase()}`}
          </span>
        {/if}
      </div>
      {#if !hasAccount}
        <button class="ghost" onclick={onaccounts}><Icon name="user" />Añadir cuenta</button>
      {/if}
      <button
        class="icon"
        class:active={current.favorite}
        aria-pressed={!!current.favorite}
        aria-label={current.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        title={current.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        onclick={() => lib.toggleFavorite(current)}
      ><Icon name="star" /></button>
      <button onclick={() => onmods(current)}><Icon name="box" />Mods</button>
      <button onclick={() => onedit(current)}><Icon name="edit" />Editar</button>
      <button
        class="primary play"
        onclick={() => lib.play(current)}
        disabled={isRunning || !hasAccount}
        title={hasAccount ? "" : "Añade una cuenta primero"}
      >
        {#if isRunning}<Icon name="spinner" />{p ? "Preparando…" : "En juego"}{:else}<Icon name="play" />Jugar{/if}
      </button>
    </div>
  {/if}
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}

<style>
  .view { height: 100%; display: flex; flex-direction: column; min-width: 0; }
  .library { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 9px; padding: 19px 21px 16px; }
  .library-top { display: flex; align-items: center; gap: 8px; min-width: 0; padding-bottom: 8px; }
  .grow { flex: 1; }
  .viewtools { display: flex; gap: 4px; }
  .viewtools .on { background: var(--control); border-color: var(--line); color: var(--text); }
  .rename { display: flex; gap: 7px; flex: 1; max-width: 460px; }
  .rename input { flex: 1; }

  .collection { padding: 11px 0 16px; border-top: 1px solid var(--line); min-width: 0; }
  .collection:first-of-type { border-top: 0; padding-top: 5px; }
  .collection-header { display: flex; align-items: baseline; gap: 9px; padding: 0 4px 11px; font-size: 13px; font-weight: 550; letter-spacing: 0; }
  .collection-header span { color: var(--muted); font-size: 11px; font-weight: 400; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(122px, 1fr)); gap: 7px; align-items: stretch; }
  .tile {
    position: relative; flex-direction: column; justify-content: flex-start; gap: 6px; min-width: 0; min-height: 108px;
    padding: 11px 7px 9px; background: transparent; border-color: transparent; text-align: center; white-space: normal; font-weight: 400;
  }
  .tile:hover:not(:disabled) { background: var(--surface); border-color: var(--line); }
  .tile.on, .tile.on:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); }
  .tile-name {
    font-size: 12px; font-weight: 500; line-height: 1.25; max-width: 100%; overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .version { color: var(--muted); font-size: 11px; line-height: 1.2; }
  .fav { position: absolute; right: 7px; top: 7px; color: var(--accent); display: grid; }
  .fav :global(svg), .fav-inline :global(svg), .active :global(svg) { fill: currentColor; }
  .fav-inline { color: var(--accent); display: grid; }
  .live { position: absolute; left: 8px; top: 8px; width: 7px; height: 7px; border-radius: 50%; background: var(--ok); }
  .bar.mini { width: 70%; height: 4px; margin-top: 4px; }

  .list-table { border: 1px solid var(--line); border-radius: var(--radius); overflow: hidden; min-width: 0; }
  .list-header, .list-row {
    display: grid; grid-template-columns: minmax(0, 2fr) minmax(75px, 0.8fr) minmax(80px, 0.9fr) minmax(70px, 0.8fr);
    align-items: center; gap: 10px; width: 100%; min-width: 0; padding: 9px 12px; text-align: left; font-size: 12px;
  }
  .list-header { background: var(--surface); border-bottom: 1px solid var(--line); }
  .list-header button {
    justify-content: flex-start; gap: 5px; min-height: 0; padding: 0; border: 0; background: transparent;
    color: var(--muted); font-size: 11px; font-weight: 500;
  }
  .list-header button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .list-row { min-height: 43px; background: var(--bg); border: 0; border-bottom: 1px solid var(--line); border-radius: 0; font-weight: 400; }
  .list-row:last-child { border-bottom: 0; }
  .list-row:hover:not(:disabled) { background: var(--surface); }
  .list-row.on, .list-row.on:hover:not(:disabled) { background: var(--selected); box-shadow: inset 2px 0 var(--focus); }
  .row-name { display: flex; align-items: center; gap: 9px; min-width: 0; font-weight: 500; }
  .row-name > span:not(.fav-inline) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .col { color: var(--muted); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .launchstrip {
    display: flex; align-items: center; gap: 13px; padding: 14px 19px; flex: none; min-width: 0;
    background: var(--surface); border-top: 1px solid var(--line);
  }
  .selected-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .selected-info h2 { font-size: 15px; letter-spacing: -0.2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .selected-info .secondary { font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .selected-info .bar { max-width: 320px; }
  .play { min-width: 106px; min-height: 37px; padding: 8px 15px; }

  .message { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }
</style>
