<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import PixelIcon from "$lib/PixelIcon.svelte";
  import Icon from "$lib/Icon.svelte";
  import { STAGES, STAGE_ORDER, STEP_TITLES, percent } from "$lib/stages";
  import { gb, instLoader } from "$lib/format";
  import { type Instance, type LaunchProgress } from "$lib/api";

  let {
    instance,
    progress,
    running,
    lines,
    onback,
    onfolder,
    children,
  }: {
    instance: Instance;
    progress?: LaunchProgress;
    running: boolean;
    lines: string[];
    onback: () => void;
    onfolder: () => void;
    children?: Snippet;
  } = $props();

  type Level = "info" | "warn" | "error" | "launcher";
  type Filter = "all" | "info" | "warn" | "error";

  let filter = $state<Filter>("all");
  let follow = $state(true);
  let copied = $state(false);
  let box = $state<HTMLDivElement>();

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

  const steps = $derived(STAGE_ORDER.filter((s) => s !== "loader" || instance.loader));
  // Índice de la fase actual: con progreso, la suya; jugando, todas hechas
  const cur = $derived(progress ? steps.indexOf(progress.stage) : running ? steps.length : -1);
  const pct = $derived(progress ? percent(progress) : 0);
  const status = $derived(progress ? "prep" : running ? "play" : "done");

  $effect(() => {
    shown.length;
    if (follow) tick().then(() => box?.scrollTo(0, box.scrollHeight));
  });

  async function copy() {
    await navigator.clipboard.writeText(lines.join("\n"));
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<div class="launch">
  <header>
    <button class="ghost icon" aria-label="Volver a instancias" title="Volver" onclick={onback}><Icon name="back" size={18} /></button>
    <span class="slot hic"><PixelIcon seed={instance.id} size={44} radius={0} /></span>
    <div class="ttl">
      <div class="row">
        <h1>{instance.name}</h1>
        <span class={`pill ${status}`}><span class="dot"></span>{status === "prep" ? "Preparando" : status === "play" ? "En juego" : "Cerrado"}</span>
      </div>
      <div class="sub">
        <span class="mono ver">{instance.version}</span><span>{instLoader(instance).full}</span><span>·</span><span>{gb(instance.settings.max_memory_mb)}</span>
      </div>
    </div>
    <button onclick={onfolder}><Icon name="folder" />Carpeta</button>
    {@render children?.()}
  </header>

  {#if cur >= 0}
    <section class="panel progress" aria-label="Progreso">
      <div class="headline">
        {#if progress}
          <span class="big">{pct}<span class="unit">%</span></span>
          <span class="what">{STAGES[progress.stage]}</span>
          <span class="mono count">{progress.done.toLocaleString("es-ES")}/{progress.total.toLocaleString("es-ES")}</span>
        {:else}
          <span class="what ok">Juego en marcha</span>
        {/if}
      </div>
      <div class="segments">
        {#each steps as s, i (s)}
          <span class:done={i < cur}>{#if i === cur}<span style:width={`${pct}%`}></span>{/if}</span>
        {/each}
      </div>
      <ol class="steps">
        {#each steps as s, i (s)}
          <li class:done={i < cur} class:now={i === cur}>
            <span class="num">{#if i < cur}<Icon name="check" size={12} stroke={3} />{:else}{i + 1}{/if}</span>
            {STEP_TITLES[s]}
          </li>
        {/each}
        <li class:now={status === "play"}>
          <span class="num">{#if status === "play"}<Icon name="play" size={10} />{:else}{steps.length + 1}{/if}</span>
          Arrancar
        </li>
      </ol>
    </section>
  {/if}

  <section class="console" aria-label="Log del juego">
    <div class="bar-top">
      <span class="lt">Log</span>
      <div class="chips" role="group" aria-label="Filtrar">
        <button class:on={filter === "all"} onclick={() => (filter = "all")}>Todo</button>
        <button class:on={filter === "info"} onclick={() => (filter = "info")}>Info</button>
        <button class:on={filter === "warn"} onclick={() => (filter = "warn")}>Avisos <span class="w">{counts.warn}</span></button>
        <button class:on={filter === "error"} onclick={() => (filter = "error")}>Errores <span class="e">{counts.error}</span></button>
      </div>
      <label class="follow"><input type="checkbox" bind:checked={follow} />Seguir el final</label>
      <button class="small" onclick={copy} disabled={!lines.length}>{copied ? "Copiado" : "Copiar"}</button>
    </div>
    <div class="lines mono" bind:this={box}>
      {#each shown as l (l.i)}
        <div class={`l ${l.level}`}>{#if l.parts[0]}<span class="pre">{l.parts[0]}</span>{" "}{/if}<span class="msg">{l.parts[1]}</span></div>
      {:else}
        <div class="l empty">{running ? "Esperando salida del juego…" : "Sin líneas que mostrar."}</div>
      {/each}
      {#if running}<div class="l caret">▍</div>{/if}
    </div>
  </section>
</div>

<style>
  .launch { height: 100%; display: flex; flex-direction: column; gap: 16px; padding: 20px 24px; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 14px; }
  .hic { width: 56px; height: 56px; display: grid; place-items: center; flex: none; }
  .ttl { margin-right: auto; display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .ttl .row { display: flex; align-items: center; gap: 10px; }
  .ttl h1 { font-size: 24px; }
  .sub { display: flex; gap: 8px; font-size: 13px; color: var(--muted); }
  .ver { color: var(--text-2); }
  .pill { display: inline-flex; align-items: center; gap: 6px; font-family: var(--font-pixel); font-size: 13px; padding: 3px 8px; border: 2px solid #000; }
  .pill .dot { width: 6px; height: 6px; background: currentColor; }
  .pill.prep { color: var(--select); background: #2e2e14; }
  .pill.play { color: var(--ok); background: #1e3112; }
  .pill.done { color: var(--muted); background: var(--surface-2); }

  .progress { padding: 16px 18px; display: flex; flex-direction: column; gap: 14px; }
  .headline { display: flex; align-items: baseline; gap: 12px; }
  .big { font-family: var(--font-pixel); font-weight: 700; font-size: 34px; line-height: 1; color: var(--accent-text); }
  .unit { font-size: 18px; color: var(--muted); }
  .what { color: var(--text-2); }
  .count { margin-left: auto; font-family: var(--font-mono); font-size: 12px; color: var(--muted); }
  .segments { display: flex; gap: 4px; height: 14px; }
  .segments > span { flex: 1; padding: 2px; background: #0d0d0d; box-shadow: var(--sunken); overflow: hidden; }
  .segments > span > span { display: block; height: 100%; background: #80d838; box-shadow: inset 0 2px 0 #b7f27a; transition: width 0.2s; }
  .segments > span.done > span { width: 100%; }
  .segments > span.done { background: #80d838; box-shadow: inset 0 2px 0 #b7f27a; }
  .steps { margin: 0; padding: 0; list-style: none; display: flex; flex-wrap: wrap; gap: 6px; }
  .steps li {
    flex: 1 1 110px; display: flex; align-items: center; gap: 8px; padding: 6px 8px;
    background: var(--slot); box-shadow: var(--sunken); font-size: 13px; font-weight: 600; color: var(--faint);
  }
  .steps li.done, .steps li.now { color: var(--text); }
  .num {
    flex: none; width: 22px; height: 22px; display: grid; place-items: center;
    font-family: var(--font-mono); font-size: 11px; font-weight: 600; background: var(--surface-3); color: var(--muted);
  }
  .done .num { background: #2d6115; color: var(--ok); }
  .now .num { background: var(--accent); color: #fff; box-shadow: var(--bevel-accent); }

  .console { flex: 1; min-height: 240px; display: flex; flex-direction: column; border: 2px solid #000; overflow: hidden; background: #0b0b0c; }
  .bar-top { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 6px 8px 6px 12px; background: var(--surface-2); border-bottom: 2px solid #000; }
  .lt { font-family: var(--font-pixel); font-size: 15px; color: var(--text-2); margin-right: 10px; }
  .chips { display: flex; gap: 4px; }
  .chips button { height: 30px; padding: 0 10px; font-size: 12px; color: var(--muted); }
  .chips button:not(.on) { background: transparent; border-color: transparent; box-shadow: none; }
  .chips button.on, .chips button.on:hover:not(:disabled) { color: var(--text); }
  .chips .w { color: #ffd36b; }
  .chips .e { color: var(--danger); }
  .follow { margin-left: auto; display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); }
  .small { height: 30px; padding: 0 10px; font-size: 12px; }

  .lines { flex: 1; overflow: auto; padding: 10px 0; font-family: var(--font-mono); font-size: 12.5px; line-height: 1.7; }
  .l { padding: 0 14px; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text-2); }
  .l:hover { background: rgba(255, 255, 255, 0.03); }
  .pre { color: #75756e; }
  .l.warn .msg { color: #ffd36b; }
  .l.error .msg { color: var(--danger); }
  .l.launcher .msg { color: var(--ok); }
  .l.empty { color: var(--faint); }
  .caret { color: var(--accent-text); }
</style>
