<script lang="ts">
  // Mods de CurseForge que su autor no deja descargar desde launchers: se bajan de la web en
  // una ventana del launcher, que los importa sola.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import { parallel, PARALLEL_OPTIONS } from "$lib/parallel.svelte";
  import { instancesApi, modpacksApi, type BlockedFile, type ManualEvent } from "$lib/api";

  let { instanceId, files }: { instanceId: string; files: BlockedFile[] } = $props();

  let done = $state<string[]>([]);
  /** Mods con la página abierta; `true` si ya se están bajando. */
  let active = $state<Record<string, boolean>>({});
  let error = $state("");

  const missing = $derived(files.filter((f) => !done.includes(f.file_name)));
  const running = $derived(Object.keys(active).length > 0);

  async function run(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    }
  }

  const download = (list: BlockedFile[]) => run(() => modpacksApi.manualDownload(instanceId, list, parallel.value));

  function onEvent(e: ManualEvent) {
    if (e.instance_id !== instanceId) return;
    const file = e.file_name;
    if (e.state === "error") {
      error = e.message ?? "";
      if (file && file in active) active[file] = false;
    } else if (!file) {
      if (e.state === "closed") active = {};
    } else if (e.state === "open" || e.state === "downloading") {
      active[file] = e.state === "downloading";
    } else {
      delete active[file];
      if (e.state === "done" && !done.includes(file)) done.push(file);
    }
  }

  onMount(() => {
    const un = listen<ManualEvent>("manual-download", (e) => onEvent(e.payload));
    return () => un.then((f) => f());
  });
</script>

<div class="actions">
  {#if missing.length}
    {#if running}
      <button type="button" onclick={() => run(modpacksApi.stopManualDownloads)}><Icon name="stop" />Parar</button>
    {:else}
      <button type="button" class="primary" onclick={() => download(missing)}>
        <Icon name="download" />{missing.length > 1 ? `Descargar los ${missing.length}` : "Descargar"}
      </button>
    {/if}
    {#if files.length > 1}
      <label class="parallel">A la vez
        <select bind:value={parallel.value} disabled={running}>
          {#each PARALLEL_OPTIONS as n (n)}<option value={n}>{n}</option>{/each}
        </select>
      </label>
    {/if}
  {:else}
    <span class="ready"><Icon name="check-circle" />Ya están todos en la instancia</span>
  {/if}
  <button type="button" onclick={() => instancesApi.openFolder(instanceId)}><Icon name="folder-open" />Abrir carpeta de la instancia</button>
</div>
{#if missing.length}
  <p class="hint">{parallel.value > 1 ? `Se abre CurseForge en ${parallel.value} ventanas del launcher` : "Se abre CurseForge en una ventana del launcher"}. Cada mod que se descargue ahí se añade solo a la instancia y se pasa al siguiente.</p>
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}

<ul>
  {#each files as f (f.file_name)}
    {@const ok = done.includes(f.file_name)}
    {@const now = active[f.file_name]}
    <li>
      <span class="mark" class:ok>
        <Icon name={ok ? "check-circle" : now ? "spinner" : now === false ? "globe" : "download"} size={15} />
      </span>
      <span class="what">
        {#if ok}
          <strong>{f.name}</strong>
        {:else}
          <button type="button" class="name" title="Descargar este mod" onclick={() => download([f])}>{f.name}</button>
        {/if}
        <small class="mono">{f.file_name} → {f.folder}/</small>
      </span>
      {#if ok}
        <span class="side">Añadido</span>
      {:else}
        <a class="side" href={f.download_url} title="Descárgalo con tu navegador y ponlo en la carpeta {f.folder}" onclick={(e) => { e.preventDefault(); openUrl(f.download_url); }}>Abrir en mi navegador</a>
      {/if}
    </li>
  {/each}
</ul>

<style>
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .ready { display: inline-flex; align-items: center; gap: 7px; color: var(--accent); font-weight: 500; }
  .parallel { display: inline-flex; align-items: center; gap: 8px; font-size: 13px; color: var(--muted); }
  .hint { margin: 0; font-size: 12px; color: var(--muted); line-height: 1.5; }
  .error { margin: 0; font-size: 12.5px; }
  ul { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 10px; }
  li { display: flex; align-items: center; gap: 10px; }
  .mark { display: grid; flex: none; color: var(--muted); }
  .mark.ok { color: var(--accent); }
  .what { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .what small { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what strong { font-weight: 500; }
  .name { min-height: 0; padding: 0; border: 0; background: transparent; color: var(--text); font-weight: 500; text-align: left; }
  .name:hover:not(:disabled) { background: transparent; text-decoration: underline; }
  .side { flex: none; font-size: 12px; color: var(--muted); }
</style>
