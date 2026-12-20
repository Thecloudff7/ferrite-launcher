<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import DefaultIcon from "$lib/DefaultIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { compact } from "$lib/format";
  import { isPack, onFileDrop, pickPack } from "$lib/files";
  import {
    instancesApi,
    modpacksApi as api,
    isSupported,
    type BlockedFile,
    type ModpackProgress,
    type PackResult,
  } from "$lib/api";

  let { oninstalled }: { oninstalled?: () => void } = $props();

  type Source = "modrinth" | "curseforge";
  // Resultado y versión normalizados para las dos fuentes
  type Hit = { id: string; title: string; author: string; description: string; icon: string | null; downloads: number };
  type Version = { id: string; title: string; meta: string; ok: boolean; install: () => Promise<PackResult> };

  let source = $state<Source>("modrinth");
  let cfAvailable = $state(false);
  let query = $state("");
  let hits = $state<Hit[]>([]);
  let loading = $state(false);
  let error = $state("");
  let notice = $state("");
  let blocked = $state<{ instanceId: string; files: BlockedFile[] } | null>(null);

  let open = $state<Hit | null>(null);
  let versions = $state<Version[] | null>(null);
  let chosen = $state("");

  let installing = $state(false);
  let progress = $state<ModpackProgress | null>(null);
  let root = $state<HTMLDivElement>();
  let dragging = $state(false);

  const SOURCES: { id: Source; label: string }[] = [
    { id: "modrinth", label: "Modrinth" },
    { id: "curseforge", label: "CurseForge" },
  ];

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    }
  }

  async function search(ev?: SubmitEvent) {
    ev?.preventDefault();
    loading = true;
    await guard(async () => {
      if (source === "modrinth") {
        hits = (await api.search(query)).map((h) => ({
          id: h.project_id,
          title: h.title,
          author: h.author,
          description: h.description,
          icon: h.icon_url,
          downloads: h.downloads,
        }));
      } else {
        hits = (await api.cfSearch(query)).map((m) => ({
          id: String(m.id),
          title: m.name,
          author: m.authors[0]?.name ?? "",
          description: m.summary,
          icon: m.logo?.thumbnailUrl ?? null,
          downloads: m.downloadCount,
        }));
      }
    });
    loading = false;
  }

  function switchSource(s: Source) {
    if (s === source) return;
    source = s;
    hits = [];
    open = null;
    search();
  }

  async function choose(hit: Hit) {
    open = hit;
    versions = null;
    chosen = "";
    await guard(async () => {
      let list: Version[];
      if (source === "modrinth") {
        list = (await api.versions(hit.id)).filter(isSupported).map((v) => ({
          id: v.id,
          title: v.version_number,
          meta: `MC ${v.game_versions.join(", ")} · ${v.loaders.join(", ")}`,
          ok: true,
          install: () => api.install(v),
        }));
      } else {
        list = (await api.cfFiles(Number(hit.id))).map((f) => ({
          id: String(f.id),
          title: f.displayName,
          meta: f.downloadUrl ? f.gameVersions.join(", ") : "No descargable desde el launcher",
          ok: !!f.downloadUrl,
          install: () => api.cfInstall(f),
        }));
      }
      // Evitar que una respuesta tardía pise otra selección
      if (open?.id !== hit.id) return;
      versions = list;
      chosen = list.find((v) => v.ok)?.id ?? "";
    });
  }

  async function run(task: () => Promise<PackResult>) {
    installing = true;
    notice = "";
    blocked = null;
    await guard(async () => {
      const res = await task();
      notice = `«${res.instance.name}» instalado en el grupo Modpacks.`;
      if (res.blocked.length) blocked = { instanceId: res.instance.id, files: res.blocked };
      open = null;
      oninstalled?.();
    });
    installing = false;
    progress = null;
  }

  function install() {
    const v = versions?.find((v) => v.id === chosen);
    if (v) run(v.install);
  }

  function importPath(path: string | null) {
    if (!path || installing) return;
    if (!isPack(path)) {
      error = "Solo se pueden importar archivos .mrpack o .zip";
      return;
    }
    run(() => api.importPath(path));
  }

  async function browse() {
    try {
      importPath(await pickPack());
    } catch (e) {
      error = String(e);
    }
  }

  // Solo si esta pestaña está a la vista y no hay un diálogo abierto encima
  const active = () => !!root?.offsetParent && !document.querySelector(".backdrop");

  onMount(() => {
    api.cfAvailable().then((v) => (cfAvailable = v));
    search();
    const un = listen<ModpackProgress>("modpack-progress", (e) => (progress = e.payload));
    const stopDrop = onFileDrop({
      hover: (on) => (dragging = on && active()),
      drop: (path) => active() && importPath(path),
    });
    return () => {
      un.then((f) => f());
      stopDrop();
    };
  });
</script>

