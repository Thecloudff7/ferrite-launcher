<script lang="ts">
  import { dyeOf } from "$lib/tint.svelte";

  // Icono por defecto: un bloque en isométrica con el tinte de la semilla (el id).
  let { seed, size = 48, radius = 6 }: { seed: string; size?: number; radius?: number } = $props();
</script>

<svg
  class="tile"
  viewBox="0 0 48 48"
  width={size}
  height={size}
  style:border-radius={`${radius}px`}
  style:--c={dyeOf(seed).bg}
  aria-hidden="true"
>
  <path class="top" d="M24 8 39 16.5 24 25 9 16.5Z" />
  <path class="left" d="M9 16.5 24 25V41L9 32.5Z" />
  <path class="right" d="M39 16.5 24 25V41L39 32.5Z" />
</svg>

<style>
  .tile { flex: none; display: block; background: color-mix(in srgb, var(--c) 38%, #0d0b0a); }
  .top { fill: color-mix(in srgb, var(--c) 62%, #fff); }
  .left { fill: var(--c); }
  .right { fill: color-mix(in srgb, var(--c) 66%, #0d0b0a); }
</style>
