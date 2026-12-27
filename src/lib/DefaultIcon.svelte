<script lang="ts">
  import Icon from "$lib/Icon.svelte";

  // Icono por defecto de una instancia sin logo: un color liso que sale
  // de la semilla (el id), con un bloque encima.
  let { seed, size = 48 }: { seed: string; size?: number } = $props();

  const hue = $derived.by(() => {
    let h = 2166136261;
    for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
    return h % 360;
  });
</script>

<span
  class="tile"
  style:width={`${size}px`}
  style:height={`${size}px`}
  style:background={`hsl(${hue} 34% 36%)`}
  aria-hidden="true"
>
  <Icon name="box" size={Math.round(size * 0.52)} stroke={1.8} />
</span>

<style>
  .tile {
    flex: none; display: grid; place-items: center; color: #ffffffd9; border-radius: var(--radius);
  }
</style>
