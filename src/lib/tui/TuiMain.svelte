<script lang="ts">
  // Pantalla principal del modo terminal: árbol de instancias, ficha, registro y línea de órdenes.
  // Comparte aspecto y teclas con la versión de Ferrite para la terminal.
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { instancesApi as api, statsApi, type Account, type Instance, type StatsItem } from "$lib/api";
  import { ago, date, duration, gb, instLoader } from "$lib/format";
  import { ALL, lib, NO_GROUP } from "$lib/library.svelte";
  import { level, split } from "$lib/log";
  import { percent, STAGES } from "$lib/stages";
  import { THEMES, type ThemeId } from "$lib/theme";
  import { updater } from "$lib/updater.svelte";
  import { COMMANDS, complete, NAMES, parse, type CommandName } from "./commands";
  import type { TuiPage } from "./TuiBar.svelte";
  import TuiPixels from "./TuiPixels.svelte";
  import { busyKeyboard, tui } from "./tui.svelte";

  let {
    accounts,
    accountError,
    toast,
    visible,
    theme = $bindable(),
    onopen,
    onedit,
    oncreate,
    onaccount,
  }: {
    accounts: Account[];
    accountError: string;
    toast: string;
    visible: boolean;
    theme: ThemeId;
    onopen: (page: TuiPage) => void;
    onedit: (inst: Instance) => void;
    oncreate: () => void;
    onaccount: (uuid: string) => void;
  } = $props();

  // ---- Árbol: grupos por orden alfabético y «Sin grupo» al final ----
  let collapsed = $state<string[]>(readCollapsed());
  /** Grupo bajo el cursor; `null` si está sobre una instancia. */
  let onGroup = $state<string | null>(null);

  const byName = (a: Instance, b: Instance) => a.name.localeCompare(b.name, "es", { numeric: true });
  const groups = $derived(
    [...lib.groupNames, ""]
      .map((id) => ({ id, items: lib.visible.filter((i) => (i.group ?? "") === id).sort(byName) }))
      .filter((g) => g.items.length)
      // Al filtrar se abre todo, para no esconder resultados
      .map((g) => ({ ...g, open: !!lib.query || !collapsed.includes(g.id) })),
  );
  type Row = { group: string; inst: Instance | null };
  const rows = $derived<Row[]>(
    groups.flatMap((g) => [{ group: g.id, inst: null }, ...(g.open ? g.items.map((inst) => ({ group: g.id, inst })) : [])]),
  );
  const at = $derived(rows.findIndex((r) => (onGroup === null ? r.inst?.id === lib.selectedId : !r.inst && r.group === onGroup)));
  const inst = $derived(rows[at]?.inst ?? undefined);
  /** Posición de la instancia elegida, sin contar los grupos. */
  const place = $derived(inst ? rows.slice(0, at + 1).filter((r) => r.inst).length : 0);
  const group = $derived(groups.find((g) => g.id === onGroup));

  const progress = $derived(inst ? lib.progress[inst.id] : undefined);
  const running = $derived(!!inst && !!lib.running[inst.id]);
  const loader = $derived(inst ? instLoader(inst) : null);
  const active = $derived(accounts.find((a) => a.active));

  function readCollapsed(): string[] {
    try {
      const v = JSON.parse(localStorage.getItem("tui-collapsed") ?? "[]");
      return Array.isArray(v) ? v : [];
    } catch {
      return [];
    }
  }

  function fold(id: string, close: boolean) {
    collapsed = close ? [...new Set([...collapsed, id])] : collapsed.filter((g) => g !== id);
    localStorage.setItem("tui-collapsed", JSON.stringify(collapsed));
    if (close) onGroup = id;
  }

  function go(row: Row | undefined) {
    if (!row) return;
    onGroup = row.inst ? null : row.group;
    if (row.inst) lib.selectedId = row.inst.id;
  }

  const move = (by: number) => go(rows[Math.max(0, Math.min(rows.length - 1, at + by))]);

  // El cursor siempre está en algún sitio: si su fila desaparece, va a la primera instancia
  $effect(() => {
    if (at < 0 && rows.length) go(rows.find((r) => r.inst) ?? rows[0]);
  });

  let tree = $state<HTMLDivElement>();
  $effect(() => {
    at;
    tick().then(() => tree?.querySelector(".cursor")?.scrollIntoView({ block: "nearest" }));
  });

  // ---- Registro ----
  let logBox = $state<HTMLDivElement>();
  let follow = true;
  const log = $derived((inst ? (lib.logs[inst.id] ?? []) : []).slice(-400).map((l) => ({ level: level(l), parts: split(l) })));
  $effect(() => {
    inst?.id;
    follow = true;
  });
  $effect(() => {
    log.length;
    tick().then(() => { if (follow) logBox?.scrollTo(0, logBox.scrollHeight); });
  });
  const onscroll = () => { if (logBox) follow = logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 30; };

  // ---- Tiempo jugado ----
  let stats = $state<StatsItem[]>([]);
  const total = $derived(stats.reduce((n, s) => n + s.total_secs, 0));
  const keyOf = (i: Instance) => i.cloud_id ?? i.id;
  const played = $derived(inst ? (stats.find((s) => s.key === keyOf(inst))?.total_secs ?? 0) : 0);
  const top = $derived(
    [...stats]
      .sort((a, b) => b.total_secs - a.total_secs)
      .slice(0, 5)
      .map((s) => ({ ...s, name: lib.instances.find((i) => keyOf(i) === s.key)?.name ?? s.name ?? s.key })),
  );

  onMount(() => {
    lib.group = ALL;
    lib.query = "";
    say(`Has entrado en el modo terminal. Con ? ves las teclas y con q vuelves al Ferrite de siempre.`);
    const load = () => statsApi.get().then((s) => (stats = s.items)).catch(() => {});
    load();
    // El tiempo se guarda justo después de cerrarse el juego
    const un = listen("game-exit", () => setTimeout(load, 600));
    return () => {
      lib.query = "";
      clearTimeout(timer);
      un.then((f) => f());
    };
  });

  // ---- Línea de estado: errores, avisos y, si no hay nada, la cuenta ----
  let said = $state<{ text: string; bad: boolean } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string, bad = false) {
    said = { text, bad };
    clearTimeout(timer);
    timer = setTimeout(() => (said = null), 7000);
  }

  const failure = $derived(lib.error || accountError);
  let seenFailure = $state("");
  $effect(() => {
    if (!failure) seenFailure = "";
  });
  const status = $derived.by(() => {
    if (failure && failure !== seenFailure) return { text: failure, bad: true };
    if (said) return said;
    if (updater.phase === "checking") return { text: "Buscando actualizaciones…", bad: false };
    if (toast) return { text: toast, bad: false };
    return null;
  });

  // ---- Línea de órdenes, filtro y confirmaciones ----
  let input = $state<{ kind: ":" | "/"; value: string } | null>(null);
  let confirm = $state<{ text: string; run: () => void } | null>(null);
  let help = $state(false);
  let inLog = $state(false);
  const hints = $derived(input?.kind === ":" && !/\s/.test(input.value.trimStart()) ? complete(input.value) : []);

  function open(kind: ":" | "/") {
    help = false;
    input = { kind, value: kind === "/" ? lib.query : "" };
  }

  /** Con cada letra del filtro, el cursor va a una instancia que coincida. */
  function onfilter() {
    onGroup = null;
    if (!lib.visible.some((i) => i.id === lib.selectedId)) go(rows.find((r) => r.inst));
  }

  function focus(el: HTMLInputElement) {
    el.focus();
  }

  function oninput(e: KeyboardEvent) {
    if (!input) return;
    if (e.key === "Escape") {
      if (input.kind === "/") lib.query = "";
      input = null;
    } else if (e.key === "Enter") {
      const { kind, value } = input;
      input = null;
      if (kind === ":") execute(value);
    } else if (e.key === "Tab") {
      if (hints.length) input.value = `${hints[0]} `;
    } else if (e.key === "Backspace" && input.kind === ":" && !input.value) {
      input = null;
    } else return;
    e.preventDefault();
    // El Escape no debe llegar a lo que haya debajo
    e.stopPropagation();
  }

  function execute(text: string) {
    const cmd = parse(text);
    if (!cmd) return;
    if ("error" in cmd) say(cmd.error, true);
    else run(cmd.name, cmd.arg);
  }

  const same = (a: string, b: string) => a.localeCompare(b, "es", { sensitivity: "base" }) === 0;

  function run(name: CommandName, arg = "") {
    switch (name) {
      case "nueva": return oncreate();
      case "estadisticas": return onopen("stats");
      case "ajustes": return onopen("settings");
      case "cuentas": return onopen("accounts");
      case "ayuda": help = true; return;
      case "salir": return tui.set(false);
      case "actualizar":
        updater.check().then(() => {
          if (updater.managed) say("Ferrite se actualiza con tu gestor de paquetes");
          else if (updater.phase === "uptodate") say("Ya tienes la última versión");
          else if (updater.phase === "error") say(`No se pudo buscar: ${updater.error}`, true);
        });
        return;
      case "paleta": {
        const i = THEMES.findIndex((t) => t.id === theme);
        const next = arg ? THEMES.find((t) => same(t.name.slice(0, arg.length), arg)) : THEMES[(i + 1) % THEMES.length];
        if (!next) return say(`Las paletas son ${THEMES.map((t) => t.name).join(", ")}`, true);
        theme = next.id;
        return say(`Paleta: ${next.name}`);
      }
      case "cuenta": {
        if (!arg) return onopen("accounts");
        const acc = accounts.find((a) => same(a.username, arg));
        if (!acc) return say(`No hay ninguna cuenta «${arg}»`, true);
        if (!acc.active) onaccount(acc.uuid);
        return;
      }
    }

    // El resto necesita una instancia
    const i = inst;
    if (!i) return say("Elige antes una instancia", true);
    const live = !!lib.running[i.id];
    switch (name) {
      case "jugar":
        if (live) return say(`«${i.name}» ya está en marcha`, true);
        if (!active) return onopen("accounts");
        lib.play(i);
        return;
      case "matar":
        if (!live || lib.progress[i.id]) return say(`«${i.name}» no está en juego`, true);
        confirm = { text: `¿Cerrar «${i.name}» a la fuerza? Lo que no esté guardado se pierde.`, run: () => lib.kill(i) };
        return;
      case "editar": return onedit(i);
      case "mods": return onopen("content");
      case "copias": return onopen("backups");
      case "registro": lib.consoleId = i.id; return onopen("console");
      case "carpeta": lib.openFolder(i); return;
      case "favorita": lib.toggleFavorite(i); return;
      case "renombrar":
        if (!arg) return say("Falta el nombre: renombrar <nombre>", true);
        lib.guard(async () => { lib.instances = await api.update(i.id, { name: arg }); });
        return;
      case "grupo":
        lib.guard(async () => { lib.instances = await api.update(i.id, { group: arg }); });
        return;
      case "copiar":
        if (live) return say("Cierra el juego antes de copiarla", true);
        lib.guard(async () => {
          lib.adopt(await api.copy(i.id, arg || `${i.name} (copia)`));
          onGroup = null;
          say("Instancia duplicada");
        });
        return;
      case "borrar":
        if (live) return say("Cierra el juego antes de borrarla", true);
        confirm = { text: `¿Borrar «${i.name}» con sus mundos y sus mods? No se puede deshacer.`, run: () => lib.remove(i) };
        return;
    }
  }

  // ---- Teclas ----
  const KEYS: Record<string, CommandName> = {
    x: "matar", e: "editar", m: "mods", b: "copias", n: "nueva", f: "favorita", o: "carpeta", D: "borrar",
    a: "cuentas", t: "paleta", "?": "ayuda", q: "salir",
  };

  function onkey(e: KeyboardEvent) {
    if (!visible) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !document.querySelector(".backdrop")) {
      e.preventDefault();
      return open("/");
    }
    if (e.ctrlKey || e.metaKey || e.altKey || busyKeyboard(e)) return;
    if (["Shift", "CapsLock", "AltGraph"].includes(e.key)) return;
    if (confirm) {
      const { run } = confirm;
      confirm = null;
      e.preventDefault();
      if (e.key.toLowerCase() === "s") run();
      return;
    }
    if (help) {
      help = false;
      e.preventDefault();
      return;
    }
    if (e.key === ":" || e.key === "/") open(e.key);
    else if (e.key === "Tab") inLog = !inLog;
    else if (e.key === "Escape") {
      said = null;
      seenFailure = failure;
      lib.query = "";
      inLog = false;
    } else if (inLog && scrollLog(e.key)) { /* hecho */ }
    else if (e.key === "j" || e.key === "ArrowDown") move(1);
    else if (e.key === "k" || e.key === "ArrowUp") move(-1);
    else if (e.key === "g" || e.key === "Home") go(rows[0]);
    else if (e.key === "G" || e.key === "End") go(rows.at(-1));
    else if (e.key === "h" || e.key === "ArrowLeft") { if (rows[at]) fold(rows[at].group, true); }
    else if (e.key === "l" || e.key === "ArrowRight") { if (group) fold(group.id, false); }
    else if (e.key === "Enter") enter();
    else if (Object.hasOwn(KEYS, e.key)) run(KEYS[e.key]);
    else return;
    e.preventDefault();
  }

  function enter() {
    if (group) fold(group.id, group.open);
    else if (inst) run("jugar");
  }

  function scrollLog(key: string) {
    const by = ({ j: 20, ArrowDown: 20, k: -20, ArrowUp: -20, PageDown: 200, PageUp: -200, g: -1e9, Home: -1e9, G: 1e9, End: 1e9 } as Record<string, number>)[key];
    if (by) logBox?.scrollBy(0, by);
    return !!by;
  }

  const FOOT: [string, string, () => void][] = [
    ["Intro", "jugar", enter],
    ["e", "editar", () => run("editar")],
    ["m", "mods", () => run("mods")],
    ["n", "nueva", () => run("nueva")],
    ["/", "filtrar", () => open("/")],
    [":", "órdenes", () => open(":")],
    ["?", "ayuda", () => run("ayuda")],
    ["q", "salir", () => run("salir")],
  ];
  const HELP: [string, string][] = [
    ["j k ↓ ↑", "moverse"], ["g G", "principio y final"], ["h l ← →", "plegar y desplegar"], ["Tab", "pasar al registro"],
    ["Intro", "jugar o plegar"], ["x", "matar el juego"], ["e", "editar"], ["m", "mods"], ["b", "copias en la nube"],
    ["n", "nueva instancia"], ["f", "favorita"], ["o", "abrir la carpeta"], ["D", "borrar"],
    ["a", "cuentas"], ["t", "cambiar de paleta"], ["1 2 3 4", "pestañas"], ["/", "filtrar"], [":", "órdenes"], ["q", "salir del modo"],
  ];

  let height = $state(800);
  const art = $derived(height < 700 ? { cols: 22, rows: 9 } : { cols: 32, rows: 13 });
