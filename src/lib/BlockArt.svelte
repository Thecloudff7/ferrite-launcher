<script lang="ts">
  import { instanceArt } from "$lib/InstanceIcon.svelte";

  // Fondo de la portada: el icono de la instancia ampliado a bloques, que se deshace
  // hacia el texto con una trama ordenada. Es un lienzo de un píxel por bloque escalado
  // por CSS, así que no cuesta nada aunque la ventana sea enorme.
  let { id, block = 20 }: { id: string; block?: number } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);

  // Matriz de Bayer 4×4: decide en qué orden aparecen y desaparecen los bloques
  const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
  const REVEAL_MS = 320;

  $effect(() => {
    const el = canvas;
    const cols = Math.ceil(width / block);
    const rows = Math.ceil(height / block);
    const art = instanceArt(id);
    if (!el || !cols || !rows) return;

    let frame = 0;
    let stale = false;

    art.then(({ src, pixel }) => {
      const img = new Image();
      img.onload = () => {
        if (stale) return;
        el.width = cols;
        el.height = rows;
        const ctx = el.getContext("2d", { willReadFrequently: true })!;

        // Recorte centrado que cubre todo el ancho
        const scale = Math.max(cols / img.naturalWidth, rows / img.naturalHeight);
        const w = img.naturalWidth * scale;
        const h = img.naturalHeight * scale;
        ctx.imageSmoothingEnabled = !pixel;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(img, (cols - w) / 2, (rows - h) / 2, w, h);
        const full = ctx.getImageData(0, 0, cols, rows);
        const out = ctx.createImageData(cols, rows);

        const paint = (progress: number) => {
          for (let y = 0; y < rows; y++) {
            for (let x = 0; x < cols; x++) {
              const at = (y * cols + x) * 4;
              const order = (BAYER[(y % 4) * 4 + (x % 4)] + 0.5) / 16;
              // Denso a la derecha; se vacía hacia la izquierda y un poco hacia abajo
              const density = (x / cols) * 1.5 - 0.22 - (y / rows) * 0.25;
              const on = density > order && progress > order * 0.9;
              out.data[at] = full.data[at];
              out.data[at + 1] = full.data[at + 1];
              out.data[at + 2] = full.data[at + 2];
              out.data[at + 3] = on ? full.data[at + 3] : 0;
            }
          }
          ctx.putImageData(out, 0, 0);
        };

        if (matchMedia("(prefers-reduced-motion: reduce)").matches) return paint(1);
        const start = performance.now();
        const step = (now: number) => {
          const t = Math.min(1, (now - start) / REVEAL_MS);
          paint(t);
          if (t < 1) frame = requestAnimationFrame(step);
        };
        frame = requestAnimationFrame(step);
      };
      img.src = src;
    });

    return () => {
      stale = true;
      cancelAnimationFrame(frame);
    };
  });
</script>

<div class="art" aria-hidden="true" bind:clientWidth={width} bind:clientHeight={height}>
  <canvas
    bind:this={canvas}
    style:width={`${Math.ceil(width / block) * block}px`}
    style:height={`${Math.ceil(height / block) * block}px`}
  ></canvas>
</div>

<style>
  .art { position: absolute; inset: 0 0 0 max(36%, 600px); overflow: hidden; pointer-events: none; }
  canvas { position: absolute; right: 0; top: 0; image-rendering: pixelated; }
</style>
