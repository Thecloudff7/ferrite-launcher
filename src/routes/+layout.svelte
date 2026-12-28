<script lang="ts">
  import "@fontsource-variable/rubik";
  import "@fontsource-variable/jetbrains-mono";
  import "../app.css";
  import "$lib/retro/retro.css";
  import "$lib/tui/tui.css";
  let { children } = $props();

  // Clic derecho: sin menú nativo del webview salvo en campos de texto
  // (copiar/pegar). Los menús propios se abren en sus propios manejadores.
  function onContextMenu(e: MouseEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, [contenteditable]:not([contenteditable=false])")) return;
    e.preventDefault();
  }
</script>

<svelte:window oncontextmenu={onContextMenu} />

{@render children()}