</script>

<svelte:window onkeydown={onkey} bind:innerHeight={height} />

<div class="tui">
  <div class="panes">
    <div class="left">
      <section class="tui-panel grow" class:active={!inLog} aria-label="Instancias">
        <h2 class="tui-title">Instancias{lib.query ? ` /${lib.query}` : ""}</h2>
        <span class="tui-foot">{place ? `${place}/${lib.visible.length}` : lib.visible.length}</span>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="scroll" bind:this={tree} onclick={() => (inLog = false)}>
          {#each groups as g (g.id)}
            <button class="plain row" class:cursor={onGroup === g.id} tabindex="-1" aria-expanded={g.open} onclick={() => { onGroup = g.id; fold(g.id, g.open); }}>
              <span class="g">{g.open ? "▾" : "▸"}</span><span class="label">{g.id || NO_GROUP}</span><span class="meta">{g.items.length}</span>
            </button>
            {#if g.open}
              {#each g.items as i (i.id)}
                {@const p = lib.progress[i.id]}
                <button
                  class="plain row leaf"
                  class:cursor={i === inst}
                  tabindex="-1"
                  aria-current={i === inst}
                  title={i.name}
                  onclick={() => go({ group: g.id, inst: i })}
                  ondblclick={() => run("jugar")}
                >
                  <span class="g live">{lib.running[i.id] ? "●" : ""}</span><span class="label">{i.name}</span>
                  {#if i.favorite}<span class="g star">★</span>{/if}
                  <span class="meta">{p ? `${percent(p)}%` : `${i.version} ${instLoader(i).name}`}</span>
                </button>
              {/each}
            {/if}
          {:else}
            {#if lib.loaded}
              <p class="none">{lib.query ? `Nada coincide con «${lib.query}».` : "Aún no hay instancias. Pulsa n para crear la primera."}</p>
            {/if}
          {/each}
        </div>
      </section>

      {#if top.length && height >= 640}
        <section class="tui-panel" aria-label="Tiempo jugado">
          <h2 class="tui-title">Lo más jugado</h2>
          <div class="played">
            {#each top as s (s.key)}
              <span class="label">{s.name}</span>
              <span class="meter"><i style:width={`${(s.total_secs / (top[0].total_secs || 1)) * 100}%`}></i></span>
              <span class="time">{duration(s.total_secs)}</span>
            {/each}
          </div>
        </section>
      {/if}
    </div>

    <div class="right">
      <section class="tui-panel card" aria-label="Ficha" style:min-height={`calc(${art.rows}lh + 28px)`}>
        <h2 class="tui-title">{inst ? inst.name : group ? group.id || NO_GROUP : "Ferrite"}</h2>
        {#if inst && loader}
          <TuiPixels id={inst.id} cols={art.cols} rows={art.rows} />
          <div class="facts">
            <dl>
              <dt>Minecraft</dt><dd>{inst.version}</dd>
              <dt>Loader</dt><dd>{loader.full}</dd>
              <dt>Grupo</dt><dd>{inst.group ?? "ninguno"}</dd>
              <dt>Memoria</dt><dd>{gb(inst.settings.max_memory_mb)}</dd>
              <dt>Jugado</dt><dd>{played ? duration(played) : "nada aún"}</dd>
              <dt>Última vez</dt><dd>{ago(inst.last_played)}</dd>
              {#if art.rows > 9}
                <dt>Creada</dt><dd>{date(inst.created_at)}</dd>
                {#if inst.notes}<dt>Notas</dt><dd>{inst.notes.split("\n")[0]}</dd>{/if}
              {/if}
            </dl>
            <span class="grow"></span>
            {#if progress}
              <div class="stage"><span>{STAGES[progress.stage]}</span><span>{percent(progress)}%</span></div>
              <span class="meter" role="progressbar" aria-label={STAGES[progress.stage]} aria-valuenow={percent(progress)} aria-valuemin={0} aria-valuemax={100}><i style:width={`${percent(progress)}%`}></i></span>
            {:else if running}
              <div class="stage"><span class="live">● En juego</span><button class="plain key" onclick={() => run("matar")}><b>x</b> matar</button></div>
            {:else}
              <button class="plain play" onclick={() => run("jugar")}>Jugar</button>
            {/if}
          </div>
        {:else if group}
          <p class="none">{group.items.length} {group.items.length === 1 ? "instancia" : "instancias"}. Intro {group.open ? "pliega" : "despliega"} el grupo.</p>
        {:else}
          <p class="none">Ninguna instancia elegida.</p>
        {/if}
      </section>

      <section class="tui-panel grow" class:active={inLog} aria-label="Registro">
        <h2 class="tui-title">Registro</h2>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="scroll log" bind:this={logBox} {onscroll} onclick={() => (inLog = true)}>
          {#each log as l, n (n)}
            <div class={l.level}>{#if l.parts[0]}<span class="pre">{l.parts[0]}</span>{" "}{/if}{l.parts[1]}</div>
          {:else}
            <p class="none">{running ? "Esperando la salida del juego…" : "Aquí sale lo que escribe el juego al lanzarlo."}</p>
          {/each}
        </div>
      </section>
    </div>
  </div>

  {#if help}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="over" onclick={() => (help = false)}>
      <div class="tui-panel active help" role="dialog" aria-label="Ayuda">
        <h2 class="tui-title">Ayuda</h2>
        <div class="cols">
          <dl>{#each HELP as [k, what] (k)}<dt>{k}</dt><dd>{what}</dd>{/each}</dl>
          <dl>{#each NAMES as n (n)}<dt>:{n}</dt><dd>{COMMANDS[n]}</dd>{/each}</dl>
        </div>
        <span class="tui-foot">cualquier tecla la cierra</span>
      </div>
    </div>
  {/if}

  <div class="line state-line" aria-live="polite">
    {#if hints.length}
      <span class="hints">{#each hints as h, n (h)}<button class="plain" class:first={n === 0} tabindex="-1" onmousedown={(e) => { e.preventDefault(); if (input) input.value = `${h} `; }}>{h}</button>{/each}</span>
    {:else if status}
      <span class="now" class:bad={status.bad} title={status.text}>{status.text}</span>
    {:else}
      <button class="plain" onclick={() => run("cuentas")}><b>{active?.username ?? "Sin cuenta"}</b>{active ? (active.kind === "microsoft" ? " Microsoft" : " offline") : ": pulsa a para añadirla"}</button>
      <span class="grow"></span>
      <span>{total ? `${duration(total)} jugados en total` : "Sin tiempo jugado"}</span>
    {/if}
  </div>
  <div class="line">
    {#if confirm}
      {@const { text, run: yes } = confirm}
      <span class="now ask">{text}</span>
      <button class="plain key" onclick={() => { confirm = null; yes(); }}><b>s</b> sí</button>
      <button class="plain key" onclick={() => (confirm = null)}><b>n</b> no</button>
    {:else if input}
      <span class="prompt">{input.kind}</span>
      {#if input.kind === ":"}
        <input use:focus bind:value={input.value} onkeydown={oninput} onblur={() => (input = null)} aria-label="Orden" spellcheck="false" autocomplete="off" />
        {#if hints.length}<span class="what">{COMMANDS[hints[0]]}</span>{/if}
      {:else}
        <input use:focus bind:value={lib.query} oninput={onfilter} onkeydown={oninput} onblur={() => (input = null)} aria-label="Filtrar instancias" spellcheck="false" autocomplete="off" />
      {/if}
    {:else}
      {#each FOOT as [k, label, act] (k)}<button class="plain key" tabindex="-1" onclick={act}><b>{k}</b> {label}</button>{/each}
    {/if}
  </div>
</div>

<style>
  .tui { position: relative; height: 100%; display: flex; flex-direction: column; padding: 8px 1ch 6px; user-select: none; -webkit-user-select: none; }
  .panes { flex: 1; min-height: 0; display: grid; grid-template-columns: clamp(34ch, 38%, 56ch) minmax(0, 1fr); gap: 1ch; }
  .left, .right { min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 14px; }
  .grow { flex: 1; min-height: 0; }
  .scroll { height: 100%; overflow-y: auto; }
  .none { padding: 0 1ch; color: var(--muted); }
  .g { flex: none; display: inline-block; width: 1ch; }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  /* Alto fijo: los símbolos salen de otra letra y estirarían la línea */
  .row { display: flex; width: 100%; height: 20px; justify-content: flex-start; gap: 1ch; padding: 0 1ch; text-align: left; }
  .row .label { flex: 1; }
  .row:not(.leaf) .label { color: var(--muted); }
  .leaf { padding-left: 3ch; }
  .row:hover { background: var(--surface); }
  .meta { flex: none; color: var(--faint); }
  .live { color: var(--ok); }
  .star { color: var(--gold); }
  .row.cursor, .row.cursor:hover { background: var(--control); }
  .active .row.cursor, .active .row.cursor:hover { background: var(--accent); }
  .active .row.cursor, .active .row.cursor * { color: var(--accent-ink); }

  .played { display: grid; grid-template-columns: minmax(0, 1fr) minmax(8ch, 0.8fr) max-content; column-gap: 1ch; align-items: center; padding: 0 1ch; }
  .time { text-align: right; color: var(--muted); }
  /* Un ━ por carácter, como en la terminal */
  .meter { display: block; height: 3px; background: var(--line); }
  .meter i { display: block; height: 100%; background: var(--accent); }

  .card { flex: none; display: flex; gap: 3ch; padding: 14px 2ch 12px; }
  .card .none { padding: 0; }
  .facts { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  dl { display: grid; grid-auto-rows: 20px; align-content: start; grid-template-columns: max-content minmax(0, 1fr); column-gap: 3ch; margin: 0; }
  dt { color: var(--faint); }
  dd { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .stage { display: flex; justify-content: space-between; margin-bottom: 4px; }
  .play { align-self: flex-start; padding: 0 3ch; background: var(--accent); color: var(--accent-ink); font-weight: 700; }
  .play:hover { background: var(--text); }

  .log { padding: 0 1ch; user-select: text; -webkit-user-select: text; white-space: pre-wrap; overflow-wrap: anywhere; }
  .log .none { padding: 0; }
  .pre { color: var(--faint); }
  .warn { color: var(--warn); }
  .error { color: var(--danger); }
  .launcher { color: var(--accent); }

  .line { flex: none; display: flex; align-items: center; gap: 2ch; height: 22px; padding: 0 1ch; overflow: hidden; white-space: nowrap; }
  .state-line { margin-top: 6px; color: var(--muted); }
  .state-line b { color: var(--text); font-weight: 400; }
  .now { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .bad { color: var(--danger); }
  .ask { color: var(--warn); }
  .key { color: var(--muted); }
  .key b { color: var(--accent); }
  .key:hover { color: var(--text); }
  .prompt { margin-right: -2ch; color: var(--accent); font-weight: 700; }
  .line input { flex: 1; min-width: 0; min-height: 0; padding: 0; border: 0; background: transparent; outline: 0; caret-color: var(--accent); caret-shape: block; }
  .what { flex: none; color: var(--faint); }
  .hints { display: flex; gap: 2ch; overflow: hidden; }
  .hints button { flex: none; color: var(--muted); }
  .hints .first { color: var(--accent); }

  .over { position: absolute; inset: 0; z-index: 5; display: grid; place-items: center; }
  .help { max-width: calc(100% - 4ch); max-height: calc(100% - 20px); padding: 16px 3ch; background: var(--bg); }
  .cols { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 5ch; max-height: calc(100vh - 160px); overflow-y: auto; }
  .help dt { color: var(--accent); }
</style>
