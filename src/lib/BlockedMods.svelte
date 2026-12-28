<script lang="ts">
  // Mods de CurseForge que su autor no deja descargar desde launchers: se bajan de la web en
  // una ventana del launcher, que los importa sola.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import { instancesApi, modpacksApi, type BlockedFile, type ManualEvent } from "$lib/api";

  let { instanceId, files }: { instanceId: string; files: BlockedFile[] } = $props();

  let done = $state<string[]>([]);
  let current = $state<{ file: string; downloading: boolean } | null>(null);
  let error = $state("");

  const missing = $derived(files.filter((f) => !done.includes(f.file_name)));

  async function download(list: BlockedFile[]) {
    error = "";
    try {
      await modpacksApi.manualDownload(instanceId, list);
    } catch (e) {
      error = String(e);
    }
  }

  function onEvent(e: ManualEvent) {
    if (e.instance_id !== instanceId) return;
    if (e.state === "closed") {
      current = null;
    } else if (e.state === "error") {
      error = e.message ?? "";
      if (current) current.downloading = false;
    } else if (e.file_name) {
      error = "";
      if (e.state === "done") {
        if (!done.includes(e.file_name)) done.push(e.file_name);
        if (current?.file === e.file_name) current = null;
      } else current = { file: e.file_name, downloading: e.state === "downloading" };
    }
  }

  onMount(() => {
    const un = listen<ManualEvent>("manual-download", (e) => onEvent(e.payload));
    return () => un.then((f) => f());
  });
</script>

<div class="actions">
  {#if missing.length}
    <button type="button" class="primary" onclick={() => download(missing)} disabled={!!current}>
      <Icon name={current ? "spinner" : "download"} />{missing.length > 1 ? `Descargar los ${missing.length}` : "Descargar"}
    </button>
  {:else}
    <span class="ready"><Icon name="check-circle" />Ya están todos en la instancia</span>
  {/if}
  <button type="button" onclick={() => instancesApi.openFolder(instanceId)}><Icon name="folder-open" />Abrir carpeta de la instancia</button>
</div>
{#if missing.length}
  <p class="hint">Se abre CurseForge en una ventana del launcher. Cada mod que se descargue ahí se añade solo a la instancia y se pasa al siguiente.</p>
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}

<ul>
  {#each files as f (f.file_name)}
    {@const ok = done.includes(f.file_name)}
    {@const now = current?.file === f.file_name}
    <li>
      <span class="mark" class:ok>
        <Icon name={ok ? "check-circle" : now && current?.downloading ? "spinner" : now ? "globe" : "download"} size={15} />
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
