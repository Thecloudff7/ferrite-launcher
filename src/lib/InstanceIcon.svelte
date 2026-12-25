<script module lang="ts">
  import { instancesApi } from "$lib/api";
  import { oreIcon } from "$lib/ore";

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
  /** Imagen de la instancia: su logo o, si no tiene, el bloque por defecto. Reactiva a `iconChanged`. */
  export function instanceArt(id: string): Promise<{ src: string; pixel: boolean }> {
    void rev[id];
    return load(id).then((url) => (url ? { src: url, pixel: false } : { src: oreIcon(id), pixel: true }));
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
    void rev[current];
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
  img { flex: none; object-fit: cover; background: var(--control); }
</style>
