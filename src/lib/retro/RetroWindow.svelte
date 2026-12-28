<script lang="ts">
  // En el modo normal es una página más; en el retro, una ventana suelta sobre la principal
  // que se mueve por su barra; en el terminal, un marco que la tapa entera. El contenido no se
  // desmonta al cambiar de modo.
  import type { Snippet } from "svelte";
  import Icon from "$lib/Icon.svelte";
  import { tui } from "$lib/tui/tui.svelte";
  import { retro } from "./retro.svelte";

  let { title, visible, onclose, children }: { title: string; visible: boolean; onclose: () => void; children: Snippet } = $props();

  const floating = $derived(retro.on && !tui.on);

  // Con left/top y no transform: un transform descolocaría los diálogos fijos de dentro
  let offset = $state({ x: 0, y: 0 });
  let grab: { x: number; y: number } | null = null;

  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    grab = { x: e.clientX - offset.x, y: e.clientY - offset.y };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function move(e: PointerEvent) {
    if (!grab) return;
    // La barra nunca sale de la ventana, para poder volver a cogerla
    const maxX = window.innerWidth / 2;
    offset = {
      x: Math.max(-maxX, Math.min(maxX, e.clientX - grab.x)),
      y: Math.max(-24, Math.min(window.innerHeight - 110, e.clientY - grab.y)),
    };
  }

  function onkey(e: KeyboardEvent) {
    // Escape cierra antes los diálogos y menús que haya encima
    if (e.key === "Escape" && (retro.on || tui.on) && visible && !document.querySelector(".backdrop, .menu")) onclose();
  }
</script>

<svelte:window onkeydowncapture={onkey} />

<div
  class={tui.on ? "frame tui-panel active" : floating ? "window" : "page"}
  role={floating ? "dialog" : undefined}
  aria-label={floating ? title : undefined}
  hidden={!visible}
  style:left={floating ? `${offset.x}px` : undefined}
  style:top={floating ? `${offset.y}px` : undefined}
>
  {#if floating}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="bar-title" onpointerdown={down} onpointermove={move} onpointerup={() => (grab = null)} onpointercancel={() => (grab = null)}>
      <img src="/favicon.png" alt="" width="16" height="16" draggable="false" />
      <span>{title}</span>
      <button class="x" aria-label="Cerrar" title="Cerrar" onclick={onclose}><Icon name="close" size={14} /></button>
    </div>
  {:else if tui.on}
    <h2 class="tui-title">{title}</h2>
    <button class="plain tui-foot" onclick={onclose}>Esc vuelve</button>
  {/if}
  <div class="content">{@render children()}</div>
</div>

<style>
  .page { height: 100%; display: flex; flex-direction: column; overflow: hidden; }
  .frame { z-index: 10; height: calc(100% - 28px); margin: 14px 1ch; display: flex; flex-direction: column; }
  .page[hidden], .window[hidden], .frame[hidden] { display: none; }
  .window {
    position: relative; z-index: 10; width: min(1000px, calc(100% - 60px)); height: calc(100% - 48px); margin: 24px auto;
    display: flex; flex-direction: column; background: var(--bg); border: 1px solid #000; box-shadow: var(--shadow);
  }
  .bar-title { flex: none; display: flex; align-items: center; gap: 8px; height: 30px; padding-left: 9px; background: var(--title); touch-action: none; user-select: none; -webkit-user-select: none; }
  .bar-title span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x, .x:hover:not(:disabled) { width: 40px; height: 100%; min-height: 0; padding: 0; background: transparent; border: 0; box-shadow: none; }
  .x:hover:not(:disabled) { background: #c42b1c; color: #fff; }
  .content { flex: 1; min-height: 0; overflow: hidden; }
</style>
