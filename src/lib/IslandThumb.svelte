<script lang="ts">
  import Island from "$lib/Island.svelte";
  import type { Island as Data } from "$lib/islands.svelte";

  let { island, size = 48, radius = 10 }: { island: Data; size?: number; radius?: number } = $props();
</script>

<span class="tile" style:width={`${size}px`} style:height={`${size}px`} style:border-radius={`${radius}px`}>
  <Island {island} width={size} height={size} clouds={false} />
</span>

<style>
  .tile { position: relative; display: block; flex: none; overflow: hidden; }
</style>
