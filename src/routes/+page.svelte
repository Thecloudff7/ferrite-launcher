<script lang="ts">
  import { onMount, tick } from "svelte";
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
  import { lib, ALL, FAVORITES } from "$lib/library.svelte";
  import { applyTheme, savedTheme, type ThemeId } from "$lib/theme";

  type Page = "library" | "console" | "stats" | "settings" | "accounts" | "content" | "backups";
  let page = $state<Page>("library");
  let accounts = $state<AccountsView>({ accounts: [], microsoft_available: false });
  let accountMenuOpen = $state(false);
  let accountError = $state("");
  let version = $state("");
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
  // Mods, Copias y Cuentas no están en el menú: las dos primeras cuelgan de la Biblioteca
  const section = $derived(page === "content" || page === "backups" ? "library" : page);
  // macOS conserva los semáforos nativos sobre la barra; Windows y Linux usan los botones propios.
  const isMac = /Mac/i.test(navigator.userAgent);

  // Abajo: a dónde ir. Arriba: qué instancias se ven.
  const NAV: [Page, string][] = [
    ["library", "Biblioteca"],
    ["console", "Consola"],
    ["stats", "Estadísticas"],
    ["settings", "Ajustes"],
  ];

  $effect(() => applyTheme(theme));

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

  // Al lanzar, la consola pasa al frente
  $effect(() => {
    if (lib.launches) page = "console";
  });

  function goGroup(g: string) {
    lib.group = g;
    page = "library";
  }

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
    {#if page === "library"}
      <nav class="groups" aria-label="Grupos">
        {@render groupButton(ALL, "Todas")}
        {@render groupButton(FAVORITES, "Favoritas")}
        {#each lib.sidebarGroups as g (g)}
          {@render groupButton(g, g)}
        {/each}
      </nav>
    {/if}
    <span class="grow"></span>
    <label class="search" data-tauri-drag-region="false">
      <Icon name="search" />
      <span class="sr-only">Buscar instancias</span>
      <input bind:this={searchBox} bind:value={lib.query} oninput={() => (page = "library")} placeholder="Buscar instancias" />
      <kbd>Ctrl K</kbd>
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

  <!-- Todas montadas: los eventos del juego y las búsquedas no se pierden al cambiar de página -->
  <main>
      <div class="page" hidden={page !== "library"}>
        <Instances
          hasAccount={!!active}
          onedit={(i, section = "version") => { editSection = section; editing = i; }}
          onmods={(i) => { lib.selectedId = i.id; page = "content"; }}
          onbackups={(i) => { lib.selectedId = i.id; page = "backups"; }}
          oncreate={() => (creating = true)}
          onaccounts={() => (page = "accounts")}
        />
      </div>
      <div class="page" hidden={page !== "content"}><ContentManager instance={current} onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "backups"}><Backups instance={current} onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "stats"}><Stats visible={page === "stats"} /></div>
      <div class="page" hidden={page !== "console"}><Console onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "settings"}><Settings bind:theme /></div>
      <div class="page" hidden={page !== "accounts"}><Accounts bind:view={accounts} /></div>
  </main>

  <UpdateBanner />

  <footer class="dock">
    <nav class="mainnav" aria-label="Navegación principal">
      {#each NAV as [id, label] (id)}
        <button class:on={section === id} aria-current={section === id ? "page" : undefined} onclick={() => (page = id)}>
          {label}
          {#if id === "console" && act}<span class="pulse" title={act.label}></span>{/if}
        </button>
      {/each}
    </nav>
    <span class="status" aria-live="polite">
      {#if act}
        {act.name}: {act.label}{act.pct !== null ? ` ${act.pct}%` : ""}
      {:else if lib.status !== "Preparado"}
        {lib.status}
      {/if}
    </span>
    {#if page === "library"}
      <div class="viewtools" role="group" aria-label="Vista">
        <button class="ghost icon" class:on={lib.layout === "grid"} aria-pressed={lib.layout === "grid"} aria-label="Estantería" title="Estantería" onclick={() => lib.setLayout("grid")}><Icon name="shelf" size={18} /></button>
        <button class="ghost icon" class:on={lib.layout === "list"} aria-pressed={lib.layout === "list"} aria-label="Lista" title="Lista" onclick={() => lib.setLayout("list")}><Icon name="list" size={18} /></button>
      </div>
    {/if}
    <button class="primary new" onclick={() => (creating = true)}><Icon name="plus" size={18} />Nueva instancia</button>
  </footer>
</div>

{#snippet groupButton(id: string, label: string)}
  <button class:on={lib.group === id} aria-pressed={lib.group === id} onclick={() => goGroup(id)}>
    <span class="group-name">{label}</span><span class="count">{lib.count(id)}</span>
  </button>
{/snippet}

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
    display: flex; align-items: center; gap: 14px; height: 56px; flex: none; padding: 0 0 0 20px;
    user-select: none; -webkit-user-select: none;
  }
  .titlebar.mac { padding-left: 84px; padding-right: 16px; }
  .brand { flex: none; }
  .brand-logo { height: 26px; width: auto; display: block; }
  .groups { display: flex; min-width: 0; margin-left: 12px; overflow-x: auto; scrollbar-width: none; }
  .groups button {
    flex: none; align-items: baseline; gap: 5px; min-height: 40px; padding: 8px 10px; background: transparent; color: var(--muted);
    font: 700 21px/1 var(--font-display);
  }
  .groups button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .groups button.on { color: var(--accent); }
  .groups button:focus-visible, .mainnav button:focus-visible { outline-offset: -3px; }
  .group-name { max-width: 180px; overflow: hidden; text-overflow: ellipsis; line-height: 1.15; }
  .count { font: 500 12px/1 var(--font-ui); font-variant-numeric: tabular-nums; }
  .titlebar .search { flex: 0 1 250px; min-width: 130px; border-color: transparent; }
  .titlebar .search:focus-within { border-color: var(--focus); }
  .pulse { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); }

  .profile { gap: 8px; padding: 4px 8px; font-weight: 550; }
  .profile.on { background: var(--control); color: var(--text); }
  .profile :global(.tile), .avatar { border-radius: 4px; }
  .account-control { position: relative; }
  .account-menu {
    position: absolute; right: 0; top: 39px; z-index: 20; min-width: 230px; padding: 5px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--surface); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 0 0 1px var(--line);
  }
  .account-menu button { justify-content: flex-start; gap: 9px; padding: 7px 8px; border: 0; border-radius: 4px; background: transparent; font-weight: 400; text-align: left; }
  .account-menu button:hover:not(:disabled), .account-menu button.on { background: var(--selected); }
  .account-menu button :global(svg) { flex: none; }
  .account-menu button.on > :global(svg) { color: var(--accent); }
  .menu-label { padding: 6px 8px 4px; color: var(--muted); font-size: 12px; font-weight: 550; }
  .menu-sep { height: 1px; margin: 4px 2px; background: var(--line); }
  .acc-who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .acc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; }
  .acc-kind { font-size: 12px; color: var(--muted); }
  .acc-kind.ms { color: var(--ok); }
  .add-icon { width: 22px; height: 22px; display: grid; place-items: center; border-radius: 4px; background: var(--control); color: var(--muted); flex: none; }
  .avatar { width: 24px; height: 24px; display: grid; place-items: center; background: var(--control); border: 1px solid var(--line); }

  kbd { font: inherit; font-size: 11px; color: var(--faint); }

  .dock { display: flex; align-items: stretch; gap: 14px; height: 60px; flex: none; background: var(--side); }
  .mainnav { display: flex; padding-left: 8px; }
  .mainnav button {
    min-height: 0; padding: 0 16px; border: 0; border-top: 4px solid transparent; border-bottom: 4px solid transparent; border-radius: 0;
    background: transparent; color: var(--muted); font: 700 24px/1 var(--font-display);
  }
  .mainnav button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .mainnav button.on { color: var(--text); border-top-color: var(--accent); }
  .status { flex: 1; min-width: 0; align-self: center; color: var(--muted); font-size: 13px; text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .viewtools { display: flex; align-items: center; gap: 2px; }
  .viewtools .on { color: var(--accent); }
  .new { height: 100%; padding: 0 24px; border-radius: 0; font: 750 24px/1 var(--font-display); }

  main { flex: 1; min-width: 0; min-height: 0; overflow: hidden; }
  .page { height: 100%; overflow: hidden; }
  .page[hidden] { display: none; }

  @media (max-width: 1080px) {
    kbd { display: none; }
    .titlebar .search { flex-basis: 170px; }
    .status { display: none; }
    .viewtools { margin-left: auto; }
  }
</style>
