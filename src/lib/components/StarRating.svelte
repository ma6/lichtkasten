<script lang="ts">
  // Five stars to click (#12): a radio group, so a screen reader says
  // "3 of 5 stars" and the arrow keys move between them. Clicking the star
  // that is already set takes the stars away, as in Apple Photos.
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    stars: number;
    disabled?: boolean;
    /** Why it is disabled, as a tooltip. */
    hint?: string;
    onrate: (stars: number) => void;
  }

  let { stars, disabled = false, hint, onrate }: Props = $props();

  function choose(n: number) {
    if (!disabled) onrate(n === stars ? 0 : n);
  }

  function onkeydown(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key];
    if (step === undefined || disabled) return;
    event.preventDefault();
    event.stopPropagation();
    onrate(Math.max(0, Math.min(5, stars + step)));
  }
</script>

<div
  class="stars"
  role="radiogroup"
  aria-label={t("stars.group")}
  aria-disabled={disabled}
  title={disabled ? hint : undefined}
  tabindex="-1"
  {onkeydown}
>
  {#each [1, 2, 3, 4, 5] as n (n)}
    <button
      type="button"
      role="radio"
      aria-checked={stars === n}
      aria-label={t("stars.label", { count: n, n })}
      tabindex={stars === n || (stars === 0 && n === 1) ? 0 : -1}
      class={{ on: n <= stars }}
      {disabled}
      onclick={() => choose(n)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M8 1.5l1.9 4.1 4.5.5-3.3 3 .9 4.4L8 11.3l-4 2.2.9-4.4-3.3-3 4.5-.5z" />
      </svg>
    </button>
  {/each}
</div>

<style>
  .stars {
    display: inline-flex;
    gap: 2px;
  }

  button {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
    cursor: default;
  }

  button:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  button:disabled {
    opacity: 0.4;
  }

  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.2;
    stroke-linejoin: round;
  }

  .on {
    color: var(--accent);
  }

  .on svg {
    fill: currentColor;
  }

  /* Hovering shows what a click would give. */
  .stars:not([aria-disabled="true"]):hover button {
    color: var(--accent);
  }

  .stars:not([aria-disabled="true"]) button:hover ~ button {
    color: var(--text-secondary);
  }

  .stars:not([aria-disabled="true"]) button:hover ~ button svg {
    fill: none;
  }
</style>
