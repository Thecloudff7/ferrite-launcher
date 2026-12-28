<script lang="ts">
  // Cuenta del launcher: guarda la lista de instancias en la nube para reinstalarlas en otro PC.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import { coalesce } from "$lib/coalesce";
  import { cloudApi, instancesApi, loaderLabel, type BlockedFile, type CloudItem, type CloudStatus, type ModpackProgress } from "$lib/api";
  import { lib } from "$lib/library.svelte";

  let status = $state<CloudStatus>({ available: false, email: null });
  let items = $state<CloudItem[]>([]);
  let mode = $state<"in" | "up" | "reset">("in");
  /** Recuperación: ya se envió el correo y falta meter el código. */
  let codeSent = $state(false);
  let code = $state("");
  let changing = $state(false);
  let email = $state("");
  let password = $state("");
  let busy = $state(false);
  let syncing = $state(false);
  let lastSync = $state<Date | null>(null);
  let restoring = $state<string | null>(null);
  let progress = $state<ModpackProgress | null>(null);
  let error = $state("");
  let notice = $state("");
  let blocked = $state<{ instanceId: string; files: BlockedFile[] } | null>(null);

  const remoteOnly = $derived(items.filter((i) => !i.local));
  const synced = $derived(items.filter((i) => i.local));
  const emailValid = $derived(/^\S+@\S+\.\S+$/.test(email.trim()));
  const isLink = $derived(code.includes("#") && code.includes("refresh_token="));
  const formValid = $derived(
    mode === "reset"
      ? codeSent
        ? (isLink || (emailValid && /^\d{6,10}$/.test(code.replace(/\s/g, "")))) && password.length >= 6
        : emailValid
      : emailValid && password.length >= 6,
  );

  async function guard(task: () => Promise<void>) {
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
      // La sesión pudo caducar: refresca el estado
      status = await cloudApi.status();
    }
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    busy = true;
    notice = "";
    await guard(async () => {
      if (mode === "reset") {
        if (!codeSent) {
          await cloudApi.recover(email.trim());
          codeSent = true;
          notice = "Te hemos enviado un correo. Mete aquí el código, o pega el enlace entero si solo te llega un enlace.";
          return;
        }
        status = await cloudApi.resetPassword(email.trim(), code.trim(), password);
        notice = "Contraseña cambiada";
        code = "";
        codeSent = false;
        mode = "in";
      } else if (mode === "up") {
        const r = await cloudApi.signUp(email.trim(), password);
        status = r.status;
        if (r.confirm_email) {
          notice = "Te hemos enviado un correo. Pulsa el enlace y vuelve aquí para entrar.";
          mode = "in";
          return;
        }
      } else {
        status = await cloudApi.signIn(email.trim(), password);
      }
      password = "";
      await sync();
    });
    busy = false;
  }

  function setMode(m: typeof mode) {
    mode = m;
    codeSent = false;
    code = "";
    notice = "";
    error = "";
  }

  async function changePassword(ev: SubmitEvent) {
    ev.preventDefault();
    busy = true;
    notice = "";
    await guard(async () => {
      await cloudApi.setPassword(password);
      password = "";
      changing = false;
      notice = "Contraseña cambiada";
    });
    busy = false;
  }

  async function signOut() {
    await guard(async () => {
      status = await cloudApi.signOut();
      items = [];
      lastSync = null;
    });
  }

  // Lo que se cambie durante una sincronización se sube en otra al terminar
  const sync = coalesce(async () => {
    if (!status.email) return;
    syncing = true;
    await guard(async () => {
      items = await cloudApi.sync();
      lastSync = new Date();
    });
    syncing = false;
  });

  async function restore(item: CloudItem) {
    restoring = item.key;
    progress = null;
    notice = "";
    blocked = null;
    await guard(async () => {
      const res = await cloudApi.restore(item.key);
      lib.adopt(await instancesApi.list());
      if (res.blocked.length) blocked = { instanceId: res.instance.id, files: res.blocked };
      notice = `«${item.name}» instalada en este PC`;
      items = await cloudApi.list();
    });
    restoring = null;
    progress = null;
  }

  async function forget(item: CloudItem) {
    await guard(async () => {
      items = await cloudApi.forget(item.key);
    });
  }

  function origin(i: CloudItem) {
    if (i.source?.platform === "modrinth") return "Modrinth";
    if (i.source?.platform === "curseforge") return "CurseForge";
    if (i.custom_loader) return `Prism · ${i.custom_loader}`;
    return loaderLabel(i.loader);
  }

  // Sube los cambios solo cuando cambia algo que se guarda en la nube.
  const fingerprint = $derived(
    JSON.stringify(lib.instances.map((i) => [i.id, i.name, i.group, i.version, i.loader, i.source, i.favorite, i.settings.min_memory_mb, i.settings.max_memory_mb, i.settings.extra_jvm_args])),
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    fingerprint;
    if (!status.email) return;
    clearTimeout(timer);
    timer = setTimeout(sync, 1500);
    return () => clearTimeout(timer);
  });

  onMount(() => {
    cloudApi.status().then((s) => (status = s)).catch(() => {});
    const un = listen<ModpackProgress>("modpack-progress", (e) => {
      if (restoring) progress = e.payload;
    });
    return () => un.then((f) => f());
  });
