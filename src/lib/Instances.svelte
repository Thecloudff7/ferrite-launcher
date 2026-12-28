<script lang="ts">
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import LogoScene from "$lib/LogoScene.svelte";
  import { defaultLogo, logos } from "$lib/logos.svelte";
  import Icon from "$lib/Icon.svelte";
  import InstanceStage from "$lib/InstanceStage.svelte";
  import World from "$lib/World.svelte";
  import { islands } from "$lib/islands.svelte";
  import InstancePanel from "$lib/InstancePanel.svelte";
  import { percent, STAGES } from "$lib/stages";
  import { ago, instLoader } from "$lib/format";
  import { instancesApi as api, type Instance } from "$lib/api";
  import { lib, ALL, FAVORITES, NO_GROUP } from "$lib/library.svelte";
  import ContextMenu, { type MenuItem } from "$lib/ContextMenu.svelte";

  let {
    hasAccount,
    onedit,
    onmods,
    onbackups,
    oncreate,
    onaccounts,
    active,
  }: {
    hasAccount: boolean;
    onedit: (inst: Instance, section?: string) => void;
    onmods: (inst: Instance) => void;
    onbackups: (inst: Instance) => void;
    oncreate: () => void;
    onaccounts: () => void;
    /** Es la página que se está viendo y no hay ninguna ventana encima. */
    active: boolean;
  } = $props();

  type SortKey = "name" | "version" | "loader" | "group";
  let sort = $state<SortKey | null>(null);
  let descending = $state(false);
  let renaming = $state(false);
  let renameTo = $state("");

  const isRealGroup = $derived(lib.group !== ALL && lib.group !== FAVORITES && lib.group !== NO_GROUP);

  const sections = $derived.by(() => {
    const list = lib.visible;
    if (lib.group !== ALL) return [["", list] as const];
    return lib.filterGroups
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
  // Columnas de la cuadrícula: con pocas instancias los logos son más grandes, y los grupos
  // pequeños comparten fila en vez de dejarla medio vacía.
  const GAP = 24;
  let width = $state(0);
  const cols = $derived.by(() => {
    const min = width < 700 ? 160 : lib.visible.length <= 8 && width > 1000 ? 236 : 184;
    return Math.max(1, Math.floor((width + GAP) / (min + GAP)));
  });

  // ---- Vista Mundo ----
  let strip = $state<HTMLElement>();
  const world = $derived(lib.layout === "world" && lib.instances.length > 0);

  $effect(() => {
    if (lib.loaded) islands.sync(lib.instances.map((i) => i.id));
  });
  $effect(() => {
    const id = current?.id;
    if (id) strip?.querySelector(`[data-id="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  });

  /** Las flechas pasan de un mundo a otro. */
  function onkey(e: KeyboardEvent) {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step || !active || !world || menu || (e.target as HTMLElement).closest?.("input, select, textarea")) return;
    e.preventDefault();
    const list = lib.visible;
    if (list.length) lib.selectedId = list[(list.findIndex((i) => i.id === current?.id) + step + list.length) % list.length].id;
  }

  const canPlay = (i: Instance) => hasAccount && !lib.running[i.id];
</script>

<svelte:window onkeydown={onkey} />

{#snippet top()}
    <div class="top">
      {#if renaming}
        <form class="rename" onsubmit={saveGroupName}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={renameTo} placeholder="Vacío = desagrupar" aria-label="Nuevo nombre del grupo" autofocus />
          <button type="submit" class="primary">Guardar</button>
          <button type="button" onclick={() => (renaming = false)}>Cancelar</button>
        </form>
      {:else}
        <nav class="tabs" aria-label="Grupos">
          {#each [[ALL, "Todas"], [FAVORITES, "Favoritas"], ...lib.filterGroups.map((g) => [g, g])] as [id, label] (id)}
            <button class:on={lib.group === id} aria-pressed={lib.group === id} onclick={() => (lib.group = id)}>
              <span class="gname">{label}</span><span class="count">{lib.count(id)}</span>
            </button>
          {/each}
          {#if isRealGroup}
            <button class="pencil" aria-label="Renombrar grupo" title="Renombrar grupo" onclick={() => { renaming = true; renameTo = lib.group; }}><Icon name="edit" size={15} /></button>
          {/if}
        </nav>
      {/if}
      <span class="grow"></span>
      <div class="viewtools" role="group" aria-label="Vista">
        <button class="ghost icon" class:on={lib.layout === "world"} aria-pressed={lib.layout === "world"} aria-label="Mundo" title="Mundo" onclick={() => lib.setLayout("world")}><Icon name="image" /></button>
        <button class="ghost icon" class:on={lib.layout === "grid"} aria-pressed={lib.layout === "grid"} aria-label="Cuadrícula" title="Cuadrícula" onclick={() => lib.setLayout("grid")}><Icon name="grid" /></button>
        <button class="ghost icon" class:on={lib.layout === "list"} aria-pressed={lib.layout === "list"} aria-label="Lista" title="Lista" onclick={() => lib.setLayout("list")}><Icon name="list" /></button>
      </div>
      <button onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
    </div>
{/snippet}

<h1 class="sr-only">Biblioteca</h1>
{#if world && current}
<div class="view world">
  <World id={current.id} island={islands.of(current.id)} logo={logos.of(current.id)} />
  <InstanceStage
    inst={current}
    {hasAccount}
    onedit={() => onedit(current)}
    onmods={() => onmods(current)}
    onbackups={() => onbackups(current)}
    {onaccounts}
  />
  <div class="dock">
    {#if lib.error}<p class="message error" role="alert"><Icon name="alert" />{lib.error}</p>{/if}
    {@render top()}
    <!-- La rueda mueve la tira de lado -->
    <div class="strip" bind:this={strip} onwheel={(e) => { if (!e.deltaX && strip) strip.scrollLeft += e.deltaY; }}>
      {#each lib.visible as inst (inst.id)}
        {@const busy = lib.progress[inst.id]}
        <button
          class="slot"
          class:on={current.id === inst.id}
          data-id={inst.id}
          aria-pressed={current.id === inst.id}
          title={inst.name}
          onclick={() => (lib.selectedId = inst.id)}
          oncontextmenu={(e) => openMenu(e, inst)}
          ondblclick={() => canPlay(inst) && lib.play(inst)}
        >
          <span class="scene">
            <LogoScene logo={logos.of(inst.id)} onerror={() => logos.set(inst.id, null)} />
            {#if lib.running[inst.id] && !busy}<span class="tag"><i></i>En juego</span>{/if}
            {#if busy}<span class="bar"><div style:width={`${percent(busy)}%`}></div></span>{/if}
          </span>
          <span class="name">{inst.name}</span>
        </button>
      {:else}
        <p class="none">{lib.query.trim() ? `Nada que coincida con «${lib.query.trim()}»` : "Aún no hay favoritas: márcalas con la estrella."}</p>
      {/each}
    </div>
  </div>
</div>
{:else}
<div class="view">
  <section class="library" aria-label="Biblioteca">
    {@render top()}

    {#if lib.error}<p class="message error" role="alert"><Icon name="alert" />{lib.error}</p>{/if}

    <div class="scroll">
    {#if lib.instances.length === 0}
      <div class="empty">
        <span class="empty-art"><LogoScene logo={defaultLogo(null)} /></span>
        <h2>Aún no tienes ninguna instancia</h2>
        <p>Crea una instancia desde cero o importa un modpack de Modrinth, CurseForge o Prism.</p>
        <button class="primary" onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
      </div>
    {:else if lib.visible.length === 0}
      <div class="empty">
        {#if lib.query.trim()}
          <h2>Nada que coincida con «{lib.query.trim()}»</h2>
          <button onclick={() => (lib.query = "")}><Icon name="close" />Borrar la búsqueda</button>
        {:else}
          <h2>Aún no hay favoritas</h2>
          <p>Marca una instancia con la estrella y aparecerá aquí.</p>
        {/if}
      </div>
    {:else if lib.layout === "grid"}
      <div class="groups" bind:clientWidth={width} style:--cols={cols} style:--gap={`${GAP}px`}>
      {#each sections as [name, items] (name)}
        <section class="group" style:--span={Math.min(items.length, cols)}>
          {#if name}<h2>{name}</h2>{/if}
          <div class="tiles">
            {#each items as inst (inst.id)}
              {@const busy = lib.progress[inst.id]}
              {@const live = !!lib.running[inst.id] && !busy}
              <div class="tile" class:on={current?.id === inst.id}>
                <button
                  class="pick"
                  aria-pressed={current?.id === inst.id}
                  title={inst.name}
                  onclick={() => (lib.selectedId = inst.id)}
                  oncontextmenu={(e) => openMenu(e, inst)}
                  ondblclick={() => canPlay(inst) && lib.play(inst)}
                >
                  <span class="scene">
                    <LogoScene logo={logos.of(inst.id)} onerror={() => logos.set(inst.id, null)} />
                    {#if inst.favorite}<span class="fav"><Icon name="star" size={15} /><span class="sr-only">Favorita</span></span>{/if}
                    {#if live}<span class="tag"><i></i>En juego</span>{/if}
                    {#if busy}<span class="bar"><div style:width={`${percent(busy)}%`}></div></span>{/if}
                  </span>
                  <span class="name">{inst.name}</span>
                  <span class="meta">{inst.version} · {instLoader(inst).name}</span>
                  <span class="meta faint">{busy ? STAGES[busy.stage] : inst.last_played ? ago(inst.last_played) : "Sin jugar"}</span>
                </button>
                {#if canPlay(inst)}
                  <button class="primary quick" aria-label={`Jugar ${inst.name}`} title="Jugar" onclick={() => lib.play(inst)}><Icon name="play" size={18} /></button>
                {/if}
              </div>
            {/each}
          </div>
        </section>
      {/each}
      </div>
    {:else}
      <div class="table">
        <div class="tr th">
          {#each [["name", "Instancia"], ["version", "Versión"], ["loader", "Loader"], ["group", "Grupo"]] as [k, label] (k)}
            <button aria-label={`Ordenar por ${label.toLowerCase()}`} onclick={() => sortBy(k as SortKey)}>
              {label}{#if sort === k}<Icon name={descending ? "chevron-down" : "chevron-up"} size={13} />{/if}
            </button>
          {/each}
        </div>
        {#each rows as inst (inst.id)}
          <button
            class="tr"
            class:on={current?.id === inst.id}
            aria-pressed={current?.id === inst.id}
            onclick={() => (lib.selectedId = inst.id)}
            oncontextmenu={(e) => openMenu(e, inst)}
            ondblclick={() => canPlay(inst) && lib.play(inst)}
          >
            <span class="row-name">
              <InstanceIcon id={inst.id} size={44} />
              <span class="ellipsis">{inst.name}</span>
              {#if inst.favorite}<span class="fav-inline"><Icon name="star" size={14} /></span>{/if}
            </span>
            <span class="col">{inst.version}</span>
            <span class="col">{instLoader(inst).name}</span>
            <span class="col">{inst.group ?? NO_GROUP}</span>
          </button>
        {/each}
      </div>
    {/if}
    </div>
  </section>

  {#if current}
    <div class="side">
      <InstancePanel
        inst={current}
        {hasAccount}
        onedit={(section) => onedit(current, section)}
        onmods={() => onmods(current)}
        onbackups={() => onbackups(current)}
        {onaccounts}
      />
    </div>
  {/if}
</div>
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}

<style>
  .view { height: 100%; display: flex; min-width: 0; }
  .view.world { position: relative; flex-direction: column; }
  .dock { position: relative; flex: none; padding: 6px 0 0 40px; }
  .dock .top { padding-right: 40px; align-items: center; }
  .dock .top, .dock .none { --text: #fff; --faint: #ffffffb8; --muted: #ffffffd0; --edge: #ffffff70; --control: #ffffff26; --accent: #fff; color: #fff; }
  .dock .none { padding: 30px 0; }
  .dock .viewtools .on { background: #ffffff33; }
  .strip { display: flex; gap: 20px; overflow-x: auto; margin-left: -8px; padding: 8px 40px 20px 8px; scrollbar-width: none; }
  .slot, .slot:hover:not(:disabled) {
    flex: none; width: 124px; min-height: 0; padding: 0; border: 0; border-radius: 1px; background: transparent; color: #fff;
    flex-direction: column; justify-content: flex-start; align-items: stretch; gap: 0; text-align: left; white-space: normal;
  }
  .slot .scene { margin-bottom: 7px; }
  .slot .name { font-size: 16px; color: inherit; -webkit-line-clamp: 1; line-clamp: 1; }
  .slot.on, .slot.on:hover:not(:disabled) { background: var(--pick); box-shadow: 0 0 0 8px var(--pick); color: var(--primary-ink); }
  .slot:focus-visible { outline: 2px solid #fff; outline-offset: 9px; }
  @media (max-width: 1180px) { .dock { padding-left: 26px; } }
  @media (max-height: 700px) { .slot, .slot:hover:not(:disabled) { width: 96px; } }

  .library { flex: 1; min-width: 0; display: flex; flex-direction: column; padding: 16px 0 0 26px; }
  .side { flex: none; width: clamp(300px, 27vw, 400px); border-left: 1px solid var(--line); }
  .grow { flex: 1; }
  .top { display: flex; align-items: flex-start; gap: 10px; padding: 0 26px 14px 0; }
  .top > button { flex: none; }
  .tabs { min-width: 0; }
  .gname { max-width: 170px; overflow: hidden; text-overflow: ellipsis; }
  .viewtools { display: flex; gap: 2px; }
  .viewtools button { min-height: 34px; min-width: 34px; padding: 6px; }
  .viewtools .on { color: var(--accent); }
  .rename { display: flex; gap: 8px; flex: 1; max-width: 460px; }
  .rename input { flex: 1; }
  .message { display: flex; align-items: center; gap: 8px; padding: 0 26px 12px 0; overflow-wrap: anywhere; }

  /* El margen negativo deja sitio al anillo de selección sin recortarlo */
  .scroll { flex: 1; min-height: 0; overflow-y: auto; margin-left: -10px; padding: 8px 16px 26px 10px; scrollbar-gutter: stable; display: flex; flex-direction: column; gap: 26px; }
  .group h2 { margin-bottom: 14px; font: 600 15px/1.3 var(--font-ui); color: var(--muted); }
  .groups { display: grid; grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); gap: 30px var(--gap); }
  .group { grid-column: span var(--span); min-width: 0; }
  .tiles { display: grid; grid-template-columns: repeat(var(--span), minmax(0, 1fr)); gap: 26px var(--gap); }
  .tile { position: relative; min-width: 0; }
  /* La elegida lleva un marco macizo que recoge también el nombre */
  .tile.on { background: var(--pick); box-shadow: 0 0 0 8px var(--pick); border-radius: 1px; }
  .pick, .pick:hover:not(:disabled) {
    width: 100%; flex-direction: column; align-items: flex-start; gap: 1px; padding: 0; min-height: 0; border: 0; border-radius: var(--radius);
    background: transparent; text-align: left; font-weight: 400; white-space: normal;
  }
  .pick:focus-visible { outline-offset: 9px; }
  .scene {
    position: relative; display: block; width: 100%; aspect-ratio: 1; margin-bottom: 9px; overflow: hidden;
  }
  .fav { position: absolute; right: 10px; top: 10px; display: grid; place-items: center; width: 28px; height: 28px; border-radius: var(--radius); background: #0009; color: var(--gold); }
  .fav :global(svg), .fav-inline :global(svg) { fill: currentColor; }
  .tag { position: absolute; left: 10px; top: 10px; display: flex; align-items: center; gap: 6px; padding: 4px 10px; border-radius: var(--radius); background: #000b; color: var(--ok); font-size: 12px; font-weight: 500; }
  .tag i { width: 7px; height: 7px; border-radius: 2px; background: currentColor; }
  .scene .bar { position: absolute; inset: auto 10px 10px; height: 8px; background: #000a; }
  .name {
    max-width: 100%; color: var(--text); font: 600 17px/1.25 var(--font-title); overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .meta { color: var(--muted); font-size: 13.5px; line-height: 1.4; }
  .faint { color: var(--faint); }
  /* Anclado a la escena: es cuadrada, su alto es el ancho de la tarjeta */
  .quick { position: absolute; right: 10px; top: 0; margin-top: calc(100% - 54px); width: 44px; height: 44px; padding: 0; border-radius: var(--radius); opacity: 0; }
  .tile:hover .quick, .quick:focus-visible { opacity: 1; }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 9px; margin: auto; padding: 30px 16px; max-width: 420px; }
  .empty h2 { color: var(--text); overflow-wrap: anywhere; }
  .empty p { margin-bottom: 8px; }
  .empty-art { position: relative; width: 280px; height: 210px; border-radius: var(--radius); overflow: hidden; margin-bottom: 12px; }

  .table { display: flex; flex-direction: column; padding-left: 0; }
  .tr {
    display: grid; grid-template-columns: minmax(0, 2.4fr) minmax(70px, 0.7fr) minmax(80px, 0.8fr) minmax(80px, 1fr);
    align-items: center; justify-content: stretch; gap: 12px; width: 100%; padding: 8px 12px 8px 8px; border: 0; border-radius: var(--radius);
    background: transparent; text-align: left; font-weight: 400;
  }
  button.tr:hover:not(:disabled) { background: var(--surface); }
  button.tr.on, button.tr.on:hover:not(:disabled) { background: var(--pick); color: var(--text); }
  .th { padding-block: 0 6px; }
  .th button { justify-content: flex-start; gap: 5px; min-height: 26px; padding: 0; border: 0; background: transparent; color: var(--faint); font-size: 12.5px; }
  .th button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .row-name { display: flex; align-items: center; gap: 13px; min-width: 0; font: 600 17px/1.25 var(--font-title); }
  .ellipsis { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fav-inline { color: var(--gold); display: grid; }
  .col { color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

</style>
