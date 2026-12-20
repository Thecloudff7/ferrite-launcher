<script lang="ts">
  // Tiempo jugado por instancia. Se mide al lanzar y se suma con los demás PCs de la cuenta del launcher.
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import DefaultIcon from "$lib/DefaultIcon.svelte";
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

<div class="stats-page">
  <div class="top">
    <h2>Estadísticas de juego</h2>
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
    <div class="tiles">
      <section class="panel tile"><span class="tiny">Tiempo jugado</span><strong>{duration(total)}</strong></section>
      <section class="panel tile"><span class="tiny">Lanzamientos</span><strong>{launches.toLocaleString("es-ES")}</strong></section>
      <section class="panel tile"><span class="tiny">Instancias jugadas</span><strong>{items.length}</strong></section>
      <section class="panel tile"><span class="tiny">Sesión más larga</span><strong>{longest ? duration(longest) : "—"}</strong></section>
    </div>

    <section class="panel list" aria-label="Tiempo por instancia">
      <ul>
        {#each items as i (i.key)}
          {@const inst = local(i)}
          {@const pct = most ? Math.max(2, Math.round((i.total_secs / most) * 100)) : 0}
          <li>
            <button class="row" aria-expanded={open === i.key} onclick={() => (open = open === i.key ? null : i.key)}>
              {#if inst}<InstanceIcon id={inst.id} size={34} radius={5} />{:else}<DefaultIcon seed={i.key} size={34} radius={5} />{/if}
              <span class="info">
                <strong>{inst?.name ?? i.name ?? i.key}</strong>
                <small class="tiny">
                  {inst ? `Minecraft ${inst.version} · ${instLoader(inst).full}` : "No está en este PC"}
                  · {i.launches} {i.launches === 1 ? "lanzamiento" : "lanzamientos"} · {i.last_played ? ago(i.last_played) : "nunca"}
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
</div>

<style>
  .stats-page { height: 100%; display: flex; flex-direction: column; gap: 14px; padding: 25px 24px; min-width: 0; overflow-y: auto; }
  .top { display: flex; align-items: center; gap: 8px; }
  .top h2 { font-size: 15px; letter-spacing: -0.2px; margin: 0; }
  .grow { flex: 1; min-width: 0; }
  .who { display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .message { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; overflow-wrap: anywhere; margin: 0; }
  .message.warn { color: var(--warn); }
  .message :global(svg) { margin-top: 1px; flex: none; }

  .tiles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; }
  .tile { display: flex; flex-direction: column; gap: 5px; padding: 12px 14px; }
  .tile strong { font-size: 19px; font-weight: 600; letter-spacing: -0.3px; }

  .list { padding: 6px; }
  .list ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  .row { display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 10px; border: 0; border-radius: var(--radius-sm); background: transparent; color: var(--text); text-align: left; font-weight: 400; }
  .row:hover { background: var(--control); }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .info strong { font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .info small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bar { display: block; height: 4px; background: var(--control); border-radius: 2px; overflow: hidden; margin-top: 2px; }
  .bar > span { display: block; height: 100%; background: var(--accent); }
  .time { font-size: 13px; font-weight: 600; white-space: nowrap; min-width: 64px; text-align: right; }

  .sessions { display: flex; flex-direction: column; gap: 6px; margin: 2px 10px 8px 56px; padding: 10px 12px; background: var(--side); border: 1px solid var(--line); border-radius: var(--radius); }
  .sessions ul { gap: 0; }
  .sessions li { display: flex; justify-content: space-between; font-size: 12px; padding: 3px 0; }
  .sessions p { margin: 0; }
  .foot { margin: 0; }

  @media (max-width: 900px) {
    .tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
</style>
