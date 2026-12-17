<script lang="ts">
  import Accounts from "$lib/Accounts.svelte";
  import Instances, { type Activity } from "$lib/Instances.svelte";
  import Modpacks from "$lib/Modpacks.svelte";
  import Icon from "$lib/Icon.svelte";
  import Avatar from "$lib/Avatar.svelte";
  import type { AccountsView } from "$lib/api";
  import { getVersion } from "@tauri-apps/api/app";
  import { onMount } from "svelte";

  type Tab = "instances" | "modpacks" | "accounts";
  let tab = $state<Tab>("instances");
  let refreshKey = $state(0);
  let accounts = $state<AccountsView | null>(null);
  let activity = $state<Activity | null>(null);
  let instanceCount = $state(0);
  let version = $state("");
  onMount(() => {
    getVersion().then((v) => (version = v)).catch(() => {});
  });
  // Pide a Instancias que abra el log de una instancia (cambia en cada clic)
  let logRequest = $state<{ id: string; n: number } | null>(null);
  const active = $derived(accounts?.accounts.find((a) => a.active));

  const NAV: { id: Tab; label: string; icon: "grid" | "package" | "user" }[] = [
    { id: "instances", label: "Instancias", icon: "grid" },
    { id: "modpacks", label: "Modpacks", icon: "package" },
    { id: "accounts", label: "Cuentas", icon: "user" },
  ];

  function openActivity() {
    if (!activity) return;
    tab = "instances";
    logRequest = { id: activity.id, n: (logRequest?.n ?? 0) + 1 };
  }
</script>

<div class="app">
  <aside class="sidebar">
    <div class="brand">
      <span class="mark" aria-hidden="true"></span>
      <span class="word">Rust Launcher</span>
    </div>

    <nav aria-label="Secciones">
      {#each NAV as item (item.id)}
        <button class="nav" class:on={tab === item.id} aria-current={tab === item.id ? "page" : undefined} onclick={() => (tab = item.id)}>
          <Icon name={item.icon} size={18} />
          {item.label}
          {#if item.id === "instances" && instanceCount}<span class="count">{instanceCount}</span>{/if}
        </button>
      {/each}
    </nav>

    {#if activity}
      <div class="activity">
        <div class="label">Actividad</div>
        <button class="act" onclick={openActivity}>
          <span class="row"><span>{activity.label}</span>{#if activity.pct !== null}<span class="pct">{activity.pct}%</span>{/if}</span>
          {#if activity.pct !== null}<span class="bar"><div style:width={`${activity.pct}%`}></div></span>{/if}
          <span class="sub">{activity.name}</span>
        </button>
      </div>
    {/if}

    <div class="foot">
      <button class="who" onclick={() => (tab = "accounts")}>
        {#if active}
          <Avatar uuid={active.uuid} size={34} />
          <span class="who-text">
            <strong>{active.username}</strong>
            <span class="kind" class:ms={active.kind === "microsoft"}><span class="dot"></span>{active.kind === "microsoft" ? "Microsoft" : "Offline"}</span>
          </span>
        {:else}
          <span class="noacc"><Icon name="plus" /></span>
          <span class="who-text"><strong>Añadir cuenta</strong><span class="kind">Necesaria para jugar</span></span>
        {/if}
      </button>
      <div class="ver mono">{version ? `v${version} · ` : ""}Rust + Tauri</div>
    </div>
  </aside>

  <!-- Todas montadas para que los eventos del juego no se pierdan al cambiar de pestaña -->
  <main>
    <div class="view" hidden={tab !== "instances"}>
      <Instances
        hasAccount={!!active}
        {refreshKey}
        {logRequest}
        onactivity={(a) => (activity = a)}
        oncount={(n) => (instanceCount = n)}
        onaccounts={() => (tab = "accounts")}
      />
    </div>
    <div class="view" hidden={tab !== "modpacks"}>
      <Modpacks oninstalled={() => refreshKey++} />
    </div>
    <div class="view" hidden={tab !== "accounts"}>
      <Accounts onchange={(v) => (accounts = v)} />
    </div>
  </main>
</div>

<style>
  .app { display: flex; height: 100vh; overflow: hidden; }
  .sidebar {
    flex: 0 0 232px; display: flex; flex-direction: column; gap: 28px; padding: 20px 14px;
    background: var(--side); border-right: 2px solid #000; overflow-y: auto;
  }
  .brand { display: flex; align-items: center; gap: 10px; padding: 0 4px; }
  .word { font-family: var(--font-pixel); font-size: 19px; font-weight: 700; letter-spacing: 0.02em; }
  /* Bloque de césped visto de frente */
  .mark {
    width: 30px; height: 30px; flex: none;
    background: linear-gradient(#6fb043 0 34%, #7a5536 34%);
    box-shadow: inset 2px 2px 0 rgba(255, 255, 255, 0.25), inset -2px -2px 0 rgba(0, 0, 0, 0.4);
  }

  nav { display: flex; flex-direction: column; gap: 6px; }
  .nav {
    justify-content: flex-start; gap: 12px; height: 40px; padding: 0 12px; border-color: transparent;
    background: transparent; color: var(--muted); font-weight: 600; box-shadow: none;
  }
  .nav:hover:not(:disabled) { background: #222224; color: var(--text); }
  .nav.on, .nav.on:hover:not(:disabled) { background: var(--raised); border-color: #000; color: #fff; box-shadow: var(--bevel); }
  .nav.on :global(svg) { color: var(--accent-text); }
  .count { margin-left: auto; font-family: var(--font-mono); font-size: 12px; color: var(--accent-text); }

  .activity { display: flex; flex-direction: column; gap: 8px; }
  .activity .label { padding: 0 12px; }
  .act {
    height: auto; flex-direction: column; align-items: stretch; gap: 8px; padding: 10px;
    background: var(--surface); text-align: left; font-weight: 400;
  }
  .act .row { display: flex; justify-content: space-between; font-size: 13px; }
  .act .pct { color: var(--accent-text); font-family: var(--font-mono); font-size: 12px; }
  .act .sub { font-size: 12px; color: var(--muted); }

  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 10px; }
  .who { height: auto; justify-content: flex-start; gap: 10px; padding: 8px; text-align: left; font-weight: 400; }
  .noacc { width: 34px; height: 34px; display: grid; place-items: center; background: var(--slot); box-shadow: var(--sunken); color: var(--accent-text); }
  .who-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .who-text strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind { font-size: 12px; color: var(--muted); display: flex; align-items: center; gap: 6px; }
  .kind.ms { color: var(--ok); }
  .dot { width: 6px; height: 6px; background: currentColor; }
  .ver { font-size: 11px; color: var(--faint); padding: 0 12px; }

  main { flex: 1; min-width: 0; overflow: hidden; background: var(--dither); }
  .view { height: 100%; }
  .view[hidden] { display: none; }
</style>
