<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import { instancesApi as api, modpacksApi, type CfKeyStatus, type InstanceSettings } from "$lib/api";
  import { THEMES, type ThemeId } from "$lib/theme";

  let { theme = $bindable() }: { theme: ThemeId } = $props();

  let defaults = $state<InstanceSettings | null>(null);
  let javaPath = $state("");
  let error = $state("");
  let saved = $state(false);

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
  <h1>Ajustes</h1>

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
          <span class="secondary">Vacío: se descarga el runtime de Mojang que pida cada versión</span>
        </div>
        <input id="def-java" class="mono java" bind:value={javaPath} placeholder="Automático" onchange={save} />
      </div>
      <p class="tiny">{saved ? "Guardado" : "Cada instancia puede cambiarlo después en Editar."}</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>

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
</div>

<style>
  .settings { height: 100%; overflow-y: auto; display: flex; flex-direction: column; gap: 18px; padding: 25px 24px; }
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
  .cf { display: flex; align-items: center; gap: 8px; }
  .cf-input { width: 280px; }

  @media (max-width: 850px) { .samples { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
