<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { instLoader } from "$lib/format";
  import { onFileDrop, pickContent } from "$lib/files";
  import {
    contentApi as api,
    type ContentItem,
    type ContentKind,
    type ContentProgress,
    type Instance,
    type RemoteInfo,
  } from "$lib/api";
  import { lib } from "$lib/library.svelte";

  let { instance, onback }: { instance: Instance | undefined; onback: () => void } = $props();

  type Filter = "all" | "on" | "off" | "updates";

  const KINDS: { id: ContentKind; label: string; one: string; many: string; ext: string }[] = [
    { id: "mods", label: "Mods", one: "mod", many: "mods", ext: ".jar" },
    { id: "resourcepacks", label: "Resource packs", one: "resource pack", many: "resource packs", ext: ".zip" },
    { id: "shaderpacks", label: "Shaders", one: "shader", many: "shaders", ext: ".zip" },
  ];

  let kind = $state<ContentKind>("mods");
  let filter = $state<Filter>("all");
  let query = $state("");
  let items = $state<Record<ContentKind, ContentItem[] | null>>({ mods: null, resourcepacks: null, shaderpacks: null });
  /** Lo que sabe Modrinth, por nombre de archivo sin `.disabled`. */
  let remote = $state<Record<ContentKind, Record<string, RemoteInfo> | null>>({ mods: null, resourcepacks: null, shaderpacks: null });
  let checking = $state<Record<ContentKind, boolean>>({ mods: false, resourcepacks: false, shaderpacks: false });
  let busy = $state(false);
  let progress = $state<ContentProgress | null>(null);
  let error = $state("");
  let notice = $state("");
  let armed = $state<string | null>(null);
  let dragging = $state(false);
  let root = $state<HTMLDivElement>();
  let loadedFor = "";

  const meta = $derived(KINDS.find((k) => k.id === kind)!);
  const running = $derived(instance ? !!lib.running[instance.id] : false);
  // En Windows los .jar del juego abierto están bloqueados
  const locked = $derived(running && kind === "mods");
  const list = $derived(items[kind] ?? []);
  const info = $derived(remote[kind] ?? {});
  const base = (f: string) => f.replace(/\.disabled$/, "");
  const remoteOf = (i: ContentItem) => info[base(i.file_name)];
  const updatable = $derived(list.filter((i) => remoteOf(i)?.update));
  const disabledCount = $derived(list.filter((i) => !i.enabled).length);
  const isVanilla = $derived(!!instance && !instance.loader && !instance.custom?.loader);

  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return list.filter((i) => {
      if (filter === "on" && !i.enabled) return false;
      if (filter === "off" && i.enabled) return false;
      if (filter === "updates" && !remoteOf(i)?.update) return false;
      if (!q) return true;
      const r = remoteOf(i);
      return `${i.name} ${r?.title ?? ""} ${i.file_name} ${i.mod_id ?? ""} ${i.authors.join(" ")}`.toLowerCase().includes(q);
    });
  });

  async function guard(task: () => Promise<void>) {
    error = "";
    busy = true;
    try {
      await task();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function load(k: ContentKind) {
    if (!instance) return;
    const id = instance.id;
    try {
      const l = await api.list(id, k);
      if (instance?.id === id) items[k] = l;
    } catch (e) {
      error = String(e);
    }
  }

  async function check(k: ContentKind, quiet = false) {
    if (!instance || checking[k]) return;
    const id = instance.id;
    checking[k] = true;
    if (!quiet) error = "";
    try {
      const res = await api.checkUpdates(id, k);
      if (instance?.id !== id) return;
      remote[k] = Object.fromEntries(res.map((r) => [base(r.file_name), r]));
      if (!quiet) {
        const n = res.filter((r) => r.update).length;
        notice = n ? `${n} ${n === 1 ? "actualización disponible" : "actualizaciones disponibles"}` : "Todo está al día";
      }
    } catch (e) {
      if (!quiet) error = `No se pudo consultar Modrinth: ${e}`;
    } finally {
      checking[k] = false;
    }
  }

  // Al cambiar de instancia: vaciar y cargar las tres listas; Modrinth solo para la pestaña abierta
  $effect(() => {
    const id = instance?.id ?? "";
    if (id === loadedFor) return;
    loadedFor = id;
    items = { mods: null, resourcepacks: null, shaderpacks: null };
    remote = { mods: null, resourcepacks: null, shaderpacks: null };
    notice = error = "";
    query = "";
    filter = "all";
    if (!id) return;
    Promise.all(KINDS.map((k) => load(k.id))).then(() => check(kind, true));
  });

  function switchKind(k: ContentKind) {
    kind = k;
    filter = "all";
    armed = null;
    notice = "";
    if (remote[k] === null && items[k]?.length) check(k, true);
  }

  async function toggle(i: ContentItem) {
    if (!instance) return;
    const id = instance.id;
    await guard(async () => {
      items[kind] = await api.setEnabled(id, kind, [i.file_name], !i.enabled);
    });
  }

  async function setAll(enabled: boolean) {
    if (!instance) return;
    const id = instance.id;
    const files = shown.filter((i) => i.enabled !== enabled).map((i) => i.file_name);
    if (!files.length) return;
    await guard(async () => {
      items[kind] = await api.setEnabled(id, kind, files, enabled);
      notice = `${files.length} ${files.length === 1 ? meta.one : meta.many} ${enabled ? "activados" : "desactivados"}`;
    });
  }

  // Borrado en dos clics, como el de instancias
  async function remove(i: ContentItem) {
    if (!instance) return;
    if (armed !== i.file_name) {
      armed = i.file_name;
      setTimeout(() => armed === i.file_name && (armed = null), 4000);
      return;
    }
    armed = null;
    const id = instance.id;
    await guard(async () => {
      items[kind] = await api.remove(id, kind, [i.file_name]);
      notice = `«${remoteOf(i)?.title ?? i.name}» borrado`;
    });
  }

  async function update(targets: ContentItem[]) {
    if (!instance || !targets.length) return;
    const id = instance.id;
    const k = kind;
    const updates = targets.flatMap((i) => {
      const u = remoteOf(i)?.update;
      return u ? [{ file_name: i.file_name, file: u.file }] : [];
    });
    await guard(async () => {
      progress = { instance_id: id, done: 0, total: updates.length };
      try {
        const res = await api.update(id, k, updates);
        items[k] = res.items;
        const ok = updates.length - res.failed.length;
        notice = ok ? `${ok} ${ok === 1 ? meta.one + " actualizado" : meta.many + " actualizados"}` : "";
        if (res.failed.length) error = res.failed.map(([f, e]) => `${f}: ${e}`).join("\n");
      } finally {
        progress = null;
      }
      await check(k, true);
    });
  }

  async function addPaths(paths: string[]) {
    if (!instance || !paths.length) return;
    const id = instance.id;
    const k = kind;
    await guard(async () => {
      items[k] = await api.addFiles(id, k, paths);
      notice = `${paths.length} ${paths.length === 1 ? "archivo añadido" : "archivos añadidos"}`;
      await check(k, true);
    });
  }

  async function browse() {
    try {
      await addPaths(await pickContent(kind === "mods"));
    } catch (e) {
      error = String(e);
    }
  }

  const active = () => !!root?.offsetParent && !document.querySelector(".backdrop");

  onMount(() => {
    const un = listen<ContentProgress>("content-progress", (e) => {
      if (progress && e.payload.instance_id === progress.instance_id) progress = e.payload;
    });
    const stopDrop = onFileDrop({
      hover: (on) => (dragging = on && active() && !locked),
      dropAll: (paths) => active() && !locked && addPaths(paths),
    });
    return () => {
      un.then((f) => f());
      stopDrop();
    };
  });

  function size(bytes: number) {
    if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toLocaleString("es-ES", { maximumFractionDigits: 1 })} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function sub(i: ContentItem) {
    const parts = [];
    if (i.authors.length) parts.push(`de ${i.authors.slice(0, 3).join(", ")}`);
    if (i.description) parts.push(i.description);
    return parts.join(" · ");
  }
</script>

<div class="content-page" class:dragging bind:this={root}>
  <div class="top">
    <h1>Mods y packs</h1>
    <span class="grow"></span>
    {#if lib.instances.length > 1 && instance}
      <label class="pick">
        <span class="sr-only">Instancia</span>
        <select value={instance.id} onchange={(e) => (lib.selectedId = e.currentTarget.value)}>
          {#each lib.instances as i (i.id)}<option value={i.id}>{i.name}</option>{/each}
        </select>
      </label>
    {/if}
    <button onclick={onback}><Icon name="grid" />Volver a la biblioteca</button>
  </div>

  {#if !instance}
    <p class="empty">Crea una instancia para gestionar sus mods.</p>
  {:else}
    <section class="panel head" aria-label="Instancia">
      <PixelIcon seed={instance.id} size={40} radius={5} />
      <div class="meta">
        <h2>{instance.name}</h2>
        <span class="secondary">
          Minecraft {instance.version} · {instLoader(instance).full}
          {#if items.mods}· {items.mods.length} {items.mods.length === 1 ? "mod" : "mods"}{/if}
        </span>
      </div>
      {#if running}<span class="state play">En juego</span>{/if}
      <button onclick={() => api.openFolder(instance.id, kind).catch((e) => (error = String(e)))}><Icon name="folder-open" />Carpeta</button>
    </section>

    <div class="tabs" role="tablist" aria-label="Tipo de contenido">
      {#each KINDS as k (k.id)}
        <button role="tab" aria-selected={kind === k.id} class:on={kind === k.id} onclick={() => switchKind(k.id)}>
          {k.label}<span class="count">{items[k.id]?.length ?? "–"}</span>
          {#if remote[k.id] && Object.values(remote[k.id]!).some((r) => r.update)}<span class="dot" title="Hay actualizaciones"></span>{/if}
        </button>
      {/each}
    </div>

    {#if locked}
      <p class="message warn" role="status"><Icon name="info" />El juego está abierto: ciérralo para activar, borrar o actualizar mods.</p>
    {:else if kind === "mods" && isVanilla}
      <p class="message muted" role="status"><Icon name="info" />Esta instancia es vanilla: los mods necesitan Fabric, Quilt, Forge o NeoForge.</p>
    {/if}
    {#if error}<p class="message error" role="alert"><Icon name="alert" /><span>{error}</span></p>{/if}

    <section class="table" aria-label={meta.label}>
      <div class="tablebar">
        <label class="search">
          <Icon name="search" />
          <span class="sr-only">Filtrar {meta.many}</span>
          <input bind:value={query} placeholder={`Filtrar ${meta.many}`} />
        </label>
        <div class="chips" role="group" aria-label="Mostrar">
          <button class:on={filter === "all"} onclick={() => (filter = "all")}>Todos</button>
          <button class:on={filter === "on"} onclick={() => (filter = "on")}>Activos</button>
          <button class:on={filter === "off"} onclick={() => (filter = "off")}>Desactivados <span class="n">{disabledCount}</span></button>
          <button class:on={filter === "updates"} onclick={() => (filter = "updates")}>Actualizables <span class="n up">{updatable.length}</span></button>
        </div>
        <span class="grow"></span>
        {#if progress}
          <span class="status"><Icon name="spinner" size={13} />Actualizando {progress.done + 1 > progress.total ? progress.total : progress.done + 1}/{progress.total}</span>
        {:else if checking[kind]}
          <span class="status"><Icon name="spinner" size={13} />Consultando Modrinth…</span>
        {:else if notice}
          <span class="status ok" aria-live="polite"><Icon name="check" size={13} />{notice}</span>
        {/if}
        <button onclick={() => check(kind)} disabled={checking[kind] || busy || !list.length} title="Buscar versiones nuevas en Modrinth">
          <Icon name="refresh" />Buscar actualizaciones
        </button>
        <button class="primary" onclick={() => update(updatable)} disabled={!updatable.length || busy || locked}>
          <Icon name="download" />Actualizar todo{updatable.length ? ` (${updatable.length})` : ""}
        </button>
      </div>

      <div class="rows">
        <div class="row header" aria-hidden="true">
          <span></span><span></span><span>Nombre</span><span>Versión</span><span>Archivo</span><span></span>
        </div>
        {#each shown as i (i.file_name)}
          {@const r = remoteOf(i)}
          <div class="row" class:off={!i.enabled}>
            <button
              class="switch"
              role="switch"
              aria-checked={i.enabled}
              aria-label={`${i.enabled ? "Desactivar" : "Activar"} ${i.name}`}
              title={i.enabled ? "Activado" : "Desactivado"}
              onclick={() => toggle(i)}
              disabled={busy || locked}
            ><span></span></button>
            <span class="ic thumb">
              {#if i.icon}<img src={i.icon} alt="" />{:else if r?.icon_url}<img src={r.icon_url} alt="" loading="lazy" />{:else}<PixelIcon seed={i.file_name} size={30} radius={4} />{/if}
            </span>
            <span class="what">
              <strong title={i.name}>{r?.title && i.name === base(i.file_name).replace(/\.(jar|zip|litemod)$/i, "") ? r.title : i.name}</strong>
              {#if sub(i)}<span class="sub" title={i.description ?? ""}>{sub(i)}</span>{/if}
            </span>
            <span class="ver mono">
              <span title={i.version ?? r?.current ?? ""}>{i.version ?? r?.current ?? "—"}</span>
              {#if r?.update}<span class="new" title={`Nueva versión: ${r.update.version_number}`}><Icon name="chevron" size={11} /><span>{r.update.version_number}</span></span>{/if}
            </span>
            <span class="file mono" title={i.file_name}><span>{i.file_name}</span><small>{i.is_dir ? "carpeta" : size(i.size)}</small></span>
            <span class="acts">
              {#if r?.update}
                <button class="small" onclick={() => update([i])} disabled={busy || locked}><Icon name="download" size={14} />Actualizar</button>
              {/if}
              <button
                class="ghost icon small danger"
                class:armed={armed === i.file_name}
                aria-label={armed === i.file_name ? `Confirmar: borrar ${i.name}` : `Borrar ${i.name}`}
                title={armed === i.file_name ? "Pulsa otra vez para borrar" : "Borrar"}
                onclick={() => remove(i)}
                disabled={busy || locked}
              ><Icon name="trash" size={14} /></button>
            </span>
          </div>
        {:else}
          <div class="empty-rows">
            {#if items[kind] === null}
              <Icon name="spinner" /> Leyendo {meta.many}…
            {:else if list.length}
              Ningún {meta.one} coincide con el filtro.
            {:else}
              <p>No hay {meta.many} en esta instancia.</p>
              <p class="tiny">Arrastra archivos {meta.ext} aquí o usa «Añadir archivos».</p>
            {/if}
          </div>
        {/each}
      </div>

      <div class="tablefoot">
        <button onclick={browse} disabled={busy || locked}><Icon name="plus" />Añadir archivos</button>
        <span class="grow"></span>
        {#if list.length}
          <span class="tiny">{list.length - disabledCount} de {list.length} activos</span>
          <button class="ghost" onclick={() => setAll(true)} disabled={busy || locked || !shown.some((i) => !i.enabled)}>Activar {query || filter !== "all" ? "los visibles" : "todos"}</button>
          <button class="ghost" onclick={() => setAll(false)} disabled={busy || locked || !shown.some((i) => i.enabled)}>Desactivar {query || filter !== "all" ? "los visibles" : "todos"}</button>
        {/if}
      </div>
    </section>
  {/if}
  {#if dragging}<div class="drop" aria-hidden="true"><Icon name="download" size={22} />Suelta para añadir {meta.many}</div>{/if}
</div>

<style>
  .content-page { position: relative; height: 100%; display: flex; flex-direction: column; gap: 14px; padding: 25px 24px; min-width: 0; }
  .top { display: flex; align-items: center; gap: 8px; }
  .grow { flex: 1; min-width: 0; }
  .pick select { min-width: 200px; max-width: 280px; }

  .head { display: flex; align-items: center; gap: 12px; padding: 11px 13px; }
  .meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .meta h2 { font-size: 15px; letter-spacing: -0.2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .state { font-size: 11px; color: var(--muted); padding: 4px 8px; border: 1px solid var(--line); border-radius: 4px; }
  .state.play { color: var(--ok); }

  .tabs { display: flex; gap: 2px; border-bottom: 1px solid var(--line); margin-bottom: -6px; }
  .tabs button {
    position: relative; min-height: 0; padding: 8px 12px 9px; border: 0; border-radius: 4px 4px 0 0; background: transparent;
    color: var(--muted); font-weight: 500;
  }
  .tabs button:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .tabs button.on { color: var(--text); font-weight: 600; box-shadow: inset 0 -2px var(--accent); }
  .tabs .count { color: var(--faint); font-size: 11px; font-weight: 400; font-variant-numeric: tabular-nums; }
  .tabs .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }

  .message { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; white-space: pre-line; overflow-wrap: anywhere; }
  .message.warn { color: var(--warn); }
  .message :global(svg) { margin-top: 1px; }

  .table { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--side); border: 1px solid var(--line); border-radius: 4px; overflow: hidden; }
  .tablebar, .tablefoot { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding: 6px 8px; background: var(--surface); }
  .tablebar { border-bottom: 1px solid var(--line); }
  .tablefoot { border-top: 1px solid var(--line); }
  .tablebar .search { width: 210px; background: var(--bg); }
  .tablebar .search input { min-height: 27px; }
  .tablebar > button, .tablefoot button { min-height: 28px; padding: 4px 9px; }
  .chips { display: flex; gap: 3px; }
  .chips button { min-height: 28px; padding: 4px 9px; background: transparent; border-color: transparent; color: var(--muted); font-weight: 500; }
  .chips button.on { background: var(--selected); border-color: var(--focus); color: var(--text); }
  .chips .n { color: var(--faint); font-variant-numeric: tabular-nums; }
  .chips .n.up { color: var(--accent); }
  .status { display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--muted); white-space: nowrap; }
  .status.ok :global(svg) { color: var(--accent); }

  .rows { flex: 1; min-height: 0; overflow-y: auto; }
  .row {
    display: grid; grid-template-columns: 34px 32px minmax(0, 2.4fr) minmax(0, 1.1fr) minmax(0, 1.4fr) 128px;
    align-items: center; gap: 10px; min-height: 46px; padding: 5px 10px; border-bottom: 1px solid #ffffff08;
  }
  .row:hover:not(.header) { background: #ffffff05; }
  .row.header {
    position: sticky; top: 0; z-index: 1; min-height: 0; padding-top: 7px; padding-bottom: 7px;
    background: var(--side); border-bottom: 1px solid var(--line); color: var(--muted); font-size: 11px; font-weight: 550;
  }
  .row.off .ic, .row.off .what, .row.off .ver { opacity: 0.5; }
  .row.off .what strong { text-decoration: line-through; text-decoration-color: #ffffff40; }

  .switch {
    width: 30px; min-width: 0; height: 17px; min-height: 0; padding: 0; border-radius: 9px;
    background: var(--control); border: 1px solid var(--line); justify-content: flex-start;
  }
  .switch span { width: 11px; height: 11px; margin-left: 2px; border-radius: 50%; background: var(--muted); transition: transform 0.12s; }
  .switch[aria-checked="true"] { background: var(--accent); border-color: var(--accent); }
  .switch[aria-checked="true"]:hover:not(:disabled) { background: var(--accent); filter: brightness(1.08); }
  .switch[aria-checked="true"] span { background: var(--accent-ink); transform: translateX(13px); }

  .ic { width: 30px; height: 30px; border-radius: 4px; }
  .ic img { image-rendering: pixelated; }
  .what { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
  .what strong { font-size: 12.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ver { display: flex; flex-direction: column; gap: 1px; min-width: 0; overflow: hidden; font-size: 11px; }
  .ver > span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .new { display: flex; align-items: center; gap: 2px; min-width: 0; color: var(--accent); }
  .new > span { overflow: hidden; text-overflow: ellipsis; }
  .file { display: flex; flex-direction: column; gap: 1px; min-width: 0; font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .file > span { overflow: hidden; text-overflow: ellipsis; }
  .file small { font-family: var(--font-ui); color: var(--faint); font-size: 10.5px; }
  .acts { display: flex; justify-content: flex-end; align-items: center; gap: 4px; }
  .acts .small { min-height: 27px; padding: 4px 8px; font-size: 11.5px; }
  .acts .icon.small { min-width: 27px; padding: 5px; }

  .empty-rows { display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 44px 12px; color: var(--muted); text-align: center; }
  .empty-rows:has(:global(svg)) { flex-direction: row; justify-content: center; }

  .drop {
    position: absolute; inset: 12px; z-index: 5; display: flex; align-items: center; justify-content: center; gap: 10px;
    border: 2px dashed var(--focus); border-radius: 8px; background: #000a; color: var(--accent); font-weight: 600; pointer-events: none;
  }

  @media (max-width: 980px) {
    .row { grid-template-columns: 34px 32px minmax(0, 2.4fr) minmax(0, 1.1fr) 112px; }
    .row > .file, .row.header > span:nth-child(5) { display: none; }
  }
</style>
