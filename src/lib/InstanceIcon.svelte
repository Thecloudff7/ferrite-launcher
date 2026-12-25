<script module lang="ts">
  import { instancesApi } from "$lib/api";

  // Se pide una sola vez por instancia; `iconChanged` lo renueva al editarlo.
  const cache = new Map<string, Promise<string | null>>();
  /** Cambia cuando se sustituye un icono, para que todas las vistas lo recarguen. */
  const rev = $state<Record<string, number>>({});
  /** Avisa de que el icono de `id` ha cambiado (o se quitó). */
  export function iconChanged(id: string, url: string | null) {
    cache.set(id, Promise.resolve(url));
    rev[id] = (rev[id] ?? 0) + 1;
  }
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
  import IslandThumb from "$lib/IslandThumb.svelte";
  import { islands } from "$lib/islands.svelte";

  // Logo guardado con la instancia; sin logo, su isla (o nada, con `logoOnly`).
  let { id, size = 48, radius = 10, logoOnly = false }: { id: string; size?: number; radius?: number; logoOnly?: boolean } = $props();
  let src = $state<string | null>(null);
  let failed = $state(false);

  $effect(() => {
    const current = id;
    void rev[current];
    src = null;
    failed = false;
    load(current).then((url) => { if (current === id) src = url; });
  });
</script>

{#if src && !failed}
  <img {src} alt="" width={size} height={size} style:border-radius={`${radius}px`} onerror={() => (failed = true)} />
{:else if !logoOnly}
  <IslandThumb island={islands.of(id)} {size} {radius} />
{/if}

<style>
  img { flex: none; object-fit: cover; background: var(--control); box-shadow: inset 0 0 0 1px #ffffff12; }
</style>
