<script lang="ts">
  import type { Logo } from "$lib/logos.svelte";
  import { lookOf, type Look } from "$lib/tint";

  // Logo en grande, ocupando lo que mida el contenedor: una imagen llena va a sangre; un
  // dibujo suelto, sin su margen y sobre un fondo oscuro con un toque de su color.
  let { logo, onerror }: { logo: Logo | null; onerror?: () => void } = $props();
  let seen = $state<{ src: string; look: Look | null } | null>(null);
  const ready = $derived(!!logo && seen?.src === logo.src);
  const look = $derived(ready ? seen!.look : null);
  const full = $derived(!!logo?.own && !!look?.full);

  function onload(e: Event) {
    if (logo) seen = { src: logo.src, look: lookOf(e.currentTarget as HTMLImageElement) };
  }
</script>

<span class="scene-logo" class:block={logo && !logo.own} style:--tint={look?.tint} aria-hidden="true">
  {#if logo}
    <img
      src={logo.src}
      alt=""
      class:ready
      class:full
      class:unread={logo.own && !look}
      style:scale={look && !full ? look.zoom : null}
      style:translate={look && !full ? `${look.x}% ${look.y}%` : null}
      {onload}
      {onerror}
    />
  {/if}
</span>

<style>
  .scene-logo {
    --base: color-mix(in srgb, var(--bg) 70%, #000);
    position: absolute; inset: 0; display: grid; place-items: center; overflow: hidden;
    background: radial-gradient(circle at 50% 45%, color-mix(in srgb, var(--tint, var(--control)) 20%, var(--surface)), color-mix(in srgb, var(--tint, var(--control)) 4%, var(--surface)) 90%);
  }
  .block {
    background: linear-gradient(color-mix(in srgb, var(--tint, var(--control)) 58%, var(--base)), color-mix(in srgb, var(--tint, var(--control)) 26%, var(--base)));
  }
  img {
    position: absolute; inset: 0; margin: auto; height: 82%; max-width: 82%; aspect-ratio: 1; object-fit: contain; opacity: 0;
    filter: drop-shadow(0 6px 10px #0007); transition: transform 0.35s cubic-bezier(0.2, 0.8, 0.3, 1);
  }
  .ready { opacity: 1; }
  .block img { height: 70%; }
  .full { width: 100%; height: 100%; max-width: none; object-fit: cover; filter: none; }
  .unread { border-radius: 12%; }
</style>
