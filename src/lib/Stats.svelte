<script lang="ts">
  // Tiempo jugado por instancia. Se mide al lanzar y se suma con los demás PCs de la cuenta del launcher.
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import IslandThumb from "$lib/IslandThumb.svelte";
  import { islands } from "$lib/islands.svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { statsApi, type StatsItem, type StatsView } from "$lib/api";
  import { ago, duration, instLoader } from "$lib/format";
  import { lib } from "$lib/library.svelte";

  let { visible }: { visible: boolean } = $props();

  let view = $state<StatsView | null>(null);
  let loading = $state(false);
  let error = $state("");
  let open = $state<string | null>(null);

  const items = $derived(view?.items ?? []);
  const total = $derived(items.reduce((n, i) => n + i.total_secs, 0));
  const launches = $derived(items.reduce((n, i) => n + i.launches, 0));
  const most = $derived(items[0]?.total_secs ?? 0);
  const longest = $derived(Math.max(0, ...items.flatMap((i) => i.sessions.map((s) => s.secs))));

  async function refresh() {
    loading = true;
    error = "";
    try {
      view = await statsApi.get();
    } catch (e) {
      error = String(e);
    }
    loading = false;
  }

  // Se vuelve a pedir al entrar en la página y al cerrarse el juego
  $effect(() => {
    if (visible) refresh();
  });

  onMount(() => {
    const un = listen("game-exit", () => setTimeout(refresh, 600));
    return () => un.then((f) => f());
  });

  function local(i: StatsItem) {
    return lib.instances.find((x) => (x.cloud_id ?? x.id) === i.key);
  }

  function when(secs: number) {
    return new Date(secs * 1000).toLocaleString("es-ES", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  }

  function recent(i: StatsItem) {
    return [...i.sessions].reverse().slice(0, 8);
  }
</script>

<div class="stats-page"><div class="column">
  <div class="top">
    <h1>Estadísticas</h1>
    <span class="grow"></span>
    {#if view?.email}
      <span class="who"><Icon name="cloud" size={14} />{view.email}</span>
    {/if}
    <button class="ghost icon" title="Actualizar" aria-label="Actualizar estadísticas" onclick={refresh} disabled={loading}>
      <Icon name={loading ? "spinner" : "refresh"} />
    </button>
  </div>

  {#if error}<p class="message error" role="alert"><Icon name="alert" /><span>{error}</span></p>{/if}
  {#if view?.sync_error}
    <p class="message warn" role="status"><Icon name="alert" /><span>No se pudo sincronizar con tu cuenta ({view.sync_error}). Se muestran solo las cifras de este PC.</span></p>
  {/if}

  {#if view && !items.length}
    <p class="empty">Todavía no has jugado nada. El tiempo se cuenta desde que arranca Minecraft hasta que lo cierras.</p>
  {:else if view}
    <div class="summary">
      <p class="total"><strong>{duration(total)}</strong><span>jugados en total</span></p>
      <dl>
        <div><dd>{launches.toLocaleString("es-ES")}</dd><dt>{launches === 1 ? "partida" : "partidas"}</dt></div>
        <div><dd>{items.length}</dd><dt>{items.length === 1 ? "instancia jugada" : "instancias jugadas"}</dt></div>
        <div><dd>{longest ? duration(longest) : "—"}</dd><dt>sesión más larga</dt></div>
      </dl>
    </div>

    <section class="panel list" aria-label="Tiempo por instancia">
      <ul>
        {#each items as i (i.key)}
          {@const inst = local(i)}
          {@const pct = most ? Math.max(2, Math.round((i.total_secs / most) * 100)) : 0}
          <li>
            <button class="row" aria-expanded={open === i.key} onclick={() => (open = open === i.key ? null : i.key)}>
              {#if inst}<InstanceIcon id={inst.id} size={56} radius={14} />{:else}<IslandThumb island={islands.of(i.key)} size={56} radius={14} />{/if}
              <span class="info">
                <strong>{inst?.name ?? i.name ?? i.key}</strong>
                <small class="tiny">
                  {inst ? `Minecraft ${inst.version} · ${instLoader(inst).full}` : "No está en este PC"}
                  · {i.launches} {i.launches === 1 ? "partida" : "partidas"} · {i.last_played ? ago(i.last_played) : "nunca"}
                  {#if i.devices > 1} · {i.devices} PCs{/if}
                </small>
                <span class="bar"><span style:width={`${pct}%`}></span></span>
              </span>
              <span class="time">{duration(i.total_secs)}</span>
              <Icon name={open === i.key ? "chevron-up" : "chevron-down"} size={14} />
            </button>
            {#if open === i.key}
              <div class="sessions">
                <span class="tiny">Últimas sesiones</span>
                {#if i.sessions.length}
                  <ul>
                    {#each recent(i) as s (s.start)}
                      <li><span>{when(s.start)}</span><span class="tiny">{duration(s.secs)}</span></li>
                    {/each}
                  </ul>
                {:else}
                  <p class="tiny">Sin sesiones guardadas.</p>
                {/if}
                {#if i.launches > 0}
                  <span class="tiny">Media por sesión: {duration(i.total_secs / i.launches)}</span>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    <p class="tiny foot">
      {#if view.email}
        Sumado con los demás PCs de tu cuenta del launcher.
      {:else}
        Guardado solo en este PC. Entra en tu cuenta del launcher (Ajustes) para guardarlo en ella y verlo desde cualquier PC.
      {/if}
    </p>
  {:else if loading}
    <p class="empty">Cargando…</p>
  {/if}
</div></div>

<style>
  .stats-page { height: 100%; padding: 14px 26px 30px; overflow-y: auto; }
  .column { display: flex; flex-direction: column; gap: 16px; max-width: 980px; margin: 0 auto; }
  .top { display: flex; align-items: center; gap: 8px; }
  .grow { flex: 1; min-width: 0; }
  .who { display: flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .message { display: flex; align-items: flex-start; gap: 8px; overflow-wrap: anywhere; margin: 0; }
  .message.warn { color: var(--warn); }
  .message :global(svg) { margin-top: 1px; flex: none; }


  .list { background: transparent; margin: 0 -12px; }
  .list ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  .row { display: flex; align-items: center; gap: 16px; width: 100%; padding: 11px 12px; border: 0; border-radius: 16px; background: transparent; color: var(--text); text-align: left; font-weight: 400; }
  .row:hover:not(:disabled) { background: var(--surface); }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .info strong { font-size: 15px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .info small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bar { display: block; height: 8px; background: var(--side); border-radius: 3px; overflow: hidden; margin-top: 2px; }
  .bar > span { display: block; height: 100%; background: var(--accent); }
  .time { font-size: 15px; font-weight: 550; white-space: nowrap; min-width: 92px; text-align: right; }

  .sessions { display: flex; flex-direction: column; gap: 6px; margin: 2px 12px 10px 84px; padding: 14px 16px; background: var(--surface); border-radius: 14px; }
  .sessions ul { gap: 0; }
  .sessions li { display: flex; justify-content: space-between; padding: 4px 0; }
  .sessions p { margin: 0; }
  .foot { margin: 0; }

  .summary { display: flex; align-items: flex-end; flex-wrap: wrap; gap: 20px 56px; padding: 8px 0 14px; }
  .total { display: flex; flex-direction: column; gap: 4px; }
  .total strong { font-size: 54px; line-height: 1; font-weight: 600; letter-spacing: -1.5px; color: var(--accent); }
  .total span, .summary dt { color: var(--muted); }
  .summary dl { display: flex; flex-wrap: wrap; gap: 16px 40px; margin: 0; }
  .summary dl div { display: flex; flex-direction: column; gap: 3px; }
  .summary dd { margin: 0; font-size: 22px; line-height: 1.1; font-weight: 500; }
</style>
