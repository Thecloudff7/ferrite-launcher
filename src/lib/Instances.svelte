<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import InstanceEditor from "$lib/InstanceEditor.svelte";
  import {
    instancesApi as api,
    type GameExit,
    type LoaderKind,
    loaderLabel,
    type GameLog,
    type Instance,
    type LaunchProgress,
    type Stage,
    type VersionSummary,
  } from "$lib/api";

  let { hasAccount, refreshKey = 0 }: { hasAccount: boolean; refreshKey?: number } = $props();

  const NO_GROUP = "Sin grupo";
  const STAGES: Record<Stage, string> = {
    version: "Descargando el juego",
    libraries: "Descargando librerías",
    natives: "Preparando nativos",
    assets: "Descargando assets",
    java: "Descargando Java",
    loader: "Instalando el loader",
  };
  const MAX_LOG_LINES = 2000;

  let instances = $state<Instance[]>([]);
  let versions = $state<VersionSummary[]>([]);
  let showSnapshots = $state(false);
  let error = $state("");

  // Formulario de nueva instancia
  let creating = $state(false);
  let newName = $state("");
  let newVersion = $state("");
  let newGroup = $state("");
  let newLoader = $state<LoaderKind | "">("");

  // Estado de lanzamiento por instancia
  let progress = $state<Record<string, LaunchProgress>>({});
  let running = $state<Record<string, boolean>>({});
  let logs = $state<Record<string, string[]>>({});
  let selected = $state<string | null>(null);
  let logBox = $state<HTMLPreElement>();

  const groups = $derived.by(() => {
    const map = new Map<string, Instance[]>();
    for (const inst of instances) {
      const g = inst.group ?? NO_GROUP;
      map.set(g, [...(map.get(g) ?? []), inst]);
    }
    // Grupos con nombre primero, en orden alfabético; "Sin grupo" al final
    return [...map.entries()].sort(([a], [b]) =>
      a === NO_GROUP ? 1 : b === NO_GROUP ? -1 : a.localeCompare(b),
    );
  });
  // Edición y grupos
  let editing = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let renameTo = $state("");
  let collapsed = $state<Record<string, boolean>>(
    JSON.parse(localStorage.getItem("collapsedGroups") ?? "{}"),
  );
  $effect(() => localStorage.setItem("collapsedGroups", JSON.stringify(collapsed)));

  async function saveGroupName(from: string) {
    await guard(async () => {
      instances = await api.renameGroup(from, renameTo);
      renaming = null;
    });
  }

  const groupNames = $derived(groups.map(([g]) => g).filter((g) => g !== NO_GROUP));

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    }
  }

  async function loadVersions() {
    await guard(async () => {
      versions = await api.listVersions(showSnapshots);
      if (!versions.some((v) => v.id === newVersion)) newVersion = versions[0]?.id ?? "";
    });
  }

  async function create(ev: SubmitEvent) {
    ev.preventDefault();
    await guard(async () => {
      instances = await api.create(newName, newVersion, newLoader || null, newGroup || null);
      newName = "";
      creating = false;
    });
  }

  // Borrado en dos clics (los diálogos nativos no van igual en todos los sistemas)
  let confirmDelete = $state<string | null>(null);

  async function remove(inst: Instance) {
    if (confirmDelete !== inst.id) {
      confirmDelete = inst.id;
      setTimeout(() => confirmDelete === inst.id && (confirmDelete = null), 4000);
      return;
    }
    confirmDelete = null;
    await guard(async () => {
      instances = await api.remove(inst.id);
      if (selected === inst.id) selected = null;
    });
  }

  async function play(inst: Instance) {
    selected = inst.id;
    logs[inst.id] = [];
    running[inst.id] = true;
    await guard(async () => {
      try {
        await api.launch(inst.id);
      } catch (e) {
        running[inst.id] = false;
        throw e;
      } finally {
        delete progress[inst.id];
      }
    });
  }

  function pushLog(id: string, line: string) {
    const list = logs[id] ?? (logs[id] = []);
    list.push(line);
    if (list.length > MAX_LOG_LINES) list.splice(0, list.length - MAX_LOG_LINES);
    if (id === selected) tick().then(() => logBox?.scrollTo(0, logBox.scrollHeight));
  }

  // Recargar cuando otra pestaña (Modpacks) crea una instancia
  $effect(() => {
    refreshKey;
    guard(async () => {
      instances = await api.list();
    });
  });

  onMount(() => {
    loadVersions();

    const unlisten = [
      listen<LaunchProgress>("launch-progress", (e) => {
        progress[e.payload.instance_id] = e.payload;
      }),
      listen<GameLog>("game-log", (e) => pushLog(e.payload.instance_id, e.payload.line)),
      listen<GameExit>("game-exit", (e) => {
        const { instance_id, code } = e.payload;
        running[instance_id] = false;
        pushLog(instance_id, `[launcher] El juego se cerró (código ${code ?? "?"})`);
        api.list().then((l) => (instances = l));
      }),
    ];
    return () => unlisten.forEach((p) => p.then((f) => f()));
  });

  function percent(p: LaunchProgress) {
    return p.total ? Math.round((p.done / p.total) * 100) : 0;
  }
</script>

