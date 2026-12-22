<script lang="ts">
  import { untrack } from "svelte";
  import InstanceIcon, { iconChanged } from "$lib/InstanceIcon.svelte";
  import InstanceJava from "$lib/InstanceJava.svelte";
  import InstanceServers from "$lib/InstanceServers.svelte";
  import Icon from "$lib/Icon.svelte";
    import { bytes, date, instLoader } from "$lib/format";
  import {
    backupApi,
    contentApi,
    instancesApi as api,
    type ContentItem,
    type ContentKind,
    type Instance,
    type WorldInfo,
  } from "$lib/api";
  import { lib } from "$lib/library.svelte";

  type Section = "version" | "mods" | "resourcepacks" | "shaderpacks" | "notes" | "worlds" | "screenshots" | "servers" | "settings" | "java" | "log";

  let {
    instance,
    groupNames,
    section = "version",
    onsaved,
    ondelete,
    onmanage,
    onclose,
  }: {
    instance: Instance;
    groupNames: string[];
    section?: string;
    onsaved: (list: Instance[]) => void;
    ondelete: () => void;
    /** Abre la página completa de mods (búsqueda, actualizaciones…). */
    onmanage: () => void;
    onclose: () => void;
  } = $props();

  // Secciones como en Prism Launcher
  const NAV: { id: Section; label: string; icon: "info" | "box" | "palette" | "layers" | "notes" | "globe" | "image" | "sliders" | "terminal" | "server" | "coffee" }[] = [
    { id: "version", label: "Versión", icon: "info" },
    { id: "mods", label: "Mods", icon: "box" },
    { id: "resourcepacks", label: "Resource packs", icon: "palette" },
    { id: "shaderpacks", label: "Shader packs", icon: "layers" },
    { id: "notes", label: "Notas", icon: "notes" },
    { id: "worlds", label: "Mundos", icon: "globe" },
    { id: "screenshots", label: "Capturas", icon: "image" },
    { id: "servers", label: "Servidores", icon: "server" },
    { id: "settings", label: "Ajustes", icon: "sliders" },
    { id: "java", label: "Java", icon: "coffee" },
    { id: "log", label: "Registro del juego", icon: "terminal" },
  ];

  // svelte-ignore state_referenced_locally
  let current = $state<Section>(NAV.some((n) => n.id === section) ? (section as Section) : "version");

  // Copia editable: la instancia no cambia hasta guardar
  // svelte-ignore state_referenced_locally
  let name = $state(instance.name);
  // svelte-ignore state_referenced_locally
  let group = $state(instance.group ?? "");
  // svelte-ignore state_referenced_locally
  let notes = $state(instance.notes ?? "");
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
  const running = $derived(!!lib.running[instance.id]);
  const logLines = $derived(lib.logs[instance.id] ?? []);

  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    error = "";
    try {
      const list = await api.update(instance.id, {
        name,
        group,
        notes,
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

  // ---- Icono: se aplica al momento, no con «Guardar cambios» ----
  let iconMenu = $state(false);
  let hasOriginal = $state(false);
  let fileInput = $state<HTMLInputElement>();
  const originLabel = $derived(
    instance.source ? "Icono del modpack" : instance.custom ? "Icono de Prism" : "Icono original",
  );

  async function openIconMenu() {
    iconMenu = !iconMenu;
    if (iconMenu) hasOriginal = !!(await api.originalIcon(instance.id).catch(() => null));
  }

  async function applyIcon(data: string | null) {
    iconMenu = false;
    await guard(async () => iconChanged(instance.id, await api.setIcon(instance.id, data)));
  }

  /** Reduce la imagen a 256 px y la pasa a PNG: pesa poco y siempre es un formato válido. */
  async function pickImage(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    await guard(async () => {
      const bmp = await createImageBitmap(file).catch(() => {
        throw new Error("No se pudo leer esa imagen");
      });
      const side = Math.min(256, Math.max(bmp.width, bmp.height));
      const k = side / Math.max(bmp.width, bmp.height);
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(bmp.width * k));
      canvas.height = Math.max(1, Math.round(bmp.height * k));
      canvas.getContext("2d")!.drawImage(bmp, 0, 0, canvas.width, canvas.height);
      await applyIcon(canvas.toDataURL("image/png"));
    });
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

  // ---- Mods, resource packs y shaders: se cargan al abrir cada sección ----
  const CONTENT: Record<ContentKind, { one: string; many: string }> = {
    mods: { one: "mod", many: "mods" },
    resourcepacks: { one: "resource pack", many: "resource packs" },
    shaderpacks: { one: "shader pack", many: "shader packs" },
  };
  let content = $state<Partial<Record<ContentKind, ContentItem[]>>>({});
  let worlds = $state<WorldInfo[] | null>(null);

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    const s = current;
    untrack(() => {
      if (s === "mods" || s === "resourcepacks" || s === "shaderpacks") {
        if (!content[s]) guard(async () => {
          const l = await contentApi.list(instance.id, s);
          content[s] = l;
        });
      } else if (s === "worlds" && !worlds) {
        guard(async () => {
          worlds = await backupApi.worlds(instance.id);
        });
      }
    });
  });

  async function toggle(kind: ContentKind, item: ContentItem) {
    await guard(async () => {
      content[kind] = await contentApi.setEnabled(instance.id, kind, [item.file_name], !item.enabled);
    });
  }

  const folder = (sub: Parameters<typeof api.openSubfolder>[1]) => guard(() => api.openSubfolder(instance.id, sub));

  let copied = $state(false);
  async function copyLog() {
    await navigator.clipboard.writeText(logLines.join("\n")).catch(() => {});
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog editor" role="dialog" aria-modal="true" aria-label="Editar instancia">
    <form class="contents" onsubmit={save}>
      <header>
        <span class="brand-mark"><Icon name="blocks" size={16} stroke={2.2} /></span>
        <strong>{instance.name}</strong>
        <span class="sep"></span>
        <span class="what">Editar instancia</span>
        <button type="button" class="ghost icon close" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
      </header>

      <div class="split">
        <nav class="nav" aria-label="Secciones de la instancia">
          {#each NAV as n (n.id)}
            <button type="button" class:on={current === n.id} aria-current={current === n.id ? "page" : undefined} onclick={() => (current = n.id)}>
              <Icon name={n.icon} />{n.label}
            </button>
          {/each}
        </nav>

        <div class="panel-body">
          {#if current === "version"}
            <div class="identity">
              <div class="iconwrap">
                <button type="button" class="pick" onclick={openIconMenu} aria-haspopup="menu" aria-expanded={iconMenu} title="Cambiar icono">
                  <InstanceIcon id={instance.id} size={60} radius={5} />
                  <span class="pen"><Icon name="edit" size={12} /></span>
                </button>
                {#if iconMenu}
                  <div class="menu" role="menu">
                    <button type="button" role="menuitem" onclick={() => fileInput?.click()}><Icon name="image" />Elegir imagen…</button>
                    {#if hasOriginal}<button type="button" role="menuitem" onclick={() => applyIcon("original")}><Icon name="history" />{originLabel}</button>{/if}
                    <button type="button" role="menuitem" onclick={() => applyIcon(null)}><Icon name="blocks" />Predeterminado</button>
                  </div>
                {/if}
                <input bind:this={fileInput} type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden onchange={pickImage} />
              </div>
              <div class="fields">
                <label class="field">Nombre <input bind:value={name} required maxlength="70" /></label>
                <label class="field">
                  Grupo
                  <input bind:value={group} list="edit-groups" placeholder="Sin grupo" />
                  <datalist id="edit-groups">
                    {#each groupNames as g (g)}<option value={g}></option>{/each}
                  </datalist>
                </label>
              </div>
            </div>
            <dl class="facts">
              <dt>Minecraft</dt><dd>{instance.version}</dd>
              <dt>Loader</dt><dd>{instLoader(instance).full}</dd>
              <dt>Creada</dt><dd>{date(instance.created_at)}</dd>
              {#if instance.source}
                <dt>Origen</dt><dd>Modpack de {instance.source.platform === "modrinth" ? "Modrinth" : "CurseForge"}</dd>
              {/if}
              <dt>Identificador</dt><dd class="mono">{instance.id}</dd>
            </dl>
            <p class="tiny">Los cambios se aplican en el siguiente arranque.</p>
          {:else if current === "mods" || current === "resourcepacks" || current === "shaderpacks"}
            {@const kind = current}
            {@const list = content[kind]}
            {@const locked = running && kind === "mods"}
            <div class="bar-row">
              <h3>{kind === "mods" ? "Mods" : kind === "resourcepacks" ? "Resource packs" : "Shader packs"}</h3>
              <span class="tiny">{list ? `${list.length} · ${list.filter((i) => i.enabled).length} activados` : ""}</span>
              <span class="grow"></span>
              <button type="button" onclick={() => folder(kind)}><Icon name="folder-open" />Abrir carpeta</button>
              <button type="button" class="primary" onclick={onmanage}><Icon name="box" />Gestionar…</button>
            </div>
            {#if locked}<p class="tiny">Cierra el juego para activar o desactivar mods.</p>{/if}
            {#if !list}
              <p class="empty">Cargando…</p>
            {:else if list.length === 0}
              <p class="empty">Aún no hay {CONTENT[kind].many}. Usa «Gestionar…» para buscarlos en Modrinth o añadirlos.</p>
            {:else}
              <ul class="items">
                {#each list as item (item.file_name)}
                  <li class:off={!item.enabled}>
                    <label>
                      <input type="checkbox" checked={item.enabled} disabled={locked} onchange={() => toggle(kind, item)} />
                      <span class="iname">{item.name}</span>
                      {#if item.version}<span class="tiny">{item.version}</span>{/if}
                    </label>
                  </li>
                {/each}
              </ul>
            {/if}
          {:else if current === "notes"}
            <label class="field grow-col">
              Notas
              <textarea class="notes" bind:value={notes} placeholder="Apuntes sobre esta instancia: qué mods lleva, errores conocidos, coordenadas…"></textarea>
            </label>
          {:else if current === "worlds"}
            <div class="bar-row">
              <h3>Mundos</h3>
              <span class="grow"></span>
              <button type="button" onclick={() => folder("saves")}><Icon name="folder-open" />Abrir carpeta</button>
            </div>
            {#if !worlds}
              <p class="empty">Cargando…</p>
            {:else if worlds.length === 0}
              <p class="empty">Esta instancia aún no tiene mundos.</p>
            {:else}
              <ul class="items">
                {#each worlds as w (w.folder)}
                  <li class="world"><span class="iname">{w.folder}</span><span class="tiny">{bytes(w.size)} · {date(w.modified)}</span></li>
                {/each}
              </ul>
            {/if}
            <p class="tiny">Para copias de seguridad en la nube, usa «Copias» en la barra de herramientas.</p>
          {:else if current === "screenshots"}
            <div class="bar-row">
              <h3>Capturas</h3>
              <span class="grow"></span>
              <button type="button" onclick={() => folder("screenshots")}><Icon name="folder-open" />Abrir carpeta</button>
            </div>
            <p class="empty">Las capturas de pantalla del juego (F2) se guardan en la carpeta de la instancia.</p>
          {:else if current === "settings"}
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
              Argumentos JVM
              <textarea class="mono" rows="3" bind:value={jvmArgs} placeholder="-XX:+UseG1GC"></textarea>
            </label>
          {:else if current === "java"}
            <div class="bar-row"><h3>Java de la instancia</h3></div>
            <InstanceJava bind:value={javaPath} mc={instance.version} />
          {:else if current === "servers"}
            <InstanceServers id={instance.id} {running} />
          {:else if current === "log"}
            <div class="bar-row">
              <h3>Registro del juego</h3>
              <span class="tiny">{running ? "En juego" : "Última sesión de esta ejecución del launcher"}</span>
              <span class="grow"></span>
              <button type="button" onclick={copyLog} disabled={!logLines.length}><Icon name={copied ? "check" : "copy"} />{copied ? "Copiado" : "Copiar"}</button>
              <button type="button" onclick={() => folder("logs")}><Icon name="folder-open" />Carpeta de logs</button>
            </div>
            {#if logLines.length}
              <pre class="log mono">{logLines.join("\n")}</pre>
            {:else}
              <p class="empty">Aún no hay registro. Lanza la instancia para ver aquí la salida del juego.</p>
            {/if}
          {/if}

          {#if error}<p class="message error" role="alert"><Icon name="alert" />{error}</p>{/if}
        </div>
      </div>

      <footer>
        <button type="button" class="ghost danger" class:armed onclick={remove} disabled={running}>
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
  .editor { width: min(860px, 100%); height: min(600px, calc(100vh - 40px)); overflow: hidden; }
  .split { flex: 1; min-height: 0; display: grid; grid-template-columns: 188px minmax(0, 1fr); }
  .nav { display: flex; flex-direction: column; gap: 2px; padding: 10px 8px; overflow-y: auto; background: var(--side); border-right: 1px solid var(--line); }
  .nav button {
    justify-content: flex-start; gap: 9px; min-height: 0; padding: 9px 8px; border: 0; border-radius: 4px;
    background: transparent; color: var(--muted); font-weight: 400; text-align: left;
  }
  .nav button:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .nav button.on, .nav button.on:hover:not(:disabled) { background: var(--selected); color: var(--text); box-shadow: inset 2px 0 var(--focus); font-weight: 550; }
  .nav button.on :global(svg) { color: var(--accent); }
  .panel-body { min-width: 0; min-height: 0; overflow-y: auto; padding: 16px 17px; display: flex; flex-direction: column; gap: 14px; }

  .identity { display: flex; align-items: flex-start; gap: 17px; }
  .iconwrap { position: relative; flex: none; }
  .pick { position: relative; display: grid; place-items: center; width: 78px; height: 78px; min-height: 0; padding: 0; background: var(--side); border: 1px solid var(--line); border-radius: 6px; }
  .pick:hover { border-color: var(--accent); }
  .pen { position: absolute; right: 3px; bottom: 3px; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; background: var(--accent); color: var(--accent-ink); }
  .menu { position: absolute; z-index: 5; top: 84px; left: 0; display: flex; flex-direction: column; min-width: 200px; padding: 4px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); box-shadow: 0 8px 24px #0006; }
  .menu button { justify-content: flex-start; gap: 9px; min-height: 0; padding: 8px 9px; border: 0; background: transparent; font-weight: 400; text-align: left; white-space: nowrap; }
  .menu button:hover { background: var(--control); }
  .fields { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr); gap: 10px 12px; }
  .facts { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 7px 18px; margin: 0; padding: 12px 14px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); font-size: 12px; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; overflow-wrap: anywhere; }

  .bar-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .items { list-style: none; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius); overflow: hidden; }
  .items li { display: flex; align-items: center; gap: 10px; padding: 7px 11px; border-bottom: 1px solid var(--line); background: var(--bg); font-size: 12px; }
  .items li:last-child { border-bottom: 0; }
  .items li:hover { background: var(--surface); }
  .items li.off .iname { color: var(--muted); text-decoration: line-through; }
  .items label { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1; cursor: pointer; }
  .iname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; font-weight: 500; }
  .world { justify-content: space-between; }
  .empty { padding: 30px 12px; }

  .grow-col { flex: 1; min-height: 0; }
  .notes { flex: 1; min-height: 260px; resize: none; line-height: 1.6; }
  .log { flex: 1; min-height: 240px; margin: 0; padding: 10px 12px; overflow: auto; background: var(--side); border: 1px solid var(--line); border-radius: var(--radius); font-size: 11px; line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }

  .mem { display: flex; flex-direction: column; gap: 9px; }
  .memhead { display: flex; align-items: baseline; justify-content: space-between; }
  .val { font-size: 13px; font-weight: 600; color: var(--accent); font-variant-numeric: tabular-nums; }
  .minrow { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); }
  .minrow input { width: 90px; }
  .grow { flex: 1; }
  textarea { line-height: 1.6; }
  .save { min-width: 120px; }
  .message { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }

  @media (max-width: 700px) {
    .split { grid-template-columns: 150px minmax(0, 1fr); }
  }
</style>
