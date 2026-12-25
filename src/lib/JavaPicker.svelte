<script lang="ts">
  import { onMount } from "svelte";
  import JavaManager from "$lib/JavaManager.svelte";
  import Icon from "$lib/Icon.svelte";
  import { javaApi, type JavaInfo, type ManagedJava } from "$lib/api";

  let {
    id,
    value = $bindable(),
    placeholder = "Automático",
    onchange,
  }: { id: string; value: string; placeholder?: string; onchange?: () => void } = $props();

  type Option = { path: string; label: string };
  let options = $state<Option[]>([]);
  let info = $state<JavaInfo | null>(null);
  let problem = $state("");

  const PROVIDER_NAMES = { temurin: "Temurin", zulu: "Zulu", mojang: "Mojang" } as const;

  let managerOpen = $state(false);

  async function load() {
    const list: Option[] = [];
    try {
      const o = await javaApi.overview();
      list.push(...o.managed.map((j: ManagedJava) => ({ path: j.path, label: `${PROVIDER_NAMES[j.provider]} ${j.major} (${j.version})` })));
    } catch {}
    options = list;
    // Los Javas del sistema tardan más: se añaden cuando están.
    javaApi.detect().then((sys) => {
      const known = new Set(options.map((o) => o.path));
      options = [...options, ...sys.filter((j) => !known.has(j.path)).map((j) => ({ path: j.path, label: `Sistema: Java ${j.major}${j.vendor ? ` (${j.vendor})` : ""}` }))];
    }).catch(() => {});
    check();
  }
  onMount(load);

  function picked(path: string) {
    value = path;
    changed();
  }

  // Comprueba la ruta escrita para decir qué Java es (o avisar de que no sirve).
  async function check() {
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

  function changed() {
    check();
    onchange?.();
  }
</script>

<div class="pick">
  <input {id} class="mono" list="{id}-list" bind:value {placeholder} onchange={changed} spellcheck="false" autocomplete="off" />
  <button type="button" class="ghost" onclick={() => (managerOpen = true)} title="Descargar, quitar y probar Javas">
    <Icon name="download" size={14} /> Gestionar
  </button>
</div>
{#if managerOpen}
  <JavaManager onclose={() => (managerOpen = false)} onpick={picked} onchange={load} />
{/if}
<datalist id="{id}-list">
  {#each options as o (o.path)}<option value={o.path}>{o.label}</option>{/each}
</datalist>
{#if info}<span class="hint ok">Java {info.major}{info.vendor ? ` · ${info.vendor}` : ""}</span>{/if}
{#if problem}<span class="hint bad" role="alert">{problem}</span>{/if}

<style>
  .pick { display: flex; gap: 6px; }
  .pick input { flex: 1; min-width: 0; }
  .hint { display: block; margin-top: 5px; font-size: 12px; color: var(--muted); }
  .hint.ok { color: var(--ok); }
  .hint.bad { color: var(--danger, #e5534b); }
</style>
