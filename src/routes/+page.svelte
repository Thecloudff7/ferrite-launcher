<script lang="ts">
  import Accounts from "$lib/Accounts.svelte";
  import Instances from "$lib/Instances.svelte";
  import Modpacks from "$lib/Modpacks.svelte";
  import type { AccountsView } from "$lib/api";

  let tab = $state<"instances" | "modpacks" | "accounts">("instances");
  let refreshKey = $state(0);
  let accounts = $state<AccountsView | null>(null);
  const active = $derived(accounts?.accounts.find((a) => a.active));
</script>

<main>
  <header>
    <h1>Rust Launcher</h1>
    <nav>
      <button class:on={tab === "instances"} onclick={() => (tab = "instances")}>Instancias</button>
      <button class:on={tab === "modpacks"} onclick={() => (tab = "modpacks")}>Modpacks</button>
      <button class:on={tab === "accounts"} onclick={() => (tab = "accounts")}>Cuentas</button>
    </nav>
    <button class="who" onclick={() => (tab = "accounts")}>
      {active ? `Jugando como ${active.username}` : "Añadir cuenta"}
    </button>
  </header>

  <!-- Ambos montados para que los eventos del juego no se pierdan al cambiar de pestaña -->
  <div hidden={tab !== "instances"}>
    <Instances hasAccount={!!active} {refreshKey} />
  </div>
  <div hidden={tab !== "modpacks"}>
    <Modpacks oninstalled={() => refreshKey++} />
  </div>
  <div hidden={tab !== "accounts"}>
    <Accounts onchange={(v) => (accounts = v)} />
  </div>
</main>

<style>
  main { max-width: 900px; margin: 0 auto; padding: 24px; }
  header { display: flex; align-items: center; gap: 16px; margin-bottom: 16px; }
  h1 { margin: 0; font-size: 1.5rem; }
  nav { display: flex; gap: 4px; flex: 1; }
  nav button { background: transparent; }
  nav button.on { background: #2b303b; }
  .who { color: #8fd18f; background: transparent; }
</style>
