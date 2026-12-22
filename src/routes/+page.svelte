<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { ask } from "@tauri-apps/plugin-dialog";
  import Accounts from "$lib/Accounts.svelte";
  import Instances from "$lib/Instances.svelte";
  import Modpacks from "$lib/Modpacks.svelte";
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
  import { THEMES, applyTheme, savedTheme, type ThemeId } from "$lib/theme";

  type Page = "library" | "modpacks" | "console" | "stats" | "settings" | "accounts" | "content" | "backups";
  let page = $state<Page>("library");
  let accounts = $state<AccountsView>({ accounts: [], microsoft_available: false });
  let accountMenuOpen = $state(false);
  let accountError = $state("");
  let version = $state("");
  let creating = $state(false);
  let editing = $state<Instance | null>(null);
  let editSection = $state("version");
  let theme = $state<ThemeId>(savedTheme());
  let paletteOpen = $state(false);
  let searchBox = $state<HTMLInputElement>();

  const active = $derived(accounts.accounts.find((a) => a.active));
  // Microsoft primero; las offline también se pueden elegir, pero van después.
  const switchable = $derived([...accounts.accounts].sort((a, b) => Number(b.kind === "microsoft") - Number(a.kind === "microsoft")));
  const current = $derived(lib.selected);
  const currentTheme = $derived(THEMES.find((t) => t.id === theme)!);
  const act = $derived(lib.activity);
  // macOS conserva los semáforos nativos sobre la barra; Windows y Linux usan los botones propios.
  const isMac = /Mac/i.test(navigator.userAgent);

  const NAV: [Page, string][] = [
    ["library", "Biblioteca"],
    ["modpacks", "Modpacks"],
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
    } else if (e.key === "Escape" && (paletteOpen || accountMenuOpen)) {
      paletteOpen = false;
      accountMenuOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onkey} onclick={() => { paletteOpen = false; accountMenuOpen = false; }} />

