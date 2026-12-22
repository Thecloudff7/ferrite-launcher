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

  const LOADER_DOT: Record<string, string> = {
    fabric: "#d9c7a0", quilt: "#b38bd9", forge: "#6f9bd6", neoforge: "#e8944a", vanilla: "#8fd19e",
  };
  const dot = (cls: string) => LOADER_DOT[cls] ?? "var(--muted)";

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
        <span class="empty-art"><Icon name="box" size={30} /></span>
        <h2>Tu biblioteca está vacía</h2>
        <p>Crea una instancia desde cero o importa un modpack de Modrinth, CurseForge o Prism.</p>
        <button class="primary" onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
      </div>
    {:else if lib.visible.length === 0}
      <div class="empty">
        <span class="empty-art"><Icon name="search" size={28} /></span>
        <h2>Nada que coincida</h2>
        <p>Prueba con otro nombre o borra la búsqueda.</p>
      </div>
    {:else if lib.layout === "grid"}
      {#each sections as [name, items] (name)}
        <section class="collection">
          <h2 class="collection-header">
            <Icon name={name === NO_GROUP ? "ungroup" : "folder"} size={14} />
            <b>{name}</b>
            <span class="count">{items.length}</span>
            <i class="rule"></i>
          </h2>
          <div class="tiles">
            {#each items as inst (inst.id)}
              {@const busy = lib.progress[inst.id]}
              {@const ld = instLoader(inst)}
              {@const isLive = !!lib.running[inst.id]}
              <button
                class="tile"
                class:on={current?.id === inst.id}
                aria-pressed={current?.id === inst.id}
                title={inst.name}
                onclick={() => (lib.selectedId = inst.id)}
                oncontextmenu={(e) => openMenu(e, inst)}
                ondblclick={() => hasAccount && !lib.running[inst.id] && lib.play(inst)}
              >
                <span class="art" class:live-ring={isLive && !busy}>
                  <InstanceIcon id={inst.id} size={64} radius={9} />
                  {#if hasAccount && !isLive && !busy}
                    <span
                      class="quick"
                      role="button"
                      tabindex="-1"
                      aria-label={`Jugar ${inst.name}`}
                      title="Jugar"
                      onclick={(e) => { e.stopPropagation(); lib.selectedId = inst.id; lib.play(inst); }}
                      onkeydown={() => {}}
                    ><Icon name="play" size={18} /></span>
                  {/if}
                </span>
                {#if inst.favorite}<span class="fav" aria-label="Favorita"><Icon name="star" size={13} /></span>{/if}
                {#if isLive && !busy}<span class="live-badge"><i></i>En juego</span>{/if}
                <span class="tile-name">{inst.name}</span>
                {#if busy}
                  <span class="bar mini"><div style:width={`${percent(busy)}%`}></div></span>
                  <span class="meta">{STAGES[busy.stage]}</span>
                {:else}
                  <span class="chips">
                    <span class="chip">{inst.version}</span>
                    <span class="chip"><i class="dot" style:background={dot(ld.cls)}></i>{ld.name}</span>
                  </span>
                  <span class="meta">{inst.last_played ? ago(inst.last_played) : "Sin jugar"}</span>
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
      <InstanceIcon id={current.id} size={52} radius={9} />
      <div class="selected-info">
        <h2>{current.name}</h2>
        {#if p}
          <span class="secondary">{STAGES[p.stage]} · {percent(p)}%</span>
          <span class="bar"><div style:width={`${percent(p)}%`}></div></span>
        {:else}
          <span class="strip-meta">
            <span class="chip">Minecraft {current.version}</span>
            <span class="chip"><i class="dot" style:background={dot(instLoader(current).cls)}></i>{instLoader(current).full}</span>
            <span class="chip">{gb(current.settings.max_memory_mb)}</span>
            <span class="played" class:on={isRunning}>
              {#if isRunning}<i class="pulse"></i>En juego{:else}<Icon name="clock" size={12} />{current.last_played ? `Jugada ${ago(current.last_played).toLowerCase()}` : "Sin jugar todavía"}{/if}
            </span>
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
      <button class="ghost" onclick={() => onmods(current)}><Icon name="box" />Mods</button>
      <button class="ghost" onclick={() => onedit(current)}><Icon name="edit" />Editar</button>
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

  .collection { padding: 6px 0 14px; min-width: 0; }
  .collection + .collection { margin-top: 4px; }
  .collection-header { display: flex; align-items: center; gap: 8px; padding: 0 4px 12px; font-size: 13px; letter-spacing: 0; color: var(--muted); }
  .collection-header b { color: var(--text); font-weight: 600; }
  .collection-header .count {
    min-width: 20px; padding: 1px 7px; border-radius: 999px; background: var(--control); color: var(--muted);
    font-size: 11px; font-weight: 500; text-align: center; font-variant-numeric: tabular-nums;
  }
  .collection-header .rule { flex: 1; height: 1px; background: linear-gradient(90deg, var(--line), transparent); }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(158px, 1fr)); gap: 12px; align-items: stretch; }
  .tile {
    position: relative; flex-direction: column; justify-content: flex-start; gap: 7px; min-width: 0; min-height: 166px;
    padding: 18px 10px 13px; background: var(--surface); border: 1px solid var(--line); border-radius: 10px;
    text-align: center; white-space: normal; font-weight: 400;
    transition: transform 0.12s ease, border-color 0.12s ease, background 0.12s ease, box-shadow 0.12s ease;
  }
  .tile:hover:not(:disabled) { background: var(--control); border-color: var(--faint); transform: translateY(-2px); box-shadow: 0 6px 16px #0006; }
  .tile.on, .tile.on:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); box-shadow: 0 0 0 1px var(--focus), 0 6px 16px #0006; }
  .art { position: relative; display: grid; border-radius: 11px; }
  .art :global(img), .art :global(svg:not(.ico)) { box-shadow: 0 3px 10px #0007; }
  .live-ring { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--ok); }
  .quick {
    position: absolute; inset: 0; display: grid; place-items: center; border-radius: 9px; color: #fff;
    background: #000a; opacity: 0; transition: opacity 0.12s ease; cursor: pointer;
  }
  .quick :global(svg) { fill: currentColor; padding: 8px; box-sizing: content-box; border-radius: 50%; background: var(--accent); color: var(--accent-ink); width: 18px; height: 18px; }
  .tile:hover .quick, .tile:focus-visible .quick { opacity: 1; }
  .tile-name {
    font-size: 13px; font-weight: 600; line-height: 1.25; max-width: 100%; overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .chips, .strip-meta { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 5px; }
  .chip {
    display: inline-flex; align-items: center; gap: 5px; padding: 2px 8px; border-radius: 999px; background: var(--control);
    border: 1px solid var(--line); color: var(--muted); font-size: 11px; line-height: 1.5; white-space: nowrap;
  }
  .tile:hover .chip { background: var(--bg); }
  .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; }
  .meta { color: var(--faint); font-size: 11px; line-height: 1.2; margin-top: auto; }
  .fav { position: absolute; right: 9px; top: 9px; color: var(--accent); display: grid; }
  .fav :global(svg), .fav-inline :global(svg), .active :global(svg) { fill: currentColor; }
  .fav-inline { color: var(--accent); display: grid; }
  .live-badge {
    position: absolute; left: 9px; top: 9px; display: inline-flex; align-items: center; gap: 5px; padding: 1px 7px;
    border-radius: 999px; background: #8fd19e22; color: var(--ok); font-size: 10px; font-weight: 600;
  }
  .live-badge i, .pulse { width: 6px; height: 6px; border-radius: 50%; background: var(--ok); animation: pulse 1.6s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.35; } }
  .bar.mini { width: 75%; height: 4px; margin-top: 4px; }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 8px; margin: auto; padding: 40px 16px; text-align: center; max-width: 380px; }
  .empty h2 { font-size: 17px; }
  .empty p { color: var(--muted); margin: 0 0 6px; }
  .empty-art { display: grid; place-items: center; width: 64px; height: 64px; border-radius: 16px; background: var(--surface); border: 1px dashed var(--faint); color: var(--accent); margin-bottom: 6px; }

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
  .strip-meta { justify-content: flex-start; }
  .played { display: inline-flex; align-items: center; gap: 5px; margin-left: 4px; color: var(--muted); font-size: 11px; }
  .played.on { color: var(--ok); }
  .selected-info .secondary { font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .selected-info .bar { max-width: 320px; }
  .play { min-width: 106px; min-height: 37px; padding: 8px 15px; }

  .message { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }
</style>
