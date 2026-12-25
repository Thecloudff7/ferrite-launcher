<script lang="ts">
  import { onMount } from "svelte";
  import JavaManager from "$lib/JavaManager.svelte";
  import Icon from "$lib/Icon.svelte";
  import { javaApi, type JavaInfo, type ManagedJava } from "$lib/api";

  /** Java de una instancia: automático, uno instalado por Ferrite, uno del sistema o una ruta. */
  let { value = $bindable(), mc }: { value: string; mc: string } = $props();

  type Mode = "auto" | "managed" | "system" | "custom";
  const PROVIDERS = { temurin: "Temurin", zulu: "Zulu", mojang: "Mojang" } as const;

  let managed = $state<ManagedJava[]>([]);
  let system = $state<JavaInfo[]>([]);
  let scanning = $state(true);
  let info = $state<JavaInfo | null>(null);
  let problem = $state("");
  let managerOpen = $state(false);
  // svelte-ignore state_referenced_locally
  let mode = $state<Mode>(value.trim() ? "custom" : "auto");

  const inManaged = (p: string) => managed.some((j) => j.path === p);
  const inSystem = (p: string) => system.some((j) => j.path === p);

  async function load() {
    try {
      managed = (await javaApi.overview()).managed;
    } catch {}
    settle();
    scanning = true;
    javaApi.detect().then((l) => { system = l; settle(); }).catch(() => {}).finally(() => (scanning = false));
    probe();
  }
  onMount(load);

  // Al abrir, la ruta guardada decide el modo según dónde esté esa Java.
  let settled = false;
  function settle() {
    if (settled || !value.trim()) return;
    if (inManaged(value)) mode = "managed";
    else if (inSystem(value)) mode = "system";
    else mode = "custom";
    if (system.length || !scanning) settled = true;
  }

  function choose(m: Mode) {
    mode = m;
    if (m === "auto") value = "";
    else if (m === "managed") value = managed.find((j) => j.path === value)?.path ?? managed[0]?.path ?? "";
    else if (m === "system") value = system.find((j) => j.path === value)?.path ?? system[0]?.path ?? "";
    probe();
  }

  async function probe() {
    info = null;
    problem = "";
    const p = value.trim();
    if (!p) return;
    try {
      info = await javaApi.probe(p);
    } catch (e) {
      problem = String(e);
    }
  }

  function picked(path: string) {
    value = path;
    mode = inManaged(path) ? "managed" : inSystem(path) ? "system" : "custom";
    probe();
  }
</script>

<div class="java">
  <div class="modes" role="radiogroup" aria-label="Qué Java usa esta instancia">
    {#each [
      ["auto", "Automático", "Ferrite elige o descarga la versión que pide Minecraft " + mc],
      ["managed", "Instalado por Ferrite", "Uno de los Javas descargados desde el gestor"],
      ["system", "Detectado en el sistema", scanning ? "Buscando…" : `${system.length} encontrado${system.length === 1 ? "" : "s"}`],
      ["custom", "Ruta propia", "Un ejecutable java concreto"],
    ] as [id, label, hint] (id)}
      <button type="button" role="radio" aria-checked={mode === id} class:on={mode === id} onclick={() => choose(id as Mode)}>
        <span class="dot"></span>
        <span class="txt"><strong>{label}</strong><small>{hint}</small></span>
      </button>
    {/each}
  </div>

  {#if mode === "managed"}
    {#if managed.length}
      <select bind:value onchange={probe} aria-label="Java instalado">
        {#each managed as j (j.path)}
          <option value={j.path}>{PROVIDERS[j.provider]} {j.major} ({j.version})</option>
        {/each}
      </select>
    {:else}
      <p class="tiny">Aún no has descargado ningún Java. Ábrelo desde «Gestionar Javas».</p>
    {/if}
  {:else if mode === "system"}
    {#if system.length}
      <select bind:value onchange={probe} aria-label="Java del sistema">
        {#each system as j (j.path)}
          <option value={j.path}>Java {j.major}{j.vendor ? ` (${j.vendor})` : ""} · {j.path}</option>
        {/each}
      </select>
    {:else if !scanning}
      <p class="tiny">No se encontró ningún Java instalado en el sistema.</p>
    {/if}
  {:else if mode === "custom"}
    <input class="mono" bind:value placeholder="/ruta/a/bin/java" onchange={probe} spellcheck="false" autocomplete="off" aria-label="Ruta de java" />
  {/if}

  {#if info}<p class="hint ok"><Icon name="check-circle" size={13} /> Java {info.major}{info.vendor ? ` · ${info.vendor}` : ""} · {info.version}</p>{/if}
  {#if problem}<p class="hint bad" role="alert"><Icon name="alert" size={13} /> {problem}</p>{/if}

  <div>
    <button type="button" onclick={() => (managerOpen = true)}><Icon name="download" />Gestionar Javas…</button>
  </div>
  <p class="tiny">Solo afecta a esta instancia. El proveedor y los Javas por defecto se configuran en Ajustes.</p>
</div>

{#if managerOpen}
  <JavaManager onclose={() => (managerOpen = false)} onpick={picked} onchange={load} />
{/if}

<style>
  .java { display: flex; flex-direction: column; gap: 11px; }
  .modes { display: grid; grid-template-columns: 1fr 1fr; gap: 7px; }
  .modes button { justify-content: flex-start; align-items: flex-start; gap: 10px; min-height: 0; padding: 13px 14px; text-align: left; font-weight: 400; }
  .modes button.on { box-shadow: 0 0 0 2px var(--accent); background: var(--selected); }
  .dot { flex: none; width: 13px; height: 13px; margin-top: 2px; border: 2px solid var(--muted); border-radius: 50%; }
  .on .dot { border-color: var(--accent); background: radial-gradient(var(--accent) 38%, transparent 42%); }
  .txt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .txt small { color: var(--muted); font-size: 12px; line-height: 1.35; }
  .hint { display: flex; align-items: center; gap: 6px; margin: 0; font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
  .hint.ok { color: var(--ok); }
  .hint.bad { color: var(--danger, #e5534b); }
  select, input { width: 100%; }
  @media (max-width: 700px) { .modes { grid-template-columns: 1fr; } }
</style>