<div class="app">
  <!-- La barra hace de barra de título: se arrastra desde cualquier hueco y doble clic maximiza -->
  <header class="titlebar" class:mac={isMac} data-tauri-drag-region="deep">
    <div class="brand"><img class="brand-logo" src="/brand/ferrite-logo.png" alt="Ferrite Launcher" draggable="false" /></div>
    <span class="sep"></span>
    <nav class="mainnav" aria-label="Navegación principal">
      {#each NAV as [id, label] (id)}
        <button class:on={page === id} aria-current={page === id ? "page" : undefined} onclick={() => (page = id)}>
          {label}
          {#if id === "console" && act}<span class="pulse" title={act.label}></span>{/if}
        </button>
      {/each}
    </nav>
    <span class="grow"></span>
    <div class="color-control">
      <button
        class="ghost"
        aria-expanded={paletteOpen}
        aria-haspopup="menu"
        aria-label="Cambiar color de acento"
        onclick={(e) => { e.stopPropagation(); accountMenuOpen = false; paletteOpen = !paletteOpen; }}
      >
        <span class="palette-dot"></span><span class="color-label">{currentTheme.name}</span><Icon name="chevron-down" size={13} />
      </button>
      {#if paletteOpen}
        <div class="palette-menu" role="menu" aria-label="Color de acento" data-tauri-drag-region="false">
          {#each THEMES as t (t.id)}
            <button role="menuitemradio" aria-checked={t.id === theme} class:on={t.id === theme} onclick={() => { theme = t.id; paletteOpen = false; }}>
              <span class="swatch" style:background={t.color}></span>{t.name}<span class="grow"></span>{#if t.id === theme}<Icon name="check" size={14} />{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
    <span class="sep"></span>
    <div class="account-control">
      <button
        class="ghost profile"
        class:on={page === "accounts" || accountMenuOpen}
        aria-expanded={active ? accountMenuOpen : undefined}
        aria-haspopup={active ? "menu" : undefined}
        title={accountError || undefined}
        onclick={(e) => {
          e.stopPropagation();
          paletteOpen = false;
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

  <!-- En Ajustes no hay instancia sobre la que actuar: la barra de acciones sobra -->
  <div class="toolbar" hidden={page === "settings" || page === "stats"}>
    <button class="primary" onclick={() => (creating = true)}><Icon name="plus" />Nueva instancia</button>
    <button onclick={() => current && ((editSection = "version"), (editing = current))} disabled={!current}><Icon name="edit" />Editar</button>
    <button class:on={page === "content"} onclick={() => (page = "content")} disabled={!current}><Icon name="box" />Mods</button>
    <button class:on={page === "backups"} onclick={() => (page = "backups")} disabled={!current}><Icon name="cloud" />Copias</button>
    <button onclick={() => current && lib.duplicate(current)} disabled={!current}><Icon name="copy" />Duplicar</button>
    <button onclick={() => current && lib.openFolder(current)} disabled={!current}><Icon name="folder-open" />Carpeta</button>
    <span class="grow"></span>
    <label class="search">
      <Icon name="search" />
      <span class="sr-only">Buscar instancias</span>
      <input bind:this={searchBox} bind:value={lib.query} oninput={() => (page = "library")} placeholder="Buscar instancias" />
      <kbd>Ctrl K</kbd>
    </label>
  </div>

  <div class="shell">
    <aside class="sidebar" aria-label="Grupos">
      {@render groupButton(ALL, "Todas las instancias", "grid")}
      {@render groupButton(FAVORITES, "Favoritas", "star")}
      <div class="nav-label">Grupos</div>
      {#each lib.sidebarGroups as g (g)}
        {@render groupButton(g, g, "folder")}
      {/each}
      <div class="nav-bottom">
        <button class="group-button" class:on={page === "settings"} onclick={() => (page = "settings")}>
          <Icon name="settings" /><span class="label">Ajustes</span>
        </button>
      </div>
    </aside>

    <!-- Todas montadas: los eventos del juego y las búsquedas no se pierden al cambiar de página -->
    <main>
      <div class="page" hidden={page !== "library"}>
        <Instances
          hasAccount={!!active}
          onedit={(i, section = "version") => { editSection = section; editing = i; }}
          onmods={(i) => { lib.selectedId = i.id; page = "content"; }}
          oncreate={() => (creating = true)}
          onaccounts={() => (page = "accounts")}
        />
      </div>
      <div class="page" hidden={page !== "modpacks"}><Modpacks oninstalled={() => lib.refresh()} /></div>
      <div class="page" hidden={page !== "content"}><ContentManager instance={current} onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "backups"}><Backups instance={current} onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "stats"}><Stats visible={page === "stats"} /></div>
      <div class="page" hidden={page !== "console"}><Console onback={() => (page = "library")} /></div>
      <div class="page" hidden={page !== "settings"}><Settings bind:theme /></div>
      <div class="page" hidden={page !== "accounts"}><Accounts bind:view={accounts} /></div>
    </main>
  </div>

  <UpdateBanner />

  <footer class="statusbar">
    <span class="status">
      {#if act}
        <Icon name="spinner" size={13} /><span aria-live="polite">{act.name}: {act.label}{act.pct !== null ? ` · ${act.pct}%` : ""}</span>
      {:else}
        <Icon name="check-circle" size={13} /><span aria-live="polite">{lib.status}</span>
      {/if}
    </span>
    <span>{lib.instances.length} {lib.instances.length === 1 ? "instancia" : "instancias"}{version ? ` · v${version}` : ""}</span>
  </footer>
</div>

{#snippet groupButton(id: string, label: string, icon: "grid" | "star" | "folder")}
  <button class="group-button" class:on={page === "library" && lib.group === id} onclick={() => goGroup(id)}>
    <Icon name={icon} /><span class="label">{label}</span><span class="count">{lib.count(id)}</span>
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
    display: flex; align-items: center; gap: 10px; height: 48px; flex: none; padding: 0 16px;
    background: var(--side); border-bottom: 1px solid var(--line);
    padding-right: 0; user-select: none; -webkit-user-select: none;
  }
  .titlebar.mac { padding-left: 84px; padding-right: 16px; }
  .brand-logo { height: 24px; width: auto; display: block; }
  .brand { display: flex; align-items: center; gap: 8px; font-size: 16px; font-weight: 700; letter-spacing: -0.55px; white-space: nowrap; }
  .mainnav { display: flex; align-items: center; gap: 4px; }
  .mainnav button { position: relative; min-height: 0; padding: 7px 10px; border: 0; border-radius: 4px; background: transparent; color: var(--muted); font-weight: 400; }
  .mainnav button:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .mainnav button.on { background: var(--control); color: var(--text); font-weight: 550; }
  .pulse { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }

  .color-control { position: relative; }
  .palette-dot { width: 12px; height: 12px; border-radius: 3px; background: var(--accent); flex: none; }
  .palette-menu {
    position: absolute; right: 0; top: 39px; z-index: 20; min-width: 170px; padding: 5px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--surface); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 10px 24px #0006;
  }
  .palette-menu button { justify-content: flex-start; gap: 8px; padding: 9px 8px; border: 0; border-radius: 4px; background: transparent; font-weight: 400; }
  .palette-menu button:hover:not(:disabled), .palette-menu button.on { background: var(--selected); }
  .swatch { width: 13px; height: 13px; border-radius: 3px; flex: none; }
  .profile { gap: 7px; padding: 4px 8px; font-size: 11px; font-weight: 400; }
  .profile.on { background: var(--control); color: var(--text); }
  .profile :global(.tile), .avatar { border-radius: 4px; }
  .account-control { position: relative; }
  .account-menu {
    position: absolute; right: 0; top: 39px; z-index: 20; min-width: 230px; padding: 5px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--surface); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 10px 24px #0006;
  }
  .account-menu button { justify-content: flex-start; gap: 9px; padding: 7px 8px; border: 0; border-radius: 4px; background: transparent; font-weight: 400; text-align: left; }
  .account-menu button:hover:not(:disabled), .account-menu button.on { background: var(--selected); }
  .account-menu button :global(svg) { flex: none; }
  .account-menu button.on > :global(svg) { color: var(--accent); }
  .menu-label { padding: 6px 8px 4px; color: var(--muted); font-size: 11px; font-weight: 550; }
  .menu-sep { height: 1px; margin: 4px 2px; background: var(--line); }
  .acc-who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .acc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; }
  .acc-kind { font-size: 10px; color: var(--muted); }
  .acc-kind.ms { color: var(--ok); }
  .add-icon { width: 22px; height: 22px; display: grid; place-items: center; border-radius: 4px; background: var(--control); color: var(--muted); flex: none; }
  .avatar { width: 24px; height: 24px; display: grid; place-items: center; background: var(--control); border: 1px solid var(--line); }

  .toolbar {
    display: flex; align-items: center; gap: 7px; flex-wrap: wrap; flex: none; padding: 10px 15px;
    background: var(--bg); border-bottom: 1px solid var(--line);
  }
  .toolbar[hidden] { display: none; }
  .toolbar .search { flex: 1; max-width: 260px; }
  .toolbar button.on { background: var(--selected); border-color: var(--focus); }
  kbd { font: inherit; font-size: 10px; color: var(--faint); border: 1px solid var(--line); border-radius: 3px; padding: 1px 4px; }

  .shell { flex: 1; min-height: 0; display: grid; grid-template-columns: 168px minmax(0, 1fr); }
  .sidebar {
    min-width: 0; display: flex; flex-direction: column; gap: 3px; padding: 13px 8px; overflow-y: auto;
    background: var(--side); border-right: 1px solid var(--line);
  }
  .nav-label { color: var(--muted); padding: 12px 9px 5px; font-size: 11px; font-weight: 550; }
  .group-button {
    justify-content: flex-start; gap: 8px; width: 100%; min-height: 0; padding: 9px 8px; border: 0; border-radius: 4px;
    background: transparent; color: var(--muted); font-weight: 400; text-align: left;
  }
  .group-button:hover:not(:disabled) { background: var(--control); color: var(--text); }
  .group-button.on, .group-button.on:hover:not(:disabled) { background: var(--selected); color: var(--text); box-shadow: inset 2px 0 var(--focus); font-weight: 550; }
  .group-button.on :global(svg) { color: var(--accent); }
  .group-button .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .group-button .count { margin-left: auto; color: var(--muted); font-size: 11px; flex: none; font-variant-numeric: tabular-nums; }
  .nav-bottom { margin-top: auto; padding-top: 8px; border-top: 1px solid var(--line); }

  main { min-width: 0; min-height: 0; overflow: hidden; }
  .page { height: 100%; overflow: hidden; }
  .page[hidden] { display: none; }

  .statusbar {
    display: flex; align-items: center; justify-content: space-between; gap: 10px; flex: none; min-height: 30px; padding: 6px 13px;
    background: var(--side); border-top: 1px solid var(--line); color: var(--muted); font-size: 11px;
  }
  .status { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .status :global(svg) { color: var(--accent); }

  @media (max-width: 850px) {
    .shell { grid-template-columns: 145px minmax(0, 1fr); }
    .toolbar .search { max-width: 200px; }
    .color-label { display: none; }
  }
</style>
