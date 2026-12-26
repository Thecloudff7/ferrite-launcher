<script lang="ts">
  import LogoImage from "$lib/LogoImage.svelte";
  import { logos } from "$lib/logos.svelte";

  let { id, size = 48, radius = 10 }: { id: string; size?: number; radius?: number } = $props();
</script>

<LogoImage logo={logos.of(id)} {size} {radius} onerror={() => logos.set(id, null)} />
