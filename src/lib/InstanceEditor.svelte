<script lang="ts">
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import JavaPicker from "$lib/JavaPicker.svelte";
  import { instLoader } from "$lib/format";
  import { instancesApi as api, type Instance } from "$lib/api";

  let {
    instance,
    groupNames,
    onsaved,
    ondelete,
    onclose,
  }: {
    instance: Instance;
    groupNames: string[];
    onsaved: (list: Instance[]) => void;
    ondelete: () => void;
    onclose: () => void;
  } = $props();

  // Copia editable: la instancia no cambia hasta guardar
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
  let error = $state("");
  let armed = $state(false);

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

  // Borrado en dos clics: los diálogos nativos no van igual en todos los sistemas
  function remove() {
    if (!armed) {
      armed = true;
      setTimeout(() => (armed = false), 4000);
      return;
    }
    ondelete();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Editar instancia">
    <form class="contents" onsubmit={save}>
      <header>
        <span class="brand-mark"><Icon name="blocks" size={16} stroke={2.2} /></span>
        <strong>Nexus</strong>
        <span class="sep"></span>
        <span class="what">Editar instancia</span>
        <button type="button" class="ghost icon close" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
      </header>

      <div class="identity">
        <span class="pick"><InstanceIcon id={instance.id} size={60} radius={5} /></span>
        <div class="fields">
          <label class="field">Nombre <input bind:value={name} required maxlength="70" /></label>
          <label class="field">
            Grupo
            <input bind:value={group} list="edit-groups" placeholder="Sin grupo" />
            <datalist id="edit-groups">
              {#each groupNames as g (g)}<option value={g}></option>{/each}
            </datalist>
          </label>
          <p class="tiny full">Minecraft {instance.version} · {instLoader(instance).full} · los cambios se aplican en el siguiente arranque</p>
        </div>
      </div>

      <div class="body">
        <section class="mem">
          <div class="memhead">
            <label for="ram"><h3>Memoria máxima</h3></label>
            <span class="val">{maxGb} GB</span>
          </div>
          <input id="ram" type="range" min="1024" max="16384" step="512" bind:value={maxMb} />
          <div class="minrow">
            <label for="minram">Mínima</label>
            <input id="minram" class="mono" type="number" min="256" step="256" bind:value={minMb} />
            <span>MB</span>
            <span class="grow"></span>
            <label for="maxram">Máxima</label>
            <input id="maxram" class="mono" type="number" min="512" step="256" bind:value={maxMb} />
            <span>MB</span>
          </div>
        </section>

        <label class="field">
          Java
          <JavaPicker id="inst-java" bind:value={javaPath} placeholder="Automático (se elige o se descarga la versión adecuada)" />
        </label>

        <label class="field">
          Argumentos JVM
          <textarea class="mono" rows="2" bind:value={jvmArgs} placeholder="-XX:+UseG1GC"></textarea>
        </label>

        {#if error}<p class="message error" role="alert"><Icon name="alert" />{error}</p>{/if}
      </div>

      <footer>
        <button type="button" class="ghost danger" class:armed onclick={remove}>
          <Icon name="trash" />{armed ? "Pulsa otra vez para borrar" : "Borrar instancia"}
        </button>
        <span class="grow"></span>
        <button type="button" onclick={onclose}><Icon name="close" />Cancelar</button>
        <button type="submit" class="primary save"><Icon name="check" />Guardar cambios</button>
      </footer>
    </form>
  </div>
</div>

<style>
  .identity {
    display: flex; align-items: flex-start; gap: 17px; padding: 15px 17px;
    background: var(--surface); border-bottom: 1px solid var(--line);
  }
  .pick { display: grid; place-items: center; width: 78px; height: 78px; flex: none; background: var(--side); border: 1px solid var(--line); border-radius: 6px; }
  .fields { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr); gap: 10px 12px; }
  .full { grid-column: 1 / -1; }
  .mem { display: flex; flex-direction: column; gap: 9px; }
  .memhead { display: flex; align-items: baseline; justify-content: space-between; }
  .val { font-size: 13px; font-weight: 600; color: var(--accent); font-variant-numeric: tabular-nums; }
  .minrow { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); }
  .minrow input { width: 90px; }
  .grow { flex: 1; }
  textarea { line-height: 1.6; }
  .save { min-width: 120px; }
  .message { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }
</style>
