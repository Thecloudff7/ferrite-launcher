<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { compact } from "$lib/format";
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
  let fileInput = $state<HTMLInputElement>();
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
          icon: m.logo?.thumbnail_url ?? null,
          downloads: m.download_count,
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
          title: f.display_name,
          meta: f.download_url ? f.game_versions.join(", ") : "No descargable desde el launcher",
          ok: !!f.download_url,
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

  async function importBlob(file: File) {
    if (!/\.(mrpack|zip)$/i.test(file.name)) {
      error = "Solo se pueden importar archivos .mrpack o .zip";
      return;
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    run(() => api.importFile(bytes));
  }

  async function importFile() {
    const file = fileInput?.files?.[0];
    if (!file) return;
    fileInput!.value = "";
    importBlob(file);
  }

  function drop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    const file = e.dataTransfer?.files[0];
    if (file && !installing) importBlob(file);
  }

  onMount(() => {
    api.cfAvailable().then((v) => (cfAvailable = v));
    search();
    const un = listen<ModpackProgress>("modpack-progress", (e) => (progress = e.payload));
    return () => un.then((f) => f());
  });
</script>

<div class="layout">
  <section class="list">
    <header class="top">
      <div class="title">
        <h1>Modpacks</h1>
        <p class="muted">Busca e instala en un clic, o importa un archivo</p>
      </div>
      <div class="sources" role="group" aria-label="Fuente">
        {#each SOURCES as s (s.id)}
          <button
            class:on={source === s.id}
            aria-pressed={source === s.id}
            onclick={() => switchSource(s.id)}
            disabled={s.id === "curseforge" && !cfAvailable}
            title={s.id === "curseforge" && !cfAvailable ? "Esta versión del launcher no tiene clave de CurseForge" : ""}
          ><span class={`dot ${s.id}`}></span>{s.label}</button>
        {/each}
      </div>
      <button onclick={() => fileInput?.click()} disabled={installing}><Icon name="download" />Importar</button>
      <input type="file" accept=".mrpack,.zip" bind:this={fileInput} onchange={importFile} hidden />
    </header>

    <form class="search" onsubmit={search}>
      <Icon name="search" size={18} />
      <span class="sr-only">Buscar modpacks</span>
      <input placeholder={`Buscar en ${source === "modrinth" ? "Modrinth" : "CurseForge"}…`} bind:value={query} />
      {#if loading}<Icon name="spinner" />{:else if hits.length}<span class="muted n">{hits.length} resultados</span>{/if}
    </form>

    {#if notice}<p class="ok note">{notice}</p>{/if}
    {#if error}<p class="error note">{error}</p>{/if}
    {#if blocked}
      <div class="blocked">
        <p>
          Estos mods no se pueden descargar automáticamente (lo decide su autor). Descárgalos a mano y
          ponlos en la carpeta indicada de la instancia:
        </p>
        <ul>
          {#each blocked.files as f (f.file_name)}
            <li>
              <a href={f.url} onclick={(e) => { e.preventDefault(); openUrl(f.url); }}>{f.name}</a>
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
            {#if hit.icon}
              <img src={hit.icon} alt="" width="52" height="52" />
            {:else}
              <PixelIcon seed={hit.id} size={52} radius={8} />
            {/if}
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
        {#if open.icon}
          <img src={open.icon} alt="" width="72" height="72" />
        {:else}
          <PixelIcon seed={open.id} size={72} radius={12} />
        {/if}
        <div class="pt">
          <h2>{open.title}</h2>
          <span class="muted">{open.author ? `de ${open.author} · ` : ""}{source === "modrinth" ? "Modrinth" : "CurseForge"}</span>
        </div>
      </div>
      <p class="long">{open.description}</p>

      <fieldset>
        <legend class="label">Versión</legend>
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

    <button
      class="drop"
      class:dragging
      disabled={installing}
      onclick={() => fileInput?.click()}
      ondragover={(e) => { e.preventDefault(); dragging = true; }}
      ondragleave={() => (dragging = false)}
      ondrop={drop}
    >
      <Icon name="package" size={26} stroke={1.6} />
      <span>Arrastra aquí un <span class="mono">.mrpack</span> o un <span class="mono">.zip</span> de CurseForge</span>
    </button>
  </aside>
</div>

<style>
  .layout { display: flex; height: 100%; }
  .list { flex: 1; min-width: 0; overflow-y: auto; padding: 24px 28px 40px; display: flex; flex-direction: column; gap: 16px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .title { margin-right: auto; display: flex; flex-direction: column; gap: 2px; }
  .title p { margin: 0; font-size: 13px; }
  .sources { display: flex; gap: 4px; padding: 4px; background: var(--surface); border: 1px solid var(--border); border-radius: 10px; }
  .sources button { height: 32px; padding: 0 12px; border: 0; background: transparent; color: var(--muted); font-weight: 600; font-size: 13px; }
  .sources button.on, .sources button.on:hover:not(:disabled) { background: var(--border); color: var(--text); }
  .dot { width: 8px; height: 8px; border-radius: 4px; }
  .dot.modrinth { background: var(--ok); }
  .dot.curseforge { background: #f0a08a; }

  .search {
    display: flex; align-items: center; gap: 10px; height: 46px; padding: 0 14px; border-radius: 10px;
    background: var(--surface); border: 1px solid var(--border); color: var(--muted);
  }
  .search:focus-within { border-color: var(--accent); box-shadow: 0 0 0 3px rgba(242, 166, 75, 0.12); color: var(--accent); }
  .search input { flex: 1; min-width: 0; border: 0; background: transparent; padding: 0; height: 100%; font-size: 15px; color: var(--text); box-shadow: none; }
  .n { font-size: 12px; white-space: nowrap; }
  .note { margin: 0; }

  .blocked { border: 1px solid rgba(242, 166, 75, 0.4); background: rgba(242, 166, 75, 0.06); border-radius: 12px; padding: 14px 16px; }
  .blocked p { margin: 0 0 8px; color: var(--text-2); }
  .blocked ul { list-style: none; padding: 0; margin: 0 0 12px; display: flex; flex-direction: column; gap: 6px; }
  .blocked li { display: flex; flex-direction: column; }

  .hits { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 8px; }
  .hit {
    width: 100%; height: auto; justify-content: flex-start; gap: 14px; padding: 12px 14px; border-radius: 12px;
    background: var(--surface); border-color: #232b27; text-align: left;
  }
  .hit:hover:not(:disabled) { background: var(--surface-2); border-color: #36423c; }
  .hit.selected, .hit.selected:hover:not(:disabled) { background: var(--surface-2); border-color: var(--accent); }
  .hit img, .packhead img { border-radius: 8px; flex: none; background: var(--surface-2); object-fit: cover; }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .name { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
  .name strong { font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .name small { font-size: 12px; white-space: nowrap; }
  .desc { font-size: 13px; color: #a9b5ae; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .dl { flex: none; display: flex; align-items: center; gap: 6px; font-size: 13px; color: var(--text-2); }

  .details {
    flex: 0 0 330px; overflow-y: auto; padding: 24px 22px; display: flex; flex-direction: column; gap: 18px;
    background: var(--side); border-left: 1px solid var(--line);
  }
  .packhead { display: flex; align-items: center; gap: 14px; }
  .packhead img { border-radius: 12px; box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45); }
  .pt { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .pt h2 { font-size: 20px; overflow-wrap: anywhere; }
  .pt span { font-size: 13px; }
  .long { margin: 0; font-size: 13px; line-height: 1.55; color: var(--text-2); }
  fieldset { margin: 0; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 8px; }
  .vers { display: flex; flex-direction: column; gap: 4px; max-height: 280px; overflow-y: auto; }
  .ver { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 8px; border: 1px solid transparent; cursor: pointer; }
  .ver:hover { background: var(--surface); }
  .ver.on { background: var(--surface-2); border-color: var(--border-strong); }
  .ver.off { opacity: 0.55; cursor: default; }
  .vt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .vt .mono { font-size: 13px; overflow-wrap: anywhere; }
  .vm { font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
  .install { height: 50px; border-radius: 10px; font-family: var(--font-display); font-weight: 700; font-size: 16px; }
  .where { margin: -8px 0 0; font-size: 12px; text-align: center; }
  .where strong { color: var(--text); font-weight: 500; }

  .placeholder, .installing { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 48px 12px; text-align: center; color: var(--muted); }
  .placeholder p, .installing p { margin: 0; }
  .installing { color: var(--accent); }
  .installing h2 { color: var(--text); }
  .installing .bar { width: 100%; margin-top: 6px; }

  .drop {
    margin-top: auto; height: auto; justify-content: flex-start; gap: 12px; padding: 16px; text-align: left;
    background: transparent; border: 1.5px dashed #33403a; border-radius: 12px; color: var(--muted); font-size: 13px;
  }
  .drop :global(svg) { color: var(--ok); }
  .drop .mono { color: var(--text); }
  .drop:hover:not(:disabled), .drop.dragging { background: rgba(127, 209, 174, 0.06); border-color: var(--ok); }

  @media (max-width: 1020px) {
    .details { flex-basis: 290px; }
  }
</style>
