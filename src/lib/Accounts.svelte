<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Icon from "$lib/Icon.svelte";
  import Avatar from "$lib/Avatar.svelte";
  import Cloud from "$lib/Cloud.svelte";
  import { api, type AccountsView, type DeviceCode } from "$lib/api";

  let offlineName = $state("");
  let pending = $state<DeviceCode | null>(null);
  let expiresAt = $state(0);
  let now = $state(Date.now());
  let copied = $state(false);
  let error = $state("");
  let dataDir = $state("");

  // Compartida con la barra de título: el desplegable de la cuenta cambia la activa sin pasar por aquí.
  let { view = $bindable({ accounts: [], microsoft_available: false, sessions_unreadable: false }) }: { view?: AccountsView } = $props();

  const offlineValid = $derived(/^[A-Za-z0-9_]{3,16}$/.test(offlineName.trim()));
  const remaining = $derived(Math.max(0, Math.round((expiresAt - now) / 1000)));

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
    await run(() => api.addOffline(offlineName.trim()));
    if (!error) offlineName = "";
  }

  async function loginMicrosoft() {
    error = "";
    const timer = setInterval(() => (now = Date.now()), 1000);
    try {
      pending = await api.startMicrosoftLogin();
      expiresAt = Date.now() + pending.expires_in * 1000;
      await openUrl(pending.verification_uri);
      view = await api.finishMicrosoftLogin(pending);
    } catch (e) {
      error = String(e);
    } finally {
      clearInterval(timer);
      pending = null;
    }
  }

  async function copyCode() {
    if (!pending) return;
    await navigator.clipboard.writeText(pending.user_code);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  const mmss = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

  onMount(async () => {
    dataDir = await api.dataDir();
    await run(api.refreshActive);
  });
</script>

<div class="page">
  <header>
    <h1>Cuentas</h1>
    <p class="secondary">La cuenta activa es la que juega en todas las instancias</p>
  </header>

  {#if error}<p class="error">{error}</p>{/if}
  {#if view.sessions_unreadable}
    <p class="error" role="status">No se han podido abrir tus sesiones guardadas. Desbloquea el llavero del sistema (GNOME Keyring, KWallet…) y vuelve a abrir el launcher. Si ya no tienes ese llavero, inicia sesión otra vez.</p>
  {/if}

  {#if view.accounts.length === 0}
    <div class="empty panel">
      <Icon name="user" size={22} />
      <span>Todavía no hay cuentas. Añade una abajo para poder jugar.</span>
    </div>
  {:else}
    <ul class="accounts">
      {#each view.accounts as acc (acc.uuid)}
        <li class:active={acc.active}>
          <Avatar uuid={acc.uuid} size={40} />
          <span class="who">
            <strong>{acc.username}</strong>
            {#if acc.kind === "microsoft"}
              <span class="ok">Microsoft</span>
            {:else}
              <span class="muted">Offline · solo local y servidores sin premium</span>
            {/if}
          </span>
          {#if acc.active}
            <span class="tag">Activa</span>
          {:else}
            <button onclick={() => run(() => api.setActive(acc.uuid))}>Usar</button>
          {/if}
          <button class="icon danger" aria-label={`Quitar ${acc.username}`} title="Quitar" onclick={() => run(() => api.removeAccount(acc.uuid))}>
            <Icon name="trash" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="cards" id="add-account">
    <section class="panel card" aria-labelledby="ms-title">
      <div class="ch">
        <span class="ms" aria-hidden="true"><span></span><span></span><span></span><span></span></span>
        <h2 id="ms-title">Añadir cuenta Microsoft</h2>
      </div>

      {#if pending}
        <ol class="steps">
          <li class="done">
            <span class="num">1</span>
            <span>Abre <a href={pending.verification_uri} class="mono" onclick={(e) => { e.preventDefault(); openUrl(pending!.verification_uri); }}>{pending.verification_uri.replace(/^https?:\/\/(www\.)?/, "")}</a> en el navegador</span>
          </li>
          <li class="now">
            <span class="num">2</span>
            <span class="col">
              Escribe este código
              <span class="coderow">
                <code class="code">{pending.user_code}</code>
                <button class="icon copy" aria-label="Copiar código" title={copied ? "Copiado" : "Copiar"} onclick={copyCode}>
                  <Icon name={copied ? "check" : "copy"} size={18} />
                </button>
              </span>
            </span>
          </li>
          <li><span class="num">3</span><span>Inicia sesión y vuelve aquí</span></li>
        </ol>
        <div class="waiting">
          <Icon name="spinner" />
          Esperando confirmación…
          <span class="mono">caduca en {mmss(remaining)}</span>
        </div>
      {:else}
        <p class="muted">Necesaria para servidores oficiales y Realms. Se abre el navegador y solo tienes que escribir un código.</p>
        <button
          class="primary"
          onclick={loginMicrosoft}
          disabled={!view.microsoft_available}
          title={view.microsoft_available ? "" : "Falta configurar MC_LAUNCHER_MS_CLIENT_ID"}
        >
          Iniciar sesión con Microsoft
        </button>
        {#if !view.microsoft_available}
          <p class="muted small">Esta versión del launcher no tiene configurado el inicio de sesión de Microsoft.</p>
        {/if}
      {/if}
    </section>

    <form class="panel card" aria-labelledby="off-title" onsubmit={addOffline}>
      <div class="ch">
        <Icon name="user" size={22} />
        <h2 id="off-title">Cuenta offline</h2>
      </div>
      <p class="muted">Para jugar sin conexión o en servidores sin premium. No da acceso a servidores oficiales ni a Realms.</p>
      <label class="field">
        Nombre de jugador
        <input placeholder="Steve" bind:value={offlineName} maxlength="16" />
      </label>
      <div class="row">
        <span class="muted small">3–16 caracteres: letras, números y _</span>
        <button type="submit" disabled={!offlineValid}>Añadir</button>
      </div>
    </form>
  </div>

  <Cloud />

  {#if dataDir}<footer class="muted mono">Datos en {dataDir}</footer>{/if}
</div>

<style>
  .page { height: 100%; overflow-y: auto; padding: 14px max(26px, calc((100% - 980px) / 2)) 40px; display: flex; flex-direction: column; gap: 18px; }
  header { display: flex; flex-direction: column; gap: 4px; }
  .empty { display: flex; align-items: center; gap: 12px; padding: 16px; color: var(--muted); text-align: left; }

  .accounts { list-style: none; padding: 0; margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(400px, 1fr)); gap: 10px; }
  .accounts li { display: flex; align-items: center; gap: 14px; padding: 13px 14px; background: var(--surface); border: 2px solid transparent; border-radius: 14px; }
  .accounts li.active { border-color: var(--accent); }
  
  .who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; font-size: 12.5px; }
  .who strong { font-size: 15px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; }
  .tag { font-size: 12.5px; font-weight: 500; color: var(--accent); }
  .icon.danger { background: transparent; border-color: transparent; }

  .cards { scroll-margin-top: 20px; display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 12px; align-items: start; }
  .card { padding: 20px; display: flex; flex-direction: column; gap: 14px; }
  .card > p { line-height: 1.5; }
  .ch { display: flex; align-items: center; gap: 10px; color: var(--muted); }
  .ch h2 { font-size: 17px; color: var(--text); }
  .ms { width: 18px; height: 18px; display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }
  .ms span:nth-child(1) { background: #f25022; }
  .ms span:nth-child(2) { background: #7fba00; }
  .ms span:nth-child(3) { background: #00a4ef; }
  .ms span:nth-child(4) { background: #ffb900; }
  .small { font-size: 12px; }
  .row { display: flex; justify-content: space-between; align-items: center; gap: 12px; }

  .steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 12px; font-size: 13px; }
  .steps li { display: flex; gap: 10px; align-items: flex-start; color: var(--muted); }
  .steps li.done, .steps li.now { color: var(--text); }
  .num { flex: none; width: 20px; height: 20px; display: grid; place-items: center; font-size: 11px; font-weight: 600; border-radius: 4px; background: var(--control); color: var(--muted); }
  .done .num { background: var(--selected); color: var(--accent); }
  .now .num { background: var(--accent); color: var(--accent-ink); }
  .col { display: flex; flex-direction: column; gap: 8px; flex: 1; min-width: 0; }
  .coderow { display: flex; gap: 7px; }
  .code {
    flex: 1; text-align: center; padding: 12px 10px; border-radius: var(--radius); background: var(--side); border: 1px solid var(--line);
    font: 600 24px/1 var(--font-mono); letter-spacing: 0.14em; color: var(--accent); user-select: all;
  }
  .copy { min-width: 48px; }
  .waiting { display: flex; align-items: center; gap: 9px; padding: 12px 14px; border-radius: var(--radius); background: var(--side); font-size: 13px; color: var(--muted); }
  .waiting :global(svg) { color: var(--accent); }
  .waiting .mono { margin-left: auto; }
  footer { font-size: 12px; overflow-wrap: anywhere; }
</style>
