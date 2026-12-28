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
  import { lib } from "$lib/library.svelte";
  import { BIOMES } from "$lib/island";
  import { islands } from "$lib/islands.svelte";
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
  // macOS conserva los semáforos nativos sobre la barra; Windows y Linux usan los botones propios.
  const isMac = /Mac/i.test(navigator.userAgent);

  const NAV = [
    ["library", "Biblioteca"],
    ["console", "Consola"],
    ["stats", "Estadísticas"],
    ["settings", "Ajustes"],
  ] as const;
  /** Mods y Copias cuelgan de la biblioteca. */
  const section = $derived(page === "content" || page === "backups" ? "library" : page);

  /** El mundo de la instancia llega hasta arriba y la barra de título flota encima. */
  const world = $derived(page === "library" && lib.layout === "world" && lib.instances.length > 0);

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
  // El tono oscuro del mundo elegido tiñe toda la app con la paleta «Según la instancia»
  $effect(() => {
    const biome = current && islands.of(current.id).biome;
    document.documentElement.style.setProperty("--ink", (BIOMES.find((b) => b.id === biome) ?? BIOMES[0]).ink);
  });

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
      tick().then(() => searchBox?.focus());
    } else if (e.key === "Escape" && accountMenuOpen) {
      accountMenuOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onkey} onclick={() => (accountMenuOpen = false)} />

<div class="app" class:world>
  <!-- La barra hace de barra de título: se arrastra desde cualquier hueco y doble clic maximiza -->
  <header class="titlebar" class:mac={isMac} data-tauri-drag-region="deep">
    <div class="brand"><img class="brand-logo" src="/brand/ferrite-logo.png" alt="Ferrite Launcher" draggable="false" /></div>
    <nav class="mainnav" aria-label="Navegación principal">
      {#each NAV as [id, label] (id)}
        <button class:on={section === id} aria-current={section === id ? "page" : undefined} onclick={() => (page = id)}>
          {label}
          {#if id === "console" && act}<span class="pulse" title={act.label}></span>{/if}
        </button>
      {/each}
    </nav>
    <div class="right">
    {#if page === "library"}
      <label class="search" data-tauri-drag-region="false">
        <Icon name="search" />
        <span class="sr-only">Buscar instancias</span>
        <input bind:this={searchBox} bind:value={lib.query} placeholder="Buscar instancias" />
        <kbd>Ctrl K</kbd>
      </label>
    {/if}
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

  <!-- Todas montadas: los eventos del juego y las búsquedas no se pierden al cambiar de página -->
    <main>
      <div class="page" hidden={page !== "library"}>
        <Instances
          hasAccount={!!active}
          active={page === "library" && !creating && !editing}
          onedit={(i, section = "version") => { editSection = section; editing = i; }}
          onbackups={(i) => { lib.selectedId = i.id; page = "backups"; }}
          onmods={(i) => { lib.selectedId = i.id; page = "content"; }}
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

  <div class="toasts" aria-live="polite">
    {#if act && page !== "library" && page !== "console"}
      <button class="toast" onclick={() => { lib.consoleId = act.id; page = "console"; }}>
        <Icon name={act.pct === null ? "play" : "spinner"} size={14} />{act.name}: {act.label}{act.pct !== null ? ` · ${act.pct}%` : ""}
      </button>
    {/if}
    {#if toast}<span class="toast">{toast}</span>{/if}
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

  .titlebar {
    display: grid; grid-template-columns: auto auto minmax(0, 1fr); align-items: center; gap: 34px;
    height: 56px; flex: none; padding-left: 26px; border-bottom: 1px solid var(--line); user-select: none; -webkit-user-select: none;
  }
  .titlebar.mac { padding-left: 84px; padding-right: 16px; }
  .brand-logo { height: 30px; width: auto; display: block; }
  .mainnav { display: flex; gap: 24px; }
  .mainnav button { min-height: 36px; padding: 0; border: 0; background: transparent; color: var(--muted); font: 600 18px/1 var(--font-title); }
  .mainnav button:hover:not(:disabled) { background: transparent; color: var(--text); }
  .mainnav button.on, .mainnav button.on:hover:not(:disabled) { color: var(--accent); }
  .world .titlebar { position: absolute; inset: 0 0 auto; z-index: 10; border-color: transparent; }
  .world .mainnav button { color: #ffffffd0; }
  .world .mainnav button.on, .world .mainnav button:hover:not(:disabled) { color: #fff; }
  .world .search { --edge: transparent; --muted: #ffffffd0; --faint: #ffffffb8; background: #0006; }
  .world .right :global(.window-controls) { --muted: #fff; --control: #ffffff30; --text: #fff; }
  .world .profile { color: #fff; }
  .world .profile.on, .world .profile:hover:not(:disabled) { background: #ffffff26; }
  .pulse { width: 7px; height: 7px; border-radius: 2px; background: var(--ok); }
  .right { display: flex; align-items: center; justify-content: flex-end; gap: 6px; align-self: stretch; min-width: 0; }

  .search { flex: 0 1 270px; margin-right: 8px; }
  kbd { font: inherit; font-size: 12px; color: var(--faint); white-space: nowrap; }
  @media (max-width: 1120px) {
    kbd { display: none; }
  }

  .account-control { position: relative; flex: none; }
  .profile { gap: 9px; max-width: 220px; padding: 4px 10px 4px 5px; color: var(--text); }
  .profile.on { background: var(--control); }
  .profile-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .avatar { width: 28px; height: 28px; display: grid; place-items: center; border-radius: var(--radius); background: var(--control); }
  .account-menu {
    position: absolute; right: 0; top: 46px; z-index: 20; min-width: 250px; padding: 7px;
    display: flex; flex-direction: column; gap: 2px;
    background: var(--control); border: 1px solid var(--edge); border-radius: var(--radius); box-shadow: var(--shadow);
  }
  .account-menu button { justify-content: flex-start; gap: 10px; padding: 8px 9px; border: 0; border-radius: var(--radius); background: transparent; font-weight: 400; text-align: left; }
  .account-menu button:hover:not(:disabled) { background: var(--control-hover); }
  .account-menu button.on > :global(svg) { color: var(--accent); }
  .menu-label { padding: 6px 9px 4px; color: var(--muted); font-size: 12px; }
  .menu-sep { height: 1px; margin: 5px 4px; background: var(--control-hover); }
  .acc-who { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .acc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .acc-kind { font-size: 12px; color: var(--muted); }
  .acc-kind.ms { color: var(--ok); }
  .add-icon { width: 22px; height: 22px; display: grid; place-items: center; color: var(--muted); flex: none; }

  main { flex: 1; min-width: 0; min-height: 0; overflow: hidden; }
  .page { height: 100%; overflow: hidden; }
  .page[hidden] { display: none; }

  .toasts { position: fixed; left: 26px; bottom: 20px; z-index: 40; display: flex; flex-direction: column; align-items: flex-start; gap: 8px; pointer-events: none; }
  .toast { display: flex; align-items: center; gap: 9px; min-height: 40px; max-width: 60vw; padding: 8px 16px; border-radius: var(--radius); background: var(--text); color: var(--bg); font-weight: 500; box-shadow: var(--shadow); }
  button.toast { pointer-events: auto; }
  button.toast:hover:not(:disabled) { background: #fff; }
</style>
