<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "$lib/Icon.svelte";
  import {
    javaApi,
    type JavaAvailable, type JavaInfo, type JavaInstallProgress, type JavaOverview, type JavaProviderId, type ManagedJava,
  } from "$lib/api";

  /** Gestor de Java: descargar, quitar y probar entornos. Con `onpick` también permite elegir uno. */
  let { onclose, onpick, onchange }: {
    onclose: () => void;
    onpick?: (path: string) => void;
    /** Se llama al instalar o quitar algo (para refrescar listas fuera del diálogo). */
    onchange?: () => void;
  } = $props();

  let overview = $state<JavaOverview | null>(null);
  let view = $state<JavaProviderId>("temurin");
  let available = $state<JavaAvailable[] | null>(null);
  let availableError = $state("");
  let system = $state<JavaInfo[] | null>(null);
  let error = $state("");
  /** "temurin-21" -> porcentaje, mientras se descarga. */
  let installing = $state<Record<string, number>>({});
  const key = (p: JavaProviderId, major: number) => `${p}-${major}`;

  let manualPath = $state("");
  let probing = $state(false);
  let probed = $state<JavaInfo | null>(null);
  let probeError = $state("");

  const provider = $derived(overview?.providers.find((p) => p.id === view));
  const managedOf = (major: number): ManagedJava | undefined =>
    overview?.managed.find((j) => j.provider === view && j.major === major);
  /** Lo instalado de este proveedor que ya no aparece en la lista (versiones antiguas). */
  const extra = $derived(
    (overview?.managed ?? []).filter((j) => j.provider === view && !(available ?? []).some((a) => a.major === j.major)),
  );

  async function loadAvailable() {
    available = null;
    availableError = "";
    const id = view;
    try {
      const list = await javaApi.available(id);
      if (id === view) available = list;
    } catch (e) {
      if (id !== view) return;
      availableError = String(e);
      // Sin red: al menos las versiones que ya se conocen.
      available = (provider?.majors ?? []).map((major) => ({ major, lts: true, version: null }));
    }
  }

  function selectProvider(id: JavaProviderId) {
    if (id === view) return;
    view = id;
    loadAvailable();
  }

  async function refresh() {
    overview = await javaApi.overview();
    onchange?.();
  }

  async function install(major: number) {
    const p = view;
    error = "";
    installing[key(p, major)] = 0;
    try {
      await javaApi.install(p, major);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      delete installing[key(p, major)];
    }
  }

  async function remove(j: ManagedJava) {
    error = "";
    try {
      await javaApi.remove(j.provider, j.major);
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }

  async function makeDefault() {
    if (!overview) return;
    error = "";
    try {
      overview.config = await javaApi.setConfig({ ...overview.config, provider: view });
    } catch (e) {
      error = String(e);
    }
  }

  async function detect() {
    system = null;
    try {
      system = await javaApi.detect();
    } catch (e) {
      error = String(e);
      system = [];
    }
  }

  async function probe() {
    probing = true;
    probed = null;
    probeError = "";
    try {
      probed = await javaApi.probe(manualPath);
    } catch (e) {
      probeError = String(e);
    } finally {
      probing = false;
    }
  }

  function pick(path: string) {
    onpick?.(path);
    onclose();
  }

  let stop: (() => void) | undefined;
  onMount(() => {
    javaApi.overview().then((o) => {
      overview = o;
      view = o.config.provider;
      loadAvailable();
    }).catch((e) => (error = String(e)));
    detect();
    listen<JavaInstallProgress>("java-install-progress", (ev) => {
      const { provider: p, major, done, total } = ev.payload;
      const k = key(p, major);
      if (k in installing) installing[k] = total ? Math.round((done / total) * 100) : 0;
    }).then((un) => (stop = un));
    return () => stop?.();
  });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog wide" role="dialog" aria-modal="true" aria-label="Gestor de Java">
    <header>
      <span class="brand-mark"><Icon name="terminal" size={16} stroke={2.2} /></span>
      <strong>Gestor de Java</strong>
      <button type="button" class="ghost icon close" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
    </header>

    <div class="body">
      {#if overview}
        <div class="segmented" role="tablist" aria-label="Proveedor">
          {#each overview.providers as p (p.id)}
            <button type="button" role="tab" aria-selected={view === p.id} class:on={view === p.id} onclick={() => selectProvider(p.id)}>
              {p.label}
            </button>
          {/each}
        </div>
        <p class="tiny">
          {#if overview.config.provider === view}
            Es el proveedor de las descargas automáticas.
          {:else}
            Las descargas automáticas usan {overview.providers.find((p) => p.id === overview!.config.provider)?.label}.
            <button type="button" class="ghost" onclick={makeDefault}>Usar este</button>
          {/if}
        </p>

        {#if view === "mojang"}
          <p class="tiny">
            Los runtimes de Mojang no se eligen a mano: el launcher descarga el que pide cada versión de Minecraft
            (Java 8, 17, 21...) al jugar.
          </p>
        {:else if available === null}
          <p class="tiny"><Icon name="spinner" size={14} /> Consultando versiones…</p>
        {:else}
          {#if availableError}
            <p class="error" role="alert">
              No se pudo consultar la lista completa: {availableError}
              <button type="button" class="ghost" onclick={loadAvailable}>Reintentar</button>
            </p>
          {/if}
          <div class="list">
            {#each available as a (a.major)}
              {@const m = managedOf(a.major)}
              {@const k = key(view, a.major)}
              <div class="row">
                <div class="desc">
                  <h3>Java {a.major} {#if a.lts}<span class="tag">LTS</span>{/if}
                    <span class="tiny">{m ? m.version : (a.version ?? "")}</span></h3>
                  {#if m}<span class="secondary mono path-left">{m.path}</span>{/if}
                </div>
                {#if k in installing}
                  <div class="progress" role="progressbar" aria-valuenow={installing[k]} aria-valuemin="0" aria-valuemax="100">
                    <div class="bar"><div style="width: {installing[k]}%"></div></div>
                    <span class="tiny">{installing[k]}%</span>
                  </div>
                {:else if m}
                  <div class="actions">
                    {#if onpick}<button type="button" onclick={() => pick(m.path)}>Usar</button>{/if}
                    <button type="button" class="ghost danger" onclick={() => remove(m)}>Quitar</button>
                  </div>
                {:else}
                  <button type="button" onclick={() => install(a.major)}><Icon name="download" size={14} /> Descargar</button>
                {/if}
              </div>
            {/each}
            {#each extra as m (m.major)}
              <div class="row">
                <div class="desc">
                  <h3>Java {m.major} <span class="tiny">{m.version}</span></h3>
                  <span class="secondary mono path-left">{m.path}</span>
                </div>
                <div class="actions">
                  {#if onpick}<button type="button" onclick={() => pick(m.path)}>Usar</button>{/if}
                  <button type="button" class="ghost danger" onclick={() => remove(m)}>Quitar</button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {:else if !error}
        <p class="tiny"><Icon name="spinner" size={14} /> Cargando…</p>
      {/if}

      <h3 class="subhead">
        Encontrados en el sistema
        <button type="button" class="ghost" onclick={detect} disabled={system === null}>Buscar de nuevo</button>
      </h3>
      {#if system === null}
        <p class="tiny"><Icon name="spinner" size={14} /> Buscando…</p>
      {:else}
        <div class="list">
          {#each system as j (j.path)}
            <div class="row">
              <div class="desc">
                <h3>Java {j.major} <span class="tiny">{j.vendor ?? ""} · {j.version}</span></h3>
                <span class="secondary mono path-left">{j.path}</span>
              </div>
              {#if onpick}<button type="button" onclick={() => pick(j.path)}>Usar</button>{/if}
            </div>
          {:else}
            <p class="tiny">No se ha encontrado ningún Java instalado.</p>
          {/each}
        </div>
      {/if}

      <h3 class="subhead">Probar una ruta</h3>
      <div class="probe">
        <input class="mono" bind:value={manualPath} placeholder="Ruta al ejecutable de java" spellcheck="false" autocomplete="off"
          onkeydown={(e) => e.key === "Enter" && manualPath.trim() && probe()} aria-label="Ruta de Java" />
        <button type="button" onclick={probe} disabled={probing || !manualPath.trim()}>
          {#if probing}<Icon name="spinner" size={14} />{/if} Probar
        </button>
        {#if probed && onpick}<button type="button" onclick={() => pick(manualPath.trim())}>Usar</button>{/if}
      </div>
      {#if probed}<p class="tiny ok">Java {probed.major} · {probed.vendor ?? "desconocido"} · {probed.version}</p>{/if}
      {#if probeError}<p class="error" role="alert">{probeError}</p>{/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </div>
  </div>
</div>

<style>
  .wide { width: min(720px, 100%); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; padding: 9px 0; border-bottom: 1px solid var(--line); }
  .desc h3 { font-size: 13px; font-weight: 600; display: flex; align-items: center; gap: 7px; flex-wrap: wrap; }
  .tag { font-size: 10px; padding: 1px 5px; border-radius: 3px; background: var(--selected); color: var(--text); }
  .subhead { display: flex; align-items: center; justify-content: space-between; margin-top: 6px; font-size: 12px; font-weight: 600; }
  .path-left { font-size: 11px; overflow-wrap: anywhere; }
  .actions { display: flex; gap: 6px; }
  .progress { display: flex; align-items: center; gap: 8px; width: 160px; }
  .progress .bar { flex: 1; }
  .probe { display: flex; gap: 8px; }
  .probe input { flex: 1; min-width: 0; }
  .ok { color: var(--ok); }
</style>
