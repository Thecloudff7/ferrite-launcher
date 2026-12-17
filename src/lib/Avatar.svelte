<script lang="ts">
  import PixelIcon from "$lib/PixelIcon.svelte";

  // Cabeza del skin; si no carga (sin red, cuenta offline…), un mosaico generado.
  let { uuid, size }: { uuid: string; size: number } = $props();
  let failed = $state(false);
</script>

{#if failed}
  <PixelIcon seed={uuid} {size} radius={Math.round(size / 6)} />
{:else}
  <img
    src={`https://mc-heads.net/avatar/${uuid}/${size}`}
    alt=""
    width={size}
    height={size}
    style:border-radius={`${Math.round(size / 6)}px`}
    onerror={() => (failed = true)}
  />
{/if}

<style>
  img { flex: none; image-rendering: pixelated; background: var(--surface-2); }
</style>
