<script lang="ts">
  import { updater } from "$lib/updater.svelte";
  import { lib } from "$lib/library.svelte";

  // Con un juego en marcha el aviso espera: aparece al cerrarlo, salvo que la descarga ya esté en curso.
  const gameRunning = $derived(Object.values(lib.running).some(Boolean));

  const show = $derived(
    !updater.dismissed &&
      (updater.phase === "downloading" ||
        updater.phase === "ready" ||
        (updater.phase === "available" && !gameRunning)),
  );
</script>

{#if show}
  <div class="update" role="status">
    <div class="text">
      <strong>Nueva versión {updater.version}</strong>
      {#if updater.phase === "available"}
        <span class="secondary">Se instala sin descargar nada a mano y el launcher se reinicia.</span>
      {:else if updater.phase === "downloading"}
        <span class="secondary">Descargando{updater.progress !== null ? ` ${Math.round(updater.progress * 100)}%` : "…"}</span>
      {:else}
        <span class="secondary">Reiniciando…</span>
      {/if}
    </div>
    {#if updater.phase === "available"}
      <button class="primary" onclick={() => updater.install()}>Actualizar ahora</button>
      <button onclick={() => (updater.dismissed = true)}>Luego</button>
    {:else}
      <progress value={updater.progress ?? undefined} max="1"></progress>
    {/if}
  </div>
{/if}

<style>
  .update {
    position: fixed; right: 16px; bottom: 40px; z-index: 50; display: flex; align-items: center; gap: 10px;
    max-width: 460px; padding: 10px 12px; background: var(--surface); border: 1px solid var(--line);
    border-left: 2px solid var(--focus); border-radius: 4px; box-shadow: 0 6px 20px rgb(0 0 0 / 0.35);
  }
  .text { display: flex; flex-direction: column; gap: 3px; min-width: 0; flex: 1; }
  progress { width: 120px; }
</style>
