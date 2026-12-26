<script lang="ts">
  import type { Logo } from "$lib/logos.svelte";

  // Logo cuadrado de tamaño fijo: los propios llenan el cuadro; los bloques van sueltos dentro.
  let { logo, size = 48, radius = 10, onerror }: { logo: Logo | null; size?: number; radius?: number; onerror?: () => void } = $props();
</script>

<span class="box" style:width={`${size}px`} style:height={`${size}px`} style:border-radius={`${radius}px`}>
  {#if logo}<img src={logo.src} alt="" class:own={logo.own} {onerror} />{/if}
</span>

<style>
  .box { display: grid; place-items: center; flex: none; overflow: hidden; background: var(--control); }
  img { width: 78%; height: 78%; object-fit: contain; }
  .own { width: 100%; height: 100%; object-fit: cover; }
</style>
