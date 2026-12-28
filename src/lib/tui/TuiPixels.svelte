<script lang="ts">
  // El logo como lo pintaría una terminal: medios bloques (▀), o sea dos puntos por carácter.
  import { logos } from "$lib/logos.svelte";

  let { id, cols, rows }: { id: string; cols: number; rows: number } = $props();
  let canvas = $state<HTMLCanvasElement>();
  const logo = $derived(logos.of(id));

  $effect(() => {
    const el = canvas;
    const src = logo?.src;
    const [w, h] = [cols, rows * 2];
    if (!el) return;
    el.width = w;
    el.height = h;
    if (!src) return;
    const img = new Image();
    let stale = false;
    img.onload = () => {
      if (stale) return;
      // Se reduce por mitades: de golpe, el navegador se salta puntos y sale ruido
      let from: CanvasImageSource = img;
      for (let k = 8; k >= 1; k /= 2) {
        const step = k === 1 ? el : document.createElement("canvas");
        step.width = w * k;
        step.height = h * k;
        const ctx = step.getContext("2d")!;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(from, 0, 0, step.width, step.height);
        from = step;
      }
    };
    img.onerror = () => { if (!stale && logo?.own) logos.set(id, null); };
    img.src = src;
    return () => { stale = true; };
  });
</script>

<canvas bind:this={canvas} style:width={`${cols}ch`} style:height={`${rows}lh`} aria-hidden="true"></canvas>

<style>
  canvas { display: block; flex: none; image-rendering: pixelated; }
</style>
