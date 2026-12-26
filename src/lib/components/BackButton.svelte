<script lang="ts">
  // The arrow back at the top left of a screen (#97); pointing at it says where to.
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    onback: () => void;
    /** What it leads to, if that has a name. */
    to?: string;
  }

  let { onback, to = "" }: Props = $props();

  const label = $derived(to ? t("view.backTo", { name: to }) : t("view.back"));
</script>

<button type="button" title={label} aria-label={label} onclick={onback}>
  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>
</button>

<style>
  button {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--control-height);
    height: var(--control-height);
    /* The arrow, not its surface, lines up with what is below. */
    margin-left: calc(-1 * var(--space-2));
    padding: 0;
    color: var(--text);
    background: transparent;
    border: 0;
    border-radius: var(--radius);
  }

  button:hover {
    background: color-mix(in srgb, var(--text) 10%, transparent);
  }

  button:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  svg {
    width: 16px;
    height: 16px;
  }
</style>