<div class="layout" bind:this={root}>
  <section class="list">
    <header class="top">
      <div class="title">
        <h1>Modpacks</h1>
      </div>
      <div class="sources" role="group" aria-label="Fuente">
        {#each SOURCES as s (s.id)}
          <button
            class:on={source === s.id}
            aria-pressed={source === s.id}
            onclick={() => switchSource(s.id)}
            disabled={s.id === "curseforge" && !cfAvailable}
            title={s.id === "curseforge" && !cfAvailable ? "Falta la clave de CurseForge: añádela en Ajustes" : ""}
          ><span class={`dot ${s.id}`}></span>{s.label}</button>
        {/each}
      </div>
      <button onclick={browse} disabled={installing}><Icon name="folder-open" />Importar</button>
    </header>

    <form class="search" onsubmit={search}>
      <Icon name="search" />
      <span class="sr-only">Buscar modpacks</span>
      <input placeholder={`Buscar en ${source === "modrinth" ? "Modrinth" : "CurseForge"}…`} bind:value={query} />
      {#if loading}<Icon name="spinner" />{:else if hits.length}<span class="muted n">{hits.length} resultados</span>{/if}
    </form>

    {#if notice}<p class="ok note">{notice}</p>{/if}
    {#if error}<p class="error note">{error}</p>{/if}
    {#if blocked}
      <div class="blocked panel">
        <p>
          Estos mods no se pueden descargar automáticamente (lo decide su autor). Descárgalos a mano y
          ponlos en la carpeta indicada de la instancia:
        </p>
        <ul>
          {#each blocked.files as f (f.file_name)}
            <li>
              <span class="bname">
                <a href={f.download_url} title="Abre CurseForge y empieza la descarga" onclick={(e) => { e.preventDefault(); openUrl(f.download_url); }}><Icon name="download" size={13} />{f.name}</a>
                <a class="bpage" href={f.url} onclick={(e) => { e.preventDefault(); openUrl(f.url); }}>ver página</a>
              </span>
              <small class="mono">{f.file_name} → {f.folder}/</small>
            </li>
          {/each}
        </ul>
        <button onclick={() => instancesApi.openFolder(blocked!.instanceId)}><Icon name="folder" />Abrir carpeta de la instancia</button>
      </div>
    {/if}

    <ul class="hits">
      {#each hits as hit (hit.id)}
        <li>
          <button class="hit" class:selected={open?.id === hit.id} onclick={() => choose(hit)}>
            <span class="thumb ic">
              {#if hit.icon}
                <img src={hit.icon} alt="" />
              {:else}
                <DefaultIcon seed={hit.id} size={46} radius={5} />
              {/if}
            </span>
            <span class="info">
              <span class="name"><strong>{hit.title}</strong>{#if hit.author}<small>de {hit.author}</small>{/if}</span>
              <span class="desc">{hit.description}</span>
            </span>
            <span class="dl mono"><Icon name="download" size={14} />{compact(hit.downloads)}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if !loading && hits.length === 0 && !error}
      <p class="muted">No hay resultados{query ? ` para «${query}»` : ""}.</p>
    {/if}
  </section>

  <aside class="details">
    {#if installing}
      <div class="installing">
        <Icon name="spinner" size={28} />
        <h2>Instalando…</h2>
        <p class="muted">{progress ? `${progress.done}/${progress.total} archivos` : "Preparando la descarga"}</p>
        <div class="bar"><div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "4%"}></div></div>
      </div>
    {:else if open}
      <div class="packhead">
        <span class="thumb ic big-ic">
          {#if open.icon}
            <img src={open.icon} alt="" />
          {:else}
            <DefaultIcon seed={open.id} size={64} radius={5} />
          {/if}
        </span>
        <div class="pt">
          <h2>{open.title}</h2>
          <span class="muted">{open.author ? `de ${open.author} · ` : ""}{source === "modrinth" ? "Modrinth" : "CurseForge"}</span>
        </div>
      </div>
      <p class="long">{open.description}</p>

      <fieldset>
        <legend><h3>Versión</h3></legend>
        {#if versions === null}
          <p class="muted"><Icon name="spinner" /> Cargando versiones…</p>
        {:else if versions.length === 0}
          <p class="muted">No hay versiones que se puedan instalar.</p>
        {:else}
          <div class="vers">
            {#each versions as v (v.id)}
              <label class="ver" class:on={chosen === v.id} class:off={!v.ok}>
                <input type="radio" name="pack-version" value={v.id} bind:group={chosen} disabled={!v.ok} />
                <span class="vt">
                  <span class="mono">{v.title}</span>
                  <span class="vm">{v.meta}</span>
                </span>
              </label>
            {/each}
          </div>
        {/if}
      </fieldset>

      <button class="primary install" onclick={install} disabled={!chosen}><Icon name="download" size={18} stroke={2.5} />Instalar</button>
      <p class="muted where">Se creará en el grupo <strong>Modpacks</strong></p>
    {:else}
      <div class="placeholder">
        <Icon name="package" size={32} stroke={1.6} />
        <p>Elige un modpack de la lista para ver sus versiones.</p>
      </div>
    {/if}

    <button class="drop" class:dragging disabled={installing} onclick={browse}>
      <Icon name="package" size={26} stroke={1.6} />
      <span>Arrastra aquí un <span class="mono">.mrpack</span>, un <span class="mono">.zip</span> de CurseForge o una exportación de Prism</span>
    </button>
  </aside>
</div>

<style>
  .layout { display: flex; height: 100%; }
  .list { flex: 1; min-width: 0; overflow-y: auto; padding: 19px 21px 30px; display: flex; flex-direction: column; gap: 12px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .title { margin-right: auto; }
  .sources { display: flex; gap: 4px; }
  .sources button { color: var(--muted); font-weight: 500; }
  .sources button.on, .sources button.on:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); color: var(--text); }
  .dot { width: 8px; height: 8px; border-radius: 2px; }
  .dot.modrinth { background: #6fc99a; }
  .dot.curseforge { background: #e78a59; }

  .search { background: var(--surface); }
  .n { font-size: 11px; white-space: nowrap; }
  .note { font-size: 12px; }

  .blocked { padding: 13px 15px; }
  .blocked p { margin: 0 0 8px; font-size: 12px; }
  .blocked ul { list-style: none; padding: 0; margin: 0 0 12px; display: flex; flex-direction: column; gap: 6px; }
  .blocked li { display: flex; flex-direction: column; }

  .hits { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 7px; }
  .hit { width: 100%; justify-content: flex-start; gap: 11px; padding: 8px; text-align: left; white-space: normal; font-weight: 400; background: var(--surface); }
  .hit.selected, .hit.selected:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); }
  .ic { width: 46px; height: 46px; }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .name { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
  .name strong { font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .name small { font-size: 11px; white-space: nowrap; }
  .desc { font-size: 12px; color: var(--muted); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .dl { flex: none; display: flex; align-items: center; gap: 5px; font-size: 11px; color: var(--muted); font-family: var(--font-ui); }

  .details {
    flex: 0 0 320px; overflow-y: auto; padding: 19px 18px; display: flex; flex-direction: column; gap: 14px;
    background: var(--surface); border-left: 1px solid var(--line);
  }
  .packhead { display: flex; align-items: center; gap: 12px; }
  .big-ic { width: 64px; height: 64px; }
  .pt { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .pt h2 { font-size: 16px; letter-spacing: -0.3px; overflow-wrap: anywhere; }
  .pt span { font-size: 11px; }
  .long { margin: 0; font-size: 12px; line-height: 1.55; color: var(--muted); }
  fieldset { margin: 0; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 8px; }
  .vers { display: flex; flex-direction: column; gap: 5px; max-height: 280px; overflow-y: auto; }
  .ver { display: flex; align-items: center; gap: 9px; padding: 8px 9px; cursor: pointer; background: var(--bg); border: 1px solid var(--line); border-radius: var(--radius); }
  .ver:hover { background: var(--control); }
  .ver.on { background: var(--selected); border-color: var(--focus); }
  .ver.off { opacity: 0.5; cursor: default; }
  .vt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .vt .mono { font-size: 12px; font-family: var(--font-ui); font-weight: 500; overflow-wrap: anywhere; }
  .vm { font-size: 11px; color: var(--muted); overflow-wrap: anywhere; }
  .install { min-height: 37px; }
  .where { font-size: 11px; color: var(--muted); text-align: center; }
  .where strong { color: var(--text); font-weight: 550; }

  .placeholder, .installing { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 48px 12px; text-align: center; color: var(--muted); }
  .placeholder p, .installing p { margin: 0; }
  .installing :global(svg) { color: var(--accent); }
  .installing h2 { color: var(--text); font-size: 15px; }
  .installing .bar { width: 100%; margin-top: 6px; }

  .drop {
    margin-top: auto; justify-content: flex-start; gap: 11px; padding: 13px; text-align: left; white-space: normal; font-weight: 400;
    background: var(--bg); border: 1px dashed var(--line); color: var(--muted); font-size: 12px;
  }
  .drop :global(svg) { color: var(--accent); }
  .drop .mono { color: var(--text); }
  .drop:hover:not(:disabled), .drop.dragging { background: var(--selected); border-color: var(--focus); }

  @media (max-width: 1020px) {
    .details { flex-basis: 280px; }
  }
  .bname { display: flex; align-items: baseline; gap: 10px; }
  .bname a:first-child { display: inline-flex; align-items: center; gap: 5px; }
  .bpage { font-size: 11px; color: var(--muted); }
</style>
