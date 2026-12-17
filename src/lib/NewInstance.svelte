<script lang="ts">
  import { onMount } from "svelte";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { instancesApi as api, type Instance, type LoaderKind, type VersionSummary } from "$lib/api";

  let {
    groupNames,
    oncreated,
    onclose,
  }: { groupNames: string[]; oncreated: (list: Instance[]) => void; onclose: () => void } = $props();

  const LOADERS: { id: LoaderKind | ""; label: string }[] = [
    { id: "", label: "Vanilla" },
    { id: "fabric", label: "Fabric" },
    { id: "quilt", label: "Quilt" },
    { id: "forge", label: "Forge" },
    { id: "neoforge", label: "NeoForge" },
  ];

  let name = $state("");
  let version = $state("");
  let group = $state("");
  let loader = $state<LoaderKind | "">("");
  let snapshots = $state(false);
  let versions = $state<VersionSummary[] | null>(null);
  let busy = $state(false);
  let error = $state("");

  async function loadVersions() {
    error = "";
    try {
      versions = await api.listVersions(snapshots);
      if (!versions.some((v) => v.id === version)) version = versions[0]?.id ?? "";
    } catch (e) {
      error = String(e);
    }
  }

  async function create(ev: SubmitEvent) {
    ev.preventDefault();
    busy = true;
    error = "";
    try {
      oncreated(await api.create(name.trim(), version, loader || null, group.trim() || null));
      onclose();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(loadVersions);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="new-title">
  <form class="contents" onsubmit={create}>
    <header>
      <PixelIcon seed={name || "nueva"} size={36} />
      <div class="ttl">
        <h2 id="new-title">Nueva instancia</h2>
        <span class="muted">Se descarga todo al jugar por primera vez</span>
      </div>
      <button type="button" class="icon" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
    </header>

    <div class="body">
      <div class="two">
        <!-- svelte-ignore a11y_autofocus -->
        <label class="field">Nombre <input bind:value={name} required autofocus placeholder="Mi mundo" /></label>
        <label class="field">
          Grupo
          <input bind:value={group} list="new-groups" placeholder="Sin grupo" />
          <datalist id="new-groups">
            {#each groupNames as g (g)}<option value={g}></option>{/each}
          </datalist>
        </label>
      </div>

      <div class="two">
        <label class="field">
          Versión de Minecraft
          <select class="mono" bind:value={version} required disabled={!versions}>
            {#if !versions}<option value="">Cargando…</option>{/if}
            {#each versions ?? [] as v (v.id)}
              <option value={v.id}>{v.id}{v.type === "snapshot" ? " · snapshot" : ""}</option>
            {/each}
          </select>
        </label>
        <label class="check"><input type="checkbox" bind:checked={snapshots} onchange={loadVersions} />Mostrar snapshots</label>
      </div>

      <fieldset>
        <legend class="field">Mod loader</legend>
        <div class="segmented">
          {#each LOADERS as l (l.id)}
            <button type="button" class:on={loader === l.id} aria-pressed={loader === l.id} onclick={() => (loader = l.id)}>{l.label}</button>
          {/each}
        </div>
        {#if loader}<p class="muted note">Se instala la última versión estable del loader para esa versión.</p>{/if}
      </fieldset>

      {#if error}<p class="error">{error}</p>{/if}
    </div>

    <footer>
      <span class="spacer"></span>
      <button type="button" onclick={onclose}>Cancelar</button>
      <button type="submit" class="primary" disabled={busy || !name.trim() || !version}>
        {#if busy}<Icon name="spinner" />{/if}Crear instancia
      </button>
    </footer>
  </form>
  </div>
</div>

<style>
  .ttl { display: flex; flex-direction: column; margin-right: auto; }
  .ttl span { font-size: 12px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; align-items: end; }
  .check { display: flex; align-items: center; gap: 8px; height: 40px; font-size: 13px; color: var(--muted); }
  fieldset { margin: 0; padding: 0; border: 0; display: flex; flex-direction: column; gap: 8px; }
  legend { padding: 0; margin-bottom: 8px; }
  .note { margin: 0; font-size: 12px; }
  .spacer { flex: 1; }
</style>
