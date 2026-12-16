<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, type AccountsView, type DeviceCode } from "$lib/api";

  let view = $state<AccountsView>({ accounts: [], microsoft_available: false });
  let offlineName = $state("");
  let pending = $state<DeviceCode | null>(null);
  let error = $state("");
  let dataDir = $state("");

  const active = $derived(view.accounts.find((a) => a.active));

  async function run(task: () => Promise<AccountsView>) {
    error = "";
    try {
      view = await task();
    } catch (e) {
      error = String(e);
    }
  }

  async function addOffline(ev: SubmitEvent) {
    ev.preventDefault();
    await run(() => api.addOffline(offlineName));
    if (!error) offlineName = "";
  }

  async function loginMicrosoft() {
    error = "";
    try {
      pending = await api.startMicrosoftLogin();
      await openUrl(pending.verification_uri);
      view = await api.finishMicrosoftLogin(pending);
    } catch (e) {
      error = String(e);
    } finally {
      pending = null;
    }
  }

  onMount(async () => {
    dataDir = await api.dataDir();
    await run(api.refreshActive);
  });
</script>

<main>
  <header>
    <h1>Rust Launcher</h1>
    <span class="who">{active ? `Jugando como ${active.username}` : "Sin cuenta"}</span>
  </header>

  <section class="card">
    <h2>Cuentas</h2>

    {#if view.accounts.length === 0}
      <p class="muted">Todavía no hay cuentas. Añade una abajo.</p>
    {/if}

    <ul>
      {#each view.accounts as acc (acc.uuid)}
        <li class:active={acc.active}>
          <img src={`https://mc-heads.net/avatar/${acc.uuid}/32`} alt="" width="32" height="32" />
          <div class="name">
            <strong>{acc.username}</strong>
            <small>{acc.kind === "microsoft" ? "Microsoft" : "Offline"}</small>
          </div>
          {#if !acc.active}
            <button onclick={() => run(() => api.setActive(acc.uuid))}>Usar</button>
          {/if}
          <button class="danger" onclick={() => run(() => api.removeAccount(acc.uuid))}>Quitar</button>
        </li>
      {/each}
    </ul>

    <div class="add">
      <button
        class="primary"
        onclick={loginMicrosoft}
        disabled={!view.microsoft_available || pending !== null}
        title={view.microsoft_available ? "" : "Falta configurar MC_LAUNCHER_MS_CLIENT_ID"}
      >
        Iniciar sesión con Microsoft
      </button>

      <form onsubmit={addOffline}>
        <input placeholder="Nombre offline" bind:value={offlineName} maxlength="16" />
        <button type="submit" disabled={!offlineName.trim()}>Añadir offline</button>
      </form>
    </div>

    {#if pending}
      <div class="code">
        <p>Abre <a href={pending.verification_uri} onclick={(e) => { e.preventDefault(); openUrl(pending!.verification_uri); }}>{pending.verification_uri}</a> e introduce este código:</p>
        <code>{pending.user_code}</code>
        <p class="muted">Esperando a que confirmes en el navegador…</p>
      </div>
    {/if}

    {#if error}
      <p class="error">{error}</p>
    {/if}
  </section>

  <footer class="muted">Datos en {dataDir}</footer>
</main>

<style>
  :global(body) {
    margin: 0;
    font-family: Inter, system-ui, sans-serif;
    background: #15171c;
    color: #e6e6e6;
  }
  main { max-width: 760px; margin: 0 auto; padding: 24px; }
  header { display: flex; justify-content: space-between; align-items: baseline; }
  h1 { margin: 0 0 16px; font-size: 1.6rem; }
  h2 { margin-top: 0; font-size: 1.1rem; }
  .who { color: #8fd18f; }
  .card { background: #1e2129; border-radius: 10px; padding: 20px; }
  ul { list-style: none; padding: 0; margin: 0 0 16px; }
  li { display: flex; align-items: center; gap: 12px; padding: 8px; border-radius: 8px; }
  li.active { background: #263026; }
  li img { border-radius: 4px; image-rendering: pixelated; }
  .name { flex: 1; display: flex; flex-direction: column; }
  small, .muted { color: #8a8f99; }
  .add { display: flex; flex-wrap: wrap; gap: 12px; align-items: center; }
  form { display: flex; gap: 8px; }
  input { background: #12141a; border: 1px solid #333846; color: inherit; border-radius: 6px; padding: 8px 10px; }
  button { background: #2b303b; border: 0; color: inherit; border-radius: 6px; padding: 8px 12px; cursor: pointer; }
  button:hover:not(:disabled) { background: #353b48; }
  button:disabled { opacity: 0.5; cursor: default; }
  button.primary { background: #3c8d3c; }
  button.primary:hover:not(:disabled) { background: #46a246; }
  button.danger:hover { background: #8d3c3c; }
  .code { margin-top: 16px; padding: 16px; border: 1px dashed #3c8d3c; border-radius: 8px; }
  .code code { font-size: 1.8rem; letter-spacing: 0.2em; }
  a { color: #7fb7ff; }
  .error { color: #ff7a7a; }
  footer { margin-top: 16px; font-size: 0.8rem; }
</style>
