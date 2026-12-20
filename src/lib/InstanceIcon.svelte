<script module lang="ts">
  import { instancesApi } from "$lib/api";

  // El icono no cambia después de crear la instancia: se pide una sola vez.
  const cache = new Map<string, Promise<string | null>>();
  function load(id: string) {
    let p = cache.get(id);
    if (!p) {
      p = instancesApi.icon(id).catch(() => null);
      cache.set(id, p);
    }
    return p;
  }
</script>

<script lang="ts">
  import DefaultIcon from "$lib/DefaultIcon.svelte";

  // Logo del modpack guardado con la instancia; sin logo, el icono por defecto.
  let { id, size = 48, radius = 6 }: { id: string; size?: number; radius?: number } = $props();
  let src = $state<string | null>(null);
  let failed = $state(false);

  $effect(() => {
    const current = id;
    src = null;
    failed = false;
    load(current).then((url) => { if (current === id) src = url; });
  });
</script>

{#if src && !failed}
  <img {src} alt="" width={size} height={size} style:border-radius={`${radius}px`} onerror={() => (failed = true)} />
{:else}
  <DefaultIcon seed={id} {size} {radius} />
{/if}

<style>
  img { flex: none; object-fit: cover; background: var(--control); box-shadow: inset 0 0 0 1px #ffffff12; }
</style>
