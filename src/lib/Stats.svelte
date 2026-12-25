<script lang="ts">
  // Tiempo jugado por instancia. Se mide al lanzar y se suma con los demás PCs de la cuenta del launcher.
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import DefaultIcon from "$lib/DefaultIcon.svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import { tintVars } from "$lib/tint.svelte";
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
    <dl class="totals">
      <div class="main"><dt>Tiempo jugado</dt><dd>{duration(total)}</dd></div>
      <div><dt>Lanzamientos</dt><dd>{launches.toLocaleString("es-ES")}</dd></div>
      <div><dt>Instancias jugadas</dt><dd>{items.length}</dd></div>
      <div><dt>Sesión más larga</dt><dd>{longest ? duration(longest) : "—"}</dd></div>
    </dl>

    <section class="list" aria-label="Tiempo por instancia">
      <ul>
        {#each items as i (i.key)}
          {@const inst = local(i)}
          {@const pct = most ? Math.max(2, Math.round((i.total_secs / most) * 100)) : 0}
          <li style={tintVars(inst?.id ?? i.key)}>
            <button class="row" aria-expanded={open === i.key} onclick={() => (open = open === i.key ? null : i.key)}>
              <span class="fill" style:width={`${pct}%`}></span>
              {#if inst}<InstanceIcon id={inst.id} size={44} radius={2} />{:else}<DefaultIcon seed={i.key} size={44} radius={2} />{/if}
              <span class="info">
                <strong>{inst?.name ?? i.name ?? i.key}</strong>
                <small class="tiny">
                  {inst ? `Minecraft ${inst.version} · ${instLoader(inst).full}` : "No está en este PC"}
                  · {i.launches} {i.launches === 1 ? "lanzamiento" : "lanzamientos"} · {i.last_played ? ago(i.last_played) : "nunca"}
                  {#if i.devices > 1} · {i.devices} PCs{/if}
                </small>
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
  .stats-page { height: 100%; display: flex; flex-direction: column; gap: 14px; padding: 10px 20px 20px; min-width: 0; overflow-y: auto; }
  .top { display: flex; align-items: center; gap: 8px; }
  .grow { flex: 1; min-width: 0; }
  .who { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .message { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; overflow-wrap: anywhere; margin: 0; }
  .message.warn { color: var(--warn); }
  .message :global(svg) { margin-top: 1px; flex: none; }

  .totals { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 14px 44px; margin: 0 0 10px; }
  .totals dt { color: var(--muted); }
  .totals dd { margin: 0; font: 750 44px/1 var(--font-display); }
  .totals .main { flex: 1 0 auto; }
  .totals .main dd { font-size: 120px; font-weight: 800; line-height: 0.86; color: var(--accent); }

  .list ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  /* La barra del pie de cada fila crece según lo jugado frente a la que más */
  .row { position: relative; overflow: hidden; gap: 14px; width: 100%; padding: 10px 14px 10px 10px; background: var(--surface); text-align: left; }
  .row > :global(*) { position: relative; }
  .row > .fill { position: absolute; inset: auto auto 0 0; height: 6px; background: var(--tint); }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .info strong { font: 700 24px/1.1 var(--font-display); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .info small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .time { font: 700 26px/1 var(--font-display); white-space: nowrap; min-width: 64px; text-align: right; }

  .sessions { display: flex; flex-direction: column; gap: 6px; margin: 2px 0 8px 68px; padding: 10px 12px; background: var(--side); border: 1px solid var(--line); border-radius: var(--radius); }
  .sessions ul { gap: 0; }
  .sessions li { display: flex; justify-content: space-between; font-size: 12px; padding: 3px 0; }
  .sessions p { margin: 0; }
  .foot { margin: 0; }
</style>
