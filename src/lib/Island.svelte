<script lang="ts">
  import { BIOMES, drawIsland } from "$lib/island";
  import type { Island } from "$lib/islands.svelte";

  // Isla sobre su cielo. Ocupa lo que mida el contenedor; `width`/`height` son la resolución del dibujo.
  let { island, width = 300, height = 235, clouds = true }: { island: Island; width?: number; height?: number; clouds?: boolean } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let near = $state(false);
  const sky = $derived((BIOMES.find((b) => b.id === island.biome) ?? BIOMES[0]).sky);

  // Solo se dibujan las que están a la vista (o a punto de estarlo)
  $effect(() => {
    if (!canvas) return;
    const io = new IntersectionObserver(([e]) => { if (e.isIntersecting) near = true; }, { rootMargin: "300px" });
    io.observe(canvas);
    return () => io.disconnect();
  });

  $effect(() => {
    if (canvas && near) drawIsland(canvas, island.seed, island.biome, width, height, Math.max(1.5, window.devicePixelRatio));
  });
</script>

<span class="sky" style:--sky-top={sky[0]} style:--sky-low={sky[1]} aria-hidden="true">
  {#if clouds}<i class="cloud a"></i><i class="cloud b"></i>{/if}
  <canvas bind:this={canvas}></canvas>
</span>

<style>
  .sky { position: absolute; inset: 0; overflow: hidden; background: linear-gradient(var(--sky-top), var(--sky-low)); }
  canvas {
    position: absolute; inset: 7% 6% 6%; width: 88%; height: 87%; object-fit: contain;
    transition: transform 0.35s cubic-bezier(0.2, 0.8, 0.3, 1);
  }
  /* Nubes planas de bloques, como las del juego */
  .cloud { position: absolute; width: 22%; height: 4.5%; background: #ffffff38; }
  .cloud::after { content: ""; position: absolute; left: 22%; bottom: 100%; width: 50%; height: 100%; background: inherit; }
  .cloud.a { left: 5%; top: 21%; }
  .cloud.b { right: 4%; top: 36%; width: 16%; }
</style>
