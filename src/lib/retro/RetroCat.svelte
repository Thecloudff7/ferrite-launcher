<script lang="ts">
  // Gato de píxeles sentado en la esquina, a la manera del de Prism pero con dibujo propio.
  const ART = [
    "..k......k..........",
    ".kok....kok.........",
    ".koookkoook.........",
    ".kooooooook.........",
    "kooooooooook........",
    "kogkooookgok........",
    "kogkooookgok........",
    "koooowwooook........",
    "kooowppwoook......k.",
    ".kooowwoook......kok",
    "..kkooookk.......kok",
    "...kooooook......kok",
    "..kowwwooook....kook",
    "..kowwwwooook...kok.",
    "..kowwwwooooookkook.",
    "..kowwwwoooooooook..",
    "..kowwwooooooookk...",
    "..kowwkoookooook....",
    "..kowwkoookooook....",
    "..kwwwkwwwkooook....",
    "...kkk.kkkkkkkk.....",
  ];
  const COLORS: Record<string, string> = { k: "#1a120c", o: "#d98a3d", w: "#f5e6d3", g: "#8fd05a", p: "#d98080" };
  const pixels = ART.flatMap((row, y) => [...row].flatMap((c, x) => (COLORS[c] ? [{ x, y, fill: COLORS[c] }] : [])));
</script>

<svg viewBox="0 0 20 21" shape-rendering="crispEdges" aria-hidden="true">
  {#each pixels as p (`${p.x},${p.y}`)}<rect x={p.x} y={p.y} width="1" height="1" fill={p.fill} />{/each}
</svg>

<style>
  svg { position: absolute; right: 18px; bottom: 0; height: min(46%, 300px); pointer-events: none; opacity: 0.85; }
</style>
