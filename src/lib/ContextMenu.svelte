<script lang="ts" module>
  import type { ComponentProps } from "svelte";
  import Icon from "$lib/Icon.svelte";

  export type MenuItem =
    | "sep"
    | {
        label: string;
        icon?: ComponentProps<typeof Icon>["name"];
        onclick?: () => void;
        danger?: boolean;
        disabled?: boolean;
        /** Marca el elemento activo (p. ej. el grupo actual). */
        checked?: boolean;
        /** No cierra el menú al pulsarlo (p. ej. para pedir confirmación). */
        keep?: boolean;
        children?: MenuItem[];
      };
</script>

<script lang="ts">
  import { tick } from "svelte";

  let { x, y, items, onclose }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();

  let el = $state<HTMLDivElement>();
  // svelte-ignore state_referenced_locally
  let pos = $state({ x, y });
  let open = $state<number | null>(null);
  // El clic derecho que abre el menú sigue burbujeando hasta la ventana: se ignora
  const born = performance.now();

  // Mantiene el menú dentro de la ventana
  $effect(() => {
    tick().then(() => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      pos = {
        x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)),
        y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)),
      };
      el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    });
  });

  function run(item: Exclude<MenuItem, "sep">) {
    if (item.disabled || item.children) return;
    if (!item.keep) onclose();
    item.onclick?.();
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") return onclose();
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const list = [...(el?.querySelectorAll<HTMLButtonElement>(":scope > button:not(:disabled)") ?? [])];
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.key === "ArrowDown" ? at + 1 : at - 1;
    list[(next + list.length) % list.length]?.focus();
  }
</script>

<svelte:window onclick={onclose} onblur={onclose} onresize={onclose} onkeydown={onkey} oncontextmenu={(e) => { if (e.timeStamp > born && !el?.contains(e.target as Node)) onclose(); }} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="menu" role="menu" tabindex="-1" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" onclick={(e) => e.stopPropagation()}>
  {#each items as item, i (i)}
    {#if item === "sep"}
      <span class="sep-line"></span>
    {:else}
      <div class="entry" onmouseenter={() => (open = item.children ? i : null)} role="presentation">
        <button
          role="menuitem"
          class:danger={item.danger}
          disabled={item.disabled}
          aria-haspopup={item.children ? "menu" : undefined}
          onclick={() => (item.children ? (open = open === i ? null : i) : run(item))}
        >
          <span class="ico">{#if item.icon}<Icon name={item.icon} size={14} />{/if}</span>
          <span class="text">{item.label}</span>
          {#if item.checked}<Icon name="check" size={13} />{/if}
          {#if item.children}<Icon name="chevron" size={13} />{/if}
        </button>
        {#if item.children && open === i}
          <div class="menu sub" role="menu">
            {#each item.children as c, j (j)}
              {#if c === "sep"}
                <span class="sep-line"></span>
              {:else}
                <button role="menuitem" disabled={c.disabled} onclick={() => run(c)}>
                  <span class="ico">{#if c.icon}<Icon name={c.icon} size={14} />{/if}</span>
                  <span class="text">{c.label}</span>
                  {#if c.checked}<Icon name="check" size={13} />{/if}
                </button>
              {/if}
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed; z-index: 80; min-width: 210px; padding: 7px; display: flex; flex-direction: column; gap: 1px;
    background: var(--surface); border: 1px solid var(--edge); border-radius: var(--radius); box-shadow: var(--shadow);
  }
  .entry { position: relative; display: flex; flex-direction: column; }
  .menu button {
    justify-content: flex-start; gap: 9px; width: 100%; min-height: 0; padding: 8px 9px; border: 0; border-radius: var(--radius);
    background: transparent; font-weight: 400; text-align: left;
  }
  .menu button:hover:not(:disabled), .menu button:focus-visible { background: var(--control-hover); outline: 0; }
  .menu button.danger { color: var(--danger); }
  .ico { width: 16px; display: grid; place-items: center; color: var(--muted); flex: none; }
  .danger .ico { color: inherit; }
  .text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sep-line { height: 1px; margin: 5px 4px; background: var(--control-hover); }
  .sub { position: absolute; left: calc(100% + 2px); top: -7px; max-height: 60vh; overflow-y: auto; }
</style>
