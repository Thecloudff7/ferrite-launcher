<script lang="ts">
  import PixelIcon from "$lib/PixelIcon.svelte";
  import { instLoader } from "$lib/format";
  import Icon from "$lib/Icon.svelte";
  import { instancesApi as api, type Instance } from "$lib/api";

  let {
    instance,
    groupNames,
    onsaved,
    onclose,
  }: {
    instance: Instance;
    groupNames: string[];
    onsaved: (list: Instance[]) => void;
    onclose: () => void;
  } = $props();

  // Copia editable (no tocar la instancia hasta guardar)
  // svelte-ignore state_referenced_locally
  let name = $state(instance.name);
  // svelte-ignore state_referenced_locally
  let group = $state(instance.group ?? "");
  // svelte-ignore state_referenced_locally
  let minMb = $state(instance.settings.min_memory_mb);
  // svelte-ignore state_referenced_locally
  let maxMb = $state(instance.settings.max_memory_mb);
  // svelte-ignore state_referenced_locally
  let javaPath = $state(instance.settings.java_path ?? "");
  // svelte-ignore state_referenced_locally
  let jvmArgs = $state(instance.settings.extra_jvm_args.join(" "));
  let copying = $state(false);
  let copyName = $state("");
  let error = $state("");

  const maxGb = $derived((Math.round((maxMb / 1024) * 2) / 2).toLocaleString("es-ES"));

  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    error = "";
    try {
      const list = await api.update(instance.id, {
        name,
        group,
        settings: {
          min_memory_mb: Number(minMb),
          max_memory_mb: Number(maxMb),
          java_path: javaPath.trim() || null,
          extra_jvm_args: jvmArgs.split(/\s+/).filter(Boolean),
        },
      });
      onsaved(list);
      onclose();
    } catch (e) {
      error = String(e);
    }
  }

  async function copy() {
    error = "";
    try {
      onsaved(await api.copy(instance.id, copyName.trim() || `${instance.name} (copia)`));
      copyName = "";
      copying = false;
    } catch (e) {
      error = String(e);
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="edit-title">
  <form class="contents" onsubmit={save}>
    <header>
      <PixelIcon seed={instance.id} size={36} radius={0} />
      <div class="ttl">
        <h2 id="edit-title">Editar instancia</h2>
        <span class="muted">Los cambios se aplican en el siguiente arranque</span>
      </div>
      <button type="button" class="icon" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
    </header>

    <div class="body">
      <div class="two">
        <label class="field">Nombre <input bind:value={name} required /></label>
        <label class="field">
          Grupo
          <input bind:value={group} list="edit-groups" placeholder="Sin grupo" />
          <datalist id="edit-groups">
            {#each groupNames as g (g)}<option value={g}></option>{/each}
          </datalist>
        </label>
      </div>

      <div class="version">
        <span>Minecraft <span class="mono">{instance.version}</span></span>
        <span>·</span>
        <span>{instLoader(instance).full}</span>
      </div>

      <div class="mem">
        <div class="memhead">
          <label for="ram" class="field">Memoria máxima</label>
          <span class="mono"><span class="gb">{maxGb}</span> GB</span>
        </div>
        <input id="ram" type="range" min="1024" max="16384" step="512" bind:value={maxMb} />
        <div class="scale mono"><span>1 GB</span><span>4</span><span>8</span><span>12</span><span>16 GB</span></div>
        <div class="minrow">
          <label for="minram">Mínima</label>
          <input id="minram" class="mono" type="number" min="256" step="256" bind:value={minMb} />
          <span>MB</span>
          <span class="sep"></span>
          <label for="maxram">Máxima</label>
          <input id="maxram" class="mono" type="number" min="512" step="256" bind:value={maxMb} />
          <span>MB</span>
        </div>
      </div>

      <label class="field">
        Java
        <input class="mono" bind:value={javaPath} placeholder="Automático (se descarga la versión adecuada)" />
      </label>

      <label class="field">
        Argumentos JVM
        <textarea class="mono" rows="2" bind:value={jvmArgs} placeholder="-XX:+UseG1GC"></textarea>
      </label>

      {#if error}<p class="error">{error}</p>{/if}
    </div>

    <footer>
      {#if copying}
        <input class="copyname" bind:value={copyName} placeholder={`${instance.name} (copia)`} aria-label="Nombre de la copia" />
        <button type="button" onclick={copy}>Duplicar</button>
        <button type="button" class="ghost" onclick={() => (copying = false)}>Cancelar</button>
        <span class="spacer"></span>
      {:else}
        <button type="button" class="ghost" onclick={() => (copying = true)}><Icon name="copy" />Duplicar como…</button>
        <span class="spacer"></span>
        <button type="button" onclick={onclose}>Cancelar</button>
        <button type="submit" class="primary">Guardar cambios</button>
      {/if}
    </footer>
  </form>
  </div>
</div>

<style>
  .ttl { display: flex; flex-direction: column; margin-right: auto; }
  .ttl span { font-size: 12px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .version { display: flex; gap: 8px; font-size: 12px; color: var(--muted); margin-top: -6px; }
  .version .mono { color: var(--text-2); }
  .mem { display: flex; flex-direction: column; gap: 10px; }
  .memhead { display: flex; align-items: baseline; justify-content: space-between; }
  .gb { font-family: var(--font-pixel); font-size: 22px; color: var(--accent-text); }
  .memhead .mono { color: var(--muted); }
  .scale { display: flex; justify-content: space-between; font-size: 11px; color: var(--faint); }
  .minrow { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); }
  .minrow input { width: 90px; height: 32px; padding: 0 8px; font-size: 13px; }
  .sep { flex: 1; }
  textarea { font-size: 12.5px !important; line-height: 1.6; color: var(--text-2) !important; }
  .spacer { flex: 1; }
  .copyname { flex: 1; max-width: 280px; }
</style>
