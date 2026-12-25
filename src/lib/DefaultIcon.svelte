<script lang="ts">
  import { oreIcon } from "$lib/ore";

  // Icono por defecto de una instancia sin logo: un bloque de mena generado con el id.
  let { seed, size = 48, radius = 6 }: { seed: string; size?: number; radius?: number } = $props();
</script>

<img src={oreIcon(seed)} alt="" width={size} height={size} style:border-radius={`${radius}px`} draggable="false" />

<style>
  img { flex: none; display: block; image-rendering: pixelated; }
</style>
