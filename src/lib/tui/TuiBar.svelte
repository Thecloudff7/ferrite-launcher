<script lang="ts" module>
  export type TuiPage = "library" | "console" | "stats" | "settings" | "accounts" | "content" | "backups";
</script>

<script lang="ts">
  // Primera línea del modo terminal: hace de barra de título y lleva las pestañas numeradas.
  import WindowControls from "$lib/WindowControls.svelte";
  import { busyKeyboard } from "./tui.svelte";

  let { page, version, mac, onpage }: { page: TuiPage; version: string; mac: boolean; onpage: (p: TuiPage) => void } = $props();

  const TABS = [
    ["library", "Instancias"],
    ["console", "Registro"],
    ["stats", "Estadísticas"],
    ["settings", "Ajustes"],
  ] as const;
  /** Mods, copias y cuentas se abren desde la pantalla principal. */
  const tab = $derived(TABS.some(([id]) => id === page) ? page : "library");

  function onkey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || busyKeyboard(e)) return;
    const to = TABS[Number(e.key) - 1];
    if (to) onpage(to[0]);
  }
</script>

<svelte:window onkeydown={onkey} />

<header class:mac data-tauri-drag-region="deep">
  <span class="name">FERRITE</span>
  <nav aria-label="Navegación principal">
    {#each TABS as [id, label], i (id)}
      <button class="plain" class:on={tab === id} aria-current={tab === id ? "page" : undefined} onclick={() => onpage(id)}><span class="n">{i + 1}</span> {label}</button>
    {/each}
  </nav>
  <span class="version">{version}</span>
  {#if !mac}<WindowControls />{/if}
</header>

<style>
  header { flex: none; display: flex; align-items: center; gap: 3ch; height: 34px; padding-left: 2ch; user-select: none; -webkit-user-select: none; }
  header.mac { height: 44px; padding-left: 84px; padding-right: 2ch; }
  .name { color: var(--accent); font-weight: 700; }
  nav { flex: 1; display: flex; gap: 1ch; min-width: 0; }
  nav button { padding: 0 1ch; color: var(--muted); }
  nav button:hover { color: var(--text); }
  nav button.on { color: var(--accent); font-weight: 700; }
  .n, .version { color: var(--faint); }
  .on .n { color: inherit; }
</style>