<section class="card">
  <div class="top">
    <h2>Instancias</h2>
    <button class="primary" onclick={() => (creating = !creating)}>
      {creating ? "Cancelar" : "Nueva instancia"}
    </button>
  </div>

  {#if creating}
    <form class="new" onsubmit={create}>
      <input placeholder="Nombre" bind:value={newName} required />
      <select bind:value={newVersion} required>
        {#each versions as v (v.id)}
          <option value={v.id}>{v.id}{v.type === "snapshot" ? " (snapshot)" : ""}</option>
        {/each}
      </select>
      <select bind:value={newLoader} title="Loader de mods">
        <option value="">Vanilla</option>
        <option value="fabric">Fabric</option>
        <option value="quilt">Quilt</option>
        <option value="forge">Forge</option>
        <option value="neoforge">NeoForge</option>
      </select>
      <input placeholder="Grupo (opcional)" bind:value={newGroup} list="groups" />
      <datalist id="groups">
        {#each groupNames as g (g)}<option value={g}></option>{/each}
      </datalist>
      <label class="muted">
        <input type="checkbox" bind:checked={showSnapshots} onchange={loadVersions} /> Snapshots
      </label>
      <button type="submit" class="primary" disabled={!newName.trim() || !newVersion}>Crear</button>
    </form>
  {/if}

  {#if instances.length === 0 && !creating}
    <p class="muted">No hay instancias. Crea una para empezar.</p>
  {/if}

  {#each groups as [group, list] (group)}
    <div class="group">
      {#if renaming === group}
        <form class="rename" onsubmit={(e) => { e.preventDefault(); saveGroupName(group); }}>
          <input bind:value={renameTo} placeholder="Vacío = desagrupar" />
          <button type="submit" class="primary">OK</button>
          <button type="button" onclick={() => (renaming = null)}>Cancelar</button>
        </form>
      {:else}
        <button class="toggle" onclick={() => (collapsed[group] = !collapsed[group])}>
          <span class="arrow">{collapsed[group] ? "▸" : "▾"}</span>
          <h3>{group}</h3>
          <small>{list.length}</small>
        </button>
        {#if group !== NO_GROUP}
          <button class="small" onclick={() => { renaming = group; renameTo = group; }}>Renombrar</button>
          <button class="small" onclick={() => guard(async () => { instances = await api.renameGroup(group, ""); })}>Desagrupar</button>
        {/if}
      {/if}
    </div>
    {#if !collapsed[group]}
    <ul>
      {#each list as inst (inst.id)}
        {@const p = progress[inst.id]}
        <li class:selected={selected === inst.id}>
          <button class="info" onclick={() => (selected = inst.id)}>
            <strong>{inst.name}</strong>
            <small>Minecraft {inst.version} · {loaderLabel(inst.loader)}</small>
          </button>

          {#if p}
            <div class="progress" title={`${p.done}/${p.total}`}>
              <span>{STAGES[p.stage]} {percent(p)}%</span>
              <div class="bar"><div style:width={`${percent(p)}%`}></div></div>
            </div>
          {/if}

          <button
            class="primary"
            onclick={() => play(inst)}
            disabled={running[inst.id] || !hasAccount}
            title={hasAccount ? "" : "Añade una cuenta primero"}
          >
            {running[inst.id] ? (p ? "Preparando…" : "Jugando") : "Jugar"}
          </button>
          <button onclick={() => (editing = editing === inst.id ? null : inst.id)}>Editar</button>
          <button onclick={() => guard(() => api.openFolder(inst.id))}>Carpeta</button>
          <button class="danger" class:armed={confirmDelete === inst.id} onclick={() => remove(inst)} disabled={running[inst.id]}>
            {confirmDelete === inst.id ? "¿Seguro?" : "Borrar"}
          </button>
        </li>
        {#if editing === inst.id}
          <InstanceEditor
            instance={inst}
            {groupNames}
            onsaved={(l) => (instances = l)}
            onclose={() => (editing = null)}
          />
        {/if}
      {/each}
    </ul>
    {/if}
  {/each}

  {#if error}
    <p class="error">{error}</p>
  {/if}
</section>

{#if selected && logs[selected]?.length}
  <section class="card log">
    <h2>Log de {instances.find((i) => i.id === selected)?.name}</h2>
    <pre bind:this={logBox}>{logs[selected].join("\n")}</pre>
  </section>
{/if}

<style>
  .top { display: flex; justify-content: space-between; align-items: center; }
  .top h2 { margin: 0; }
  .new { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 16px 0; }
  ul { list-style: none; padding: 0; margin: 0; }
  li { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 8px; }
  li.selected { background: #252a34; }
  .info {
    flex: 1; display: flex; flex-direction: column; align-items: flex-start;
    background: transparent; padding: 4px 0; text-align: left;
  }
  .info:hover:not(:disabled) { background: transparent; }
  .progress { width: 220px; font-size: 0.8rem; color: #8a8f99; }
  .bar { height: 6px; background: #12141a; border-radius: 3px; overflow: hidden; margin-top: 4px; }
  .bar div { height: 100%; background: #3c8d3c; transition: width 0.2s; }
  .armed { background: #8d3c3c; }
  .group { display: flex; align-items: center; gap: 6px; margin-top: 12px; }
  .toggle { display: flex; align-items: center; gap: 8px; background: transparent; padding: 4px 0; flex: 1; text-align: left; }
  .toggle:hover:not(:disabled) { background: transparent; }
  .toggle h3 { margin: 0; }
  .arrow { width: 12px; color: #8a8f99; }
  .small { font-size: 0.75rem; padding: 4px 8px; background: transparent; color: #8a8f99; }
  .rename { display: flex; gap: 8px; flex: 1; }
  .log { margin-top: 16px; }
  pre {
    max-height: 300px; overflow: auto; margin: 0; padding: 12px;
    background: #12141a; border-radius: 6px; font-size: 0.75rem; white-space: pre-wrap;
  }
</style>
