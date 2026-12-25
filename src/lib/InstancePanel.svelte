<script lang="ts">
  // Ficha de la instancia elegida: su isla, Jugar y lo que se suele querer saber de ella.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "$lib/Icon.svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Island from "$lib/Island.svelte";
  import { BIOMES } from "$lib/island";
  import { islands } from "$lib/islands.svelte";
  import { backupApi, statsApi, type Instance, type StatsItem, type WorldInfo } from "$lib/api";
  import { ago, bytes, duration, gb, instLoader } from "$lib/format";
  import { STAGES, percent } from "$lib/stages";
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

  const p = $derived(lib.progress[inst.id]);
  const running = $derived(!!lib.running[inst.id]);
  const island = $derived(islands.of(inst.id));
  const biome = $derived(BIOMES.find((b) => b.id === island.biome)?.name ?? "");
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
    <Island {island} width={340} height={260} />
    <div class="corner">
      <button class="icon glass" aria-label="Otra isla" title={`${biome}. Pulsa para cambiar de isla`} onclick={() => islands.reroll(inst.id)}><Icon name="refresh" /></button>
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
    <div class="who">
      <span class="logo"><InstanceIcon id={inst.id} size={60} radius={14} logoOnly /></span>
      <div class="names">
        <h2 title={inst.name}>{inst.name}</h2>
        <span class="secondary">Minecraft {inst.version} · {instLoader(inst).full}</span>
      </div>
    </div>

    {#if !hasAccount}
      <button class="primary play" onclick={onaccounts}><Icon name="user" size={18} />Añadir cuenta para jugar</button>
    {:else if p}
      <div class="play loading" role="progressbar" aria-label={STAGES[p.stage]} aria-valuenow={percent(p)} aria-valuemin={0} aria-valuemax={100}>
        <span class="fill" style:width={`${percent(p)}%`}></span>
        <span class="over"><Icon name="spinner" size={17} />{STAGES[p.stage]}<b>{percent(p)}%</b></span>
      </div>
    {:else if running}
      <div class="live">
        <span class="play on"><i></i>En juego</span>
        <button class="stop" onclick={() => lib.kill(inst)} title="Cierra Minecraft a la fuerza; lo no guardado se pierde"><Icon name="stop" size={14} />Matar</button>
      </div>
    {:else}
      <button class="primary play" onclick={() => lib.play(inst)}><Icon name="play" size={20} />Jugar</button>
    {/if}

    <div class="actions">
      <button class="diamond" onclick={onmods}><Icon name="box" size={19} />Mods</button>
      <button class="gold" onclick={() => onedit()}><Icon name="edit" size={19} />Editar</button>
      <button class="lapis" onclick={onbackups}><Icon name="cloud" size={19} />Copias</button>
      <button class="oak" onclick={() => lib.openFolder(inst)}><Icon name="folder-open" size={19} />Carpeta</button>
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
  .card { height: 100%; display: flex; flex-direction: column; overflow: hidden; background: var(--surface); border-radius: var(--radius-lg); }
  .scene { position: relative; flex: none; height: clamp(170px, 32vh, 330px); overflow: hidden; }
  .corner { position: absolute; top: 12px; right: 12px; display: flex; gap: 6px; }
  .glass, .glass:hover:not(:disabled) { background: #0009; color: #fff; }
  .glass:hover:not(:disabled) { background: #000c; }
  .fav :global(svg) { fill: var(--gold); color: var(--gold); }

  .body { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 16px; padding: 18px 20px 22px; }
  .who { display: flex; align-items: center; gap: 13px; min-width: 0; }
  .logo { flex: none; display: flex; }
  .logo:empty { display: none; }
  .names { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  h2 {
    font-size: 21px; line-height: 1.2; overflow: hidden; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }

  .play { width: 100%; min-height: 54px; border-radius: 14px; font-size: 17px; font-weight: 600; gap: 10px; }
  .loading { position: relative; overflow: hidden; background: var(--control); font-size: 14px; font-weight: 500; }
  .fill { position: absolute; inset: 0 auto 0 0; background: var(--control-hover); border-bottom: 5px solid var(--accent); transition: width 0.25s; }
  .over { position: relative; min-height: 54px; display: flex; align-items: center; justify-content: center; gap: 9px; }
  .over b { font-weight: 600; font-variant-numeric: tabular-nums; }
  .live { display: flex; gap: 8px; }
  .play.on { flex: 1; width: auto; display: flex; align-items: center; justify-content: center; background: color-mix(in srgb, var(--ok) 18%, var(--surface)); color: var(--ok); font-size: 15px; }
  .play.on i { width: 9px; height: 9px; border-radius: 2px; background: var(--ok); animation: blink 1.6s ease-in-out infinite; }
  .stop { border-radius: 14px; color: var(--danger); }
  @keyframes blink { 50% { opacity: 0.35; } }

  .actions { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  .actions button { flex-direction: column; gap: 6px; padding: 11px 4px 9px; border-radius: 12px; font-size: 12px; }
  .actions :global(svg) { color: var(--tone); }
  .diamond { --tone: var(--diamond); }
  .gold { --tone: var(--gold); }
  .lapis { --tone: var(--lapis); }
  .oak { --tone: var(--oak); }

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
