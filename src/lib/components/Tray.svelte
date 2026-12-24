<script lang="ts">
  // The tray (#18): a bar at the bottom with the photos collected from any
  // folder. A photo moved or deleted outside Lichtkasten shows as "not
  // found". Photos dragged from the grid onto it are added (data-drop-tray).
  import { convertFileSrc, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { clearTray, removeFromTray, tray, type TrayItem } from "$lib/tray.svelte";
  import { dragging } from "$lib/drag.svelte";

  interface Action {
    label: string;
    run: (event: MouseEvent) => void;
    enabled?: boolean;
  }

  interface Props {
    /** Click on a photo: show it in its folder. */
    onshow: (path: string) => void;
    /** What can be done with all of them (album, export, slideshow). */
    actions?: Action[];
  }

  let { onshow, actions = [] }: Props = $props();

  /** Open while photos are dragged, so they can be put here (#71). */
  const open = $derived(!tray.folded || dragging());
  const empty = $derived(tray.items.length === 0);

  const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

  function src(item: TrayItem): string | undefined {
    if (!isTauri() || !item.exists) return undefined;
    const edit = item.edit ? `&e=${item.edit}` : "";
    return `${convertFileSrc(item.path, "lk-thumb")}?s=320&m=${item.modified ?? 0}${edit}`;
  }
</script>

<section class="tray" aria-label={t("tray.title")} data-drop-tray="">
  <header>
    <button
      type="button"
      class="fold"
      aria-expanded={open}
      onclick={() => (tray.folded = !tray.folded)}
    >
      <svg class={["chevron", { folded: !open }]} viewBox="0 0 12 12" aria-hidden="true"><path d="M3 4.5l3 3 3-3" /></svg>
      {t("tray.title")}
      <span class="text-secondary">{formatNumber(tray.items.length, i18n.locale)}</span>
    </button>
    {#if !empty}
      <div class="actions">
        {#each actions as action (action.label)}
          <button type="button" class="button" disabled={action.enabled === false} onclick={action.run}>{action.label}</button>
        {/each}
        <button type="button" class="button" onclick={() => void clearTray()}>{t("tray.clear")}</button>
      </div>
    {/if}
  </header>
  {#if open && empty}
    <p class="hint text-secondary">{t("tray.dropHere")}</p>
  {:else if open}
    <ul class="items">
      {#each tray.items as item (item.path)}
        <li class={["item", { missing: !item.exists }]} title={item.path}>
          <button type="button" class="thumb" aria-label={nameOf(item.path)} onclick={() => item.exists && onshow(item.path)}>
            {#if item.exists}
              <img src={src(item)} alt="" decoding="async" draggable="false" />
            {:else}
              <span class="text-secondary">{t("tray.missing")}</span>
            {/if}
          </button>
          <button
            type="button"
            class="remove"
            aria-label={t("tray.remove", { name: nameOf(item.path) })}
            title={t("tray.remove", { name: nameOf(item.path) })}
            onclick={() => void removeFromTray(item.path)}
          >
            <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 3l6 6M9 3l-6 6" /></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .tray {
    flex: none;
    border-top: var(--border-width) solid var(--separator);
    background: var(--surface);
  }

  .tray:global(.drop-target) {
    background: var(--selection);
    box-shadow: inset 0 0 0 var(--focus-width) var(--accent);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-6);
  }

  .fold {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-weight: var(--font-weight-semibold);
    color: var(--text);
  }

  .fold:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }

  .chevron {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    transition: transform 0.15s;
  }

  .chevron.folded {
    transform: rotate(-90deg);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .hint {
    margin: 0;
    padding: var(--space-3) var(--space-6) var(--space-4);
  }

  .items {
    display: flex;
    gap: var(--space-2);
    margin: 0;
    padding: 0 var(--space-6) var(--space-3);
    overflow-x: auto;
    list-style: none;
  }

  .item {
    position: relative;
    flex: none;
  }

  .thumb {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--surface-sunken);
    font-size: var(--font-size-sm);
  }

  .thumb:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .missing .thumb {
    padding: var(--space-1);
    text-align: center;
  }

  .remove {
    position: absolute;
    top: 2px;
    right: 2px;
    display: none;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--text) 70%, transparent);
    color: var(--surface);
  }

  .item:hover .remove,
  .remove:focus-visible {
    display: grid;
  }

  .remove svg {
    width: 10px;
    height: 10px;
    stroke: currentColor;
    stroke-width: 1.5;
  }
</style>
