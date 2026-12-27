<script lang="ts">
  import type { Logo } from "$lib/logos.svelte";

  // Logo cuadrado de tamaño fijo: los propios llenan el cuadro; los bloques van sueltos dentro.
  let { logo, size = 48, onerror }: { logo: Logo | null; size?: number; onerror?: () => void } = $props();
</script>

<span class="box" style:width={`${size}px`} style:height={`${size}px`}>
  {#if logo}<img src={logo.src} alt="" class:own={logo.own} {onerror} />{/if}
</span>

<style>
  .box { display: grid; place-items: center; flex: none; overflow: hidden; background: var(--control); border-radius: var(--radius); }
  img { width: 78%; height: 78%; object-fit: contain; }
  .own { width: 100%; height: 100%; object-fit: cover; }
</style>
