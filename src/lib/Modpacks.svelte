<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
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
  type Version = { id: string; label: string; install: () => Promise<PackResult> };

  let source = $state<Source>("modrinth");
  let cfAvailable = $state(false);
  let query = $state("");
  let hits = $state<Hit[]>([]);
  let loading = $state(false);
  let error = $state("");
  let notice = $state("");
  let blocked = $state<{ instanceId: string; files: BlockedFile[] } | null>(null);

  let open = $state<string | null>(null);
  let versions = $state<Version[] | null>(null);
  let chosen = $state("");

  let installing = $state(false);
  let progress = $state<ModpackProgress | null>(null);
  let fileInput = $state<HTMLInputElement>();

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
    open = null;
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
    search();
  }

  async function choose(hit: Hit) {
    open = hit.id;
    versions = null;
    chosen = "";
    await guard(async () => {
      if (source === "modrinth") {
        versions = (await api.versions(hit.id)).filter(isSupported).map((v) => ({
          id: v.id,
          label: `${v.version_number} · MC ${v.game_versions.join(", ")} · ${v.loaders.join(", ")}`,
          install: () => api.install(v),
        }));
      } else {
        versions = (await api.cfFiles(Number(hit.id))).map((f) => ({
          id: String(f.id),
          label: `${f.display_name} · ${f.game_versions.join(", ")}${f.download_url ? "" : " (no descargable)"}`,
          install: () => api.cfInstall(f),
        }));
      }
      chosen = versions[0]?.id ?? "";
    });
  }

  async function run(task: () => Promise<PackResult>) {
    installing = true;
    notice = "";
    blocked = null;
    await guard(async () => {
      const res = await task();
      notice = `"${res.instance.name}" instalado en el grupo Modpacks.`;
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

  async function importFile() {
    const file = fileInput?.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    fileInput!.value = "";
    run(() => api.importFile(bytes));
  }

  function fmt(n: number) {
    return n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : `${Math.round(n)}`;
  }

  onMount(() => {
    api.cfAvailable().then((v) => (cfAvailable = v));
    search();
    const un = listen<ModpackProgress>("modpack-progress", (e) => (progress = e.payload));
    return () => un.then((f) => f());
  });
</script>

<section class="card">
  <div class="top">
    <div class="sources">
      <button class:on={source === "modrinth"} onclick={() => switchSource("modrinth")}>Modrinth</button>
      <button
        class:on={source === "curseforge"}
        onclick={() => switchSource("curseforge")}
        disabled={!cfAvailable}
        title={cfAvailable ? "" : "Esta versión del launcher no tiene clave de CurseForge"}
      >
        CurseForge
      </button>
    </div>
    <button onclick={() => fileInput?.click()} disabled={installing}>Importar archivo</button>
    <input type="file" accept=".mrpack,.zip" bind:this={fileInput} onchange={importFile} hidden />
  </div>

  <form onsubmit={search}>
    <input placeholder="Buscar modpacks…" bind:value={query} />
    <button type="submit" disabled={loading}>Buscar</button>
  </form>

  {#if installing}
    <div class="installing">
      <span>Instalando… {progress ? `${progress.done}/${progress.total} archivos` : ""}</span>
      <div class="bar">
        <div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "5%"}></div>
      </div>
    </div>
  {/if}
  {#if notice}<p class="ok">{notice}</p>{/if}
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
            <small>{f.file_name} → {f.folder}/</small>
          </li>
        {/each}
      </ul>
      <button onclick={() => instancesApi.openFolder(blocked!.instanceId)}>Abrir carpeta de la instancia</button>
    </div>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}

  <ul>
    {#each hits as hit (hit.id)}
      <li>
        {#if hit.icon}
          <img src={hit.icon} alt="" width="48" height="48" />
        {:else}
          <div class="noicon"></div>
        {/if}
        <div class="info">
          <strong>{hit.title}</strong>
          <small>de {hit.author} · {fmt(hit.downloads)} descargas</small>
          <p>{hit.description}</p>

          {#if open === hit.id}
            <div class="pick">
              {#if versions === null}
                <span class="muted">Cargando versiones…</span>
              {:else if versions.length === 0}
                <span class="muted">No hay versiones que se puedan instalar.</span>
              {:else}
                <select bind:value={chosen}>
                  {#each versions as v (v.id)}
                    <option value={v.id}>{v.label}</option>
                  {/each}
                </select>
                <button class="primary" onclick={install} disabled={installing || !chosen}>Instalar</button>
              {/if}
              <button onclick={() => (open = null)}>Cancelar</button>
            </div>
          {/if}
        </div>
        {#if open !== hit.id}
          <button onclick={() => choose(hit)} disabled={installing}>Ver versiones</button>
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  .top { display: flex; justify-content: space-between; align-items: center; }
  .sources { display: flex; gap: 4px; }
  .sources button { background: transparent; }
  .sources button.on { background: #2b303b; }
  form { display: flex; gap: 8px; margin: 16px 0; }
  form input { flex: 1; }
  ul { list-style: none; padding: 0; margin: 0; }
  li { display: flex; gap: 12px; padding: 10px 0; border-top: 1px solid #262a33; align-items: flex-start; }
  img, .noicon { border-radius: 8px; flex-shrink: 0; background: #12141a; width: 48px; height: 48px; }
  .info { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .info p { margin: 4px 0 0; color: #b8bcc6; font-size: 0.9rem; }
  .pick { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 8px; align-items: center; }
  .pick select { max-width: 100%; }
  .installing { font-size: 0.85rem; color: #8a8f99; margin-bottom: 12px; }
  .bar { height: 6px; background: #12141a; border-radius: 3px; overflow: hidden; margin-top: 4px; }
  .bar div { height: 100%; background: #3c8d3c; transition: width 0.2s; }
  .ok { color: #8fd18f; }
  .blocked { border: 1px solid #8d6a3c; border-radius: 8px; padding: 12px; margin-bottom: 12px; }
  .blocked li { border: 0; padding: 4px 0; flex-direction: column; gap: 0; }
</style>
