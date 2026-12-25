<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { updater } from "$lib/updater.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import JavaPicker from "$lib/JavaPicker.svelte";
  import JavaManager from "$lib/JavaManager.svelte";
  import {
    api as accountsApi, instancesApi as api, modpacksApi, javaApi,
    type CfKeyStatus, type InstanceSettings, type JavaOverview,
  } from "$lib/api";
  import { THEMES, type ThemeId } from "$lib/theme";

  let { theme = $bindable() }: { theme: ThemeId } = $props();

  type Section = "appearance" | "java" | "curseforge" | "about";
  type IconName = "palette" | "coffee" | "flame" | "info";
  const MENU: { id: Section; label: string; icon: IconName }[] = [
    { id: "appearance", label: "Apariencia", icon: "palette" },
    { id: "java", label: "Java y memoria", icon: "coffee" },
    { id: "curseforge", label: "CurseForge", icon: "flame" },
    { id: "about", label: "Acerca de", icon: "info" },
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
  let javaError = $state("");
  let managerOpen = $state(false);
  const refreshJava = () => javaApi.overview().then((o) => (java = o)).catch((e) => (javaError = String(e)));

  async function saveJavaConfig() {
    if (!java) return;
    javaError = "";
    try {
      java.config = await javaApi.setConfig(java.config);
    } catch (e) {
      javaError = String(e);
    }
  }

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

  onMount(async () => {
    getVersion().then((v) => (version = v)).catch(() => {});
    accountsApi.dataDir().then((d) => (dataDir = d)).catch(() => {});
    javaApi.overview().then((o) => (java = o)).catch((e) => (javaError = String(e)));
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
  <div class="column">
  <h1>Ajustes</h1>
  <nav class="pills" aria-label="Secciones de Ajustes">
    {#each MENU as it (it.id)}
      <button class:on={section === it.id} aria-current={section === it.id ? "page" : undefined} onclick={() => (section = it.id)}>
        <Icon name={it.icon} />{it.label}
      </button>
    {/each}
  </nav>

  <div class="content">
  {#if section === "appearance"}
  <section class="section">
    <h2 class="section-title">Apariencia</h2>
    <span class="secondary">Paleta: cambia el acento y el tono de las superficies</span>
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
            <span class="pcards"><i></i><i></i><i></i><i></i></span>
            <span class="pside"><i></i></span>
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

      <div class="row">
        <div class="desc">
          <h3>Gestor de Java</h3>
          <span class="secondary">
            {java.managed.length
              ? `${java.managed.length} instalado${java.managed.length === 1 ? "" : "s"} por el launcher`
              : "Aún no hay ninguno: se descargan al jugar"}
            · descarga, quita y prueba versiones a mano
          </span>
        </div>
        <button onclick={() => (managerOpen = true)}><Icon name="download" size={14} /> Administrar Java…</button>
      </div>
    {/if}
    {#if javaError}<p class="error" role="alert">{javaError}</p>{/if}
  </section>
  {#if managerOpen}
    <JavaManager onclose={() => (managerOpen = false)} onchange={refreshJava} />
  {/if}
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
      <div class="desc"><h3>Versión</h3><span class="secondary">Ferrite, launcher de Minecraft hecho en Rust</span></div>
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
</div>

<style>
  .settings { height: 100%; overflow-y: auto; padding: 14px 26px 30px; }
  .column { display: flex; flex-direction: column; gap: 16px; max-width: 860px; margin: 0 auto; }
  .column > .pills { margin-left: -6px; }
  .content { display: flex; flex-direction: column; gap: 14px; }
  .path { max-width: 380px; overflow-wrap: anywhere; text-align: right; font-size: 12px; }
  .section { display: flex; flex-direction: column; gap: 6px; padding: 20px 22px; background: var(--surface); border-radius: var(--radius-lg); }
  .section-title { display: flex; align-items: baseline; gap: 8px; font-size: 17px; padding-bottom: 4px; }
  .samples { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin-top: 10px; }
  .sample {
    flex-direction: column; align-items: stretch; gap: 11px; padding: 10px 10px 12px; border-radius: 14px; text-align: left; white-space: normal;
    background: var(--bg); font-weight: 400;
  }
  .sample.on, .sample.on:hover:not(:disabled) { background: var(--bg); box-shadow: 0 0 0 2px var(--accent); }
  .preview { display: grid; grid-template-columns: 1fr 34%; gap: 8px; height: 92px; padding: 10px; border-radius: 9px; background: color-mix(in srgb, var(--sample-selection) 70%, #000); }
  .pcards { display: grid; grid-template-columns: 1fr 1fr; gap: 7px; }
  .pcards i { border-radius: 6px; background: color-mix(in srgb, var(--sample-selection) 82%, #fff); }
  .pcards i:first-child { box-shadow: 0 0 0 2px var(--sample-color); }
  .pside { display: flex; flex-direction: column; justify-content: flex-end; padding: 6px; border-radius: 6px; background: var(--sample-selection); }
  .pside i { height: 13px; border-radius: 4px; background: var(--sample-color); }
  .slabel { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 0 3px; font-size: 14px; font-weight: 500; }
  .slabel :global(svg) { color: var(--accent); }

  .row { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; padding: 13px 0; }
  .row + .row { border-top: 1px solid var(--line); }
  .desc { display: flex; flex-direction: column; gap: 3px; max-width: 480px; }
  .java { width: 280px; }
  .cf { display: flex; align-items: center; gap: 8px; }
  .cf-input { width: 280px; }

</style>
