<script lang="ts">
  import "@fontsource/barlow/400.css";
  import "@fontsource/barlow/500.css";
  import "@fontsource/barlow/600.css";
  import "@fontsource/barlow/700.css";
  import "@fontsource/barlow-condensed/800.css";
  import "@fontsource/barlow-semi-condensed/600.css";
  import "@fontsource/barlow-semi-condensed/700.css";
  import "../app.css";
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