</script>

<section class="panel cloud" aria-labelledby="cloud-title">
  <div class="ch">
    <Icon name="cloud" size={22} />
    <h2 id="cloud-title">Cuenta del launcher</h2>
    {#if status.email}
      <span class="grow"></span>
      <span class="who mono">{status.email}</span>
      <button class="icon" title="Cambiar contraseña" aria-label="Cambiar contraseña" aria-expanded={changing} onclick={() => { changing = !changing; password = ""; }}><Icon name="key" /></button>
      <button class="icon" title="Cerrar sesión" aria-label="Cerrar sesión" onclick={signOut}><Icon name="logout" /></button>
    {/if}
  </div>

  {#if !status.available}
    <p class="muted">Esta versión del launcher no tiene la nube configurada.</p>
  {:else if !status.email}
    <p class="muted">
      Guarda la lista de tus instancias y modpacks para reinstalarlas en otro PC. Solo se guardan nombres, versiones
      y de qué modpack salen: ni mods ni tu cuenta de Microsoft. Los mundos se guardan aparte, en «Copias», con tu Google Drive.
    </p>
    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={mode === "in"} class:on={mode === "in"} onclick={() => setMode("in")}>Entrar</button>
      <button role="tab" aria-selected={mode === "up"} class:on={mode === "up"} onclick={() => setMode("up")}>Crear cuenta</button>
    </div>
    <form onsubmit={submit}>
      {#if mode === "reset"}
        <p class="muted small">Restablecer la contraseña</p>
      {/if}
      <label class="field">Correo<input type="email" autocomplete="email" bind:value={email} placeholder="tu@correo.com" disabled={mode === "reset" && codeSent} /></label>
      {#if mode === "reset" && codeSent}
        <label class="field">
          Código del correo
          <input bind:value={code} autocomplete="one-time-code" placeholder="123456 o el enlace entero" />
        </label>
      {/if}
      {#if mode !== "reset" || codeSent}
        <label class="field">
          {mode === "reset" ? "Contraseña nueva" : "Contraseña"}
          <input type="password" autocomplete={mode === "in" ? "current-password" : "new-password"} bind:value={password} />
        </label>
      {/if}
      <div class="row">
        {#if mode === "in"}
          <button type="button" class="link" onclick={() => setMode("reset")}>¿Olvidaste la contraseña?</button>
        {:else if mode === "reset"}
          <button type="button" class="link" onclick={() => setMode("in")}>Volver</button>
        {:else}
          <span class="muted small">Mínimo 6 caracteres</span>
        {/if}
        <button class="primary" type="submit" disabled={!formValid || busy}>
          {#if busy}<Icon name="spinner" />{/if}{mode === "up" ? "Crear cuenta" : mode === "in" ? "Entrar" : codeSent ? "Cambiar contraseña" : "Enviar correo"}
        </button>
      </div>
    </form>
  {:else}
    {#if changing}
      <form onsubmit={changePassword}>
        <label class="field">Contraseña nueva<input type="password" autocomplete="new-password" bind:value={password} /></label>
        <div class="row">
          <span class="muted small">Mínimo 6 caracteres</span>
          <button class="primary" type="submit" disabled={password.length < 6 || busy}>{#if busy}<Icon name="spinner" />{/if}Cambiar contraseña</button>
        </div>
      </form>
    {/if}
    <div class="row">
      <span class="muted small">
        {#if syncing}Sincronizando…{:else if lastSync}{synced.length} de este PC guardadas · {lastSync.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}{:else}Los cambios se guardan solos{/if}
      </span>
      <button onclick={sync} disabled={syncing}><Icon name={syncing ? "spinner" : "refresh"} />Sincronizar</button>
    </div>

    {#if remoteOnly.length}
      <h3>En la nube, no en este PC</h3>
      <ul class="items">
        {#each remoteOnly as item (item.key)}
          <li>
            <span class="info">
              <strong>{item.name}</strong>
              <small class="muted">{item.version} · {origin(item)}{item.group ? ` · ${item.group}` : ""}</small>
              {#if restoring === item.key && progress}
                <span class="bar"><span style:width={`${Math.round((progress.done / Math.max(1, progress.total)) * 100)}%`}></span></span>
              {/if}
            </span>
            <button class="primary" onclick={() => restore(item)} disabled={!!restoring}>
              {#if restoring === item.key}<Icon name="spinner" />Instalando{:else}<Icon name="download" />Instalar{/if}
            </button>
            <button class="icon danger" title="Quitar de la nube" aria-label={`Quitar ${item.name} de la nube`} onclick={() => forget(item)} disabled={!!restoring}>
              <Icon name="trash" />
            </button>
          </li>
        {/each}
      </ul>
    {:else if lastSync}
      <p class="muted small">Todo lo que hay en la nube ya está en este PC.</p>
    {/if}
    <p class="muted small">Si borras una instancia aquí, sigue en la nube hasta que la quites desde esta lista.</p>
  {/if}

  {#if notice}<p class="ok small">{notice}</p>{/if}
  {#if error}<p class="error small">{error}</p>{/if}
  {#if blocked}
    <div class="blocked">
      <p class="small">Estos mods hay que descargarlos a mano (lo decide su autor) y ponerlos en la carpeta indicada:</p>
      <ul>
        {#each blocked.files as f (f.file_name)}
          <li>
            <a href={f.url} onclick={(e) => { e.preventDefault(); openUrl(f.url); }}>{f.name}</a>
            <small class="mono">{f.file_name} → {f.folder}/</small>
          </li>
        {/each}
      </ul>
      <button onclick={() => instancesApi.openFolder(blocked!.instanceId)}><Icon name="folder" />Abrir carpeta de la instancia</button>
    </div>
  {/if}
</section>

<style>
  .cloud { padding: 20px; display: flex; flex-direction: column; gap: 14px; }
  .cloud > p { line-height: 1.5; }
  .ch { display: flex; align-items: center; gap: 10px; color: var(--muted); }
  .ch h2 { font-size: 17px; color: var(--text); }
  .grow { flex: 1; }
  .who { font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .small { font-size: 12px; }
  .row { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  form { display: flex; flex-direction: column; gap: 12px; max-width: 420px; }
  .tabs { display: flex; gap: 4px; }
  .link { min-height: 0; padding: 0; border: 0; background: transparent; color: var(--muted); font-size: 12.5px; font-weight: 400; text-decoration: underline; text-underline-offset: 2px; }
  .link:hover:not(:disabled) { background: transparent; color: var(--text); }
  .tabs button { min-height: 0; padding: 8px 13px; border: 0; background: transparent; color: var(--muted); font-weight: 400; }
  .tabs button.on { background: var(--control); color: var(--text); font-weight: 550; }
  h3 { font-size: 12px; font-weight: 600; color: var(--muted); margin: 0; }
  .items { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 7px; }
  .items li { display: flex; align-items: center; gap: 10px; padding: 11px 13px; background: var(--bg); border-radius: 12px; }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .info strong { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bar { height: 3px; background: var(--control); border-radius: 2px; overflow: hidden; margin-top: 3px; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width 0.2s; }
  .icon.danger { background: transparent; border-color: transparent; }
  .blocked p { margin: 0 0 8px; }
  .blocked ul { list-style: none; padding: 0; margin: 0 0 12px; display: flex; flex-direction: column; gap: 6px; }
  .blocked li { display: flex; flex-direction: column; }
</style>
