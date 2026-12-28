<script lang="ts">
  // El mundo de una instancia, de borde a borde: su cielo, sus nubes y su isla con el logo.
  import { fly } from "svelte/transition";
  import { BIOMES, drawIsland, type Emblem } from "$lib/island";
  import type { Island } from "$lib/islands.svelte";
  import type { Logo } from "$lib/logos.svelte";
  import { lookOf } from "$lib/tint";

  let { id, island, logo }: { id: string; island: Island; logo: Logo | null } = $props();

  const biome = $derived(BIOMES.find((b) => b.id === island.biome) ?? BIOMES[0]);
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;

  // Posiciones fijas repartidas por la escena; no hace falta azar
  const MOTES = Array.from({ length: 22 }, (_, i) => ({
    left: (i * 37) % 100, size: 4 + ((i * 7) % 3) * 2, time: 11 + ((i * 5) % 9), delay: -((i * 13) % 20),
  }));

  /** Mezcla un `rgb(r g b)` con casi negro; `k` es lo que queda del color. */
  function darker(tint: string | null | undefined, k: number) {
    const c = tint?.match(/\d+/g)?.map(Number) ?? [107, 107, 107];
    return `rgb(${[23, 18, 14].map((d, i) => Math.round(c[i] * k + d * (1 - k))).join(" ")})`;
  }

  async function emblemOf(l: Logo): Promise<Emblem | null> {
    const image = new Image();
    image.src = l.src;
    try {
      await image.decode();
    } catch {
      return null;
    }
    const look = lookOf(image);
    const loose = l.own && !!look && !look.full;
    // Un logo suelto se separa del borde de la cara y va sobre un fondo oscuro de su color
    return {
      image,
      own: l.own,
      tint: darker(look?.tint, loose ? 0.34 : 0.8),
      zoom: loose ? look.zoom * 0.84 : 1,
      x: loose ? (look.x / 100) * 0.84 : 0,
      y: loose ? (look.y / 100) * 0.84 : 0,
    };
  }

  function paint(canvas: HTMLCanvasElement, what: { island: Island; logo: Logo | null }) {
    let turn = 0;
    const run = async ({ island, logo }: typeof what) => {
      const mine = ++turn;
      const emblem = logo && (await emblemOf(logo));
      if (mine !== turn) return;
      drawIsland(canvas, island.seed, island.biome, emblem, 1500, 1420);
      canvas.classList.add("ready");
    };
    run(what);
    return { update: run, destroy: () => void turn++ };
  }
</script>

<div class="world" style:--sky-top={biome.sky[0]} style:--sky-low={biome.sky[1]} style:--ink={biome.ink} style:--mote={biome.mote} aria-hidden="true">
  <i class="cloud a"></i><i class="cloud b"></i><i class="cloud c"></i><i class="cloud d"></i>
  {#key `${id}:${island.biome}:${island.seed}`}
    <div class="land" in:fly={{ y: calm ? 0 : 260, duration: calm ? 0 : 650 }} out:fly={{ y: calm ? 0 : -160, duration: calm ? 0 : 260 }}>
      <canvas use:paint={{ island, logo }}></canvas>
    </div>
  {/key}
  {#each MOTES as m, i (i)}
    <i class="mote" style:left={`${m.left}%`} style:width={`${m.size}px`} style:height={`${m.size}px`} style:animation-duration={`${m.time}s`} style:animation-delay={`${m.delay}s`}></i>
  {/each}
  <div class="veil"></div>
</div>

<style>
  .world { position: absolute; inset: 0; overflow: hidden; background: linear-gradient(var(--sky-top), var(--sky-low)); }
  .land { position: absolute; right: -2%; top: 5%; width: 62%; height: 84%; }
  canvas { width: 100%; height: 100%; object-fit: contain; opacity: 0; transition: opacity 0.2s; animation: float 9s ease-in-out infinite; }
  canvas:global(.ready) { opacity: 1; }
  @keyframes float { 50% { transform: translateY(-12px); } }

  /* Nubes planas de bloques, como las del juego */
  .cloud { position: absolute; left: 0; width: 260px; height: 34px; background: #ffffff40; animation: drift 120s linear infinite; }
  .cloud::after { content: ""; position: absolute; left: 22%; bottom: 100%; width: 48%; height: 100%; background: inherit; }
  .cloud.a { top: 17%; animation-delay: -84s; }
  .cloud.b { top: 34%; width: 170px; height: 22px; animation-duration: 170s; animation-delay: -70s; }
  .cloud.c { top: 58%; width: 340px; animation-duration: 140s; animation-delay: -62s; }
  .cloud.d { top: 25%; width: 200px; height: 26px; animation-duration: 150s; animation-delay: -142s; }
  @keyframes drift { from { transform: translateX(-360px); } to { transform: translateX(100vw); } }

  .mote { position: absolute; top: -10px; background: var(--mote); opacity: 0.75; animation: fall linear infinite; }
  @keyframes fall { to { transform: translate(-140px, 105vh); } }

  /* Oscurece solo donde va el texto */
  .veil {
    position: absolute; inset: 0;
    background:
      linear-gradient(transparent 52%, color-mix(in srgb, var(--ink) 88%, transparent) 84%),
      linear-gradient(var(--ink) -60px, transparent 130px),
      linear-gradient(90deg, color-mix(in srgb, var(--ink) 74%, transparent), transparent 56%);
  }
  @media (prefers-reduced-motion: reduce) {
    canvas, .cloud, .mote { animation: none; }
    .mote { display: none; }
    .cloud { transform: translateX(30vw); }
  }
</style>
