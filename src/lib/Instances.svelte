<script lang="ts">
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import DefaultIcon from "$lib/DefaultIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import BlockArt from "$lib/BlockArt.svelte";
  import { percent, STAGES } from "$lib/stages";
  import { ago, gb, instLoader } from "$lib/format";
  import { instancesApi as api, type Instance } from "$lib/api";
  import { lib, ALL, FAVORITES, NO_GROUP } from "$lib/library.svelte";
  import ContextMenu, { type MenuItem } from "$lib/ContextMenu.svelte";

  let {
    hasAccount,
    onedit,
    onmods,
    onbackups,
    onconsole,
    oncreate,
    onaccounts,
  }: {
    hasAccount: boolean;
    onedit: (inst: Instance, section?: string) => void;
    onmods: (inst: Instance) => void;
    onbackups: (inst: Instance) => void;
    onconsole: (inst: Instance) => void;
    oncreate: () => void;
    onaccounts: () => void;
  } = $props();

  type SortKey = "name" | "version" | "loader" | "group";
  let sort = $state<SortKey | null>(null);
  let descending = $state(false);
  let renaming = $state(false);
  let renameTo = $state("");

  const title = $derived(lib.group === ALL ? "Todas" : lib.group === FAVORITES ? "Favoritas" : lib.group);
  const isRealGroup = $derived(lib.group !== ALL && lib.group !== FAVORITES && lib.group !== NO_GROUP);

  const sections = $derived.by(() => {
    const list = lib.visible;
    if (lib.group !== ALL) return [[title, list] as const];
    return lib.shelfGroups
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
      { label: "Copias", icon: "cloud", onclick: () => onbackups(inst) },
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

  const playable = (inst: Instance) => hasAccount && !lib.running[inst.id] && !lib.progress[inst.id];
  /** "Jugada hace 14 h", "Jugada el 3 oct 2026". */
  function played(inst: Instance) {
    if (!inst.last_played) return "Sin jugar todavía";
    const when = ago(inst.last_played).toLowerCase();
    return /^\d/.test(when) ? `Jugada el ${when}` : `Jugada ${when}`;
  }

  const current = $derived(lib.selected);
  const p = $derived(current ? lib.progress[current.id] : undefined);
  const isRunning = $derived(current ? !!lib.running[current.id] : false);
</script>

<div class="view">
  <h1 class="sr-only">Biblioteca</h1>

  {#if current}
    <section class="hero" aria-label="Instancia seleccionada">
      <BlockArt id={current.id} />
      <div class="cover"><InstanceIcon id={current.id} size={128} radius={10} /></div>
      <div class="hero-text">
        <h2 title={current.name}>{current.name}</h2>
        <p class="facts">
          <span>Minecraft {current.version}</span>
          <span>{instLoader(current).full}</span>
          <span>{gb(current.settings.max_memory_mb)} de memoria</span>
          <span>{played(current)}</span>
        </p>
        <div class="actions">
          {#if !hasAccount}
            <button class="primary play" onclick={onaccounts}><Icon name="user" size={18} />Añade una cuenta para jugar</button>
          {:else if p}
            <button class="play busy" onclick={() => onconsole(current)} title="Ver la consola">
              <i class="fill" style:width={`${percent(p)}%`}></i>
              <span>{STAGES[p.stage]}</span><b>{percent(p)}%</b>
            </button>
          {:else if isRunning}
            <button class="play live" onclick={() => onconsole(current)}><i class="pulse"></i>En juego · ver consola</button>
          {:else}
            <button class="primary play" onclick={() => lib.play(current)}><Icon name="play" size={18} />Jugar</button>
          {/if}
          <button onclick={() => onmods(current)}><Icon name="box" />Mods</button>
          <button onclick={() => onedit(current)}><Icon name="edit" />Editar</button>
          <button onclick={() => onbackups(current)}><Icon name="cloud" />Copias</button>
          <button class="icon" aria-label="Abrir carpeta" title="Abrir carpeta" onclick={() => lib.openFolder(current)}><Icon name="folder-open" /></button>
          <button
            class="icon"
            class:fav-on={current.favorite}
            aria-pressed={!!current.favorite}
            aria-label={current.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
            title={current.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
            onclick={() => lib.toggleFavorite(current)}
          ><Icon name="star" /></button>
        </div>
      </div>
    </section>
  {/if}

  {#if lib.instances.length}
    <div class="shelfbar">
      {#if renaming}
        <form class="rename" onsubmit={saveGroupName}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={renameTo} placeholder="Vacío = desagrupar" aria-label="Nuevo nombre del grupo" autofocus />
          <button type="submit" class="primary">Guardar</button>
          <button type="button" onclick={() => (renaming = false)}>Cancelar</button>
        </form>
      {:else}
        <nav class="groups" aria-label="Grupos">
          {#each [ALL, FAVORITES, ...lib.shelfGroups] as g (g)}
            <button class:on={lib.group === g} aria-current={lib.group === g ? "true" : undefined} onclick={() => (lib.group = g)}>
              <span class="gname">{g === ALL ? "Todas" : g === FAVORITES ? "Favoritas" : g}</span><span class="count">{lib.count(g)}</span>
            </button>
          {/each}
        </nav>
        {#if isRealGroup}
          <button class="ghost icon" aria-label="Renombrar grupo" title="Renombrar grupo" onclick={() => { renaming = true; renameTo = lib.group; }}><Icon name="edit" size={15} /></button>
        {/if}
      {/if}
      <span class="grow"></span>
      <div class="viewtools" role="group" aria-label="Vista">
        <button class="ghost icon" class:on={lib.layout === "grid"} aria-pressed={lib.layout === "grid"} aria-label="Cuadrícula" title="Cuadrícula" onclick={() => lib.setLayout("grid")}><Icon name="grid" /></button>
        <button class="ghost icon" class:on={lib.layout === "list"} aria-pressed={lib.layout === "list"} aria-label="Lista" title="Lista" onclick={() => lib.setLayout("list")}><Icon name="list" /></button>
      </div>
      <button onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
    </div>
  {/if}

  <section class="library" aria-label="Instancias">
    {#if lib.error}<p class="message error" role="alert"><Icon name="alert" />{lib.error}</p>{/if}

    {#if lib.instances.length === 0}
      <div class="empty">
        <span class="empty-art">{#each ["hierro", "cobre", "oro"] as seed (seed)}<DefaultIcon {seed} size={64} radius={0} />{/each}</span>
        <h2>Tu biblioteca está vacía</h2>
        <p>Crea una instancia desde cero o importa un modpack de Modrinth, CurseForge o Prism.</p>
        <button class="primary" onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
      </div>
    {:else if lib.visible.length === 0}
      <div class="empty">
        {#if lib.query.trim()}
          <h2>Nada que coincida con «{lib.query.trim()}»</h2>
          <p>Prueba con otro nombre, versión o loader.</p>
          <button onclick={() => (lib.query = "")}>Borrar la búsqueda</button>
        {:else if lib.group !== FAVORITES}
          <h2>Este grupo está vacío</h2>
          <button onclick={() => (lib.group = ALL)}>Ver todas</button>
        {:else}
          <h2>Aún no tienes favoritas</h2>
          <p>Marca la estrella de una instancia y aparecerá aquí.</p>
        {/if}
      </div>
    {:else if lib.layout === "grid"}
      <div class="shelves">
        {#each sections as [name, items] (name)}
          <section class="shelf" style:--n={items.length}>
            {#if lib.group === ALL}<h3>{name}</h3>{/if}
            <div class="tiles">
              {#each items as inst (inst.id)}
                {@const busy = lib.progress[inst.id]}
                {@const isLive = !!lib.running[inst.id]}
                <div class="tile" class:on={current?.id === inst.id}>
                  <button
                    class="pick"
                    aria-pressed={current?.id === inst.id}
                    title={inst.name}
                    onclick={() => (lib.selectedId = inst.id)}
                    oncontextmenu={(e) => openMenu(e, inst)}
                    ondblclick={() => playable(inst) && lib.play(inst)}
                  >
                    <span class="art">
                      <InstanceIcon id={inst.id} size={172} radius={0} />
                      {#if busy}
                        <span class="tag">{STAGES[busy.stage]}</span>
                        <span class="load"><i style:width={`${percent(busy)}%`}></i></span>
                      {:else if isLive}
                        <span class="tag live"><i class="pulse"></i>En juego</span>
                      {/if}
                    </span>
                    <span class="tile-name">
                      {inst.name}{#if inst.favorite}<span class="fav" role="img" aria-label="Favorita"><Icon name="star" size={12} /></span>{/if}
                    </span>
                    <span class="meta">{inst.version} · {instLoader(inst).name}</span>
                    <span class="meta when">{inst.last_played ? ago(inst.last_played) : "Sin jugar"}</span>
                  </button>
                  {#if playable(inst)}
                    <button class="quick" tabindex="-1" aria-label={`Jugar ${inst.name}`} title="Jugar" onclick={() => lib.play(inst)}><Icon name="play" size={18} /></button>
                  {/if}
                </div>
              {/each}
            </div>
          </section>
        {/each}
      </div>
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
            ondblclick={() => playable(inst) && lib.play(inst)}
          >
            <span class="row-name">
              <InstanceIcon id={inst.id} size={34} radius={5} />
              <span class="rname">{inst.name}</span>
              {#if inst.favorite}<span class="fav" role="img" aria-label="Favorita"><Icon name="star" size={12} /></span>{/if}
            </span>
            <span class="col">{inst.version}</span>
            <span class="col">{instLoader(inst).name}</span>
            <span class="col">{inst.group ?? NO_GROUP}</span>
          </button>
        {/each}
      </div>
    {/if}
  </section>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}

<style>
  .view { height: 100%; display: flex; flex-direction: column; min-width: 0; --gutter: 28px; }
  .grow { flex: 1; }

  /* Portada: la instancia elegida, con su icono deshecho en bloques de fondo */
  .hero {
    position: relative; flex: none; display: flex; align-items: flex-end; gap: 24px; min-width: 0;
    height: clamp(208px, 33vh, 340px); padding: 26px var(--gutter); background: var(--side); overflow: hidden;
  }
  .cover { position: relative; flex: none; border-radius: 10px; box-shadow: 0 0 0 4px var(--side), 0 14px 30px 4px #0009; }
  .hero-text { position: relative; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .hero h2 {
    max-width: min(100%, 24ch); padding-bottom: 2px; overflow: hidden;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
    font-size: clamp(26px, 2.7vw, 42px); line-height: 1.08; font-weight: 780; font-stretch: 122%; letter-spacing: -0.5px;
    text-shadow: 0 0 14px var(--side), 0 0 4px var(--side);
  }
  .facts {
    display: flex; flex-wrap: wrap; gap: 2px 18px; margin: 7px 0 17px; color: var(--text); font-size: 13px; font-weight: 520;
    text-shadow: 0 0 8px var(--side), 0 0 3px var(--side), 0 0 2px var(--side);
  }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .actions button { min-height: 44px; padding: 8px 15px; font-size: 13px; }
  .actions button.icon { min-width: 44px; padding: 8px; }
  .actions .play { min-width: 172px; padding: 8px 24px; font-size: 16px; font-weight: 740; font-stretch: 112%; }
  .fav-on { color: var(--accent); }
  .fav-on :global(svg), .fav :global(svg) { fill: currentColor; }
  .play.busy { position: relative; justify-content: space-between; gap: 18px; min-width: 270px; overflow: hidden; font-size: 14px; font-weight: 620; font-stretch: 100%; }
  .play.busy .fill { position: absolute; inset: 0 auto 0 0; background: var(--selected); border-right: 3px solid var(--accent); transition: width 0.25s; }
  .play.busy span, .play.busy b { position: relative; }
  .play.busy b { font-variant-numeric: tabular-nums; color: var(--accent); }
  .play.live { gap: 10px; color: var(--ok); font-size: 14px; font-stretch: 100%; }
  .pulse { width: 8px; height: 8px; flex: none; background: var(--ok); animation: pulse 1.6s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.35; } }

  .shelfbar { flex: none; display: flex; align-items: center; gap: 8px; min-width: 0; padding: 16px var(--gutter) 8px; }
  .groups { display: flex; gap: 2px; min-width: 0; overflow-x: auto; scrollbar-width: none; }
  .groups::-webkit-scrollbar { display: none; }
  .groups button { flex: none; gap: 7px; padding: 6px 12px; background: transparent; color: var(--muted); font-size: 13px; }
  .groups button:hover:not(:disabled) { background: var(--surface); color: var(--text); }
  .groups button:focus-visible { outline-offset: -2px; }
  .groups button.on, .groups button.on:hover:not(:disabled) { background: var(--control); color: var(--text); font-weight: 660; }
  .gname { max-width: 180px; overflow: hidden; text-overflow: ellipsis; }
  .count { color: var(--faint); font-size: 12px; font-weight: 500; font-variant-numeric: tabular-nums; }
  .on .count { color: var(--muted); }
  .viewtools { display: flex; gap: 2px; margin-right: 6px; }
  .viewtools .on { color: var(--accent); }
  .rename { display: flex; gap: 7px; flex: 1; max-width: 460px; }
  .rename input { flex: 1; }

  .library { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 12px; padding: 10px var(--gutter) 32px; }

  /* Los grupos pequeños comparten fila en vez de dejar media ventana vacía */
  .shelves { --tile: clamp(128px, 9vw, 172px); --gap: 20px; display: flex; flex-wrap: wrap; gap: 28px 44px; }
  .shelf { width: calc(var(--n) * (var(--tile) + var(--gap)) - var(--gap)); max-width: 100%; min-width: 0; }
  .shelf h3 { margin-bottom: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; font-weight: 680; font-stretch: 112%; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, var(--tile)); gap: 24px var(--gap); }

  .tile { position: relative; min-width: 0; }
  .pick, .pick:hover:not(:disabled) { background: transparent; }
  .pick {
    flex-direction: column; align-items: flex-start; justify-content: flex-start; gap: 2px; width: 100%; height: 100%; min-height: 0; padding: 0; border: 0;
    border-radius: 10px; text-align: left; white-space: normal; font-weight: 400;
  }
  .art {
    position: relative; display: block; width: 100%; aspect-ratio: 1; margin-bottom: 9px; border-radius: 10px; overflow: hidden;
    background: var(--surface); transition: box-shadow 0.12s;
  }
  .art :global(img) { display: block; width: 100%; height: 100%; }
  .tile:hover .art { box-shadow: 0 0 0 3px var(--bg), 0 0 0 5px var(--control-hover); }
  .tile.on .art { box-shadow: 0 0 0 3px var(--bg), 0 0 0 6px var(--accent); }
  .tile-name {
    max-width: 100%; overflow: hidden; overflow-wrap: anywhere; font-size: 13.5px; font-weight: 640; line-height: 1.25;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .fav { display: inline-block; height: 12px; margin-left: 5px; color: var(--accent); line-height: 1; vertical-align: -1px; }
  .row-name .fav { margin-left: -4px; }
  .meta { color: var(--muted); font-size: 12px; line-height: 1.35; }
  .meta.when { color: var(--faint); }
  .tag {
    position: absolute; left: 0; right: 0; bottom: 0; display: flex; align-items: center; gap: 7px; padding: 7px 10px 9px;
    background: #000000c9; color: #fff; font-size: 11.5px; font-weight: 600;
  }
  .tag.live { color: var(--ok); }
  .load { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: #000; }
  .load i { display: block; height: 100%; background: var(--accent); transition: width 0.25s; }

  .quick, .quick:hover:not(:disabled) { background: var(--accent); color: var(--accent-ink); }
  .quick {
    position: absolute; right: 9px; top: calc(var(--tile) - 49px); width: 40px; min-height: 40px; padding: 0; border-radius: 8px;
    opacity: 0; box-shadow: 0 4px 14px #0009; transition: opacity 0.12s;
  }
  .tile:hover .quick, .tile:has(:focus-visible) .quick { opacity: 1; }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 8px; margin: auto; padding: 32px 16px; max-width: 420px; }
  .empty h2 { color: var(--text); }
  .empty p { color: var(--muted); margin: 0 0 8px; }
  .empty-art { display: flex; margin-bottom: 14px; }

  .list-table { min-width: 0; }
  .list-header, .list-row {
    display: grid; grid-template-columns: minmax(0, 2.4fr) minmax(75px, 0.7fr) minmax(80px, 0.8fr) minmax(70px, 1fr);
    align-items: center; gap: 14px; width: 100%; min-width: 0; padding: 7px 12px; text-align: left;
  }
  .list-header button {
    justify-content: flex-start; gap: 5px; min-height: 0; padding: 0; border: 0; background: transparent;
    color: var(--muted); font-size: 12px; font-weight: 560;
  }
  .list-header button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .list-row { min-height: 50px; background: transparent; border: 0; border-radius: var(--radius); font-size: 13px; font-weight: 400; }
  .list-row:hover:not(:disabled) { background: var(--surface); }
  .list-row:focus-visible { outline-offset: -2px; }
  .list-row.on, .list-row.on:hover:not(:disabled) { background: var(--selected); }
  .row-name { display: flex; align-items: center; gap: 12px; min-width: 0; font-weight: 620; }
  .rname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .col { color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
  .list-row.on .col { color: var(--text); }

  .message { display: flex; align-items: center; gap: 8px; overflow-wrap: anywhere; }

  @media (max-height: 760px) {
    .hero { padding-block: 18px; }
    .shelfbar { padding-top: 12px; }
  }
</style>
