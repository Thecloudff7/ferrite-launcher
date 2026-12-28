<script lang="ts" module>
  /** Cuadro de diálogo pequeño: pide un texto (`input`), confirma algo o enseña un aviso. */
  export type Prompt = {
    title: string;
    text: string;
    input?: { value: string; options?: string[]; required?: boolean };
    /** Sin acción solo queda el botón de cerrar. */
    action?: { label: string; run: (value: string) => void };
  };
</script>

<script lang="ts">
  import Icon from "$lib/Icon.svelte";

  let { prompt, onclose }: { prompt: Prompt; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let value = $state(prompt.input?.value ?? "");
  let el = $state<HTMLFormElement>();

  $effect(() => {
    const input = el?.querySelector<HTMLInputElement>("input");
    if (input) input.select();
    else el?.querySelector<HTMLButtonElement>("footer button")?.focus();
  });

  function submit(e: SubmitEvent) {
    e.preventDefault();
    // Al cerrar desaparece `prompt`: la acción se saca antes
    const run = prompt.action?.run;
    const text = value.trim();
    onclose();
    run?.(text);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop">
  <div class="dialog small" role="dialog" aria-modal="true" aria-label={prompt.title}>
    <form bind:this={el} onsubmit={submit}>
      <header>
        <strong>{prompt.title}</strong>
        <button type="button" class="ghost icon close" aria-label="Cerrar" onclick={onclose}><Icon name="close" /></button>
      </header>
      <div class="body">
        <label class="text" for="retro-prompt">{prompt.text}</label>
        {#if prompt.input}
          <input id="retro-prompt" bind:value required={prompt.input.required} maxlength="70" list="retro-options" autocomplete="off" />
          <datalist id="retro-options">{#each prompt.input.options ?? [] as o (o)}<option value={o}></option>{/each}</datalist>
        {/if}
      </div>
      <footer>
        <button type="button" onclick={onclose}>{prompt.action ? "Cancelar" : "Aceptar"}</button>
        {#if prompt.action}<button type="submit" class="primary">{prompt.action.label}</button>{/if}
      </footer>
    </form>
  </div>
</div>

<style>
  .small { width: min(420px, 100%); }
  .text { overflow-wrap: anywhere; white-space: pre-line; }
  footer { justify-content: flex-end; }
</style>
