<script lang="ts">
  import { tick } from "svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { percent, STAGES } from "$lib/stages";
  import { ago, date, gb, instLoader } from "$lib/format";
  import { instancesApi as api, type Instance } from "$lib/api";
  import { lib, ALL, FAVORITES, NO_GROUP } from "$lib/library.svelte";
  import { tintVars } from "$lib/tint.svelte";
  import ContextMenu, { type MenuItem } from "$lib/ContextMenu.svelte";

  let {
    hasAccount,
    onedit,
    onmods,
    onbackups,
    oncreate,
    onaccounts,
  }: {
    hasAccount: boolean;
    onedit: (inst: Instance, section?: string) => void;
    onmods: (inst: Instance) => void;
    onbackups: (inst: Instance) => void;
    oncreate: () => void;
    onaccounts: () => void;
  } = $props();

  type SortKey = "name" | "version" | "loader" | "group" | "played";
  let sort = $state<SortKey | null>(null);
  let descending = $state(false);
  let renaming = $state(false);
  let renameTo = $state("");

  const isRealGroup = $derived(lib.group !== ALL && lib.group !== FAVORITES && lib.group !== NO_GROUP);

  // Un tramo de estantería por grupo; con un filtro puesto, uno solo.
  const sections = $derived.by(() => {
    const list = lib.visible;
    if (lib.group !== ALL) return [[lib.group === FAVORITES ? "Favoritas" : lib.group, list] as const];
    return lib.sidebarGroups
      .map((g) => [g, list.filter((i) => (i.group ?? NO_GROUP) === g)] as const)
      .filter(([, items]) => items.length);
  });

  // Siempre hay un lomo abierto: el elegido o, si el filtro lo esconde, el primero que se ve.
  const openId = $derived((lib.visible.find((i) => i.id === lib.selected?.id) ?? sections[0]?.[1][0])?.id);

  const sortValue = (i: Instance, k: Exclude<SortKey, "played">) =>
    k === "name" ? i.name : k === "version" ? i.version : k === "loader" ? instLoader(i).name : (i.group ?? NO_GROUP);
  const compare = (a: Instance, b: Instance, k: SortKey) =>
    k === "played"
      ? (b.last_played ?? 0) - (a.last_played ?? 0)
      : sortValue(a, k).localeCompare(sortValue(b, k), "es", { numeric: true });
  const rows = $derived.by(() => {
    const list = [...lib.visible];
    if (sort) {
      const k = sort;
      list.sort((a, b) => compare(a, b, k) * (descending ? -1 : 1));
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

  function open(inst: Instance) {
    lib.selectedId = inst.id;
  }

  // ---- Estantería ----
  let shelf = $state<HTMLDivElement>();
  const REDUCED = matchMedia("(prefers-reduced-motion: reduce)");

  // Al abrir un lomo se deja a la vista, también cuando termina de ensancharse
  $effect(() => {
    const id = openId;
    if (!id || !shelf) return;
    const show = () => shelf?.querySelector(`[data-id="${CSS.escape(id)}"]`)?.scrollIntoView({ inline: "nearest", block: "nearest", behavior: REDUCED.matches ? "auto" : "smooth" });
    const t = setTimeout(show, 280);
    return () => clearTimeout(t);
  });

  // La rueda normal recorre la estantería en horizontal, salvo sobre algo que ya se desplaza en vertical
  function onwheel(e: WheelEvent) {
    if (!shelf || Math.abs(e.deltaY) <= Math.abs(e.deltaX) || shelf.scrollWidth <= shelf.clientWidth) return;
    const inner = (e.target as HTMLElement).closest<HTMLElement>(".face");
    if (inner && inner.scrollHeight > inner.clientHeight) return;
    e.preventDefault();
    shelf.scrollLeft += e.deltaY;
  }

  async function onarrow(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    const order = sections.flatMap(([, items]) => items);
    const next = order[order.findIndex((i) => i.id === openId) + (e.key === "ArrowRight" ? 1 : -1)];
    if (!next) return;
    e.preventDefault();
    open(next);
    await tick();
    shelf?.querySelector<HTMLElement>(`[data-id="${CSS.escape(next.id)}"] .face`)?.focus({ preventScroll: true });
  }

  // Doble clic en un lomo juega; dentro de la ficha, los botones mandan
  function ondbl(e: MouseEvent, inst: Instance) {
    if ((e.target as HTMLElement).closest(".face button, .row-acts")) return;
    if (hasAccount && !lib.running[inst.id]) lib.play(inst);
  }

  /** Medidas del nombre en letras, para que el CSS elija el cuerpo más grande que cabe. */
  const nameVars = (name: string) =>
    `--len: ${Math.max(4, name.length)}; --word: ${Math.max(4, ...name.split(/\s+/).map((w) => w.length))}`;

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
</script>

<div class="view">
  {#if lib.error}<p class="message error" role="alert"><Icon name="alert" />{lib.error}</p>{/if}

  {#if lib.instances.length === 0}
    <div class="empty">
      <h1>La estantería está vacía</h1>
      <p>Crea una instancia desde cero o importa un modpack de Modrinth, CurseForge o Prism.</p>
      <button class="primary" onclick={oncreate}><Icon name="plus" />Nueva instancia</button>
    </div>
  {:else if lib.visible.length === 0}
    <div class="empty">
      {#if lib.query.trim()}
        <h1>Nada que coincida</h1>
        <p>Ninguna instancia de aquí se llama así.</p>
        <button onclick={() => (lib.query = "")}><Icon name="close" />Borrar la búsqueda</button>
      {:else}
        <h1>Aún no hay favoritas</h1>
        <p>Marca una instancia con la estrella y aparecerá aquí.</p>
        <button onclick={() => (lib.group = ALL)}><Icon name="back" />Ver todas</button>
      {/if}
    </div>
  {:else if lib.layout === "grid"}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div class="shelf" bind:this={shelf} {onwheel} onkeydown={onarrow} role="group" aria-label="Instancias">
      {#each sections as [name, items] (name)}
        {@const hasOpen = items.some((i) => i.id === openId)}
        <section class="bay" class:has-open={hasOpen} style:--closed={items.length - (hasOpen ? 1 : 0)}>
          <div class="bay-label">
            {#if isRealGroup && renaming}
              {@render renameForm()}
            {:else if isRealGroup}
              <h2>{name}</h2>
              {@render renameButton()}
            {:else if lib.group === ALL}
              <h2><button onclick={() => (lib.group = name)} title={`Ver solo ${name}`}>{name}</button></h2>
            {:else}
              <h2>{name}</h2>
            {/if}
          </div>
          <div class="spines">
            {#each items as inst (inst.id)}
              {@const isOpen = inst.id === openId}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="spine tinted"
                class:open={isOpen}
                data-id={inst.id}
                style={tintVars(inst.id)}
                oncontextmenu={(e) => openMenu(e, inst)}
                ondblclick={(e) => ondbl(e, inst)}
              >
                {#if isOpen}{@render face(inst)}{:else}{@render back(inst)}{/if}
              </div>
            {/each}
          </div>
        </section>
      {/each}
    </div>
  {:else}
    {#if isRealGroup}
      <div class="bay-label list-label">
        {#if renaming}{@render renameForm()}{:else}<h2>{lib.group}</h2>{@render renameButton()}{/if}
      </div>
    {/if}
    <div class="list">
      <div class="list-header">
        {#each [["name", "Instancia"], ["version", "Versión"], ["loader", "Loader"], ["group", "Grupo"], ["played", "Última vez"]] as [k, label] (k)}
          <button aria-label={`Ordenar por ${label.toLowerCase()}`} onclick={() => sortBy(k as SortKey)}>
            {label}{#if sort === k}<Icon name={descending ? "chevron-down" : "chevron-up"} size={12} />{/if}
          </button>
        {/each}
      </div>
      {#each rows as inst (inst.id)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="list-row"
          class:tinted={inst.id === openId}
          style={tintVars(inst.id)}
          oncontextmenu={(e) => openMenu(e, inst)}
          ondblclick={(e) => ondbl(e, inst)}
        >
          <button class="row-main" aria-pressed={inst.id === openId} onclick={() => open(inst)}>
            <span class="row-name">
              <InstanceIcon id={inst.id} size={40} radius={0} />
              <span class="row-title">{inst.name}</span>
              {#if inst.favorite}<span class="fav"><Icon name="star" size={13} /></span>{/if}
            </span>
            <span class="col">{inst.version}</span>
            <span class="col">{instLoader(inst).name}</span>
            <span class="col">{inst.group ?? NO_GROUP}</span>
            <span class="col">{lib.running[inst.id] ? "En juego" : inst.last_played ? ago(inst.last_played) : "Sin jugar"}</span>
          </button>
          <span class="row-acts">
            {#if inst.id === openId}
              <button class="icon ghost" aria-label={`Mods de ${inst.name}`} title="Mods" onclick={() => onmods(inst)}><Icon name="box" /></button>
              <button class="icon ghost" aria-label={`Editar ${inst.name}`} title="Editar" onclick={() => onedit(inst)}><Icon name="edit" /></button>
              <button class="icon ghost" aria-label={`Copias de ${inst.name}`} title="Copias" onclick={() => onbackups(inst)}><Icon name="cloud" /></button>
            {/if}
            <button class="icon" class:primary={inst.id === openId} aria-label={`Jugar ${inst.name}`} title={hasAccount ? "Jugar" : "Añade una cuenta primero"} disabled={!hasAccount || !!lib.running[inst.id]} onclick={() => lib.play(inst)}>
              <Icon name={lib.running[inst.id] ? "spinner" : "play"} />
            </button>
          </span>
        </div>
      {/each}
    </div>
  {/if}
</div>

{#snippet renameButton()}
  <button class="ghost icon" aria-label="Renombrar grupo" title="Renombrar grupo" onclick={() => { renaming = true; renameTo = lib.group; }}><Icon name="edit" size={14} /></button>
{/snippet}

{#snippet renameForm()}
  <form class="rename" onsubmit={saveGroupName}>
    <!-- svelte-ignore a11y_autofocus -->
    <input bind:value={renameTo} placeholder="Vacío = desagrupar" aria-label="Nuevo nombre del grupo" autofocus onkeydown={(e) => e.stopPropagation()} />
    <button type="submit" class="primary">Guardar</button>
    <button type="button" onclick={() => (renaming = false)}>Cancelar</button>
  </form>
{/snippet}

<!-- Lomo cerrado -->
{#snippet back(inst: Instance)}
  {@const busy = lib.progress[inst.id]}
  {@const live = !!lib.running[inst.id]}
  <button class="back" onclick={() => open(inst)} title={inst.name} aria-label={`${inst.name}, Minecraft ${inst.version}, ${instLoader(inst).name}`}>
    {#if busy}<span class="level" style:height={`${percent(busy)}%`}></span>{/if}
    <InstanceIcon id={inst.id} size={48} radius={2} />
    <span class="back-name" style={nameVars(inst.name)}><span>{inst.name}</span></span>
    {#if inst.favorite}<span class="fav"><Icon name="star" size={14} /></span>{/if}
    <span class="back-meta">
      {#if busy}<b>{percent(busy)}%</b>{:else if live}<b>En juego</b>{:else}<b>{inst.version}</b>{instLoader(inst).name}{/if}
    </span>
  </button>
{/snippet}

<!-- Lomo abierto: la ficha de la instancia -->
{#snippet face(inst: Instance)}
  {@const busy = lib.progress[inst.id]}
  {@const live = !!lib.running[inst.id]}
  <article class="face" aria-label={inst.name} tabindex="-1">
    <div class="face-top">
      <span class="cover"><InstanceIcon id={inst.id} size={200} radius={2} /></span>
      <dl class="facts">
        <div><dt>Minecraft</dt><dd>{inst.version}</dd></div>
        <div><dt>Loader</dt><dd>{instLoader(inst).full}</dd></div>
        <div><dt>Memoria</dt><dd>{gb(inst.settings.max_memory_mb)}</dd></div>
        <div><dt>Última vez</dt><dd>{live && !busy ? "Jugando ahora" : inst.last_played ? ago(inst.last_played) : "Sin jugar todavía"}</dd></div>
        <div><dt>Creada</dt><dd>{date(inst.created_at)}</dd></div>
      </dl>
      <button
        class="icon ghost star"
        class:lit={inst.favorite}
        aria-pressed={!!inst.favorite}
        aria-label={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        title={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        onclick={() => lib.toggleFavorite(inst)}
      ><Icon name="star" size={20} /></button>
    </div>
    <div class="title-box"><h1 style={nameVars(inst.name)}>{inst.name}</h1></div>
    {#if inst.notes?.trim()}<p class="notes">{inst.notes.trim()}</p>{/if}
    <div class="acts">
      {#if live && !busy}
        <button class="primary play" onclick={() => lib.kill(inst)}><Icon name="stop" size={20} />Cerrar juego</button>
      {:else if live}
        <button class="primary play" disabled>
          {#if busy}<span class="fill" style:width={`${percent(busy)}%`}></span>{/if}
          <span class="play-label" aria-live="polite">{busy ? `${STAGES[busy.stage]} ${percent(busy)}%` : "Preparando…"}</span>
        </button>
      {:else if hasAccount}
        <button class="primary play" onclick={() => lib.play(inst)}><Icon name="play" size={22} />Jugar</button>
      {:else}
        <button class="primary play" onclick={onaccounts}><Icon name="user" size={20} />Añadir cuenta</button>
      {/if}
      <button onclick={() => onmods(inst)}><Icon name="box" />Mods</button>
      <button onclick={() => onedit(inst)}><Icon name="edit" />Editar</button>
      <button onclick={() => onbackups(inst)}><Icon name="cloud" />Copias</button>
      <button onclick={() => lib.openFolder(inst)}><Icon name="folder-open" />Carpeta</button>
    </div>
  </article>
{/snippet}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}

<style>
  .view { height: 100%; display: flex; flex-direction: column; min-width: 0; }
  .message { display: flex; align-items: center; gap: 8px; padding: 0 20px 10px; font-size: 13px; overflow-wrap: anywhere; }

  /* --- Estantería: los lomos reparten el ancho y el abierto se queda el resto --- */
  .shelf { flex: 1; min-height: 0; display: flex; gap: 22px; padding: 0 20px; overflow-x: auto; overflow-y: hidden; }
  .bay {
    --spine: 76px; --open: 640px; --gap: 4px;
    display: flex; flex-direction: column; min-width: 0;
    flex: var(--closed) 0 calc(var(--closed) * (var(--spine) + var(--gap)));
    max-width: calc(var(--closed) * 168px);
    transition: flex-grow 0.26s cubic-bezier(0.3, 0.7, 0.2, 1), flex-basis 0.26s cubic-bezier(0.3, 0.7, 0.2, 1);
  }
  .bay.has-open {
    flex-grow: calc(var(--closed) + 14); max-width: none;
    flex-basis: calc(var(--closed) * (var(--spine) + var(--gap)) + var(--open));
  }
  .bay-label { display: flex; align-items: center; gap: 4px; height: 40px; flex: none; min-width: 0; }
  .bay-label h2 { min-width: 0; font-size: 22px; line-height: 1.2; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bay-label h2 button { display: inline; min-height: 0; padding: 0; background: none; font: inherit; color: inherit; }
  .bay-label h2 button:hover { color: var(--accent); }
  .rename { display: flex; gap: 7px; flex: 1; max-width: 460px; }
  .rename input { flex: 1; min-width: 0; }

  .spines { flex: 1; min-height: 0; display: flex; gap: var(--gap); }
  .spine {
    position: relative; flex: 1 0 var(--spine); min-width: 0; overflow: hidden;
    border-radius: var(--radius) var(--radius) 0 0;
    transition: flex-grow 0.26s cubic-bezier(0.3, 0.7, 0.2, 1), flex-basis 0.26s cubic-bezier(0.3, 0.7, 0.2, 1);
  }
  .spine.open { flex: 14 0 var(--open); }

  .back {
    container-type: size; position: relative; width: 100%; height: 100%; flex-direction: column; justify-content: flex-start; gap: 14px;
    padding: 14px 6px 16px; border: 0; border-radius: inherit; background: transparent; color: var(--ink);
  }
  .back:hover:not(:disabled) { background: color-mix(in srgb, var(--ink) 9%, transparent); }
  .back:focus-visible { outline-offset: -4px; }
  .back > :global(*) { position: relative; }
  .back > .level { position: absolute; inset: auto 0 0; background: color-mix(in srgb, var(--ink) 22%, transparent); transition: height 0.25s; }
  .back-name { flex: 1; min-height: 0; display: flex; justify-content: flex-start; writing-mode: vertical-rl; transform: rotate(180deg); }
  .back-name > span {
    max-height: 100%; margin-top: auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 1.12;
    font: 750 clamp(24px, min(62cqw, 165cqh / var(--len)), 92px) / 1.12 var(--font-display);
  }
  .back-meta { display: flex; flex-direction: column; align-items: center; font-size: 12px; line-height: 1.35; }
  .back-meta b { font-size: 13px; font-weight: 700; }
  .fav { display: grid; }
  .fav :global(svg), .star.lit :global(svg) { fill: currentColor; }

  .face {
    height: 100%; display: flex; flex-direction: column; gap: 18px; padding: 24px 26px 26px; overflow-y: auto; outline: 0;
    animation: reveal 0.24s 0.08s ease-out backwards;
  }
  @keyframes reveal { from { opacity: 0; } }
  .face-top { display: flex; align-items: flex-start; gap: 26px; min-width: 0; }
  .cover { flex: none; width: clamp(96px, 22vh, 200px); }
  .cover :global(img), .cover :global(svg) { width: 100%; height: auto; aspect-ratio: 1; display: block; }
  .facts { flex: 1; min-width: 0; max-width: 420px; margin: 0; font-size: 15px; }
  .facts div { display: flex; gap: 12px; padding: 5px 0; }
  .facts dt { width: 92px; flex: none; color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; font-weight: 650; overflow-wrap: anywhere; }
  .star { margin-left: auto; color: var(--ink); min-width: 44px; min-height: 44px; }

  .title-box { container-type: size; flex: 1; min-height: 120px; display: flex; align-items: flex-end; }
  .title-box h1 {
    padding-bottom: 0.06em; font-weight: 800; line-height: 0.84; overflow-wrap: anywhere;
    font-size: clamp(44px, min(46cqh, 225cqw / var(--word), 560cqw / var(--len)), 260px);
  }
  .notes { max-width: 70ch; white-space: pre-line; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; flex: none; }

  .acts { display: flex; gap: 6px; flex: none; }
  .acts button { min-height: 60px; padding: 0 14px; font-size: 15px; }
  .play {
    position: relative; overflow: hidden; flex: 1 1 170px; max-width: 300px; white-space: normal; gap: 10px;
    font: 750 30px/1 var(--font-display) !important;
  }
  .play:disabled { opacity: 1; }
  .play .fill { position: absolute; inset: 0 auto 0 0; background: color-mix(in srgb, var(--tint) 32%, transparent); transition: width 0.25s; }
  .play-label { position: relative; font-size: 21px; text-wrap: balance; }

  /* --- Lista --- */
  .list-label { padding: 0 20px; }
  .list { flex: 1; min-height: 0; overflow-y: auto; padding: 0 20px 20px; }
  .list-header, .row-main { display: grid; grid-template-columns: minmax(0, 2.4fr) repeat(4, minmax(0, 0.8fr)); align-items: center; gap: 14px; }
  .list-header { position: sticky; top: 0; z-index: 1; padding: 8px 186px 8px 8px; background: var(--bg); }
  .list-header button { justify-content: flex-start; gap: 5px; min-height: 0; padding: 0; background: transparent; color: var(--muted); font-size: 13px; }
  .list-header button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .list-row { display: flex; align-items: center; margin-bottom: 3px; border-left: 8px solid var(--tint); border-radius: var(--radius); background: var(--surface); }
  .list-row.tinted { background: var(--tint); }
  .list-row:not(.tinted):hover { background: var(--control); }
  .row-main { flex: 1; min-width: 0; padding: 8px; background: transparent; text-align: left; }
  .row-main:hover:not(:disabled) { background: transparent; }
  .row-name { display: flex; align-items: center; gap: 13px; min-width: 0; }
  .row-title { font: 700 24px/1.15 var(--font-display); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .col { color: var(--muted); font-weight: 450; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row-acts { flex: none; width: 178px; display: flex; justify-content: flex-end; gap: 4px; padding-right: 10px; }

  .empty { display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-end; gap: 14px; flex: 1; padding: 40px 20px; text-align: left; }
  .empty h1 { font-size: clamp(56px, 11vw, 150px); line-height: 0.9; color: var(--text); max-width: 9ch; }
  .empty p { max-width: 46ch; font-size: 16px; }
  .empty button { min-height: 48px; padding: 0 20px; font-size: 15px; }
</style>
