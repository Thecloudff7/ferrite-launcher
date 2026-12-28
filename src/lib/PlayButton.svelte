<script lang="ts">
  // Jugar y lo que ocupa su sitio: añadir cuenta, la preparación o la partida en marcha.
  import Icon from "$lib/Icon.svelte";
  import type { Instance } from "$lib/api";
  import { STAGES, percent } from "$lib/stages";
  import { lib } from "$lib/library.svelte";

  let { inst, hasAccount, onaccounts }: { inst: Instance; hasAccount: boolean; onaccounts: () => void } = $props();

  const p = $derived(lib.progress[inst.id]);
  const running = $derived(!!lib.running[inst.id]);
</script>

{#if !hasAccount}
  <button class="primary play" onclick={onaccounts}><Icon name="user" size={18} />Añadir cuenta para jugar</button>
{:else if p}
  <div class="play loading" role="progressbar" aria-label={STAGES[p.stage]} aria-valuenow={percent(p)} aria-valuemin={0} aria-valuemax={100}>
    <span class="fill" style:width={`${percent(p)}%`}></span>
    <span class="over"><Icon name="spinner" size={17} />{STAGES[p.stage]}<b>{percent(p)}%</b></span>
  </div>
{:else if running}
  <div class="live">
    <span class="play on"><i></i>En juego</span>
    <button class="stop" onclick={() => lib.kill(inst)} title="Cierra Minecraft a la fuerza; lo no guardado se pierde"><Icon name="stop" size={14} />Matar</button>
  </div>
{:else}
  <button class="primary play cut" onclick={() => lib.play(inst)}>Jugar<Icon name="play" size={22} /></button>
{/if}

<style>
  .play { width: 100%; min-height: 56px; border-radius: 0; font-size: 16px; font-weight: 600; gap: 10px; }
  /* La esquina va cortada como la F del logo */
  .cut { justify-content: space-between; padding-inline: 18px 26px; border: 0; font: 700 26px/1 var(--font-title); clip-path: polygon(0 0, 100% 0, 100% calc(100% - 20px), calc(100% - 25px) 100%, 0 100%); }
  .cut:focus-visible { outline: 2px solid var(--primary-ink); outline-offset: -5px; }
  .loading { position: relative; overflow: hidden; background: var(--control); font-size: 14px; font-weight: 500; }
  .fill { position: absolute; inset: 0 auto 0 0; background: var(--control-hover); border-bottom: 5px solid var(--accent); transition: width 0.25s; }
  .over { position: relative; min-height: 54px; display: flex; align-items: center; justify-content: center; gap: 9px; }
  .over b { font-weight: 600; font-variant-numeric: tabular-nums; }
  .live { display: flex; gap: 8px; }
  .play.on { flex: 1; width: auto; display: flex; align-items: center; justify-content: center; background: color-mix(in srgb, var(--ok) 18%, var(--surface)); color: var(--ok); font-size: 15px; }
  .play.on i { width: 9px; height: 9px; border-radius: 2px; background: var(--ok); animation: blink 1.6s ease-in-out infinite; }
  .stop { border-radius: var(--radius); color: var(--danger); }
  @keyframes blink { 50% { opacity: 0.35; } }
</style>
