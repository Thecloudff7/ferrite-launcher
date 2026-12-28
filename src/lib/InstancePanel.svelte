<script lang="ts">
  // Ficha de la instancia elegida: su logo, Jugar y lo que se suele querer saber de ella.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "$lib/Icon.svelte";
  import PlayButton from "$lib/PlayButton.svelte";
  import LogoScene from "$lib/LogoScene.svelte";
  import { logos } from "$lib/logos.svelte";
  import { backupApi, statsApi, type Instance, type StatsItem, type WorldInfo } from "$lib/api";
  import { ago, bytes, duration, gb, instLoader } from "$lib/format";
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
    onedit: (section?: string) => void;
    onmods: () => void;
    onbackups: () => void;
    onaccounts: () => void;
  } = $props();

  let stats = $state<StatsItem[]>([]);
  let worlds = $state<WorldInfo[]>([]);
  let exits = $state(0);

  const played = $derived(stats.find((s) => s.key === (inst.cloud_id ?? inst.id))?.total_secs ?? 0);

  const id = $derived(inst.id);
  $effect(() => {
    void exits;
    const current = id;
    worlds = [];
    backupApi.worlds(current).then((w) => { if (current === id) worlds = w; }).catch(() => {});
  });

  onMount(() => {
    const load = () => statsApi.get().then((s) => (stats = s.items)).catch(() => {});
    load();
    // El tiempo se guarda justo después de cerrarse el juego
    const un = listen("game-exit", () => setTimeout(() => { load(); exits++; }, 600));
    return () => un.then((f) => f());
  });
</script>

<aside class="card" aria-label={`Instancia elegida: ${inst.name}`}>
  <div class="scene">
    <LogoScene logo={logos.of(inst.id)} onerror={() => logos.set(inst.id, null)} />
    <div class="corner">
      <button
        class="icon glass"
        class:fav={inst.favorite}
        aria-pressed={!!inst.favorite}
        aria-label={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        title={inst.favorite ? "Quitar de favoritas" : "Añadir a favoritas"}
        onclick={() => lib.toggleFavorite(inst)}
      ><Icon name="star" /></button>
    </div>
  </div>

  <div class="body">
    <div class="names">
      <h2 title={inst.name}>{inst.name}</h2>
      <span class="secondary">Minecraft {inst.version} · {instLoader(inst).full}</span>
    </div>

    <PlayButton {inst} {hasAccount} {onaccounts} />

    <div class="actions">
      <button onclick={onmods}>Mods</button>
      <button onclick={() => onedit()}>Editar</button>
      <button onclick={onbackups}>Copias</button>
      <button onclick={() => lib.openFolder(inst)}>Carpeta</button>
    </div>

    <dl>
      <div><dt>Tiempo jugado</dt><dd>{played ? duration(played) : "Nada aún"}</dd></div>
      <div><dt>Última partida</dt><dd>{inst.last_played ? ago(inst.last_played) : "Sin jugar"}</dd></div>
      <div><dt>Memoria</dt><dd>{gb(inst.settings.max_memory_mb)}</dd></div>
      {#if inst.group}<div><dt>Grupo</dt><dd>{inst.group}</dd></div>{/if}
    </dl>

    {#if worlds.length}
      <section>
        <h3>Mundos</h3>
        <ul>
          {#each worlds.slice(0, 3) as w (w.folder)}
            <li><Icon name="globe" size={15} /><span>{w.folder}</span><small>{bytes(w.size)}</small></li>
          {/each}
        </ul>
        {#if worlds.length > 3}<button class="ghost more" onclick={() => onedit("worlds")}>Ver los {worlds.length}</button>{/if}
      </section>
    {/if}

    {#if inst.notes?.trim()}
      <section>
        <h3>Notas</h3>
        <p class="notes">{inst.notes}</p>
      </section>
    {/if}
  </div>
</aside>

<style>
  .card { height: 100%; display: flex; flex-direction: column; overflow: hidden; background: var(--side); }
  .scene { position: relative; flex: none; height: clamp(170px, 32vh, 330px); overflow: hidden; }
  .corner { position: absolute; top: 12px; right: 12px; display: flex; gap: 6px; }
  .glass, .glass:hover:not(:disabled) { background: #0009; color: #fff; }
  .glass:hover:not(:disabled) { background: #000c; }
  .fav :global(svg) { fill: var(--gold); color: var(--gold); }

  .body { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 16px; padding: 18px 20px 22px; }
  .names { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  h2 {
    font-size: 28px; line-height: 1.1; overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }

  .actions { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); border: 1px solid var(--edge); border-radius: var(--radius); }
  .actions button { min-height: 38px; padding: 6px 2px; border: 0; border-radius: 0; }
  .actions button + button { border-left: 1px solid var(--edge); }
  .actions button:focus-visible { outline-offset: -3px; }

  .body > * { flex: none; }
  dl { margin: 0; display: flex; flex-direction: column; gap: 9px; }
  dl div { display: flex; justify-content: space-between; gap: 12px; }
  dt { color: var(--muted); }
  dd { margin: 0; min-width: 0; font-weight: 500; text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  section { display: flex; flex-direction: column; gap: 9px; padding-top: 16px; border-top: 1px solid var(--line); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  li { display: flex; align-items: center; gap: 9px; min-width: 0; }
  li :global(svg) { color: var(--faint); }
  li span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  li small { font-size: 12px; }
  .more { align-self: flex-start; min-height: 30px; padding: 4px 10px; margin-left: -10px; }
  .notes { color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; }
</style>
