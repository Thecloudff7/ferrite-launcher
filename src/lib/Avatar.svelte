<script lang="ts">
  import DefaultIcon from "$lib/DefaultIcon.svelte";

  // Cabeza del skin; si no carga (sin red, cuenta offline…), un mosaico generado.
  let { uuid, size }: { uuid: string; size: number } = $props();
  let failed = $state(false);
</script>

{#if failed}
  <DefaultIcon seed={uuid} {size} radius={4} />
{:else}
  <img
    src={`https://mc-heads.net/avatar/${uuid}/${size}`}
    alt=""
    width={size}
    height={size}
    style:border-radius="4px"
    onerror={() => (failed = true)}
  />
{/if}

<style>
  img { flex: none; image-rendering: pixelated; background: var(--control); }
</style>
