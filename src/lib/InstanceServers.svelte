<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "$lib/Icon.svelte";
  import { instancesApi as api, type ServerEntry } from "$lib/api";

  /** Editor de `servers.dat` de la instancia: añadir, renombrar, reordenar y borrar. */
  let { id, running }: { id: string; running: boolean } = $props();

  type Row = { key: number; index: number | null; name: string; ip: string };
  let rows = $state<Row[]>([]);
  let saved = $state("[]");
  let loaded = $state(false);
  let error = $state("");
  let busy = $state(false);
  let next = 0;

  const snapshot = (r: Row[]) => JSON.stringify(r.map((x) => [x.index, x.name, x.ip]));
  const dirty = $derived(loaded && snapshot(rows) !== saved);
  const invalid = $derived(rows.some((r) => !r.ip.trim()));

  function fill(list: ServerEntry[]) {
    rows = list.map((s) => ({ key: next++, index: s.index, name: s.name, ip: s.ip }));
    saved = snapshot(rows);
  }

  onMount(async () => {
    try {
      fill(await api.servers(id));
    } catch (e) {
      error = String(e);
    }
    loaded = true;
  });

  function add() {
    rows.push({ key: next++, index: null, name: "", ip: "" });
  }
  function move(i: number, d: number) {
    const j = i + d;
    if (j < 0 || j >= rows.length) return;
    [rows[i], rows[j]] = [rows[j], rows[i]];
  }
  function remove(i: number) {
    rows.splice(i, 1);
  }

  async function save() {
    busy = true;
    error = "";
    try {
      fill(await api.saveServers(id, rows.map((r) => ({ index: r.index, name: r.name, ip: r.ip }))));
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }

  async function reload() {
    error = "";
    try {
      fill(await api.servers(id));
    } catch (e) {
      error = String(e);
    }
  }

  // Dentro del formulario del editor, Intro no debe guardar la instancia entera.
  const noSubmit = (e: KeyboardEvent) => e.key === "Enter" && e.preventDefault();
</script>

<div class="bar-row">
  <h3>Servidores</h3>
  <span class="tiny">{loaded ? `${rows.length} guardado${rows.length === 1 ? "" : "s"} en servers.dat` : ""}</span>
  <span class="grow"></span>
  <button type="button" onclick={add} disabled={running}><Icon name="plus" />Añadir servidor</button>
</div>
{#if running}<p class="tiny">Cierra el juego para editar los servidores: Minecraft reescribe el archivo al salir.</p>{/if}

{#if !loaded}
  <p class="empty">Cargando…</p>
{:else if rows.length === 0}
  <p class="empty">Esta instancia aún no tiene servidores. Añade uno con su dirección (por ejemplo <span class="mono">mc.ejemplo.net</span>).</p>
{:else}
  <ul class="servers">
    {#each rows as r, i (r.key)}
      <li>
        <span class="order">
          <button type="button" class="ghost icon" aria-label="Subir" disabled={running || i === 0} onclick={() => move(i, -1)}><Icon name="chevron-up" size={14} /></button>
          <button type="button" class="ghost icon" aria-label="Bajar" disabled={running || i === rows.length - 1} onclick={() => move(i, 1)}><Icon name="chevron-down" size={14} /></button>
        </span>
        <input bind:value={r.name} placeholder="Nombre" maxlength="80" disabled={running} onkeydown={noSubmit} aria-label="Nombre del servidor" />
        <input class="mono" class:bad={!r.ip.trim()} bind:value={r.ip} placeholder="dirección:puerto" spellcheck="false" autocomplete="off" disabled={running} onkeydown={noSubmit} aria-label="Dirección del servidor" />
        <button type="button" class="ghost icon danger" aria-label="Borrar servidor" disabled={running} onclick={() => remove(i)}><Icon name="trash" size={14} /></button>
      </li>
    {/each}
  </ul>
{/if}

{#if dirty}
  <div class="bar-row">
    <button type="button" class="primary" onclick={save} disabled={busy || running || invalid}><Icon name={busy ? "spinner" : "save"} />Guardar servidores</button>
    <button type="button" onclick={reload} disabled={busy}>Descartar</button>
    {#if invalid}<span class="tiny">Todos los servidores necesitan una dirección.</span>{/if}
  </div>
{/if}
{#if error}<p class="message error" role="alert"><Icon name="alert" />{error}</p>{/if}
<p class="tiny">Se guarda en <span class="mono">servers.dat</span>; la versión anterior queda en <span class="mono">servers.dat_old</span>. Esto es independiente de «Guardar cambios».</p>

<style>
  .bar-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .grow { flex: 1; }
  .servers { list-style: none; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius); overflow: hidden; }
  .servers li { display: grid; grid-template-columns: auto minmax(0, 1fr) minmax(0, 1.2fr) auto; align-items: center; gap: 8px; padding: 7px 9px; background: var(--bg); border-bottom: 1px solid var(--line); }
  .servers li:last-child { border-bottom: 0; }
  .order { display: flex; flex-direction: column; }
  .order button { min-height: 0; padding: 1px 4px; }
  input.bad { border-color: var(--danger, #e5534b); }
  .empty { padding: 30px 12px; }
  .message { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }
</style>
