<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { compact } from "$lib/format";
  import { baseName, isPack, onFileDrop, pickPack } from "$lib/files";
  import {
    instancesApi as api,
    modpacksApi as packs,
    isSupported,
    type BlockedFile,
    type Instance,
    type LoaderKind,
    type LoaderVersion,
    type ModpackProgress,
    type PackResult,
    type VersionSummary,
  } from "$lib/api";

  let {
    groupNames,
    oncreated,
    onclose,
  }: { groupNames: string[]; oncreated: (list: Instance[]) => void; onclose: () => void } = $props();

  type Pane = "custom" | "import" | "modrinth" | "curseforge";
  type Hit = { id: string; title: string; author: string; description: string; icon: string | null; downloads: number };
  type PackVersion = { id: string; title: string; meta: string; ok: boolean; install: () => Promise<PackResult> };

  const PANES: { id: Pane; label: string; icon: "grid" | "download" | "package" }[] = [
    { id: "custom", label: "Personalizado", icon: "grid" },
    { id: "import", label: "Importar", icon: "download" },
    { id: "modrinth", label: "Modrinth", icon: "package" },
    { id: "curseforge", label: "CurseForge", icon: "package" },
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
  let name = $state("");
  let group = $state("");
  let busy = $state(false);
  let progress = $state<ModpackProgress | null>(null);
  let error = $state("");
  let blocked = $state<{ instanceId: string; files: BlockedFile[] } | null>(null);
  let cfAvailable = $state(false);

  // --- Personalizado ---
  let versions = $state<VersionSummary[] | null>(null);
  let showRelease = $state(true);
  let showSnapshot = $state(false);
  let showOld = $state(false);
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
        ((v.type === "old_beta" || v.type === "old_alpha") && showOld);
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
              icon: m.logo?.thumbnail_url ?? null, downloads: m.download_count,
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
              id: String(f.id), title: f.display_name,
              meta: f.download_url ? f.game_versions.join(", ") : "No descargable desde el launcher", ok: !!f.download_url,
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
        ? ""
        : (openHit?.title ?? ""),
  );
  const iconSeed = $derived(name || suggested || "nueva");
  const canSubmit = $derived(
    !busy &&
      (pane === "custom"
        ? !!version && (!loader || !!loaderVersion)
        : pane === "import"
          ? !!file
          : !!packVersions?.find((v) => v.id === packVersion && v.ok)),
  );
  const submitLabel = $derived(pane === "custom" ? "Crear instancia" : pane === "import" ? "Importar" : "Instalar");

  async function finishPack(task: () => Promise<PackResult>) {
    const res = await task();
    // El nombre y el grupo del diálogo mandan sobre los del modpack
    const list = await api.update(res.instance.id, { name: name.trim() || res.instance.name, group: group.trim() });
    oncreated(list);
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
        oncreated(await api.create(name.trim() || version, version, loader || null, group.trim() || null, loader ? loaderVersion : null));
        onclose();
      } else if (pane === "import") {
        await finishPack(() => packs.importPath(file!));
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
  <div class="dialog wide" role="dialog" aria-modal="true" aria-labelledby="new-title">
    <header class="top">
      <PixelIcon seed={iconSeed} size={72} radius={2} />
      <div class="fields">
        <h2 id="new-title" class="sr-only">Nueva instancia</h2>
        <label class="row"><span>Nombre</span><input bind:value={name} placeholder={suggested || (pane === "custom" ? "Mi instancia" : "El del modpack")} /></label>
        <label class="row">
          <span>Grupo</span>
          <input bind:value={group} list="new-groups" placeholder="Sin grupo" />
          <datalist id="new-groups">
            {#each groupNames as g (g)}<option value={g}></option>{/each}
          </datalist>
        </label>
      </div>
      <button type="button" class="icon close" aria-label="Cerrar" onclick={onclose} disabled={busy}><Icon name="close" /></button>
    </header>

    <div class="split">
      <nav aria-label="Origen">
        {#each PANES as p (p.id)}
          <button
            type="button"
            class="src"
            class:on={pane === p.id}
            aria-current={pane === p.id ? "page" : undefined}
            onclick={() => switchPane(p.id)}
            disabled={busy || !!blocked || (p.id === "curseforge" && !cfAvailable)}
            title={p.id === "curseforge" && !cfAvailable ? "Esta versión del launcher no tiene clave de CurseForge" : ""}
          >
            {#if p.id === "modrinth" || p.id === "curseforge"}<span class={`dot ${p.id}`}></span>{:else}<Icon name={p.icon} size={17} />{/if}
            {p.label}
          </button>
        {/each}
      </nav>

      <section class="pane">
        {#if blocked}
          <h3>Faltan algunos mods</h3>
          <p class="muted">
            La instancia se ha creado, pero estos mods no se pueden descargar automáticamente (lo decide su autor).
            Descárgalos a mano y ponlos en la carpeta indicada:
          </p>
          <ul class="blocked">
            {#each blocked.files as f (f.file_name)}
              <li>
                <a href={f.url} onclick={(e) => { e.preventDefault(); openUrl(f.url); }}>{f.name}</a>
                <small class="mono">{f.file_name} → {f.folder}/</small>
              </li>
            {/each}
          </ul>
          <div><button type="button" onclick={() => api.openFolder(blocked!.instanceId)}><Icon name="folder" />Abrir carpeta de la instancia</button></div>
        {:else if pane === "custom"}
          <div class="toolbar">
            <label class="search">
              <Icon name="search" />
              <span class="sr-only">Buscar versión</span>
              <input bind:value={versionQuery} placeholder="Buscar versión…" />
            </label>
            <label class="chk"><input type="checkbox" bind:checked={showRelease} />Lanzamientos</label>
            <label class="chk"><input type="checkbox" bind:checked={showSnapshot} />Snapshots</label>
            <label class="chk"><input type="checkbox" bind:checked={showOld} />Betas y alfas</label>
            <button type="button" class="icon" aria-label="Actualizar lista" title="Actualizar" onclick={() => loadVersions(true)} disabled={versions === null}>
              <Icon name={versions === null ? "spinner" : "refresh"} />
            </button>
          </div>

          <div class="table">
            <div class="thead" aria-hidden="true"><span>Versión</span><span>Publicada</span><span>Tipo</span></div>
            <div class="tbody" role="listbox" aria-label="Versiones de Minecraft">
              {#if versions === null}
                <p class="muted pad"><Icon name="spinner" /> Cargando versiones…</p>
              {:else if shownVersions.length === 0}
                <p class="muted pad">Ninguna versión coincide con los filtros.</p>
              {/if}
              {#each shownVersions as v (v.id)}
                <button type="button" role="option" aria-selected={version === v.id} class="tr" class:on={version === v.id} onclick={() => (version = v.id)}>
                  <span class="mono">{v.id}{#if v.id === latestRelease}<span class="latest">última</span>{/if}</span>
                  <span class="mono date">{fmtDate(v.releaseTime)}</span>
                  <span class={`type ${v.type}`}>{TYPE_LABEL[v.type]}</span>
                </button>
              {/each}
            </div>
          </div>

          <div class="loader">
            <div class="lhead">
              <span class="field">Mod loader</span>
              <div class="segmented">
                {#each LOADERS as l (l.id)}
                  <button type="button" class:on={loader === l.id} aria-pressed={loader === l.id} onclick={() => (loader = l.id)}>{l.label}</button>
                {/each}
              </div>
            </div>
            {#if loader}
              <div class="field lver">
                <label for="nv-loader">Versión del loader</label>
                {#if loaderVersions === null}
                  <span class="muted inline"><Icon name="spinner" /> Buscando versiones para {version}…</span>
                {:else if loaderVersions.length === 0}
                  <span class="error inline">No hay versiones de {LOADERS.find((l) => l.id === loader)?.label} para {version}.</span>
                {:else}
                  <select id="nv-loader" class="mono" bind:value={loaderVersion}>
                    {#each loaderVersions as lv, i (lv.version)}
                      <option value={lv.version}>{lv.version}{isStable(lv) ? "" : " · beta"}{i === loaderVersions.findIndex(isStable) ? " · recomendada" : ""}</option>
                    {/each}
                  </select>
                {/if}
              </div>
            {/if}
          </div>
        {:else if pane === "import"}
          <button type="button" class="drop" class:dragging class:has={!!file} onclick={browse}>
            <Icon name={file ? "check" : "package"} size={34} stroke={1.6} />
            {#if file}
              <strong class="mono">{baseName(file)}</strong>
              <span class="muted path">{file}</span>
              <span class="muted">Pulsa para elegir otro</span>
            {:else}
              <strong>Arrastra aquí un archivo o pulsa para elegirlo</strong>
              <span class="muted">.mrpack de Modrinth, .zip de CurseForge o .zip exportado de Prism / MultiMC</span>
            {/if}
          </button>
        {:else}
          <form class="search big" onsubmit={search}>
            <Icon name="search" size={18} />
            <span class="sr-only">Buscar modpacks</span>
            <input bind:value={query} placeholder={`Buscar en ${pane === "modrinth" ? "Modrinth" : "CurseForge"}…`} />
            {#if searching}<Icon name="spinner" />{/if}
          </form>
          <div class="packs">
            <ul class="hits">
              {#each hits as hit (hit.id)}
                <li>
                  <button type="button" class="hit" class:on={openHit?.id === hit.id} onclick={() => chooseHit(hit)}>
                    {#if hit.icon}<img src={hit.icon} alt="" width="40" height="40" />{:else}<PixelIcon seed={hit.id} size={40} radius={2} />{/if}
                    <span class="hinfo">
                      <strong>{hit.title}</strong>
                      <small>{hit.author ? `de ${hit.author} · ` : ""}{compact(hit.downloads)} descargas</small>
                    </span>
                  </button>
                </li>
              {:else}
                {#if !searching}<li class="muted pad">Sin resultados.</li>{/if}
              {/each}
            </ul>
            <div class="pvers">
              {#if !openHit}
                <p class="muted pad">Elige un modpack para ver sus versiones.</p>
              {:else}
                <p class="desc">{openHit.description}</p>
                <span class="label">Versión</span>
                {#if packVersions === null}
                  <p class="muted"><Icon name="spinner" /> Cargando versiones…</p>
                {:else if packVersions.length === 0}
                  <p class="muted">No hay versiones que se puedan instalar.</p>
                {:else}
                  <div class="vlist">
                    {#each packVersions as v (v.id)}
                      <label class="ver" class:on={packVersion === v.id} class:off={!v.ok}>
                        <input type="radio" name="nv-pack" value={v.id} bind:group={packVersion} disabled={!v.ok} />
                        <span><span class="mono">{v.title}</span><small>{v.meta}</small></span>
                      </label>
                    {/each}
                  </div>
                {/if}
              {/if}
            </div>
          </div>
        {/if}
      </section>
    </div>

    <footer>
      <div class="status">
        {#if error}
          <span class="error" title={error}>{error}</span>
        {:else if busy && pane !== "custom"}
          <span class="muted">{progress ? `Descargando ${progress.done}/${progress.total} archivos` : "Preparando…"}</span>
          <span class="bar"><div style:width={progress?.total ? `${(progress.done / progress.total) * 100}%` : "4%"}></div></span>
        {/if}
      </div>
      {#if blocked}
        <button type="button" class="primary" onclick={onclose}>Hecho</button>
      {:else}
        <button type="button" onclick={onclose} disabled={busy}>Cancelar</button>
        <button type="button" class="primary" onclick={() => submit()} disabled={!canSubmit}>{#if busy}<Icon name="spinner" />{/if}{submitLabel}</button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .wide { width: 940px; height: min(680px, 100%); }
  .top { gap: 16px !important; }
  .fields { flex: 1; display: flex; flex-direction: column; gap: 8px; }
  .row { display: grid; grid-template-columns: 64px 1fr; align-items: center; gap: 10px; font-size: 13px; color: var(--muted); }
  .row input { height: 36px; }
  .close { align-self: flex-start; }

  .split { flex: 1; min-height: 0; display: flex; }
  nav { flex: 0 0 190px; display: flex; flex-direction: column; gap: 2px; padding: 12px 10px; border-right: 1px solid var(--line); background: var(--side); }
  .src { justify-content: flex-start; gap: 10px; height: 38px; border: 0; background: transparent; color: var(--muted); font-weight: 500; box-shadow: none; }
  .src:hover:not(:disabled) { background: #1a201d; color: var(--text); border: 0; }
  .src.on, .src.on:hover:not(:disabled) { background: var(--surface-2); color: var(--text); font-weight: 600; }
  .src.on :global(svg) { color: var(--accent); }
  .dot { width: 8px; height: 8px; margin: 0 4px; }
  .dot.modrinth { background: var(--ok); }
  .dot.curseforge { background: #f0a08a; }

  .pane { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 12px; padding: 16px 18px; overflow: hidden; }
  .pane h3 { font-size: 16px; }
  .pane > p { margin: 0; }
  .pad { padding: 12px; margin: 0; }

  .toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .search { flex: 1 1 200px; display: flex; align-items: center; gap: 8px; height: 38px; padding: 0 12px; border-radius: var(--r); background: var(--field); border: 1px solid #2a3430; color: var(--muted); }
  .search:focus-within { border-color: var(--accent); }
  .search input { flex: 1; min-width: 0; height: 100%; border: 0; padding: 0; background: transparent; box-shadow: none; }
  .search.big { flex: none; height: 42px; }
  .chk { display: flex; align-items: center; gap: 6px; font-size: 13px; color: var(--text-2); }

  .table { flex: 1; min-height: 0; display: flex; flex-direction: column; border: 1px solid #232b27; border-radius: var(--r); overflow: hidden; background: var(--field); }
  .thead, .tr { display: grid; grid-template-columns: 1fr 120px 90px; gap: 12px; padding: 0 14px; align-items: center; }
  .thead { height: 32px; flex: none; font-family: var(--font-pixel); font-size: 9px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--faint); border-bottom: 1px solid var(--line); background: var(--side); }
  .tbody { flex: 1; overflow-y: auto; }
  .tr { width: 100%; height: 30px; border: 0; border-radius: 0; background: transparent; text-align: left; font-size: 13px; box-shadow: none; }
  .tr:nth-child(even) { background: rgba(255, 255, 255, 0.015); }
  .tr:active:not(:disabled) { transform: none; }
  .tr:hover:not(:disabled) { background: var(--surface); border: 0; }
  .tr.on, .tr.on:hover:not(:disabled) { background: rgba(242, 166, 75, 0.14); box-shadow: inset 3px 0 0 var(--accent); }
  .latest { margin-left: 8px; font-family: var(--font-pixel); font-size: 9px; text-transform: uppercase; color: var(--accent); }
  .date { color: var(--muted); font-size: 12px; }
  .type { font-size: 12px; color: var(--muted); }
  .type.snapshot { color: var(--info); }
  .type.old_beta, .type.old_alpha { color: #e8c48f; }

  .loader { display: flex; flex-direction: column; gap: 10px; padding-top: 4px; }
  .lhead { display: flex; align-items: center; gap: 14px; }
  .lhead .segmented { flex: 1; }
  .lver { flex-direction: row; align-items: center; gap: 12px; }
  .lver select { flex: 1; max-width: 360px; height: 36px; }
  .inline { font-weight: 400; display: inline-flex; align-items: center; gap: 6px; }

  .drop {
    flex: 1; height: auto; flex-direction: column; gap: 10px; padding: 24px; text-align: center;
    background: transparent; border: 1.5px dashed #33403a; border-radius: var(--r); color: var(--text-2);
  }
  .drop :global(svg) { color: var(--ok); }
  .drop:hover:not(:disabled), .drop.dragging { background: rgba(127, 209, 174, 0.06); border-color: var(--ok); }
  .drop.has { border-style: solid; border-color: rgba(127, 209, 174, 0.5); }
  .drop span { font-size: 13px; }
  .drop .path { font-family: var(--font-mono); font-size: 12px; overflow-wrap: anywhere; }

  .packs { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; }
  .hits { list-style: none; margin: 0; padding: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; }
  .hit { width: 100%; height: auto; justify-content: flex-start; gap: 10px; padding: 8px 10px; text-align: left; background: transparent; border-color: transparent; box-shadow: none; }
  .hit:hover:not(:disabled) { background: var(--surface); border-color: transparent; }
  .hit.on, .hit.on:hover:not(:disabled) { background: var(--surface-2); border-color: var(--accent); }
  .hit img { border-radius: var(--r); flex: none; object-fit: cover; background: var(--surface-2); }
  .hinfo { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .hinfo strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hinfo small { font-size: 12px; }
  .pvers { display: flex; flex-direction: column; gap: 8px; min-height: 0; border-left: 1px solid var(--line); padding-left: 12px; }
  .desc { margin: 0; font-size: 13px; line-height: 1.5; color: var(--text-2); }
  .vlist { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
  .ver { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: var(--r); border: 1px solid transparent; cursor: pointer; }
  .ver > span { display: flex; flex-direction: column; min-width: 0; }
  .ver .mono { font-size: 13px; overflow-wrap: anywhere; }
  .ver small { font-size: 12px; overflow-wrap: anywhere; }
  .ver:hover { background: var(--surface); }
  .ver.on { background: var(--surface-2); border-color: var(--border-strong); }
  .ver.off { opacity: 0.55; cursor: default; }

  .blocked { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 6px; overflow-y: auto; }
  .blocked li { display: flex; flex-direction: column; }

  .status { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; font-size: 13px; }
  .status .error { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .status .bar { flex: 1; max-width: 240px; }
</style>
