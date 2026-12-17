<script lang="ts">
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
  let copyName = $state("");
  let error = $state("");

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
      onsaved(await api.copy(instance.id, copyName || `${instance.name} (copia)`));
      copyName = "";
    } catch (e) {
      error = String(e);
    }
  }
</script>

<form class="editor" onsubmit={save}>
  <label>Nombre <input bind:value={name} required /></label>
  <label>
    Grupo
    <input bind:value={group} list="edit-groups" placeholder="Sin grupo" />
    <datalist id="edit-groups">
      {#each groupNames as g (g)}<option value={g}></option>{/each}
    </datalist>
  </label>
  <label>RAM mínima (MB) <input type="number" min="256" step="256" bind:value={minMb} /></label>
  <label>
    RAM máxima (MB)
    <input type="number" min="512" step="256" bind:value={maxMb} />
    <input type="range" min="1024" max="16384" step="512" bind:value={maxMb} />
  </label>
  <label class="wide">
    Java propio (vacío = automático)
    <input bind:value={javaPath} placeholder="C:\Program Files\Java\jdk-21\bin\javaw.exe" />
  </label>
  <label class="wide">
    Argumentos JVM extra
    <input bind:value={jvmArgs} placeholder="-XX:+UseG1GC" />
  </label>

  <div class="actions wide">
    <button type="submit" class="primary">Guardar</button>
    <button type="button" onclick={onclose}>Cancelar</button>
    <span class="spacer"></span>
    <input bind:value={copyName} placeholder={`${instance.name} (copia)`} />
    <button type="button" onclick={copy}>Duplicar</button>
  </div>
  {#if error}<p class="error wide">{error}</p>{/if}
</form>

<style>
  .editor {
    display: grid; grid-template-columns: 1fr 1fr; gap: 10px 16px;
    padding: 12px; margin: 4px 0 8px; background: #181b22; border-radius: 8px;
  }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 0.8rem; color: #8a8f99; }
  .wide { grid-column: 1 / -1; }
  .actions { display: flex; gap: 8px; align-items: center; }
  .spacer { flex: 1; }
</style>
