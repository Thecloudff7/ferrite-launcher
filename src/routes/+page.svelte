<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { ask } from "@tauri-apps/plugin-dialog";
  import Accounts from "$lib/Accounts.svelte";
  import Instances from "$lib/Instances.svelte";
  import Console from "$lib/Console.svelte";
  import Settings from "$lib/Settings.svelte";
  import NewInstance from "$lib/NewInstance.svelte";
  import InstanceEditor from "$lib/InstanceEditor.svelte";
  import ContentManager from "$lib/ContentManager.svelte";
  import Backups from "$lib/Backups.svelte";
  import Stats from "$lib/Stats.svelte";
  import Icon from "$lib/Icon.svelte";
  import UpdateBanner from "$lib/UpdateBanner.svelte";
  import { updater } from "$lib/updater.svelte";
  import { startUpdateWatch } from "$lib/updateWatch";
  import Avatar from "$lib/Avatar.svelte";
  import WindowControls from "$lib/WindowControls.svelte";
  import { api, type AccountsView, type Instance } from "$lib/api";
  import { lib } from "$lib/library.svelte";
  import RetroMain from "$lib/retro/RetroMain.svelte";
  import RetroWindow from "$lib/retro/RetroWindow.svelte";
  import { retro } from "$lib/retro/retro.svelte";
  import TuiBar from "$lib/tui/TuiBar.svelte";
  import TuiMain from "$lib/tui/TuiMain.svelte";
  import { busyKeyboard, tui } from "$lib/tui/tui.svelte";
  import { applyTheme, savedTheme, type ThemeId } from "$lib/theme";

  type Page = "library" | "console" | "stats" | "settings" | "accounts" | "content" | "backups";
  let page = $state<Page>("library");
  let accounts = $state<AccountsView>({ accounts: [], microsoft_available: false, sessions_unreadable: false });
  let accountMenuOpen = $state(false);
  let accountError = $state("");
  let version = $state("");
  let creating = $state(false);
  let editing = $state<Instance | null>(null);
  let editSection = $state("version");
  let theme = $state<ThemeId>(savedTheme());
  let searchBox = $state<HTMLInputElement>();

  // Los dos modos ocultos; al salir del terminal se vuelve al que hubiera antes
  const mode = $derived(tui.on ? "tui" : retro.on ? "retro" : "normal");

  const active = $derived(accounts.accounts.find((a) => a.active));
  // Microsoft primero; las offline también se pueden elegir, pero van después.
  const switchable = $derived([...accounts.accounts].sort((a, b) => Number(b.kind === "microsoft") - Number(a.kind === "microsoft")));
  const current = $derived(lib.selected);
  const act = $derived(lib.activity);
  // macOS conserva los semáforos nativos sobre la barra; Windows y Linux usan los botones propios.
  const isMac = /Mac/i.test(navigator.userAgent);

  const NAV = [
    ["library", "Biblioteca", "grid"],
    ["console", "Consola", "terminal"],
    ["stats", "Estadísticas", "chart"],
    ["settings", "Ajustes", "settings"],
  ] as const;
  /** Mods y Copias cuelgan de la biblioteca. */
  const section = $derived(page === "content" || page === "backups" ? "library" : page);

  // Los avisos de `lib.status` salen unos segundos y se van
  let toast = $state("");
  $effect(() => {
    const text = lib.status;
    if (text === "Preparado") return;
    toast = text;
    const t = setTimeout(() => (toast = ""), 4000);
    return () => clearTimeout(t);
  });

  $effect(() => applyTheme(theme));
  $effect(() => {
    document.documentElement.toggleAttribute("data-retro", mode === "retro");
    document.documentElement.toggleAttribute("data-tui", mode === "tui");
  });

  // Los siete clics del modo retro (ver $lib/retro)
  function tapLogo() {
    if (retro.tap()) page = "library";
  }

  function openEditor(inst: Instance, section = "version") {
    editSection = section;
    editing = inst;
  }
  const closeWindow = () => (page = "library");

  onMount(() => {
    getVersion().then((v) => (version = v)).catch(() => {});
    const stopWatch = startUpdateWatch({ check: () => updater.check(true) });
    offerMenuEntry();
    lib.refresh();
    const stopListen = lib.listen();
    return () => {
      stopWatch();
      stopListen();
    };
  });

  // Solo Linux y solo como AppImage: ofrece añadirlo al menú de aplicaciones (una vez).
  async function offerMenuEntry() {
    try {
      if (!(await api.appimageMenuShouldAsk())) return;
      const accept = await ask(
        "¿Añadir Ferrite Launcher al menú de aplicaciones?\n\nSe guardará una copia en ~/.local/share/ferrite-launcher y aparecerá en rofi, dmenu y el menú de tu escritorio. Las actualizaciones se aplicarán a esa copia.",
        { title: "Ferrite Launcher", okLabel: "Añadir", cancelLabel: "No, gracias" },
      );
      await api.appimageMenuAnswer(accept);
    } catch (e) {
      console.error("menú de aplicaciones:", e);
    }
  }

  // Al lanzar, la consola pasa al frente; el modo terminal ya tiene el registro a la vista
  $effect(() => {
    if (lib.launches && !untrack(() => tui.on)) page = "console";
  });

  async function switchAccount(uuid: string) {
    accountMenuOpen = false;
    accountError = "";
    try {
      accounts = await api.setActive(uuid);
    } catch (e) {
      accountError = String(e);
    }
  }

  async function addAccount() {
    accountMenuOpen = false;
    page = "accounts";
    await tick();
    document.getElementById("add-account")?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function onkey(e: KeyboardEvent) {
    // La palabra secreta del modo terminal (ver $lib/tui)
    if (!e.ctrlKey && !e.metaKey && !e.altKey && !busyKeyboard(e) && tui.key(e)) {
      page = "library";
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      page = "library";
      tick().then(() => searchBox?.focus());
    } else if (e.key === "Escape" && accountMenuOpen) {
      accountMenuOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onkey} onclick={() => (accountMenuOpen = false)} />

<div class="app">
  <!-- La barra hace de barra de título: se arrastra desde cualquier hueco y doble clic maximiza -->
  {#if mode === "tui"}
  <TuiBar {page} {version} mac={isMac} onpage={(p) => (page = p)} />
  {:else if mode === "retro"}
  <header class="retrobar" class:mac={isMac} data-tauri-drag-region="deep">
    <button class="logo" tabindex="-1" data-tauri-drag-region="false" onclick={tapLogo}><img src="/favicon.png" alt="Ferrite Launcher" width="18" height="18" draggable="false" /></button>
    <span class="retro-title">Ferrite Launcher {version}</span>
    {#if !isMac}<WindowControls />{/if}
  </header>
  {:else}
  <header class="titlebar" class:mac={isMac} data-tauri-drag-region="deep">
    <div class="brand"><button class="logo" tabindex="-1" data-tauri-drag-region="false" onclick={tapLogo}><img class="brand-logo" src="/brand/ferrite-logo.png" alt="Ferrite Launcher" draggable="false" /></button></div>
    <nav class="mainnav" aria-label="Navegación principal">
      {#each NAV as [id, label, icon] (id)}
        <button class:on={section === id} aria-current={section === id ? "page" : undefined} onclick={() => (page = id)}>
          <Icon name={icon} />{label}
          {#if id === "console" && act}<span class="pulse" title={act.label}></span>{/if}
        </button>
      {/each}
    </nav>
    <div class="right">
    <div class="account-control">
      <button
        class="ghost profile"
        class:on={page === "accounts" || accountMenuOpen}
        aria-expanded={active ? accountMenuOpen : undefined}
        aria-haspopup={active ? "menu" : undefined}
        title={accountError || undefined}
        onclick={(e) => {
          e.stopPropagation();
          if (active) accountMenuOpen = !accountMenuOpen;
          else page = "accounts";
        }}
      >
        {#if active}
          <Avatar uuid={active.uuid} size={28} />
          <span class="profile-label">{active.username}</span>
          <Icon name="chevron-down" size={13} />
        {:else}
          <span class="avatar"><Icon name="user" size={14} /></span>
          <span class="profile-label">Añadir cuenta</span>
        {/if}
      </button>
      {#if accountMenuOpen}
        <div class="account-menu" role="menu" aria-label="Cambiar de cuenta" data-tauri-drag-region="false">
          <div class="menu-label">Cambiar de cuenta</div>
          {#each switchable as acc (acc.uuid)}
            <button role="menuitemradio" aria-checked={acc.active} class:on={acc.active} onclick={() => !acc.active && switchAccount(acc.uuid)}>
              <Avatar uuid={acc.uuid} size={22} />
              <span class="acc-who">
                <span class="acc-name">{acc.username}</span>
                <span class="acc-kind" class:ms={acc.kind === "microsoft"}>{acc.kind === "microsoft" ? "Microsoft" : "Offline"}</span>
              </span>
              {#if acc.active}<Icon name="check" size={14} />{/if}
            </button>
          {/each}
          <span class="menu-sep"></span>
          <button role="menuitem" onclick={addAccount}>
            <span class="add-icon"><Icon name="plus" size={14} /></span>Añadir cuenta
          </button>
          <button role="menuitem" onclick={() => { accountMenuOpen = false; page = "accounts"; }}>
            <span class="add-icon"><Icon name="settings" size={14} /></span>Gestionar cuentas
          </button>
        </div>
      {/if}
    </div>
    {#if !isMac}<WindowControls />{/if}
    </div>
  </header>
  {/if}

  <!-- Todas montadas: los eventos del juego y las búsquedas no se pierden al cambiar de página -->
    <main>
      {#if mode === "tui"}
      <div class="behind" hidden={page !== "library"}>
        <TuiMain
          accounts={switchable}
          {accountError}
          {toast}
          visible={page === "library"}
          bind:theme
          onopen={(p) => (page = p)}
          onedit={openEditor}
          oncreate={() => (creating = true)}
          onaccount={switchAccount}
        />
      </div>
      {:else if mode === "retro"}
      <div class="behind">
        <RetroMain
          accounts={switchable}
          {accountError}
          onopen={(p) => (page = p)}
          onedit={openEditor}
          oncreate={() => (creating = true)}
          onaccount={switchAccount}
        />
      </div>
      {:else}
      <div class="page" hidden={page !== "library"}>
        <Instances
          hasAccount={!!active}
          onedit={openEditor}
          bind:searchBox
          onbackups={(i) => { lib.selectedId = i.id; page = "backups"; }}
          onmods={(i) => { lib.selectedId = i.id; page = "content"; }}
          oncreate={() => (creating = true)}
          onaccounts={() => (page = "accounts")}
        />
      </div>
      {/if}
      <RetroWindow title="Mods y packs" visible={page === "content"} onclose={closeWindow}><ContentManager instance={current} onback={() => (page = "library")} /></RetroWindow>
      <RetroWindow title="Copias en la nube" visible={page === "backups"} onclose={closeWindow}><Backups instance={current} onback={() => (page = "library")} /></RetroWindow>
      <RetroWindow title="Estadísticas" visible={page === "stats"} onclose={closeWindow}><Stats visible={page === "stats"} /></RetroWindow>
      <RetroWindow title={mode === "tui" ? "Registro" : "Consola"} visible={page === "console"} onclose={closeWindow}><Console /></RetroWindow>
      <RetroWindow title="Ajustes" visible={page === "settings"} onclose={closeWindow}><Settings bind:theme /></RetroWindow>
      <RetroWindow title="Cuentas" visible={page === "accounts"} onclose={closeWindow}><Accounts bind:view={accounts} /></RetroWindow>
    </main>

  <UpdateBanner />

  <div class="toasts" aria-live="polite">
    {#if act && mode !== "retro" && page !== "library" && page !== "console"}
      <button class="toast" onclick={() => { lib.consoleId = act.id; page = "console"; }}>
        <Icon name={act.pct === null ? "play" : "spinner"} size={14} />{act.name}: {act.label}{act.pct !== null ? ` · ${act.pct}%` : ""}
      </button>
    {/if}
    {#if toast && (mode === "normal" || (mode === "tui" && page !== "library"))}<span class="toast">{toast}</span>{/if}
  </div>
</div>

{#if creating}
  <NewInstance groupNames={lib.groupNames} oncreated={(l) => {
    lib.adopt(l);
    lib.status = "Instancia creada";
    page = "library";
  }} onclose={() => (creating = false)} />
{/if}

{#if editing}
  {@const inst = editing}
  <InstanceEditor
    instance={inst}
    groupNames={lib.groupNames}
    section={editSection}
    onmanage={() => { editing = null; lib.selectedId = inst.id; page = "content"; }}
    onsaved={(l) => { lib.instances = l; lib.status = "Instancia actualizada"; }}
    ondelete={() => { editing = null; lib.remove(inst); }}
    onclose={() => (editing = null)}
  />
{/if}

<style>
  .app { display: flex; flex-direction: column; height: 100vh; overflow: hidden; }

  /* Tres columnas para que el menú quede centrado aunque cambie el nombre de la cuenta */
  .titlebar {
    display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 12px;
    height: 60px; flex: none; padding-left: 26px; user-select: none; -webkit-user-select: none;
  }
  .titlebar.mac { padding-left: 84px; padding-right: 16px; }
  .brand-logo { height: 30px; width: auto; display: block; }
  .mainnav { display: flex; gap: 2px; padding: 4px; border-radius: 14px; background: var(--side); }
  .mainnav button { min-height: 34px; padding: 6px 14px; border-radius: 10px; background: transparent; color: var(--muted); }
  .mainnav button:hover:not(:disabled) { color: var(--text); }
  .mainnav button.on, .mainnav button.on:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .mainnav button.on :global(svg) { color: var(--accent); }
  @media (max-width: 1120px) {
    .mainnav button { padding-inline: 11px; }
    .mainnav button > :global(svg) { display: none; }
  }
  .pulse { width: 7px; height: 7px; border-radius: 2px; background: var(--ok); }
  .right { display: flex; align-items: center; justify-content: flex-end; gap: 6px; align-self: stretch; min-width: 0; }

  .account-control { position: relative; min-width: 0; }
  .profile { gap: 9px; max-width: 100%; padding: 4px 10px 4px 5px; color: var(--text); }
  .profile.on { background: var(--control); }
  .profile-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .avatar { width: 28px; height: 28px; display: grid; place-items: center; border-radius: 8px; background: var(--control); }
  .account-menu {
    position: absolute; right: 0; top: 46px; z-index: 20; min-width: 250px; padding: 7px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--control); border-radius: 14px; box-shadow: var(--shadow);
  }
  .account-menu button { justify-content: flex-start; gap: 10px; padding: 8px 9px; border-radius: 9px; background: transparent; font-weight: 400; text-align: left; }
  .account-menu button:hover:not(:disabled) { background: var(--control-hover); }
  .account-menu button.on > :global(svg) { color: var(--accent); }
  .menu-label { padding: 6px 9px 4px; color: var(--muted); font-size: 12px; }
  .menu-sep { height: 1px; margin: 5px 4px; background: var(--control-hover); }
  .acc-who { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .acc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .acc-kind { font-size: 12px; color: var(--muted); }
  .acc-kind.ms { color: var(--ok); }
  .add-icon { width: 22px; height: 22px; display: grid; place-items: center; color: var(--muted); flex: none; }

  /* El logo no parece un botón a propósito */
  .logo, .logo:hover:not(:disabled) { display: block; min-height: 0; padding: 0; background: transparent; border: 0; cursor: default; }
  .logo img { display: block; }
  .retrobar { flex: none; display: flex; align-items: center; gap: 8px; height: 32px; padding-left: 9px; background: var(--title); user-select: none; -webkit-user-select: none; }
  .retrobar.mac { height: 48px; padding-left: 84px; }
  .retro-title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .behind { position: absolute; inset: 0; }
  .behind[hidden] { display: none; }

  main { position: relative; flex: 1; min-width: 0; min-height: 0; overflow: hidden; }
  .page { height: 100%; overflow: hidden; }
  .page[hidden] { display: none; }

  .toasts { position: fixed; left: 26px; bottom: 20px; z-index: 40; display: flex; flex-direction: column; align-items: flex-start; gap: 8px; pointer-events: none; }
  .toast { display: flex; align-items: center; gap: 9px; min-height: 40px; max-width: 60vw; padding: 8px 16px; border-radius: 12px; background: var(--text); color: var(--bg); font-weight: 500; box-shadow: var(--shadow); }
  button.toast { pointer-events: auto; }
  button.toast:hover:not(:disabled) { background: #fff; }
</style>
