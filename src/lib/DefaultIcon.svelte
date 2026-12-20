<script lang="ts">
  import Icon from "$lib/Icon.svelte";

  // Icono por defecto de una instancia sin logo: un degradado suave cuyo color sale
  // de la semilla (el id), con un bloque encima.
  let { seed, size = 48, radius = 6 }: { seed: string; size?: number; radius?: number } = $props();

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
  style:border-radius={`${radius}px`}
  style:--a={`hsl(${hue} 55% 48%)`}
  style:--b={`hsl(${(hue + 40) % 360} 60% 32%)`}
  aria-hidden="true"
>
  <Icon name="box" size={Math.round(size * 0.52)} stroke={1.8} />
</span>

<style>
  .tile {
    flex: none; display: grid; place-items: center; color: #ffffffd9;
    background: linear-gradient(145deg, var(--a), var(--b));
    box-shadow: inset 0 0 0 1px #ffffff1f, inset 0 1px 0 #ffffff33;
  }
</style>
