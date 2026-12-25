<script lang="ts">
  // Copias de los mundos y la configuración de la instancia en la nube del usuario.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import { tintVars } from "$lib/tint.svelte";
  import Icon from "$lib/Icon.svelte";
  import { ago, bytes, instLoader } from "$lib/format";
  import {
    backupApi as api,
    type BackupProgress,
    type Instance,
    type ProviderKind,
    type ProviderStatus,
    type RemoteBackup,
    type WorldInfo,
  } from "$lib/api";
  import { lib } from "$lib/library.svelte";

  let { instance, onback }: { instance: Instance | undefined; onback: () => void } = $props();

  // Solo Google Drive por ahora; OneDrive o Dropbox serían otra entrada de la lista.
  const KIND: ProviderKind = "google_drive";

  let providers = $state<ProviderStatus[]>([]);
  let backups = $state<RemoteBackup[] | null>(null);
  let worlds = $state<WorldInfo[]>([]);
  let picked = $state<Record<string, boolean>>({});
  let configs = $state(true);
  let connecting = $state(false);
  let loginUrl = $state("");
  let loading = $state(false);
  let busy = $state<"upload" | string | null>(null);
  let progress = $state<BackupProgress | null>(null);
  let armed = $state<string | null>(null);
  let showOthers = $state(false);
  let error = $state("");
  let notice = $state("");
  let loadedFor = "";

  const drive = $derived(providers.find((p) => p.kind === KIND));
  const running = $derived(instance ? !!lib.running[instance.id] : false);
  const key = $derived(instance ? (instance.cloud_id ?? instance.id) : "");
  const mine = $derived((backups ?? []).filter((b) => b.instance_key === key));
  const others = $derived((backups ?? []).filter((b) => b.instance_key !== key));
  const chosen = $derived(worlds.filter((w) => picked[w.folder]).map((w) => w.folder));
  const canUpload = $derived(!!instance && !busy && !running && (chosen.length > 0 || configs));
  const pct = $derived(progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0);

  const STAGES = {
    compressing: "Comprimiendo",
    uploading: "Subiendo",
    downloading: "Descargando",
    extracting: "Descomprimiendo",
  } as const;

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
      // La conexión pudo caducar
      providers = await api.providers().catch(() => providers);
      if (!drive?.connected) backups = null;
    }
  }

  async function refresh() {
    if (!drive?.connected) return;
    loading = true;
    await guard(async () => {
      backups = await api.list(KIND);
    });
    loading = false;
  }

  async function loadWorlds(id: string) {
    worlds = await api.worlds(id).catch(() => []);
    // Por defecto, el mundo jugado más recientemente
    picked = worlds.length ? { [worlds[0].folder]: true } : {};
  }

  $effect(() => {
    const id = instance?.id;
    if (!id || id === loadedFor) return;
    loadedFor = id;
    notice = "";
    error = "";
    armed = null;
    loadWorlds(id);
  });

  async function connect() {
    connecting = true;
    loginUrl = "";
    notice = "";
    await guard(async () => {
      providers = await api.connect(KIND);
      await refresh();
    });
    if (error === "inicio de sesión cancelado") error = "";
    connecting = false;
  }

  async function disconnect() {
    await guard(async () => {
      providers = await api.disconnect(KIND);
      backups = null;
    });
  }

  function stamp() {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}.${p(d.getMinutes())}`;
  }

  async function upload() {
    if (!instance) return;
    const inst = instance;
    busy = "upload";
    progress = null;
    notice = "";
    await guard(async () => {
      const b = await api.create(KIND, inst.id, chosen, configs, stamp());
      backups = [b, ...(backups ?? [])];
      notice = `Copia subida a Google Drive (${bytes(b.size)})`;
    });
    busy = null;
    progress = null;
  }

  // Restaurar y borrar en dos clics, como borrar instancias
  function arm(id: string) {
    armed = id;
    setTimeout(() => {
      if (armed === id) armed = null;
    }, 4000);
  }

  async function restore(b: RemoteBackup) {
    if (!instance) return;
    if (armed !== `r${b.id}`) return arm(`r${b.id}`);
    armed = null;
    const inst = instance;
    busy = b.id;
    progress = null;
    notice = "";
    await guard(async () => {
      const r = await api.restore(KIND, b.id, inst.id);
      const parts = [];
      if (r.worlds.length) parts.push(r.worlds.length === 1 ? `«${r.worlds[0]}»` : `${r.worlds.length} mundos`);
      if (r.configs) parts.push("la configuración");
      notice = `Restaurado ${parts.join(" y ") || "todo"}.`;
      if (r.kept_local.length) {
        notice += ` Tu versión de este PC sigue ahí como ${r.kept_local.map(([, n]) => `«${n}»`).join(", ")}.`;
      }
      await loadWorlds(inst.id);
    });
    busy = null;
    progress = null;
  }

  async function remove(b: RemoteBackup) {
    if (armed !== `d${b.id}`) return arm(`d${b.id}`);
    armed = null;
    busy = b.id;
    await guard(async () => {
      await api.remove(KIND, b.id);
      backups = (backups ?? []).filter((x) => x.id !== b.id);
    });
    busy = null;
  }

  function when(secs: number) {
    return new Date(secs * 1000).toLocaleString("es-ES", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  }

  function contents(b: RemoteBackup) {
    const w = b.worlds.length === 0 ? "" : b.worlds.length <= 2 ? b.worlds.join(", ") : `${b.worlds.length} mundos`;
    return [w, b.configs ? "configuración" : ""].filter(Boolean).join(" + ");
  }

  onMount(() => {
    api.providers().then((p) => {
      providers = p;
      refresh();
    }).catch(() => {});
    const un = [
      listen<BackupProgress>("backup-progress", (e) => {
        if (e.payload.instance_id === instance?.id) progress = e.payload;
      }),
      listen<string>("backup-login-url", (e) => (loginUrl = e.payload)),
    ];
    return () => un.forEach((p) => p.then((f) => f()));
  });
</script>

<div class="content-page">
  <div class="top">
    <button class="ghost" onclick={onback}><Icon name="back" />Biblioteca</button>
    <span class="grow"></span>
    {#if drive?.connected}
      <span class="who"><Icon name="cloud" size={14} />Google Drive{drive.email ? ` · ${drive.email}` : ""}</span>
      <button class="ghost icon" title="Desconectar Google Drive" aria-label="Desconectar Google Drive" onclick={disconnect} disabled={!!busy}><Icon name="logout" /></button>
    {/if}
  </div>

  {#if !instance}
    <p class="empty">Crea una instancia para guardar copias de sus mundos.</p>
  {:else}
    <section class="panel head tinted" style={tintVars(instance.id)} aria-label="Instancia">
      <InstanceIcon id={instance.id} size={72} radius={2} />
      <div class="meta">
        <h2>{instance.name}</h2>
        <span class="secondary">Minecraft {instance.version} · {instLoader(instance).full} · copias de mundos y configuración</span>
      </div>
      {#if running}<span class="state play">En juego</span>{/if}
    </section>

    {#if error}<p class="message error" role="alert"><Icon name="alert" /><span>{error}</span></p>{/if}
    {#if notice}<p class="message ok" role="status"><Icon name="check" /><span>{notice}</span></p>{/if}

    {#if !drive?.available}
      <section class="panel intro">
        <Icon name="cloud" size={22} />
        <div>
          <h3>Google Drive no está configurado en esta versión</h3>
          <p class="secondary">Falta el secreto del cliente de Google al compilar: ponlo en <code>.env.local</code> como <code>MC_LAUNCHER_GOOGLE_CLIENT_SECRET=...</code> y vuelve a lanzar. Más detalles en el README, en «Copias en Google Drive».</p>
        </div>
      </section>
    {:else if !drive.connected}
      <section class="panel intro">
        <Icon name="cloud" size={22} />
        <div class="grow">
          <h3>Guarda tus mundos en tu Google Drive</h3>
          <p class="secondary">
            Las copias van a una carpeta «Ferrite Launcher» de tu Drive. El launcher solo puede ver los archivos que crea él,
            no el resto de tu Drive. La conexión se guarda solo en este PC.
          </p>
          {#if connecting}
            <p class="secondary waiting">
              <Icon name="spinner" size={13} />Termina en el navegador…
              {#if loginUrl}<a href={loginUrl} onclick={(e) => { e.preventDefault(); openUrl(loginUrl); }}>Abrir otra vez</a>{/if}
            </p>
          {/if}
        </div>
        {#if connecting}
          <button onclick={() => api.cancelConnect()}><Icon name="close" />Cancelar</button>
        {:else}
          <button class="primary" onclick={connect}><Icon name="globe" />Conectar Google Drive</button>
        {/if}
      </section>
    {:else}
      <div class="cols">
        <section class="panel card" aria-labelledby="new-title">
          <h3 id="new-title">Nueva copia</h3>
          {#if worlds.length}
            <ul class="worlds">
              {#each worlds as w (w.folder)}
                <li>
                  <label>
                    <input type="checkbox" bind:checked={picked[w.folder]} disabled={!!busy} />
                    <span class="wname">{w.folder}</span>
                    <small class="tiny">{bytes(w.size)} · {ago(w.modified)}</small>
                  </label>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="secondary">Esta instancia aún no tiene mundos.</p>
          {/if}
          <label class="cfg">
            <input type="checkbox" bind:checked={configs} disabled={!!busy} />
            <span>Configuración <small class="tiny">opciones, servidores y config de los mods</small></span>
          </label>
          {#if busy && progress}
            <div class="prog">
              <span class="tiny">{STAGES[progress.stage]}… {pct}%{progress.total ? ` · ${bytes(progress.total)}` : ""}</span>
              <div class="bar"><div style:width={`${pct}%`}></div></div>
            </div>
          {/if}
          <div class="row">
            <span class="tiny">{running ? "Cierra el juego para hacer la copia" : ""}</span>
            <button class="primary" onclick={upload} disabled={!canUpload}>
              <Icon name={busy === "upload" ? "spinner" : "cloud-up"} />Subir a Drive
            </button>
          </div>
        </section>

        <section class="panel card list" aria-labelledby="list-title">
          <div class="row">
            <h3 id="list-title">Copias de esta instancia</h3>
            <button class="ghost icon" title="Actualizar" aria-label="Actualizar lista" onclick={refresh} disabled={loading}>
              <Icon name={loading ? "spinner" : "refresh"} />
            </button>
          </div>
          {#if backups === null}
            <p class="secondary">{loading ? "Cargando…" : "No se ha podido cargar la lista."}</p>
          {:else if !mine.length}
            <p class="secondary">Todavía no hay copias de esta instancia en tu Drive.</p>
          {:else}
            <ul class="items">
              {#each mine as b (b.id)}
                {@render item(b)}
              {/each}
            </ul>
          {/if}

          {#if others.length}
            <button class="ghost more" onclick={() => (showOthers = !showOthers)} aria-expanded={showOthers}>
              <Icon name={showOthers ? "chevron-up" : "chevron-down"} />Copias de otras instancias ({others.length})
            </button>
            {#if showOthers}
              <p class="tiny">Puedes restaurarlas en esta instancia, por ejemplo para pasar un mundo de un modpack a otro.</p>
              <ul class="items">
                {#each others as b (b.id)}
                  {@render item(b, true)}
                {/each}
              </ul>
            {/if}
          {/if}
        </section>
      </div>
    {/if}
  {/if}
</div>

{#snippet item(b: RemoteBackup, foreign = false)}
  <li>
    <span class="info">
      <strong>{foreign ? b.instance_name : when(b.created_at)}</strong>
      <small class="tiny">
        {foreign ? `${when(b.created_at)} · ` : ""}{contents(b)} · {bytes(b.size)} · {b.version}{b.loader ? ` ${b.loader}` : ""}
      </small>
      {#if instance && b.version !== instance.version && armed === `r${b.id}`}
        <small class="warn">Es de Minecraft {b.version} y esta instancia es {instance.version}.</small>
      {/if}
      {#if busy === b.id && progress}
        <div class="bar"><div style:width={`${pct}%`}></div></div>
      {/if}
    </span>
    <button onclick={() => restore(b)} disabled={!!busy || running} class:armed={armed === `r${b.id}`}>
      <Icon name={busy === b.id ? "spinner" : "history"} />{armed === `r${b.id}` ? "¿Restaurar aquí?" : "Restaurar"}
    </button>
    <button class="icon danger" class:armed={armed === `d${b.id}`} title={armed === `d${b.id}` ? "Pulsa otra vez para borrarla de Drive" : "Borrar de Drive"} aria-label={`Borrar copia ${b.name}`} onclick={() => remove(b)} disabled={!!busy}>
      <Icon name={armed === `d${b.id}` ? "check" : "trash"} />
    </button>
  </li>
{/snippet}

<style>
  .content-page { position: relative; height: 100%; display: flex; flex-direction: column; gap: 14px; padding: 10px 20px 20px; min-width: 0; overflow-y: auto; }
  .top { display: flex; align-items: center; gap: 8px; }
  .grow { flex: 1; min-width: 0; }
  .who { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .head { display: flex; align-items: center; gap: 16px; padding: 0 18px 0 0; overflow: hidden; flex: none; }
  .meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .meta h2 { font-size: 34px; line-height: 1.1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .state { font-size: 13px; font-weight: 650; color: var(--muted); }
  .state.play { color: var(--ok); }

  .message { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; overflow-wrap: anywhere; margin: 0; }
  .message :global(svg) { margin-top: 1px; flex: none; }

  .intro { display: flex; align-items: center; gap: 14px; padding: 16px 17px; color: var(--muted); }
  .intro h3 { font-size: 14px; color: var(--text); margin: 0 0 4px; }
  .intro p { margin: 0; max-width: 560px; }
  .waiting { display: flex; align-items: center; gap: 6px; margin-top: 8px !important; }

  .cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr); gap: 14px; align-items: start; }
  .card { padding: 14px 15px; display: flex; flex-direction: column; gap: 11px; }
  .card h3 { font-size: 13px; font-weight: 600; margin: 0; }
  .card p { margin: 0; }
  .row { display: flex; justify-content: space-between; align-items: center; gap: 10px; }

  .worlds { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 3px; max-height: 280px; overflow-y: auto; }
  .worlds label, .cfg { display: flex; align-items: center; gap: 9px; padding: 7px 8px; border-radius: 4px; cursor: pointer; }
  .worlds label:hover, .cfg:hover { background: var(--control); }
  .wname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  .cfg { border-top: 1px solid var(--line); padding-top: 11px; font-size: 12px; }
  .cfg small { margin-left: 4px; }
  .prog { display: flex; flex-direction: column; gap: 6px; }

  .items { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 7px; }
  .items li { display: flex; align-items: center; gap: 8px; padding: 9px 10px; background: var(--side); border: 1px solid var(--line); border-radius: var(--radius); }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .info strong { font-size: 12px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .info small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .info .bar { margin-top: 4px; height: 3px; }
  .warn { color: var(--warn); font-size: 12px; }
  .armed { border-color: var(--focus); color: var(--text); }
  .icon.danger { background: transparent; border-color: transparent; }
  .icon.danger.armed { color: var(--danger); border-color: var(--danger); }
  .more { align-self: flex-start; font-size: 12px; font-weight: 500; color: var(--muted); }

  @media (max-width: 900px) {
    .cols { grid-template-columns: minmax(0, 1fr); }
  }
</style>
