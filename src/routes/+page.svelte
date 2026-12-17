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
      <span class="mark" aria-hidden="true">
        <span></span><span class="d"></span><span></span>
        <span class="d"></span><span class="o"></span><span class="d"></span>
        <span></span><span class="d"></span><span class="g"></span>
      </span>
      <span class="word"><span class="pixel">RUST</span><span class="sub">launcher</span></span>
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
    background: var(--side); border-right: 1px solid var(--line); overflow-y: auto;
  }
  .brand { display: flex; align-items: center; gap: 10px; padding: 0 8px; }
  .word { display: flex; flex-direction: column; line-height: 1; gap: 3px; }
  .word .pixel { font-size: 18px; letter-spacing: 0.08em; color: var(--text); }
  .word .sub { font-family: var(--font-mono); font-size: 11px; color: var(--muted); letter-spacing: 0.12em; }
  .mark { width: 30px; height: 30px; display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; filter: drop-shadow(2px 2px 0 rgba(0, 0, 0, 0.5)); }
  .mark span { background: var(--accent); }
  .mark .d { background: #b9773a; }
  .mark .o { background: #2c3531; }
  .mark .g { background: var(--ok); }

  nav { display: flex; flex-direction: column; gap: 2px; }
  .nav {
    justify-content: flex-start; gap: 12px; height: 38px; padding: 0 12px; border: 0;
    background: transparent; color: var(--muted); font-weight: 500; box-shadow: none;
  }
  .nav:hover:not(:disabled) { background: #1a201d; color: var(--text); border: 0; }
  .nav.on, .nav.on:hover:not(:disabled) { background: var(--surface-2); color: var(--text); font-weight: 600; box-shadow: inset 3px 0 0 var(--accent); }
  .nav:active:not(:disabled) { transform: none; }
  .nav.on :global(svg) { color: var(--accent); }
  .count { margin-left: auto; font-family: var(--font-mono); font-size: 12px; color: var(--muted); }

  .activity { display: flex; flex-direction: column; gap: 8px; }
  .activity .label { padding: 0 12px; }
  .act {
    height: auto; flex-direction: column; align-items: stretch; gap: 8px; padding: 12px;
    background: transparent; text-align: left; box-shadow: none; border-style: dashed;
  }
  .act .row { display: flex; justify-content: space-between; font-size: 13px; }
  .act .pct { color: var(--accent); font-family: var(--font-pixel); font-size: 11px; }
  .act .bar { height: 4px; }
  .act .sub { font-size: 12px; color: var(--muted); }

  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 10px; }
  .who { height: auto; justify-content: flex-start; gap: 10px; padding: 10px; border-radius: var(--r); text-align: left; }
  .noacc { width: 34px; height: 34px; border-radius: var(--r); display: grid; place-items: center; background: var(--surface-2); color: var(--accent); }
  .who-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .who-text strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind { font-size: 12px; color: var(--muted); display: flex; align-items: center; gap: 6px; }
  .kind.ms { color: var(--ok); }
  .dot { width: 6px; height: 6px; border-radius: 3px; background: currentColor; }
  .ver { font-size: 11px; color: var(--faint); padding: 0 12px; }
  .who { box-shadow: none; background: var(--surface); }

  main { flex: 1; min-width: 0; overflow: hidden; background: var(--dither); }
  .view { height: 100%; }
  .view[hidden] { display: none; }
</style>
