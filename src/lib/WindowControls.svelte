<script lang="ts">
  // Botones de ventana propios (Windows y Linux). En macOS se usan los semáforos nativos.
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "$lib/Icon.svelte";

  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    const sync = () => win.isMaximized().then((m) => (maximized = m)).catch(() => {});
    sync();
    const off = win.onResized(sync);
    return () => { off.then((f) => f()); };
  });
</script>

<div class="window-controls">
  <button aria-label="Minimizar" title="Minimizar" onclick={() => win.minimize()}>
    <Icon name="win-min" size={15} stroke={1.4} />
  </button>
  <button
    aria-label={maximized ? "Restaurar" : "Maximizar"}
    title={maximized ? "Restaurar" : "Maximizar"}
    onclick={() => win.toggleMaximize()}
  >
    <Icon name={maximized ? "win-restore" : "win-max"} size={15} stroke={1.4} />
  </button>
  <button class="close" aria-label="Cerrar" title="Cerrar" onclick={() => win.close()}>
    <Icon name="close" size={15} stroke={1.4} />
  </button>
</div>

<style>
  .window-controls { display: flex; align-self: stretch; flex: none; }
  button {
    width: 46px; height: 100%; min-height: 0; padding: 0; border: 0; border-radius: 0;
    background: transparent; color: var(--muted);
  }
  button:hover:not(:disabled) { background: var(--control); color: var(--text); }
  button:active:not(:disabled) { background: var(--control-hover); }
  button:focus-visible { outline-offset: -2px; }
  /* Rojo de cierre estándar: el mismo en todas las paletas, como en el sistema */
  .close:hover:not(:disabled) { background: #c42b1c; color: #fff; }
  .close:active:not(:disabled) { background: #b22a1d; color: #fff; }
</style>
