<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    modpacksApi as api,
    isSupported,
    type ModpackProgress,
    type ProjectVersion,
    type SearchHit,
  } from "$lib/api";

  let { oninstalled }: { oninstalled?: () => void } = $props();

  let query = $state("");
  let hits = $state<SearchHit[]>([]);
  let loading = $state(false);
  let error = $state("");
  let notice = $state("");

  // Proyecto abierto para elegir versión
  let open = $state<SearchHit | null>(null);
  let versions = $state<ProjectVersion[]>([]);
  let chosen = $state("");

  let installing = $state(false);
  let progress = $state<ModpackProgress | null>(null);
  let fileInput = $state<HTMLInputElement>();

  const supported = $derived(versions.filter(isSupported));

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
      hits = await api.search(query);
    });
    loading = false;
  }

  async function choose(hit: SearchHit) {
    open = hit;
    versions = [];
    chosen = "";
    await guard(async () => {
      versions = await api.versions(hit.project_id);
      chosen = supported[0]?.id ?? "";
    });
  }

  async function run(task: () => Promise<{ name: string }>) {
    installing = true;
    notice = "";
    await guard(async () => {
      const inst = await task();
      notice = `"${inst.name}" instalado en el grupo Modpacks.`;
      open = null;
      oninstalled?.();
    });
    installing = false;
    progress = null;
  }

  function install() {
    const v = versions.find((v) => v.id === chosen);
    if (v) run(() => api.install(v));
  }

  async function importFile() {
    const file = fileInput?.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    fileInput!.value = "";
    run(() => api.importFile(bytes));
  }

  function fmt(n: number) {
    return n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : `${n}`;
  }

  onMount(() => {
    search();
    const un = listen<ModpackProgress>("modpack-progress", (e) => (progress = e.payload));
    return () => un.then((f) => f());
  });
</script>

<section class="card">
  <div class="top">
    <h2>Modpacks de Modrinth</h2>
    <button onclick={() => fileInput?.click()} disabled={installing}>Importar .mrpack</button>
    <input type="file" accept=".mrpack" bind:this={fileInput} onchange={importFile} hidden />
  </div>

  <form onsubmit={search}>
    <input placeholder="Buscar modpacks…" bind:value={query} />
    <button type="submit" disabled={loading}>Buscar</button>
  </form>

  {#if installing}
    <div class="installing">
      <span>Instalando… {progress ? `${progress.done}/${progress.total} mods` : ""}</span>
      <div class="bar">
        <div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "5%"}></div>
      </div>
    </div>
  {/if}
  {#if notice}<p class="ok">{notice}</p>{/if}
  {#if error}<p class="error">{error}</p>{/if}

  <ul>
    {#each hits as hit (hit.project_id)}
      <li>
        {#if hit.icon_url}
          <img src={hit.icon_url} alt="" width="48" height="48" />
        {:else}
          <div class="noicon"></div>
        {/if}
        <div class="info">
          <strong>{hit.title}</strong>
          <small>de {hit.author} · {fmt(hit.downloads)} descargas</small>
          <p>{hit.description}</p>

          {#if open?.project_id === hit.project_id}
            <div class="pick">
              {#if versions.length === 0 && !error}
                <span class="muted">Cargando versiones…</span>
              {:else if supported.length === 0}
                <span class="muted">Ninguna versión usa Fabric o Quilt (Forge aún no está soportado).</span>
              {:else}
                <select bind:value={chosen}>
                  {#each supported as v (v.id)}
                    <option value={v.id}>{v.version_number} · MC {v.game_versions.join(", ")} · {v.loaders.join(", ")}</option>
                  {/each}
                </select>
                <button class="primary" onclick={install} disabled={installing || !chosen}>Instalar</button>
              {/if}
              <button onclick={() => (open = null)}>Cancelar</button>
            </div>
          {/if}
        </div>
        {#if open?.project_id !== hit.project_id}
          <button onclick={() => choose(hit)} disabled={installing}>Ver versiones</button>
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  .top { display: flex; justify-content: space-between; align-items: center; }
  .top h2 { margin: 0; }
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
</style>
