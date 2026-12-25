<script lang="ts">
  import { onMount, tick } from "svelte";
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
  import { applyTheme, savedTheme, type ThemeId } from "$lib/theme";

  type Page = "library" | "console" | "stats" | "settings" | "accounts" | "content" | "backups";
  let page = $state<Page>("library");
  let accounts = $state<AccountsView>({ accounts: [], microsoft_available: false });
  let accountMenuOpen = $state(false);
  let accountError = $state("");
  let creating = $state(false);
  let editing = $state<Instance | null>(null);
  let editSection = $state("version");
  let theme = $state<ThemeId>(savedTheme());
  let searchBox = $state<HTMLInputElement>();

  const active = $derived(accounts.accounts.find((a) => a.active));
  // Microsoft primero; las offline también se pueden elegir, pero van después.
  const switchable = $derived([...accounts.accounts].sort((a, b) => Number(b.kind === "microsoft") - Number(a.kind === "microsoft")));
  const current = $derived(lib.selected);
  const act = $derived(lib.activity);
  // macOS conserva los semáforos nativos sobre la barra; Windows y Linux usan los botones propios.
  const isMac = /Mac/i.test(navigator.userAgent);

  const NAV: [Page, string][] = [
    ["library", "Biblioteca"],
    ["console", "Consola"],
    ["stats", "Estadísticas"],
    ["settings", "Ajustes"],
  ];

  $effect(() => applyTheme(theme));

  onMount(() => {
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

  // Al lanzar, la consola pasa al frente
  $effect(() => {
    if (lib.launches) page = "console";
  });

  // Los avisos («Instancia creada», «Juego cerrado»…) salen un momento abajo y se van solos
  let toast = $state("");
  $effect(() => {
    if (lib.status === "Preparado") return;
    toast = lib.status;
    const timer = setTimeout(() => {
      toast = "";
      lib.status = "Preparado";
    }, 3500);
    return () => clearTimeout(timer);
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
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      page = "library";
      searchBox?.focus();
    } else if (e.key === "Escape" && accountMenuOpen) {
      accountMenuOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onkey} onclick={() => (accountMenuOpen = false)} />

<div class="app">
  <!-- La barra hace de barra de título: se arrastra desde cualquier hueco y doble clic maximiza -->
  <header class="titlebar" class:mac={isMac} data-tauri-drag-region="deep">
    <div class="brand"><img class="brand-logo" src="/brand/ferrite-logo.png" alt="Ferrite Launcher" draggable="false" /></div>
    <nav class="mainnav" aria-label="Navegación principal">
      {#each NAV as [id, label] (id)}
        <button class:on={page === id} aria-current={page === id ? "page" : undefined} onclick={() => (page = id)}>
          {label}
          {#if id === "console" && act}<span class="live" title={`${act.name}: ${act.label}`}>{#if act.pct !== null}{act.pct}%{/if}</span>{/if}
        </button>
      {/each}
    </nav>
    <span class="grow"></span>
    <label class="search">
      <Icon name="search" size={15} />
      <span class="sr-only">Buscar instancias</span>
      <input bind:this={searchBox} bind:value={lib.query} oninput={() => (page = "library")} placeholder="Buscar instancias" />
      <kbd>{isMac ? "⌘ K" : "Ctrl K"}</kbd>
    </label>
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
          <Avatar uuid={active.uuid} size={24} />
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
  </header>

  <main>
    <div class="page" hidden={page !== "library"}>
      <Instances
        hasAccount={!!active}
        onedit={(i, section = "version") => { editSection = section; editing = i; }}
        onmods={(i) => { lib.selectedId = i.id; page = "content"; }}
        onbackups={(i) => { lib.selectedId = i.id; page = "backups"; }}
        onconsole={(i) => { lib.consoleId = i.id; page = "console"; }}
        oncreate={() => (creating = true)}
        onaccounts={() => (page = "accounts")}
      />
    </div>
    <div class="page" hidden={page !== "content"}><ContentManager instance={current} onback={() => (page = "library")} /></div>
    <div class="page" hidden={page !== "backups"}><Backups instance={current} onback={() => (page = "library")} /></div>
    <div class="page" hidden={page !== "stats"}><Stats visible={page === "stats"} /></div>
    <div class="page" hidden={page !== "console"}><Console /></div>
    <div class="page" hidden={page !== "settings"}><Settings bind:theme /></div>
    <div class="page" hidden={page !== "accounts"}><Accounts bind:view={accounts} /></div>
  </main>

  <UpdateBanner />

  <div class="toast" class:show={!!toast} role="status">{toast}</div>
</div>

{#if creating}
  <NewInstance groupNames={lib.groupNames} oncreated={(l) => { lib.adopt(l); lib.status = "Instancia creada"; page = "library"; }} onclose={() => (creating = false)} />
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
  .grow { flex: 1; min-width: 0; }

  .titlebar {
    display: flex; align-items: center; gap: 12px; height: 54px; flex: none; padding-left: 20px;
    background: var(--side); user-select: none; -webkit-user-select: none;
  }
  .titlebar.mac { padding-left: 84px; padding-right: 16px; }
  .brand { flex: none; margin-right: 10px; }
  .brand-logo { height: 27px; width: auto; display: block; }

  .mainnav { display: flex; align-items: stretch; align-self: stretch; gap: 2px; }
  .mainnav button {
    position: relative; min-height: 0; padding: 0 12px; border: 0; border-radius: 0; background: transparent;
    color: var(--muted); font-size: 13px; font-weight: 560;
  }
  .mainnav button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .mainnav button:focus-visible { outline-offset: -4px; }
  .mainnav button.on { color: var(--text); font-weight: 660; }
  /* Tres bloques bajo la página actual */
  .mainnav button.on::after {
    content: ""; position: absolute; left: 12px; bottom: 0; width: 22px; height: 4px;
    background: linear-gradient(90deg, var(--accent) 0 6px, transparent 6px 8px, var(--accent) 8px 14px, transparent 14px 16px, var(--accent) 16px);
  }
  .live { display: inline-flex; align-items: center; gap: 5px; color: var(--ok); font-size: 11px; font-variant-numeric: tabular-nums; }
  .live::before { content: ""; width: 7px; height: 7px; background: currentColor; }

  .titlebar .search { width: 250px; flex: 0 1 250px; background: var(--bg); border-color: transparent; }
  .titlebar .search:focus-within { border-color: var(--focus); }
  kbd { flex: none; font: inherit; font-size: 10.5px; color: var(--faint); }

  .profile { gap: 8px; padding: 4px 9px; font-size: 12.5px; color: var(--text); }
  .profile.on { background: var(--control); }
  .profile-label { max-width: 130px; overflow: hidden; text-overflow: ellipsis; }
  .account-control { position: relative; }
  .account-menu {
    position: absolute; right: 0; top: 42px; z-index: 20; min-width: 236px; padding: 6px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--control); border-radius: var(--radius); box-shadow: var(--shadow);
  }
  .account-menu button { justify-content: flex-start; gap: 10px; padding: 8px; border: 0; border-radius: var(--radius-sm); background: transparent; font-weight: 500; text-align: left; }
  .account-menu button:hover:not(:disabled) { background: var(--control-hover); }
  .account-menu button.on > :global(svg) { color: var(--accent); }
  .menu-label { padding: 6px 8px 4px; color: var(--muted); font-size: 11.5px; font-weight: 560; }
  .menu-sep { height: 1px; margin: 4px 8px; background: var(--control-hover); }
  .acc-who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .acc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .acc-kind { font-size: 11px; color: var(--muted); }
  .acc-kind.ms { color: var(--ok); }
  .add-icon { width: 22px; height: 22px; display: grid; place-items: center; color: var(--muted); flex: none; }
  .avatar { width: 24px; height: 24px; display: grid; place-items: center; background: var(--control); border-radius: var(--radius-sm); }

  main { flex: 1; min-width: 0; min-height: 0; overflow: hidden; }
  .page { height: 100%; overflow: hidden; }
  .page[hidden] { display: none; }

  .toast {
    position: fixed; left: 50%; bottom: 22px; z-index: 60; max-width: min(520px, 80vw); padding: 10px 16px; overflow-wrap: anywhere;
    background: var(--text); color: var(--bg); border-radius: var(--radius); box-shadow: var(--shadow); font-weight: 600;
    opacity: 0; transform: translate(-50%, 10px); pointer-events: none; transition: opacity 0.18s, transform 0.18s;
  }
  .toast.show { opacity: 1; transform: translate(-50%, 0); }

  @media (max-width: 1080px) {
    .mainnav button { padding: 0 9px; }
    .mainnav button.on::after { left: 9px; }
    kbd { display: none; }
  }
</style>
