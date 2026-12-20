<script lang="ts">
  import { tick } from "svelte";
  import InstanceIcon from "$lib/InstanceIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { STAGES, STAGE_ORDER, STEP_TITLES, percent } from "$lib/stages";
  import { gb, instLoader } from "$lib/format";
  import { lib } from "$lib/library.svelte";

  let { onback }: { onback: () => void } = $props();

  type Level = "info" | "warn" | "error" | "launcher";
  type Filter = "all" | "info" | "warn" | "error";

  let filter = $state<Filter>("all");
  let follow = $state(true);
  let copied = $state(false);
  let box = $state<HTMLDivElement>();

  const inst = $derived(lib.consoleInstance);
  const progress = $derived(inst ? lib.progress[inst.id] : undefined);
  const running = $derived(inst ? !!lib.running[inst.id] : false);
  const lines = $derived(inst ? (lib.logs[inst.id] ?? []) : []);
  // Instancias con registro en esta sesión, para cambiar de una a otra
  const withLogs = $derived(lib.instances.filter((i) => lib.logs[i.id]?.length || lib.running[i.id]));

  function level(line: string): Level {
    if (line.startsWith("[launcher]")) return "launcher";
    if (/\/(ERROR|FATAL)\]|\bERROR\b|Exception|^\s+at /.test(line)) return "error";
    if (/\/WARN\]|\bWARN(ING)?\b/.test(line)) return "warn";
    return "info";
  }

  // "[12:00:01] [Render thread/INFO]: mensaje" → prefijo atenuado + mensaje
  function split(line: string): [string, string] {
    const m = /^(\[[^\]]*\]\s*\[[^\]]*\]:?)\s?(.*)$/.exec(line);
    return m ? [m[1], m[2]] : ["", line];
  }

  const parsed = $derived(lines.map((l, i) => ({ i, level: level(l), parts: split(l) })));
  const counts = $derived({
    warn: parsed.filter((l) => l.level === "warn").length,
    error: parsed.filter((l) => l.level === "error").length,
  });
  const shown = $derived(
    filter === "all" ? parsed : parsed.filter((l) => (filter === "info" ? l.level === "info" || l.level === "launcher" : l.level === filter)),
  );

  const steps = $derived(STAGE_ORDER.filter((s) => s !== "loader" || inst?.loader));
  const cur = $derived(progress ? steps.indexOf(progress.stage) : running ? steps.length : -1);
  const pct = $derived(progress ? percent(progress) : 0);
  const stateLabel = $derived(progress ? "Preparando" : running ? "En juego" : lines.length ? "Cerrado" : "Sin ejecutar");

  $effect(() => {
    shown.length;
    if (follow) tick().then(() => box?.scrollTo(0, box.scrollHeight));
  });

  async function copy() {
    await navigator.clipboard.writeText(lines.join("\n"));
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function clear() {
    if (inst) lib.logs[inst.id] = [];
  }
</script>

<div class="console-page">
  <div class="top">
    <h1>Registro de ejecución</h1>
    <span class="grow"></span>
    {#if withLogs.length > 1}
      <label class="pick">
        <span class="sr-only">Instancia</span>
        <select value={inst?.id} onchange={(e) => (lib.consoleId = e.currentTarget.value)}>
          {#each withLogs as i (i.id)}<option value={i.id}>{i.name}</option>{/each}
        </select>
      </label>
    {/if}
    <button onclick={clear} disabled={!lines.length || running}><Icon name="trash" />Limpiar</button>
  </div>

  {#if inst}
    <section class="panel head" aria-label="Estado">
      <InstanceIcon id={inst.id} size={40} radius={5} />
      <div class="meta">
        <h2>{inst.name}</h2>
        <span class="secondary">Minecraft {inst.version} · {instLoader(inst).full} · {gb(inst.settings.max_memory_mb)}</span>
      </div>
      <span class={`state ${progress ? "prep" : running ? "play" : ""}`}>{stateLabel}</span>
      <button onclick={() => lib.openFolder(inst)}><Icon name="folder-open" />Carpeta</button>
    </section>

    {#if cur >= 0}
      <section class="progress" aria-label="Progreso">
        <div class="headline">
          {#if progress}
            <span class="secondary">{STAGES[progress.stage]} · {pct}%</span>
            <span class="tiny count">{progress.done.toLocaleString("es-ES")}/{progress.total.toLocaleString("es-ES")}</span>
          {:else}
            <span class="secondary ok">Juego en marcha</span>
          {/if}
        </div>
        <div class="bar" role="progressbar" aria-label="Progreso de la preparación" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
          <div style:width={`${progress ? ((cur + pct / 100) / steps.length) * 100 : 100}%`}></div>
        </div>
        <ol class="steps">
          {#each steps as s, i (s)}
            <li class:done={i < cur} class:now={i === cur}>
              {#if i < cur}<Icon name="check" size={12} stroke={2.4} />{:else}<span class="n">{i + 1}</span>{/if}{STEP_TITLES[s]}
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  {/if}

  <section class="log" aria-label="Registro">
    <div class="logbar">
      <div class="chips" role="group" aria-label="Filtrar">
        <button class:on={filter === "all"} onclick={() => (filter = "all")}>Todo</button>
        <button class:on={filter === "info"} onclick={() => (filter = "info")}>Info</button>
        <button class:on={filter === "warn"} onclick={() => (filter = "warn")}>Avisos <span class="w">{counts.warn}</span></button>
        <button class:on={filter === "error"} onclick={() => (filter = "error")}>Errores <span class="e">{counts.error}</span></button>
      </div>
      <span class="grow"></span>
      <label class="follow"><input type="checkbox" bind:checked={follow} />Seguir el final</label>
      <button onclick={copy} disabled={!lines.length}><Icon name="copy" />{copied ? "Copiado" : "Copiar"}</button>
    </div>
    <div class="lines" bind:this={box} aria-live="polite">
      {#each shown as l (l.i)}
        <div class={`l ${l.level}`}>{#if l.parts[0]}<span class="pre">{l.parts[0]}</span>{" "}{/if}<span class="msg">{l.parts[1]}</span></div>
      {:else}
        <div class="l muted">{running ? "Esperando salida del juego…" : "Aún no hay registro. Lanza una instancia para verlo aquí."}</div>
      {/each}
    </div>
  </section>

  <div><button onclick={onback}><Icon name="grid" />Volver a la biblioteca</button></div>
</div>

<style>
  .console-page { height: 100%; display: flex; flex-direction: column; gap: 14px; padding: 25px 24px; min-width: 0; }
  .top { display: flex; align-items: center; gap: 8px; }
  .grow { flex: 1; }
  .pick select { min-width: 200px; }

  .head { display: flex; align-items: center; gap: 12px; padding: 11px 13px; }
  .meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .meta h2 { font-size: 15px; letter-spacing: -0.2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .state { font-size: 11px; color: var(--muted); padding: 4px 8px; border: 1px solid var(--line); border-radius: 4px; }
  .state.prep { color: var(--accent); border-color: var(--focus); background: var(--selected); }
  .state.play { color: var(--ok); }

  .progress { display: flex; flex-direction: column; gap: 8px; }
  .headline { display: flex; align-items: baseline; gap: 10px; }
  .count { margin-left: auto; font-variant-numeric: tabular-nums; }
  .steps { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 14px; font-size: 11px; color: var(--muted); }
  .steps li { display: flex; align-items: center; gap: 5px; }
  .steps li.done { color: var(--text); }
  .steps li.done :global(svg) { color: var(--accent); }
  .steps li.now { color: var(--accent); font-weight: 600; }
  .n { font-variant-numeric: tabular-nums; }

  .log { flex: 1; min-height: 200px; display: flex; flex-direction: column; background: var(--side); border: 1px solid var(--line); border-radius: 4px; overflow: hidden; }
  .logbar { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; padding: 6px 8px; background: var(--surface); border-bottom: 1px solid var(--line); }
  .chips { display: flex; gap: 3px; }
  .chips button { min-height: 28px; padding: 4px 9px; background: transparent; border-color: transparent; color: var(--muted); font-weight: 500; }
  .chips button.on { background: var(--selected); border-color: var(--focus); color: var(--text); }
  .chips .w { color: var(--warn); }
  .chips .e { color: var(--danger); }
  .follow { display: flex; align-items: center; gap: 7px; font-size: 12px; color: var(--muted); }
  .logbar > button { min-height: 28px; padding: 4px 9px; }

  .lines { flex: 1; overflow: auto; padding: 12px 0; font: 12px/1.75 var(--font-mono); color: #cdd5c9; }
  .l { padding: 0 15px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .l:hover { background: #ffffff06; }
  .pre { color: #7d8285; }
  .l.warn .msg { color: var(--warn); }
  .l.error .msg { color: var(--danger); }
  .l.launcher .msg { color: var(--accent); }
</style>
