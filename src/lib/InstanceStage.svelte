<script lang="ts">
  // La instancia elegida a pantalla completa: su mundo detrás y, encima, el nombre y Jugar.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "$lib/Icon.svelte";
  import PlayButton from "$lib/PlayButton.svelte";
  import { statsApi, type Instance, type StatsItem } from "$lib/api";
  import { ago, duration, instLoader } from "$lib/format";
  import { islands } from "$lib/islands.svelte";
  import { lib } from "$lib/library.svelte";

  let {
    inst,
    hasAccount,
    onedit,
    onmods,
    onbackups,
    onaccounts,
  }: {
    inst: Instance;
    hasAccount: boolean;
    onedit: () => void;
    onmods: () => void;
    onbackups: () => void;
    onaccounts: () => void;
  } = $props();

  let stats = $state<StatsItem[]>([]);
  const played = $derived(stats.find((s) => s.key === (inst.cloud_id ?? inst.id))?.total_secs ?? 0);

  // El nombre va tan grande como quepa: cuenta lo que ocupa su palabra más larga y el total
  const longest = $derived(Math.max(...inst.name.split(/\s+/).map((w) => w.length), inst.name.length / 2.4, 5));

  onMount(() => {
    const load = () => statsApi.get().then((s) => (stats = s.items)).catch(() => {});
    load();
    // El tiempo se guarda justo después de cerrarse el juego
    const un = listen("game-exit", () => setTimeout(load, 600));
    return () => un.then((f) => f());
  });
</script>

<section class="stage" aria-label={`Instancia elegida: ${inst.name}`}>
  <h2 title={inst.name} style:--chars={longest}>{inst.name}</h2>
  <p>
    <span>Minecraft {inst.version}</span><span>{instLoader(inst).full}</span>
    <span>{played ? `${duration(played)} jugadas` : "Sin horas todavía"}</span>
    {#if inst.last_played}<span>{ago(inst.last_played)}</span>{/if}
  </p>
  <div class="do">
    <div class="main"><PlayButton {inst} {hasAccount} {onaccounts} /></div>
    <button onclick={onmods}>Mods</button>
    <button onclick={onedit}>Editar</button>
    <button onclick={onbackups}>Copias</button>
    <button onclick={() => lib.openFolder(inst)}>Carpeta</button>
    <button
      class="sq"
      class:fav={inst.favorite}
      aria-pressed={!!inst.favorite}
      aria-label={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
      title={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
      onclick={() => lib.toggleFavorite(inst)}
    ><Icon name="star" size={18} /></button>
    <button class="sq" aria-label="Otra isla" title="Otra isla" onclick={() => islands.reroll(inst.id)}><Icon name="refresh" size={18} /></button>
  </div>
</section>

<style>
  .stage { position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; justify-content: center; align-items: flex-start; gap: 14px; padding: 60px 40px 8px; pointer-events: none; }
  .stage > * { flex: none; }
  h2 {
    max-width: 56vw; color: #fff; font: 800 min(calc(108vw / var(--chars)), 16.5vh, 168px) / 0.88 "Barlow Condensed", var(--font-title);
    text-transform: uppercase; text-wrap: balance; letter-spacing: -0.01em; overflow: hidden; overflow-wrap: anywhere; padding-block: 0.08em;
    display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical;
  }
  p { display: flex; flex-wrap: wrap; gap: 2px 20px; max-width: 52vw; color: #fff; font-size: 17px; font-weight: 500; }
  .do { display: flex; flex-wrap: wrap; align-items: stretch; gap: 8px; max-width: 62vw; margin-top: 6px; pointer-events: auto; }
  .main { width: 250px; }
  .do > button { min-height: 56px; padding: 8px 18px; border: 0; background: color-mix(in srgb, var(--ink) 72%, transparent); color: #fff; font-size: 16px; }
  .do > button:hover:not(:disabled) { background: var(--ink); }
  .do > .sq { width: 56px; padding: 0; }
  .fav :global(svg) { fill: var(--gold); color: var(--gold); }
  @media (max-width: 1180px) {
    .stage { padding-inline: 26px; }
    .do { max-width: none; gap: 6px; }
    .main { width: 180px; }
    .do > button { padding-inline: 12px; font-size: 15px; }
    .do > .sq { width: 46px; }
  }
  @media (max-height: 700px) {
    .stage { gap: 8px; padding-top: 52px; }
    h2 { font-size: min(calc(108vw / var(--chars)), 14.5vh); }
  }
</style>
