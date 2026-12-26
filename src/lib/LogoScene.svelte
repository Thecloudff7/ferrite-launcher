<script lang="ts">
  import type { Logo } from "$lib/logos.svelte";
  import { tintOf } from "$lib/tint";

  // Logo en grande sobre un fondo de su mismo color. Ocupa lo que mida el contenedor.
  let { logo, onerror }: { logo: Logo | null; onerror?: () => void } = $props();
  let tint = $state<string | null>(null);
</script>

<span class="scene-logo" style:--tint={tint} aria-hidden="true">
  {#if logo}
    <img src={logo.src} alt="" class:own={logo.own} onload={(e) => (tint = tintOf(e.currentTarget as HTMLImageElement))} {onerror} />
  {/if}
</span>

<style>
  .scene-logo {
    position: absolute; inset: 0; display: grid; place-items: center; overflow: hidden;
    background: linear-gradient(color-mix(in srgb, var(--tint, var(--control)) 62%, var(--surface)), color-mix(in srgb, var(--tint, var(--control)) 30%, var(--surface)));
  }
  img {
    position: absolute; inset: 0; margin: auto; height: 70%; max-width: 80%; aspect-ratio: 1; object-fit: contain;
    filter: drop-shadow(0 8px 14px #0006); transition: transform 0.35s cubic-bezier(0.2, 0.8, 0.3, 1);
  }
  .own { border-radius: 12%; }
</style>
