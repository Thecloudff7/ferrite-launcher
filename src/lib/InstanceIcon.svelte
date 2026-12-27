<script lang="ts">
  import LogoImage from "$lib/LogoImage.svelte";
  import { logos } from "$lib/logos.svelte";

  let { id, size = 48 }: { id: string; size?: number } = $props();
</script>

<LogoImage logo={logos.of(id)} {size} onerror={() => logos.set(id, null)} />
