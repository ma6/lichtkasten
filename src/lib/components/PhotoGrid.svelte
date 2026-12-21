<script lang="ts">
  // The photos of the open folder as a virtual grid (#6). Only the rows on
  // screen plus a small buffer are in the DOM, so 50,000 photos cost no
  // more than fifty. Thumbnails come over the lk-thumb scheme; the grid
  // tells Rust what it shows so those are made first.
  //
  // Focus stays on the grid itself and the selected cell is announced via
  // aria-activedescendant: cells come and go while scrolling, the focus
  // must not go with them.
  import { untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { t } from "$lib/i18n/index.svelte";
  import type { Entry } from "$lib/folder/folder.svelte";
  import { cachedSize, gridLayout, moveSelection, scrollTopFor, visibleRows } from "$lib/grid/layout";
  import { EMPTY, click, moveTo, type Selection } from "$lib/grid/selection";

  interface Props {
    /** Folder path the entries are in. */
    path: string;
    entries: Entry[];
    /** The selected photos and the current one (grid/selection.ts). */
    selection: Selection;
    /** Cell edge in CSS pixels, from the slider. */
    cell: number;
    label: string;
    onselect: (selection: Selection) => void;
    /** Double-click or Return: show this photo large (#7). */
    onopen: (name: string) => void;
  }

  let { path, entries, selection, cell, label, onselect, onopen }: Props = $props();
  const selected = $derived(selection.selected);
  const names = $derived(entries.map((e) => e.name));

  /** Same as --space-6 and --space-1 in tokens.css; the layout needs numbers. */
  const PADDING = 32;
  const GAP = 4;
  /** Rows rendered above and below the screen. */
  const BUFFER = 2;
  /** At most this often the grid tells Rust what it shows... */
  const VISIBLE_EVERY_MS = 100;
  /** ...and once more when scrolling has stopped, so Rust drops what
   * scrolled away (it keeps a request for one list, see queue.rs). */
  const VISIBLE_SETTLED_MS = 400;

  let scroller = $state<HTMLDivElement>();
  let outerWidth = $state(0);
  let viewport = $state(0);
  let scrollTop = $state(0);

  const layout = $derived(gridLayout(Math.max(0, outerWidth - 2 * PADDING), cell, GAP, entries.length));
  const range = $derived(visibleRows(scrollTop - PADDING, viewport, layout, BUFFER));
  // Nothing before the grid knows its size: with a width of 0 it would
  // ask for hundreds of thumbnails for cells one pixel wide.
  const measured = $derived(outerWidth > 0 && viewport > 0);
  const rows = $derived(
    measured ? Array.from({ length: range.last - range.first }, (_, i) => range.first + i) : [],
  );
  const size = $derived(cachedSize(layout.size, typeof window === "undefined" ? 1 : window.devicePixelRatio));
  const selectedIndex = $derived(selected === null ? -1 : entries.findIndex((e) => e.name === selected));

  /** Thumbnails that failed once are asked for again once, then shown as unreadable. */
  const retried = new SvelteSet<string>();
  const failed = new SvelteSet<string>();

  function fullPath(name: string): string {
    return path.endsWith("/") ? path + name : `${path}/${name}`;
  }

  function src(entry: Entry): string | undefined {
    if (!isTauri()) return undefined;
    const retry = retried.has(entry.name) ? "&r=1" : "";
    return `${convertFileSrc(fullPath(entry.name), "lk-thumb")}?s=${size}&m=${entry.modified ?? 0}${retry}`;
  }

  function onError(name: string) {
    if (retried.has(name)) failed.add(name);
    else retried.add(name);
  }

  function cellsOf(row: number): Entry[] {
    return entries.slice(row * layout.cols, (row + 1) * layout.cols);
  }

  // Another folder: start at the top with a clean slate.
  $effect(() => {
    void path;
    untrack(() => {
      retried.clear();
      failed.clear();
      if (scroller) scroller.scrollTop = 0;
      scrollTop = 0;
    });
  });

  // Keep the selection in view: after a click, a key, a photo opened from
  // outside, or when the slider changes the rows.
  $effect(() => {
    const index = selectedIndex;
    const current = layout;
    const height = viewport;
    if (index < 0 || !scroller || height === 0) return;
    untrack(() => {
      if (!scroller) return;
      const top = scroller.scrollTop;
      // In the first row, show the padding above it too.
      const target = index < current.cols ? 0 : scrollTopFor(index, top - PADDING, height, current) + PADDING;
      if (index < current.cols ? top > PADDING : Math.abs(target - top) > 1) scroller.scrollTop = target;
    });
  });

  // Tell Rust which photos are rendered: at most every 100 ms while
  // scrolling, and once more after it stopped.
  let latest: string[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  let settled: ReturnType<typeof setTimeout> | undefined;
  const sendVisible = () => void invoke("thumbs_visible", { paths: latest });
  $effect(() => {
    latest = rows.flatMap((row) => cellsOf(row).map((e) => fullPath(e.name)));
    if (!isTauri()) return;
    clearTimeout(settled);
    settled = setTimeout(sendVisible, VISIBLE_SETTLED_MS);
    if (timer !== undefined) return;
    timer = setTimeout(() => {
      timer = undefined;
      sendVisible();
    }, VISIBLE_EVERY_MS);
  });
  $effect(() => () => {
    clearTimeout(timer);
    clearTimeout(settled);
  });

  /** One listener for all cells: they come and go while scrolling. A
   * click beside the photos clears the selection, as in the Finder. */
  function onclick(event: MouseEvent) {
    const cell = (event.target as Element).closest<HTMLElement>("[data-name]");
    scroller?.focus({ preventScroll: true });
    if (!cell?.dataset.name) {
      if (!event.metaKey && !event.shiftKey) onselect(EMPTY);
      return;
    }
    const index = names.indexOf(cell.dataset.name);
    onselect(click(selection, names, index, { toggle: event.metaKey, extend: event.shiftKey }));
  }

  function ondblclick(event: MouseEvent) {
    const cell = (event.target as Element).closest<HTMLElement>("[data-name]");
    if (cell?.dataset.name && !event.metaKey && !event.shiftKey) onopen(cell.dataset.name);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if ((event.key === "Enter" || event.key === " ") && selected !== null) {
      event.preventDefault();
      onopen(selected);
      return;
    }
    const pageRows = Math.floor(viewport / layout.rowHeight);
    const next = moveSelection(selectedIndex, event.key, layout.cols, entries.length, pageRows);
    if (next === null) return;
    event.preventDefault();
    onselect(moveTo(selection, names, next, event.shiftKey));
  }
</script>

<div
  class="grid"
  role="grid"
  tabindex="0"
  aria-label={label}
  aria-rowcount={layout.rows}
  aria-colcount={layout.cols}
  aria-multiselectable="true"
  aria-activedescendant={selectedIndex >= 0 ? `photo-${selectedIndex}` : undefined}
  bind:this={scroller}
  bind:clientWidth={outerWidth}
  bind:clientHeight={viewport}
  onscroll={() => (scrollTop = scroller?.scrollTop ?? 0)}
  {onclick}
  {ondblclick}
  {onkeydown}
>
  <div class="canvas" style:height="{layout.height + 2 * PADDING}px">
    {#each rows as row (row)}
      <div
        class="row"
        role="row"
        aria-rowindex={row + 1}
        style:transform="translateY({PADDING + row * layout.rowHeight}px)"
        style:grid-template-columns="repeat({layout.cols}, {layout.size}px)"
        style:height="{layout.size}px"
      >
        {#each cellsOf(row) as entry, col (entry.name)}
          <div
            id="photo-{row * layout.cols + col}"
            class={["cell", { selected: selection.chosen.has(entry.name), current: entry.name === selected }]}
            role="gridcell"
            aria-selected={selection.chosen.has(entry.name)}
            aria-label={failed.has(entry.name) ? t("grid.unreadable", { name: entry.name }) : entry.name}
            title={entry.name}
            tabindex="-1"
            data-name={entry.name}
          >
            {#if failed.has(entry.name)}
              <svg class="unreadable" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 5h16v14H4z M4 15l4-4 3 3 3-3 6 6" fill="none" stroke="currentColor" stroke-width="1.5" />
                <path d="M3 3l18 18" stroke="currentColor" stroke-width="1.5" />
              </svg>
            {:else}
              <img src={src(entry)} alt="" decoding="async" draggable="false" onerror={() => onError(entry.name)} />
            {/if}
            {#if entry.kind === "video"}
              <span class="video" aria-label={t("grid.video")} role="img">
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3.5v9l7.5-4.5z" fill="currentColor" /></svg>
              </span>
            {/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    outline: none;
    /* Scrolling a tall grid repaints only what moves. */
    contain: strict;
  }

  .canvas {
    position: relative;
  }

  .row {
    position: absolute;
    top: 0;
    left: var(--space-6);
    display: grid;
    gap: var(--space-1);
    will-change: transform;
  }

  .cell {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: var(--radius-sm);
    background: var(--surface-sunken);
    cursor: default;
  }

  /* Absolute, so a tall photo never takes its own height and spills out
     of the cell. */
  .cell img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    /* Square crops, centred, as in Apple Photos: a calm, even grid. */
    object-fit: cover;
  }

  /* The selection must stand out at a glance, after a click as after a
     key, in light and dark: a ring in the accent colour, the photo set
     back a little inside it. */
  .cell.selected {
    background: var(--selection);
  }

  /* The ring is its own layer above the photo, so nothing covers it. */
  .cell.selected::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 var(--focus-width) var(--accent);
    pointer-events: none;
  }

  /* The current photo, when the grid has the keyboard focus: a focus ring
     outside the cell, so it shows among several selected ones. */
  .grid:focus-visible .cell.current {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .cell.selected img {
    padding: calc(var(--focus-width) + var(--space-1));
  }

  .unreadable {
    width: 40%;
    max-width: 48px;
    color: var(--text-secondary);
  }

  .video {
    position: absolute;
    left: var(--space-1);
    bottom: var(--space-1);
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--surface);
    background: color-mix(in srgb, var(--text) 65%, transparent);
  }

  .video svg {
    width: 12px;
    height: 12px;
  }
</style>
