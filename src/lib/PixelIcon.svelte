<script lang="ts">
  // Mosaico de píxeles generado a partir de una semilla (el id de la instancia).
  const PALETTES = [
    { top: ["#5e9e3c", "#4c8530"], rest: ["#7a5434", "#6a4a2e", "#8a6040"] }, // hierba
    { rest: ["#8a918e", "#737a77", "#5f6663", "#9aa19e", "#6b7370"] }, // piedra
    { rest: ["#e2cf94", "#d4be7e", "#c9a866", "#bfa060", "#e8d8a6"] }, // arena
    { rest: ["#8e2f2f", "#6e2222", "#a33a30", "#f2a64b", "#5a1c1c"] }, // nether
    { rest: ["#a9d6ea", "#8cc2dc", "#6fa9c8", "#d3ecf5", "#5c94b5"] }, // hielo
    { rest: ["#dde0a8", "#c7cb8e", "#b4b87a", "#2e2a3a", "#e9ebc2"] }, // end
    { rest: ["#7fd1ae", "#5faf8e", "#3e7f66", "#2c5e4b", "#9be0c2"] }, // musgo
    { rest: ["#a57a4a", "#8e673d", "#6e4f2e", "#bb8f5b", "#5c4026"] }, // madera
  ];

  let { seed, size = 48, radius = 6 }: { seed: string; size?: number; radius?: number } = $props();

  const cells = $derived.by(() => {
    let h = 2166136261;
    for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
    const pal = PALETTES[h % PALETTES.length];
    let s = h % 233280;
    const r = () => (s = (s * 9301 + 49297) % 233280) / 233280;
    const pick = (xs: string[]) => {
      const v = r();
      const w = [0.4, 0.25, 0.2, 0.1, 0.05];
      let acc = 0;
      for (let i = 0; i < xs.length; i++) if (v < (acc += w[i] ?? 0) || i === xs.length - 1) return xs[i];
      return xs[0];
    };
    return Array.from({ length: 36 }, (_, i) =>
      pal.top && i < 12 ? (r() < 0.65 ? pal.top[0] : pal.top[1]) : pick(pal.rest),
    );
  });
</script>

<span class="tile" style:width={`${size}px`} style:height={`${size}px`} style:border-radius={`${radius}px`} aria-hidden="true">
  {#each cells as c, i (i)}<span style:background={c}></span>{/each}
</span>

<style>
  .tile {
    flex: none; display: grid; grid-template-columns: repeat(6, 1fr); overflow: hidden;
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.06);
  }
</style>
