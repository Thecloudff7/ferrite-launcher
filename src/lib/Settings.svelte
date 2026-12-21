<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { updater } from "$lib/updater.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import { listen } from "@tauri-apps/api/event";
  import JavaPicker from "$lib/JavaPicker.svelte";
  import {
    api as accountsApi, instancesApi as api, modpacksApi, javaApi,
    type CfKeyStatus, type InstanceSettings, type JavaOverview, type JavaInfo, type JavaProviderId, type JavaInstallProgress,
  } from "$lib/api";
  import { THEMES, type ThemeId } from "$lib/theme";

  let { theme = $bindable() }: { theme: ThemeId } = $props();

  type Section = "appearance" | "java" | "curseforge" | "about";
  type IconName = "circle-dot" | "terminal" | "flame" | "info";
  // Submenús agrupados; cada sección se ve sola para que Ajustes no sea una lista infinita.
  const MENU: { group: string; items: { id: Section; label: string; icon: IconName }[] }[] = [
    { group: "Launcher", items: [{ id: "appearance", label: "Apariencia", icon: "circle-dot" }] },
    { group: "Juego", items: [{ id: "java", label: "Java y memoria", icon: "terminal" }] },
    { group: "Integraciones", items: [{ id: "curseforge", label: "CurseForge", icon: "flame" }] },
    { group: "", items: [{ id: "about", label: "Acerca de", icon: "info" }] },
  ];
  let section = $state<Section>("appearance");
  let version = $state("");
  let dataDir = $state("");

  let defaults = $state<InstanceSettings | null>(null);
  let javaPath = $state("");
  let error = $state("");
  let saved = $state(false);

  // Gestión de Java
  let java = $state<JavaOverview | null>(null);
  let system = $state<JavaInfo[] | null>(null);
  let javaError = $state("");
  /** "temurin-21" -> porcentaje, mientras se descarga. */
  let installing = $state<Record<string, number>>({});
  const key = (p: JavaProviderId, major: number) => `${p}-${major}`;

  async function detectSystem() {
    system = null;
    try {
      system = await javaApi.detect();
    } catch (e) {
      javaError = String(e);
      system = [];
    }
  }

  async function saveJavaConfig() {
    if (!java) return;
    javaError = "";
    try {
      java.config = await javaApi.setConfig(java.config);
    } catch (e) {
      javaError = String(e);
    }
  }

  async function installJava(p: JavaProviderId, major: number) {
    javaError = "";
    installing[key(p, major)] = 0;
    try {
      await javaApi.install(p, major);
      java = await javaApi.overview();
    } catch (e) {
      javaError = String(e);
    } finally {
      delete installing[key(p, major)];
    }
  }

  async function removeJava(p: JavaProviderId, major: number) {
    javaError = "";
    try {
      await javaApi.remove(p, major);
      java = await javaApi.overview();
    } catch (e) {
      javaError = String(e);
    }
  }

  const providerLabel = (id: JavaProviderId) => java?.providers.find((p) => p.id === id)?.label ?? id;
  /** Versiones que se pueden descargar del proveedor elegido y aún no están. */
  const downloadable = $derived(
    java
      ? (java.providers.find((p) => p.id === java!.config.provider)?.majors ?? []).filter(
          (m) => !java!.managed.some((j) => j.provider === java!.config.provider && j.major === m),
        )
      : [],
  );

  const CF_CONSOLE = "https://console.curseforge.com/";
  let cfStatus = $state<CfKeyStatus | null>(null);
  let cfKey = $state("");
  let cfBusy = $state(false);
  let cfError = $state("");
  let cfSaved = $state(false);

  const cfLabel = $derived(
    !cfStatus ? "" :
    cfStatus.source === "user" ? "Usando tu clave" :
    cfStatus.source === "builtin" ? "Usando la clave incluida en el launcher" :
    "Sin clave: CurseForge está desactivado",
  );

  async function setCfKey(key: string | null) {
    cfBusy = true;
    cfError = "";
    try {
      cfStatus = await modpacksApi.setCfKey(key);
      cfKey = "";
      cfSaved = true;
      setTimeout(() => (cfSaved = false), 1500);
    } catch (e) {
      cfError = String(e);
    } finally {
      cfBusy = false;
    }
  }

  const maxGb = $derived(defaults ? Math.round((defaults.max_memory_mb / 1024) * 2) / 2 : 0);

  let stopListening: (() => void) | undefined;
  onMount(() => {
    return () => stopListening?.();
  });

  onMount(async () => {
    getVersion().then((v) => (version = v)).catch(() => {});
    accountsApi.dataDir().then((d) => (dataDir = d)).catch(() => {});
    javaApi.overview().then((o) => (java = o)).catch((e) => (javaError = String(e)));
    detectSystem();
    listen<JavaInstallProgress>("java-install-progress", (ev) => {
      const { provider, major, done, total } = ev.payload;
      const k = key(provider, major);
      if (k in installing) installing[k] = total ? Math.round((done / total) * 100) : 0;
    }).then((un) => (stopListening = un));
    modpacksApi.cfKeyStatus().then((s) => (cfStatus = s)).catch((e) => (cfError = String(e)));
    try {
      defaults = await api.getDefaults();
      javaPath = defaults.java_path ?? "";
    } catch (e) {
      error = String(e);
    }
  });

  async function save() {
    if (!defaults) return;
    error = "";
    try {
      const next = { ...defaults, java_path: javaPath.trim() || null };
      next.min_memory_mb = Math.min(next.min_memory_mb, next.max_memory_mb);
      defaults = await api.setDefaults(next);
      saved = true;
      setTimeout(() => (saved = false), 1500);
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="settings">
  <nav class="subnav" aria-label="Secciones de Ajustes">
    <h1>Ajustes</h1>
    {#each MENU as m, i (i)}
      {#if m.group}<div class="sublabel">{m.group}</div>{:else}<span class="subsep"></span>{/if}
      {#each m.items as it (it.id)}
        <button class="subitem" class:on={section === it.id} aria-current={section === it.id ? "page" : undefined} onclick={() => (section = it.id)}>
          <Icon name={it.icon} size={15} /><span>{it.label}</span>
        </button>
      {/each}
    {/each}
  </nav>

  <div class="content">
  {#if section === "appearance"}
  <section class="section">
    <h2 class="section-title">Apariencia</h2>
    <span class="secondary">Color de acento</span>
    <div class="samples">
      {#each THEMES as t (t.id)}
        <button
          class="sample"
          class:on={theme === t.id}
          aria-pressed={theme === t.id}
          style:--sample-color={t.color}
          style:--sample-selection={t.selection}
          onclick={() => (theme = t.id)}
        >
          <span class="preview" aria-hidden="true">
            <span class="phead"><span class="mark"></span><span class="pline"></span></span>
            <span class="pbody"><span class="psel"></span><span class="pbtn"></span></span>
          </span>
          <span class="slabel">{t.name}{#if theme === t.id}<Icon name="check" size={14} />{/if}</span>
        </button>
      {/each}
    </div>
  </section>
  {:else if section === "java"}
  <section class="section">
    <h2 class="section-title">Java y memoria <span class="tiny">para instancias nuevas</span></h2>
    {#if defaults}
      <div class="row">
        <div class="desc">
          <h3><label for="def-ram">Memoria predeterminada</label></h3>
          <span class="secondary">{maxGb.toLocaleString("es-ES")} GB como máximo</span>
        </div>
        <input id="def-ram" type="range" min="1024" max="16384" step="512" bind:value={defaults.max_memory_mb} onchange={save} />
      </div>
      <div class="row">
        <div class="desc">
          <h3><label for="def-java">Entorno de Java</label></h3>
          <span class="secondary">Vacío: el launcher elige o descarga el Java que pida cada versión de Minecraft</span>
        </div>
        <div class="java"><JavaPicker id="def-java" bind:value={javaPath} onchange={save} /></div>
      </div>
      <p class="tiny">{saved ? "Guardado" : "Cada instancia puede cambiarlo después en Editar."}</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>

  <section class="section">
    <h2 class="section-title">Gestión de Java <span class="tiny">descargas automáticas</span></h2>
    {#if java}
      <div class="row">
        <div class="desc">
          <h3><label for="java-provider">Descargar Java de</label></h3>
          <span class="secondary">Se descarga solo la versión que pide cada Minecraft (8, 17, 21...) y se guarda en el launcher</span>
        </div>
        <select id="java-provider" bind:value={java.config.provider} onchange={saveJavaConfig}>
          {#each java.providers as p (p.id)}
            <option value={p.id}>{p.label}{p.open_source ? "" : " · no es código abierto"}</option>
          {/each}
        </select>
      </div>
      <div class="row">
        <div class="desc">
          <h3><label for="java-system">Reutilizar el Java del sistema</label></h3>
          <span class="secondary">Si ya tienes instalada justo la versión que hace falta, no se descarga otra</span>
        </div>
        <input id="java-system" type="checkbox" bind:checked={java.config.use_system} onchange={saveJavaConfig} />
      </div>

      <h3 class="subhead">Instalados por el launcher</h3>
      {#each java.managed as j (key(j.provider, j.major))}
        <div class="row">
          <div class="desc">
            <h3>Java {j.major} <span class="tiny">{providerLabel(j.provider)} · {j.version}</span></h3>
            <span class="secondary mono path-left">{j.path}</span>
          </div>
          <button class="ghost danger" onclick={() => removeJava(j.provider, j.major)}>Quitar</button>
        </div>
      {:else}
        <p class="tiny">Aún no hay ninguno: se descargan al jugar una instancia o con los botones de abajo.</p>
      {/each}
      {#if downloadable.length}
        <div class="row">
          <div class="desc"><h3>Descargar ahora</h3><span class="secondary">{providerLabel(java.config.provider)}</span></div>
          <div class="installs">
            {#each downloadable as m (m)}
              {@const k = key(java.config.provider, m)}
              <button disabled={k in installing || java.config.provider === "mojang"} onclick={() => installJava(java!.config.provider, m)}>
                {#if k in installing}<Icon name="spinner" size={14} />{installing[k]}%{:else}Java {m}{/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <h3 class="subhead">
        Encontrados en el sistema
        <button class="ghost" onclick={detectSystem} disabled={system === null}>Buscar de nuevo</button>
      </h3>
      {#if system === null}
        <p class="tiny"><Icon name="spinner" size={14} /> Buscando…</p>
      {:else}
        {#each system as j (j.path)}
          <div class="row">
            <div class="desc">
              <h3>Java {j.major} <span class="tiny">{j.vendor ?? ""} · {j.version}</span></h3>
              <span class="secondary mono path-left">{j.path}</span>
            </div>
          </div>
        {:else}
          <p class="tiny">No se ha encontrado ningún Java instalado.</p>
        {/each}
      {/if}
    {/if}
    {#if javaError}<p class="error" role="alert">{javaError}</p>{/if}
  </section>
  {:else if section === "curseforge"}
  <section class="section">
    <h2 class="section-title">CurseForge <span class="tiny">clave de la API</span></h2>
    <div class="row">
      <div class="desc">
        <h3><label for="cf-key">Clave de la API</label></h3>
        <span class="secondary">
          {#if cfStatus}<span class:ok={cfStatus.source !== "none"}>{cfLabel}</span>{" · "}{/if}Se consigue gratis en
          <a href={CF_CONSOLE} onclick={(e) => { e.preventDefault(); openUrl(CF_CONSOLE); }}>console.curseforge.com</a>
        </span>
      </div>
      <form class="cf" onsubmit={(e) => { e.preventDefault(); if (cfKey.trim()) setCfKey(cfKey); }}>
        <input
          id="cf-key"
          class="mono cf-input"
          type="password"
          autocomplete="off"
          spellcheck="false"
          bind:value={cfKey}
          placeholder={cfStatus?.source === "user" ? "••••••••  (guardada)" : "Pega tu clave"}
          disabled={cfBusy}
        />
        <button type="submit" class="primary" disabled={cfBusy || !cfKey.trim()}>
          {#if cfBusy}<Icon name="spinner" size={14} />{/if}Guardar
        </button>
        {#if cfStatus?.source === "user"}
          <button type="button" class="ghost danger" disabled={cfBusy} onclick={() => setCfKey(null)}>Quitar</button>
        {/if}
      </form>
    </div>
    <p class="tiny">
      {cfSaved ? "Guardado" : "Se comprueba con CurseForge antes de guardarla y se queda solo en este equipo."}
      {#if cfStatus?.source === "user" && cfStatus.builtin}Si la quitas, se vuelve a usar la incluida.{/if}
    </p>
    {#if cfError}<p class="error" role="alert">{cfError}</p>{/if}
  </section>
  {:else}
  <section class="section">
    <h2 class="section-title">Acerca de</h2>
    <div class="row">
      <div class="desc"><h3>Versión</h3><span class="secondary">Nexus, launcher de Minecraft hecho en Rust</span></div>
      <span class="mono">{version ? `v${version}` : "—"}</span>
    </div>
    <div class="row">
      <div class="desc">
        <h3>Actualizaciones</h3>
        <span class="secondary">
          {#if updater.phase === "checking"}Buscando…
          {:else if updater.phase === "available"}Hay una versión nueva: {updater.version}
          {:else if updater.phase === "downloading"}Descargando{updater.progress !== null ? ` ${Math.round(updater.progress * 100)}%` : "…"}
          {:else if updater.phase === "uptodate"}Ya tienes la última versión
          {:else if updater.phase === "error"}No se pudo comprobar: {updater.error}
          {:else}Se buscan solas al abrir el launcher{/if}
        </span>
      </div>
      {#if updater.phase === "available"}
        <button class="primary" onclick={() => updater.install()}>Actualizar y reiniciar</button>
      {:else}
        <button onclick={() => updater.check()} disabled={updater.phase === "checking" || updater.phase === "downloading"}>Buscar ahora</button>
      {/if}
    </div>
    <div class="row">
      <div class="desc"><h3>Carpeta de datos</h3><span class="secondary">Instancias, cuentas, Java y descargas</span></div>
      <span class="mono path">{dataDir || "—"}</span>
    </div>
  </section>
  {/if}
  </div>
</div>

<style>
  .settings { height: 100%; display: grid; grid-template-columns: 190px minmax(0, 1fr); }
  .subnav { display: flex; flex-direction: column; gap: 2px; padding: 25px 10px; overflow-y: auto; border-right: 1px solid var(--line); }
  .subnav h1 { padding: 0 8px 10px; }
  .sublabel { color: var(--muted); padding: 12px 8px 5px; font-size: 11px; font-weight: 550; }
  .subsep { height: 1px; margin: 10px 4px; background: var(--line); }
  .subitem {
    justify-content: flex-start; gap: 8px; width: 100%; min-height: 0; padding: 8px; border: 0; border-radius: 4px;
    background: transparent; color: var(--muted); font-weight: 400; text-align: left;
  }
  .subitem:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .subitem.on, .subitem.on:hover:not(:disabled) { background: var(--selected); color: var(--text); box-shadow: inset 2px 0 var(--focus); font-weight: 550; }
  .subitem.on :global(svg) { color: var(--accent); }
  .content { min-width: 0; overflow-y: auto; padding: 25px 24px; }
  .path { max-width: 380px; overflow-wrap: anywhere; text-align: right; font-size: 12px; }
  .section { display: flex; flex-direction: column; gap: 10px; max-width: 760px; }
  .section-title { display: flex; align-items: baseline; gap: 8px; font-size: 13px; font-weight: 600; letter-spacing: 0; padding-bottom: 9px; border-bottom: 1px solid var(--line); }
  .samples { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin-top: 3px; }
  .sample {
    flex-direction: column; align-items: stretch; gap: 11px; padding: 10px; text-align: left; white-space: normal;
    background: var(--surface); font-weight: 400;
  }
  .sample.on, .sample.on:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); }
  .preview { display: flex; flex-direction: column; height: 58px; overflow: hidden; background: var(--side); border: 1px solid var(--line); border-radius: 4px; }
  .phead { display: flex; align-items: center; gap: 4px; padding: 6px; background: #282a2d; border-bottom: 1px solid #393c3f; }
  .mark { width: 9px; height: 9px; border-radius: 2px; background: var(--sample-color); }
  .pline { width: 29px; height: 4px; border-radius: 3px; background: #85888a; }
  .pbody { flex: 1; display: flex; align-items: center; gap: 5px; padding: 5px; }
  .psel { width: 35%; height: 22px; border-radius: 3px; background: var(--sample-selection); border-left: 2px solid var(--sample-color); }
  .pbtn { width: 38%; height: 15px; margin-left: auto; border-radius: 3px; background: var(--sample-color); }
  .slabel { display: flex; align-items: center; justify-content: space-between; gap: 6px; font-size: 12px; font-weight: 550; }
  .slabel :global(svg) { color: var(--accent); }

  .row { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; padding: 10px 0; border-bottom: 1px solid var(--line); }
  .desc { display: flex; flex-direction: column; gap: 5px; }
  .desc h3 { font-weight: 550; }
  .java { width: 280px; }
  .subhead { display: flex; align-items: center; justify-content: space-between; margin-top: 8px; font-size: 12px; font-weight: 600; }
  .path-left { font-size: 11px; overflow-wrap: anywhere; }
  .installs { display: flex; gap: 8px; flex-wrap: wrap; }
  .cf { display: flex; align-items: center; gap: 8px; }
  .cf-input { width: 280px; }

  @media (max-width: 850px) { .samples { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
