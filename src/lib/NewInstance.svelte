<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import DefaultIcon from "$lib/DefaultIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import IslandPicture from "$lib/Island.svelte";
  import IslandThumb from "$lib/IslandThumb.svelte";
  import { islands, randomIsland, type Island } from "$lib/islands.svelte";
  import { compact } from "$lib/format";
  import { baseName, isPack, onFileDrop, packName, pickFolder, pickPack } from "$lib/files";
  import {
    instancesApi as api,
    modpacksApi as packs,
    prismApi as prism,
    isSupported,
    type BlockedFile,
    type Instance,
    type LoaderKind,
    type LoaderVersion,
    type ModpackProgress,
    type PackResult,
    type PrismInstall,
    type PrismInstance,
    type VersionSummary,
  } from "$lib/api";

  let {
    groupNames,
    oncreated,
    onclose,
  }: { groupNames: string[]; oncreated: (list: Instance[], island: Island | null) => void; onclose: () => void } = $props();

  type Pane = "custom" | "prism" | "import" | "modrinth" | "curseforge";
  type Hit = { id: string; title: string; author: string; description: string; icon: string | null; downloads: number };
  type PackVersion = { id: string; title: string; meta: string; ok: boolean; install: () => Promise<PackResult> };

  // Color de cada origen, como en el prototipo de Colección
  const PANES: { id: Pane; label: string; icon: "box" | "import" | "folder-open" | "circle-dot" | "flame"; color: string; hint: string }[] = [
    { id: "custom", label: "Personalizado", icon: "box", color: "#a9be7f", hint: "Selecciona la versión de Minecraft" },
    { id: "prism", label: "Prism Launcher", icon: "import", color: "#b59cf0", hint: "Copia tus instancias de Prism Launcher con sus mods, mundos y ajustes" },
    { id: "import", label: "Importar", icon: "folder-open", color: "#a8b8d5", hint: "Importa un modpack o una instancia existente" },
    { id: "modrinth", label: "Modrinth", icon: "circle-dot", color: "#6fc99a", hint: "Modpacks publicados en Modrinth" },
    { id: "curseforge", label: "CurseForge", icon: "flame", color: "#e78a59", hint: "Modpacks publicados en CurseForge" },
  ];
  const LOADERS: { id: LoaderKind | ""; label: string }[] = [
    { id: "", label: "Ninguno" },
    { id: "fabric", label: "Fabric" },
    { id: "quilt", label: "Quilt" },
    { id: "forge", label: "Forge" },
    { id: "neoforge", label: "NeoForge" },
  ];
  const TYPE_LABEL: Record<VersionSummary["type"], string> = {
    release: "release",
    snapshot: "snapshot",
    old_beta: "beta",
    old_alpha: "alpha",
  };

  let pane = $state<Pane>("custom");
  /** La isla que tendrá la instancia: la que se ve en el diálogo es la que se queda. */
  let island = $state(randomIsland());
  let name = $state("");
  let group = $state("");
  let busy = $state(false);
  let progress = $state<ModpackProgress | null>(null);
  let error = $state("");
  let blocked = $state<{ instanceId: string; files: BlockedFile[] } | null>(null);
  let cfAvailable = $state(false);
  // Prism solo aparece si está instalado
  let prismInstalls = $state<PrismInstall[]>([]);
  const panes = $derived(PANES.filter((p) => p.id !== "prism" || prismInstalls.length > 0 || pane === "prism"));

  // --- Personalizado ---
  let versions = $state<VersionSummary[] | null>(null);
  let showRelease = $state(true);
  let showSnapshot = $state(false);
  let showBeta = $state(false);
  let showAlpha = $state(false);
  let versionQuery = $state("");
  let version = $state("");
  let loader = $state<LoaderKind | "">("");
  let loaderVersions = $state<LoaderVersion[] | null>(null);
  let loaderVersion = $state("");

  const isStable = (v: LoaderVersion) => v.stable ?? !/beta|alpha|rc|pre/i.test(v.version);
  const latestRelease = $derived(versions?.find((v) => v.type === "release")?.id);
  const shownVersions = $derived(
    (versions ?? []).filter((v) => {
      const typeOk =
        (v.type === "release" && showRelease) ||
        (v.type === "snapshot" && showSnapshot) ||
        (v.type === "old_beta" && showBeta) ||
        (v.type === "old_alpha" && showAlpha);
      return typeOk && v.id.toLowerCase().includes(versionQuery.trim().toLowerCase());
    }),
  );

  async function loadVersions(refresh = false) {
    error = "";
    try {
      versions = null;
      versions = await api.listVersions(true, true, refresh);
      if (!version || !versions.some((v) => v.id === version)) version = versions.find((v) => v.type === "release")?.id ?? "";
    } catch (e) {
      error = String(e);
      versions = [];
    }
  }

  // Versiones del loader para la versión elegida; por defecto la última estable
  $effect(() => {
    const kind = loader;
    const mc = version;
    loaderVersions = null;
    loaderVersion = "";
    if (!kind || !mc) return;
    let stale = false;
    api
      .loaderVersions(kind, mc)
      .then((list) => {
        if (stale) return;
        loaderVersions = list;
        loaderVersion = (list.find(isStable) ?? list[0])?.version ?? "";
      })
      .catch(() => !stale && (loaderVersions = []));
    return () => (stale = true);
  });

  // --- Modrinth / CurseForge ---
  let query = $state("");
  let hits = $state<Hit[]>([]);
  let searching = $state(false);
  let openHit = $state<Hit | null>(null);
  let packVersions = $state<PackVersion[] | null>(null);
  let packVersion = $state("");
  let searchedFor = $state<Pane | null>(null);

  async function search(ev?: SubmitEvent) {
    ev?.preventDefault();
    ev?.stopPropagation();
    const source = pane;
    searching = true;
    error = "";
    openHit = null;
    try {
      const list: Hit[] =
        source === "modrinth"
          ? (await packs.search(query)).map((h) => ({
              id: h.project_id, title: h.title, author: h.author, description: h.description, icon: h.icon_url, downloads: h.downloads,
            }))
          : (await packs.cfSearch(query)).map((m) => ({
              id: String(m.id), title: m.name, author: m.authors[0]?.name ?? "", description: m.summary,
              icon: m.logo?.thumbnailUrl ?? null, downloads: m.downloadCount,
            }));
      if (pane === source) hits = list;
    } catch (e) {
      error = String(e);
    }
    searchedFor = source;
    searching = false;
  }

  async function chooseHit(hit: Hit) {
    openHit = hit;
    packVersions = null;
    packVersion = "";
    const source = pane;
    try {
      const list: PackVersion[] =
        source === "modrinth"
          ? (await packs.versions(hit.id)).filter(isSupported).map((v) => ({
              id: v.id, title: v.version_number, meta: `MC ${v.game_versions.join(", ")} · ${v.loaders.join(", ")}`, ok: true,
              install: () => packs.install(v),
            }))
          : (await packs.cfFiles(Number(hit.id))).map((f) => ({
              id: String(f.id), title: f.displayName,
              meta: f.downloadUrl ? f.gameVersions.join(", ") : "No descargable desde el launcher", ok: !!f.downloadUrl,
              install: () => packs.cfInstall(f),
            }));
      if (openHit?.id !== hit.id) return;
      packVersions = list;
      packVersion = list.find((v) => v.ok)?.id ?? "";
    } catch (e) {
      error = String(e);
      packVersions = [];
    }
  }

  function switchPane(p: Pane) {
    if (p === pane) return;
    pane = p;
    error = "";
    if ((p === "modrinth" || p === "curseforge") && searchedFor !== p) {
      hits = [];
      search();
    }
    if (p === "prism" && prismList === null && !prismPath && prismInstalls[0]) {
      prismPath = prismInstalls[0].instances_dir;
      loadPrism();
    }
  }

  // --- Prism Launcher ---
  let prismPath = $state("");
  let prismList = $state<PrismInstance[] | null>(null);
  let prismLoading = $state(false);
  let prismDetecting = $state(false);
  let prismSelected = $state<string[]>([]);
  let prismCurrent = $state<{ index: number; count: number; name: string } | null>(null);

  const prismChosen = $derived((prismList ?? []).filter((i) => prismSelected.includes(i.path)));
  const allPrismSelected = $derived(!!prismList?.length && prismChosen.length === prismList.length);

  async function detectPrism() {
    prismDetecting = true;
    error = "";
    try {
      prismInstalls = await prism.detect();
      if (prismInstalls[0]) {
        prismPath = prismInstalls[0].instances_dir;
        await loadPrism();
      } else {
        error = "No se ha encontrado Prism Launcher. Escribe a mano la ruta de su carpeta de instancias.";
      }
    } catch (e) {
      error = String(e);
    } finally {
      prismDetecting = false;
    }
  }

  async function loadPrism(ev?: SubmitEvent) {
    ev?.preventDefault();
    ev?.stopPropagation();
    const path = prismPath.trim();
    if (!path) return;
    prismLoading = true;
    error = "";
    try {
      const list = await prism.list(path);
      prismList = list;
      prismSelected = prismSelected.filter((p) => list.some((i) => i.path === p));
      if (!list.length) error = "No hay instancias de Prism en esa carpeta.";
    } catch (e) {
      prismList = [];
      error = String(e);
    } finally {
      prismLoading = false;
    }
  }

  async function browsePrism() {
    try {
      const path = await pickFolder(prismPath.trim() || prismInstalls[0]?.data_dir);
      if (!path) return;
      prismPath = path;
      await loadPrism();
    } catch (e) {
      error = String(e);
    }
  }

  function togglePrismAll() {
    prismSelected = allPrismSelected ? [] : (prismList ?? []).map((i) => i.path);
  }

  const prismMeta = (i: PrismInstance) =>
    [
      `MC ${i.minecraft}`,
      i.loader ? `${i.loader} ${i.loader_version ?? ""}`.trim() : "Vanilla",
      i.mods ? `${i.mods} mods` : "",
      i.group ?? "",
    ]
      .filter(Boolean)
      .join(" · ");

  async function importPrism() {
    const chosen = prismChosen;
    const failed: string[] = [];
    const failedPaths: string[] = [];
    for (const [k, inst] of chosen.entries()) {
      prismCurrent = { index: k + 1, count: chosen.length, name: inst.name };
      progress = null;
      try {
        // El grupo del diálogo manda; si no, el que tenía en Prism
        const created = await prism.importInstance(inst.path, group.trim() || inst.group);
        if (chosen.length === 1 && name.trim()) await api.update(created.id, { name: name.trim() });
      } catch (e) {
        failed.push(`${inst.name}: ${e}`);
        failedPaths.push(inst.path);
      }
    }
    prismCurrent = null;
    oncreated(await api.list(), chosen.length === 1 ? $state.snapshot(island) : null);
    if (failed.length) {
      // Quedan marcadas solo las que fallaron, para reintentar
      prismSelected = failedPaths;
      error = `No se pudieron importar ${failed.length} de ${chosen.length}: ${failed.join(" | ")}`;
    } else onclose();
  }

  // --- Importar ---
  let file = $state<string | null>(null);
  let dragging = $state(false);

  function pickFile(path: string | null) {
    if (!path) return;
    if (!isPack(path)) {
      error = "Solo se pueden importar archivos .mrpack o .zip";
      return;
    }
    error = "";
    file = path;
    pane = "import";
  }

  async function browse() {
    try {
      pickFile(await pickPack());
    } catch (e) {
      error = String(e);
    }
  }

  // --- Común ---
  const suggested = $derived(
    pane === "custom"
      ? version
      : pane === "import"
        ? (file ? packName(file) : "")
        : pane === "prism"
          ? prismChosen.length === 1
            ? prismChosen[0].name
            : ""
          : (openHit?.title ?? ""),
  );
  /** Con una sola instancia de Prism marcada, su icono real en la vista previa. */
  const prismPreviewIcon = $derived(
    pane === "prism" && prismChosen.length === 1 ? (prismChosen[0].icon ?? null) : null,
  );
  const canSubmit = $derived(
    !busy &&
      (pane === "custom"
        ? !!version && (!loader || !!loaderVersion)
        : pane === "import"
          ? !!file
          : pane === "prism"
            ? prismChosen.length > 0
            : !!packVersions?.find((v) => v.id === packVersion && v.ok)),
  );
  const submitLabel = $derived(
    pane === "custom"
      ? "Crear instancia"
      : pane === "import"
        ? "Importar"
        : pane === "prism"
          ? prismChosen.length > 1
            ? `Importar ${prismChosen.length}`
            : "Importar"
          : "Instalar",
  );

  async function finishPack(task: () => Promise<PackResult>, fallbackName?: string) {
    const res = await task();
    // El nombre y el grupo del diálogo mandan sobre los del modpack
    const finalName = name.trim() || fallbackName || res.instance.name;
    const list = await api.update(res.instance.id, { name: finalName, group: group.trim() });
    oncreated(list, $state.snapshot(island));
    if (res.blocked.length) blocked = { instanceId: res.instance.id, files: res.blocked };
    else onclose();
  }

  async function submit(ev?: SubmitEvent) {
    ev?.preventDefault();
    if (!canSubmit) return;
    busy = true;
    error = "";
    progress = null;
    try {
      if (pane === "custom") {
        oncreated(await api.create(name.trim() || version, version, loader || null, group.trim() || null, loader ? loaderVersion : null), $state.snapshot(island));
        onclose();
      } else if (pane === "import") {
        // Al importar, el nombre sale del archivo (el que se ve en el campo)
        await finishPack(() => packs.importPath(file!), packName(file!));
      } else if (pane === "prism") {
        await importPrism();
      } else {
        await finishPack(packVersions!.find((v) => v.id === packVersion)!.install);
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }

  onMount(() => {
    loadVersions();
    packs.cfAvailable().then((v) => (cfAvailable = v)).catch(() => {});
    prism.detect().then((v) => (prismInstalls = v)).catch(() => {});
    const un = listen<ModpackProgress>("modpack-progress", (e) => (progress = e.payload));
    const stopDrop = onFileDrop({
      hover: (on) => (dragging = on && !busy && !blocked),
      drop: (path) => !busy && !blocked && pickFile(path),
    });
    return () => {
      un.then((f) => f());
      stopDrop();
    };
  });

  const fmtDate = (iso: string) =>
    iso ? new Date(iso).toLocaleDateString("es-ES", { day: "numeric", month: "numeric", year: "2-digit" }) : "";
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog wide" role="dialog" aria-modal="true" aria-label="Nueva instancia">
    <header>
      <strong>Nueva instancia</strong>
      <button type="button" class="ghost icon close" aria-label="Cerrar" onclick={onclose} disabled={busy}><Icon name="close" /></button>
    </header>

    <div class="identity">
      <span class="pick">
        {#if prismPreviewIcon}
          <img src={prismPreviewIcon} alt="" />
        {:else}
          <IslandPicture {island} width={150} height={120} />
          <button type="button" class="icon reroll" aria-label="Otra isla" title="Otra isla" onclick={() => (island = randomIsland(island.biome))}><Icon name="refresh" size={15} /></button>
        {/if}
      </span>
      <div class="fields">
        <label class="field">Nombre<input bind:value={name} maxlength="70" placeholder={suggested || (pane === "custom" ? "Mi instancia" : pane === "prism" ? "El de Prism" : "El del modpack")} /></label>
        <label class="field">
          Grupo
          <input bind:value={group} list="new-groups" placeholder="Sin grupo" />
          <datalist id="new-groups">
            {#each groupNames as g (g)}<option value={g}></option>{/each}
          </datalist>
        </label>
      </div>
    </div>

    <div class="content">
      <nav class="sources" aria-label="Origen de la instancia">
        <div class="source-heading">Crear</div>
        {#each panes as p, i (p.id)}
          {#if i === 1}<div class="source-heading">Importar desde</div>{/if}
          <button
            type="button"
            class="source"
            class:on={pane === p.id}
            aria-pressed={pane === p.id}
            onclick={() => switchPane(p.id)}
            disabled={busy || !!blocked || (p.id === "curseforge" && !cfAvailable)}
            title={p.id === "curseforge" && !cfAvailable ? "Falta la clave de CurseForge: añádela en Ajustes" : ""}
          >
            <span class="source-icon" style:--source-color={p.color}><Icon name={p.icon} size={14} /></span>
            <span class="source-name">{p.label}</span>
          </button>
        {/each}
      </nav>

      <section class="pane">
        {#if blocked}
          <div class="heading"><h2>Faltan algunos mods</h2>
            <p class="secondary">
              La instancia se ha creado, pero estos mods no se pueden descargar automáticamente (lo decide su autor).
              Descárgalos a mano y ponlos en la carpeta indicada:
            </p>
          </div>
          <ul class="blocked">
            {#each blocked.files as f (f.file_name)}
              <li>
                <span class="bname">
                <a href={f.download_url} title="Abre CurseForge y empieza la descarga" onclick={(e) => { e.preventDefault(); openUrl(f.download_url); }}><Icon name="download" size={13} />{f.name}</a>
                <a class="bpage" href={f.url} onclick={(e) => { e.preventDefault(); openUrl(f.url); }}>ver página</a>
              </span>
                <small class="mono">{f.file_name} → {f.folder}/</small>
              </li>
            {/each}
          </ul>
          <div><button type="button" onclick={() => api.openFolder(blocked!.instanceId)}><Icon name="folder-open" />Abrir carpeta de la instancia</button></div>
        {:else}
          <div class="heading">
            <h2>{PANES.find((p) => p.id === pane)?.label}</h2>
            <p class="secondary">{PANES.find((p) => p.id === pane)?.hint}</p>
          </div>

          {#if pane === "custom"}
            <div class="version-area">
              <div class="version-list">
                <div class="version-table">
                  <div class="version-header" aria-hidden="true"><span>Versión</span><span>Fecha</span><span>Tipo</span></div>
                  <div class="tbody" role="listbox" aria-label="Versiones de Minecraft">
                    {#if versions === null}
                      <p class="empty"><Icon name="spinner" /> Cargando versiones…</p>
                    {:else if shownVersions.length === 0}
                      <p class="empty">No hay versiones que coincidan.</p>
                    {/if}
                    {#each shownVersions as v (v.id)}
                      <button type="button" role="option" aria-selected={version === v.id} class="version-row" class:on={version === v.id} onclick={() => (version = v.id)}>
                        <span class="version-name">{#if v.id === latestRelease}<span class="star" title="Última versión"><Icon name="star" size={13} /></span>{/if}<span>{v.id}</span></span>
                        <span class="col">{fmtDate(v.releaseTime) || "—"}</span>
                        <span class="col">{TYPE_LABEL[v.type]}</span>
                      </button>
                    {/each}
                  </div>
                </div>
                <div class="table-foot"><span>{shownVersions.length} versiones</span></div>
                <label class="search">
                  <Icon name="search" />
                  <span class="sr-only">Buscar versión</span>
                  <input bind:value={versionQuery} placeholder="Buscar versión…" />
                </label>
              </div>
              <aside class="filters">
                <h3>Filtrar versiones</h3>
                <div class="filter-list">
                  <label class="check"><input type="checkbox" bind:checked={showRelease} />Lanzamientos</label>
                  <label class="check"><input type="checkbox" bind:checked={showSnapshot} />Snapshots</label>
                  <label class="check"><input type="checkbox" bind:checked={showBeta} />Betas</label>
                  <label class="check"><input type="checkbox" bind:checked={showAlpha} />Alfas</label>
                </div>
                <button type="button" onclick={() => loadVersions(true)} disabled={versions === null}>
                  <Icon name={versions === null ? "spinner" : "refresh"} />Actualizar
                </button>
              </aside>
            </div>

            <div class="loader-box">
              <div class="loader-heading"><h3>Cargador de mods</h3><span class="tiny">Opcional</span></div>
              <div class="loaders" role="radiogroup" aria-label="Cargador de mods">
                {#each LOADERS as l (l.id)}
                  <label class="radio" class:on={loader === l.id}><input type="radio" name="nv-loader-kind" value={l.id} bind:group={loader} />{l.label}</label>
                {/each}
              </div>
              {#if loader}
                <div class="loader-version">
                  <label for="nv-loader">Versión</label>
                  {#if loaderVersions === null}
                    <span class="secondary"><Icon name="spinner" /> Buscando versiones para {version}…</span>
                  {:else if loaderVersions.length === 0}
                    <span class="error">No hay versiones de {LOADERS.find((l) => l.id === loader)?.label} para {version}.</span>
                  {:else}
                    <select id="nv-loader" bind:value={loaderVersion}>
                      {#each loaderVersions as lv, i (lv.version)}
                        <option value={lv.version}>{lv.version}{isStable(lv) ? "" : " · beta"}{i === loaderVersions.findIndex(isStable) ? " · recomendada" : ""}</option>
                      {/each}
                    </select>
                  {/if}
                </div>
              {/if}
            </div>
          {:else if pane === "prism"}
            <form class="prism-path" onsubmit={loadPrism}>
              <label class="search">
                <Icon name="folder" />
                <span class="sr-only">Carpeta de instancias de Prism</span>
                <input bind:value={prismPath} placeholder="Ruta de la carpeta de instancias de Prism" spellcheck="false" />
                {#if prismLoading}<Icon name="spinner" />{/if}
              </label>
              <button type="button" onclick={detectPrism} disabled={prismDetecting} title="Buscar Prism Launcher en el sistema">
                <Icon name={prismDetecting ? "spinner" : "search"} />Detectar
              </button>
              <button type="button" onclick={browsePrism} title="Elegir la carpeta a mano"><Icon name="folder-open" />Examinar…</button>
              <button type="submit" disabled={!prismPath.trim() || prismLoading} title="Volver a leer la carpeta"><Icon name="refresh" /></button>
            </form>
            {#if prismInstalls.length > 1}
              <div class="installs" role="group" aria-label="Instalaciones de Prism encontradas">
                {#each prismInstalls as ins (ins.instances_dir)}
                  <button
                    type="button"
                    class="install"
                    class:on={prismPath === ins.instances_dir}
                    title={ins.instances_dir}
                    onclick={() => { prismPath = ins.instances_dir; loadPrism(); }}
                  >{ins.portable ? "Portable" : "Instalado"} · <span class="mono">{ins.data_dir}</span></button>
                {/each}
              </div>
            {/if}
            <div class="prism-table">
              <div class="prism-head">
                <label class="check"><input type="checkbox" checked={allPrismSelected} onchange={togglePrismAll} disabled={!prismList?.length} />Seleccionar todas</label>
                <span class="tiny">{prismList ? `${prismChosen.length} de ${prismList.length} seleccionadas` : ""}</span>
              </div>
              <div class="tbody">
                {#if prismList === null}
                  <p class="empty">{prismLoading ? "Leyendo instancias…" : "Pulsa Detectar o escribe la ruta de las instancias de Prism."}</p>
                {:else if prismList.length === 0}
                  <p class="empty">No hay instancias en esta carpeta.</p>
                {/if}
                {#each prismList ?? [] as inst (inst.path)}
                  <label class="prism-row" class:on={prismSelected.includes(inst.path)}>
                    <input type="checkbox" value={inst.path} bind:group={prismSelected} />
                    {#if inst.icon}
                      <img class="prism-icon" src={inst.icon} alt="" width="40" height="40" />
                    {:else}
                      <IslandThumb island={islands.of(inst.name)} size={40} radius={10} />
                    {/if}
                    <span class="desc">
                      <strong>{inst.name}</strong>
                      <span class="tiny">{prismMeta(inst)}</span>
                    </span>
                    {#if inst.custom}<span class="badge" title="Lleva componentes propios de Prism; se lanzará con su perfil">Perfil propio</span>{/if}
                  </label>
                {/each}
              </div>
            </div>
            <p class="tiny">Se copian a este launcher con sus mods, mundos y ajustes. Las instancias de Prism no se modifican.</p>
          {:else if pane === "import"}
            <button type="button" class="drop" class:dragging class:has={!!file} onclick={browse}>
              <Icon name={file ? "check-circle" : "folder-open"} size={26} />
              {#if file}
                <strong>{baseName(file)}</strong>
                <span class="secondary path">{file}</span>
                <span class="tiny">Pulsa para elegir otro</span>
              {:else}
                <strong>Arrastra aquí un archivo o pulsa para elegirlo</strong>
                <span class="secondary">.mrpack de Modrinth, .zip de CurseForge o .zip exportado de Prism / MultiMC</span>
              {/if}
            </button>
          {:else}
            <form class="search" onsubmit={search}>
              <Icon name="search" />
              <span class="sr-only">Buscar modpacks</span>
              <input bind:value={query} placeholder="Buscar modpack…" />
              {#if searching}<Icon name="spinner" />{/if}
            </form>
            <div class="packs">
              <ul class="catalog">
                {#each hits as hit (hit.id)}
                  <li>
                    <button type="button" class="catalog-row" class:on={openHit?.id === hit.id} aria-pressed={openHit?.id === hit.id} onclick={() => chooseHit(hit)}>
                      <span class="thumb cat">{#if hit.icon}<img src={hit.icon} alt="" />{:else}<DefaultIcon seed={hit.id} size={48} radius={10} />{/if}</span>
                      <span class="desc">
                        <strong>{hit.title}</strong>
                        <span class="tiny">{hit.author ? `${hit.author} · ` : ""}{compact(hit.downloads)} descargas</span>
                      </span>
                      {#if openHit?.id === hit.id}<span class="selected-icon"><Icon name="check-circle" /></span>{/if}
                    </button>
                  </li>
                {:else}
                  {#if !searching}<li class="empty">No hay modpacks que coincidan.</li>{/if}
                {/each}
              </ul>
              <div class="pvers">
                {#if !openHit}
                  <p class="empty">Elige un modpack para ver sus versiones.</p>
                {:else}
                  <p class="secondary">{openHit.description}</p>
                  <h3>Versión</h3>
                  {#if packVersions === null}
                    <p class="secondary"><Icon name="spinner" /> Cargando versiones…</p>
                  {:else if packVersions.length === 0}
                    <p class="secondary">No hay versiones que se puedan instalar.</p>
                  {:else}
                    <div class="vlist">
                      {#each packVersions as v (v.id)}
                        <label class="radio ver" class:on={packVersion === v.id} class:off={!v.ok}>
                          <input type="radio" name="nv-pack" value={v.id} bind:group={packVersion} disabled={!v.ok} />
                          <span><span>{v.title}</span><small class="tiny">{v.meta}</small></span>
                        </label>
                      {/each}
                    </div>
                  {/if}
                {/if}
              </div>
            </div>
          {/if}
        {/if}
      </section>
    </div>

    <footer>
      <div class="status">
        {#if error}
          <span class="message error" title={error}><Icon name="alert" />{error}</span>
        {:else if busy && pane === "prism" && prismCurrent}
          <span class="secondary">
            Importando {prismCurrent.name}{prismCurrent.count > 1 ? ` (${prismCurrent.index}/${prismCurrent.count})` : ""}{progress?.total ? ` · ${progress.done}/${progress.total} archivos` : "…"}
          </span>
          <span class="bar"><div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "4%"}></div></span>
        {:else if busy && pane !== "custom"}
          <span class="secondary">{progress ? `Descargando ${progress.done}/${progress.total} archivos` : "Preparando…"}</span>
          <span class="bar"><div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "4%"}></div></span>
        {/if}
      </div>
      {#if blocked}
        <button type="button" class="primary act" onclick={onclose}><Icon name="check" />Hecho</button>
      {:else}
        <button type="button" onclick={onclose} disabled={busy}><Icon name="close" />Cancelar</button>
        <button type="button" class="primary act" onclick={() => submit()} disabled={!canSubmit}>{#if busy}<Icon name="spinner" />{:else}<Icon name="check" />{/if}{submitLabel}</button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .wide { width: min(980px, 100%); height: min(760px, 100%); }

  .identity { display: flex; align-items: center; gap: 18px; padding: 2px 22px 18px; flex: none; }
  .pick { position: relative; width: 150px; height: 108px; flex: none; overflow: hidden; border-radius: 16px; }
  .pick img { width: 100%; height: 100%; object-fit: cover; }
  .reroll, .reroll:hover:not(:disabled) { position: absolute; right: 7px; bottom: 7px; min-width: 30px; min-height: 30px; padding: 6px; border-radius: 9px; background: #0d1220a6; color: #fff; }
  .fields { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr); gap: 10px 12px; }

  .content { flex: 1; min-height: 0; display: grid; grid-template-columns: 194px minmax(0, 1fr); }
  .sources { display: flex; flex-direction: column; gap: 3px; padding: 0 10px 12px 16px; min-width: 0; overflow-y: auto; }
  .source-heading { color: var(--muted); font-size: 12px; padding: 8px 10px 4px; }
  .source { justify-content: flex-start; gap: 10px; width: 100%; min-height: 0; padding: 8px 9px; border: 0; background: transparent; color: var(--muted); font-weight: 400; text-align: left; }
  .source:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .source.on, .source.on:hover:not(:disabled) { background: var(--control); color: var(--text); font-weight: 500; }
  .source-icon {
    display: grid; place-items: center; width: 26px; height: 26px; flex: none; border-radius: 8px;
    color: var(--source-color); background: color-mix(in srgb, var(--source-color) 13%, transparent);
  }
  .source-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }

  .pane { min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 13px; padding: 4px 22px 18px 12px; overflow-y: auto; }
  .heading { display: flex; flex-direction: column; gap: 4px; }

  .version-area { flex: 1 0 230px; height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 155px; gap: 12px; align-items: start; }
  .version-list { min-height: 0; height: 100%; display: flex; flex-direction: column; gap: 7px; min-width: 0; }
  .version-table { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--surface); border-radius: 14px; overflow: hidden; }
  .tbody { flex: 1; overflow-y: auto; }
  .version-header, .version-row {
    display: grid; grid-template-columns: minmax(78px, 1.1fr) minmax(70px, 0.8fr) minmax(55px, 0.65fr);
    align-items: center; gap: 7px; width: 100%; padding: 8px 14px; white-space: nowrap; text-align: left;
  }
  .version-header { font-size: 12px; color: var(--faint); }
  .version-row { min-height: 34px; background: transparent; border: 0; border-radius: 0; font-weight: 400; }
  .version-row:hover:not(:disabled) { background: var(--control); }
  .version-row.on, .version-row.on:hover:not(:disabled) { background: var(--selected); }
  .version-name { display: flex; align-items: center; gap: 6px; min-width: 0; font-weight: 500; overflow: hidden; }
  .star { display: grid; color: var(--accent); }
  .star :global(svg) { fill: currentColor; }
  .col { color: var(--muted); font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
  .version-row.on .col { color: var(--text); }
  .table-foot { color: var(--muted); font-size: 12px; }
  .pane .search { background: var(--surface); flex: none; }

  .filters { display: flex; flex-direction: column; gap: 12px; padding: 14px; background: var(--surface); border-radius: 14px; min-width: 0; }
  .filter-list { display: flex; flex-direction: column; gap: 10px; }
  .check { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: 13px; line-height: 1.3; }
  .check:has(input:checked) { color: var(--text); }

  .loader-box { flex: none; display: flex; flex-direction: column; gap: 9px; }
  .loader-heading { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .loaders { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 5px; }
  .radio {
    display: flex; align-items: center; gap: 7px; min-width: 0; padding: 10px 11px; line-height: 1.2; cursor: pointer;
    background: var(--surface); border: 1px solid transparent; border-radius: var(--radius); color: var(--muted);
  }
  .radio.on { background: var(--selected); border-color: var(--focus); color: var(--text); }
  .loader-version { display: flex; align-items: center; gap: 10px; color: var(--muted); }
  .loader-version select { max-width: 240px; }

  .drop {
    flex: 1; flex-direction: column; gap: 10px; padding: 24px; text-align: center; white-space: normal; font-weight: 400;
    background: var(--surface); border: 2px dashed var(--control-hover); border-radius: 16px; color: var(--text);
  }
  .drop :global(svg) { color: var(--accent); }
  .drop:hover:not(:disabled), .drop.dragging { background: var(--selected); border-color: var(--focus); }
  .drop.has { border-style: solid; border-color: var(--focus); }
  .path { font-family: var(--font-mono); overflow-wrap: anywhere; }

  .packs { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; }
  .catalog { list-style: none; margin: 0; padding: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 7px; }
  .catalog-row {
    justify-content: flex-start; gap: 11px; width: 100%; padding: 8px; text-align: left; white-space: normal; font-weight: 400;
    background: var(--surface);
  }
  .catalog-row.on, .catalog-row.on:hover:not(:disabled) { background: var(--selected); border-color: var(--focus); }
  .thumb.cat { width: 48px; height: 48px; }
  .desc { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .desc strong { font-size: 14px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .selected-icon { color: var(--accent); display: grid; }
  .pvers { min-height: 0; display: flex; flex-direction: column; gap: 9px; padding-left: 6px; }
  .vlist { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 5px; }
  .ver > span { display: flex; flex-direction: column; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
  .ver.off { opacity: 0.5; cursor: default; }

  .prism-path { display: flex; gap: 6px; flex: none; }
  .prism-path .search { flex: 1; min-width: 0; }
  .installs { display: flex; flex-wrap: wrap; gap: 5px; flex: none; }
  .install { min-height: 0; padding: 6px 10px; font-size: 12px; font-weight: 400; color: var(--muted); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .install.on { background: var(--selected); border-color: var(--focus); color: var(--text); }
  .prism-table { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--surface); border-radius: 14px; overflow: hidden; }
  .prism-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 11px 14px; border-bottom: 1px solid var(--line); }
  .prism-row { display: flex; align-items: center; gap: 12px; padding: 8px 14px; cursor: pointer; }
  .prism-row:hover { background: var(--control); }
  .prism-row.on { background: var(--selected); }
  .prism-icon { border-radius: 10px; object-fit: cover; flex: none; image-rendering: auto; }
  .prism-row .desc strong { font-size: 13px; }

  .blocked { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 6px; overflow-y: auto; }
  .blocked li { display: flex; flex-direction: column; }

  footer { flex: none; }
  .status { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; }
  .status .bar { flex: 1; max-width: 240px; }
  .message { display: flex; align-items: center; gap: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .act { min-width: 120px; }

  /* Ventana baja: la cabecera cede sitio a la lista */
  @media (max-height: 720px) {
    .identity { padding-bottom: 12px; }
    .pick { width: 96px; height: 68px; border-radius: 12px; }
    .heading { display: none; }
  }
  @media (max-width: 850px) {
    .content { grid-template-columns: 145px minmax(0, 1fr); }
    .version-area { grid-template-columns: minmax(0, 1fr) 132px; }
    .loaders { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  }
  .bname { display: flex; align-items: baseline; gap: 10px; }
  .bname a:first-child { display: inline-flex; align-items: center; gap: 5px; }
  .bpage { font-size: 12px; color: var(--muted); }
</style>
