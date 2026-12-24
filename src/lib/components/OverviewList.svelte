<script lang="ts" module>
  export type Overview = "timeline" | "day" | "map" | "people";
</script>

<script lang="ts">
  // The overviews of the saved folders at the top of the sidebar: the
  // timeline (#31), "On This Day" (#83), the map (#29) and people (#28).
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    /** The overview shown, if any. */
    current: Overview | null;
    onopen: (overview: Overview) => void;
  }

  let { current, onopen }: Props = $props();

  const ITEMS: { id: Overview; label: () => string }[] = [
    { id: "timeline", label: () => t("timeline.title") },
    { id: "day", label: () => t("onThisDay.title") },
    { id: "map", label: () => t("map.title") },
    { id: "people", label: () => t("people.title") },
  ];
</script>

<ul class="overviews" aria-label={t("overview.title")}>
  {#each ITEMS as item (item.id)}
    <li>
      <button
        type="button"
        class={["item", { selected: current === item.id }]}
        aria-current={current === item.id ? "true" : undefined}
        onclick={() => onopen(item.id)}
      >
        {#if item.id === "timeline"}
          <svg class="symbol" viewBox="0 0 16 16" aria-hidden="true">
            <rect x="2" y="3" width="12" height="11" rx="1.5" />
            <path d="M2 6.5h12M5.5 1.5v3M10.5 1.5v3" />
          </svg>
        {:else if item.id === "day"}
          <svg class="symbol" viewBox="0 0 16 16" aria-hidden="true">
            <rect x="2" y="3" width="12" height="11" rx="1.5" />
            <path d="M2 6.5h12M5.5 1.5v3M10.5 1.5v3" />
            <path d="M8 8.2l.8 1.6 1.7.2-1.3 1.1.4 1.7L8 12l-1.6.8.4-1.7-1.3-1.1 1.7-.2z" />
          </svg>
        {:else if item.id === "map"}
          <svg class="symbol" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 14.5s4.5-4.2 4.5-8a4.5 4.5 0 0 0-9 0c0 3.8 4.5 8 4.5 8z" />
            <circle cx="8" cy="6.5" r="1.6" />
          </svg>
        {:else if item.id === "people"}
          <svg class="symbol" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="5.5" r="2.8" />
            <path d="M2.5 14c.6-3 2.8-4.6 5.5-4.6s4.9 1.6 5.5 4.6" />
          </svg>
        {/if}
        <span class="name">{item.label()}</span>
      </button>
    </li>
  {/each}
</ul>

<style>
  .overviews {
    display: grid;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: 26px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius);
    background: none;
    font: inherit;
    color: var(--text);
    text-align: left;
    cursor: default;
  }

  .item:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: -1px;
  }

  .item.selected {
    background: var(--selection);
  }

  .symbol {
    width: 14px;
    height: 14px;
    flex: none;
    fill: none;
    stroke: var(--text-secondary);
    stroke-width: 1.2;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
