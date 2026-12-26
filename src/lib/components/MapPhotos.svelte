<script lang="ts">
  // The photos beside the small map (#102): every photo in the part of the
  // map shown, as a virtual grid like PhotoGrid, but without selection,
  // renaming and the like: a click or the return key opens a photo. Focus
  // stays on the grid itself, because cells come and go while scrolling.
  import { onDestroy, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { moveSelection, scrollTopFor, sectionLayout, visibleRows } from "$lib/grid/layout";
  import type { MapPoint } from "$lib/map/points";

  interface Props {
    photos: MapPoint[];
    label: string;
    thumb: (point: MapPoint) => string;
    /** Where the grid starts, and where it is scrolled to from then on. */
    top: number;
    onscrolled: (top: number) => void;
    onopen: (point: MapPoint) => void;
    /** The photo under the pointer, or none. */
    onpoint: (point: MapPoint | null) => void;
    /** The photo reached with the keyboard, or none. */
    onreach: (point: MapPoint | null) => void;
  }

  let { photos, label, thumb, top, onscrolled, onopen, onpoint, onreach }: Props = $props();

  const CELL = 110;
  /** Same as --space-1 in tokens.css; the layout needs numbers. */
  const GAP = 4;
  /** Rows rendered above and below the screen. */
  const BUFFER = 2;
  /** Rust hears what is shown at most this often, and once scrolling stopped. */
  const VISIBLE_EVERY_MS = 100;

  let scroller = $state<HTMLDivElement>();
  let width = $state(0);
  let viewport = $state(0);
  let scrollTop = $state(0);
  /** The photo the keyboard is at; -1 before the first key. */
  let current = $state(-1);
  let byKeyboard = $state(false);

  const layout = $derived(sectionLayout(width, CELL, GAP, [{ dir: "", count: photos.length }], false));
  const range = $derived(visibleRows(scrollTop, viewport, layout, BUFFER));
  const rows = $derived(width > 0 && viewport > 0 ? layout.list.slice(range.first, range.last) : []);

  /** The photos of those rows, each with where it goes. */
  const cells = $derived(
    rows.flatMap((row) =>
      photos.slice(row.start, row.end).map((point, column) => ({
        point,
        index: row.start + column,
        name: point.path.slice(point.path.lastIndexOf("/") + 1),
        x: column * (layout.size + GAP),
        y: row.top,
      })),
    ),
  );

  // Back at the place it was left, as soon as there is something to scroll.
  let placed = false;
  $effect(() => {
    if (placed || !scroller || rows.length === 0) return;
    placed = true;
    scroller.scrollTop = untrack(() => top);
  });

  // Other photos: the keyboard starts over.
  $effect(() => {
    void photos;
    current = -1;
  });

  /** Other photos after moving the map: from the start. */
  export function toTop() {
    if (scroller) scroller.scrollTop = 0;
  }

  function onscroll() {
    if (!scroller) return;
    scrollTop = scroller.scrollTop;
    if (placed) onscrolled(scrollTop);
  }

  function pointAt(event: Event): MapPoint | null {
    const index = (event.target as Element).closest<HTMLElement>("[data-index]")?.dataset.index;
    return index === undefined ? null : (photos[Number(index)] ?? null);
  }

  function onclick(event: MouseEvent) {
    const point = pointAt(event);
    if (point) onopen(point);
  }

  function reach(index: number) {
    current = index;
    byKeyboard = true;
    onreach(photos[index] ?? null);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.key === "Enter") {
      const point = photos[current];
      if (!point) return;
      event.preventDefault();
      onopen(point);
      return;
    }
    const pageRows = Math.max(1, Math.floor(viewport / layout.rowHeight));
    const next = moveSelection(current, event.key, layout, photos.length, pageRows);
    if (next === null || !scroller) return;
    event.preventDefault();
    scroller.scrollTop = scrollTopFor(next, scroller.scrollTop, viewport, layout);
    reach(next);
  }

  function onfocus() {
    // With Tab, not with a click: at the first photo that shows in full.
    if (!scroller?.matches(":focus-visible") || photos.length === 0) return;
    const row = layout.list.find((r) => r.top >= scrollTop);
    reach(current >= 0 ? current : (row?.start ?? 0));
  }

  function onblur() {
    byKeyboard = false;
    onreach(null);
  }

  /** A thumbnail that failed (it had scrolled away) is asked for once more. */
  const retried = new SvelteSet<string>();

  // Tell Rust what is rendered, so it makes those first and drops the rest.
  let latest: string[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stale = false;
  function sendVisible() {
    void invoke("thumbs_visible", { paths: latest });
    stale = false;
    timer = setTimeout(() => {
      timer = undefined;
      if (stale) sendVisible();
    }, VISIBLE_EVERY_MS);
  }
  $effect(() => {
    latest = cells.map((c) => c.point.path);
    if (!isTauri() || latest.length === 0) return;
    stale = true;
    timer ??= setTimeout(sendVisible, VISIBLE_EVERY_MS);
  });
  onDestroy(() => clearTimeout(timer));
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="photos"
  role="listbox"
  tabindex="0"
  aria-label={label}
  aria-activedescendant={byKeyboard && current >= 0 ? `map-photo-${current}` : undefined}
  bind:this={scroller}
  bind:clientWidth={width}
  bind:clientHeight={viewport}
  {onscroll}
  {onclick}
  {onkeydown}
  {onfocus}
  {onblur}
  onpointerover={(event) => onpoint(pointAt(event))}
  onpointerleave={() => onpoint(null)}
>
  <div class="all" role="presentation" style:height="{layout.height}px">
    {#each cells as { point, index, name, x, y } (point.path)}
      <div
        id="map-photo-{index}"
        class={["photo", { current: byKeyboard && index === current }]}
        role="option"
        aria-selected={byKeyboard && index === current}
        aria-label={name}
        title={name}
        data-index={index}
        style:width="{layout.size}px"
        style:height="{layout.size}px"
        style:transform="translate({x}px, {y}px)"
      >
        <img
          src={thumb(point) + (retried.has(point.path) ? "&r=1" : "")}
          alt=""
          decoding="async"
          draggable="false"
          onerror={() => retried.add(point.path)}
        />
      </div>
    {/each}
  </div>
</div>

<style>
  .photos {
    min-width: 0;
    min-height: 0;
    overflow: hidden auto;
    outline: none;
  }

  .all {
    position: relative;
  }

  .photo {
    position: absolute;
    top: 0;
    left: 0;
    overflow: hidden;
    border-radius: var(--radius-thumb);
    background: var(--surface-sunken);
    cursor: default;
  }

  .photo img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Inside the photo, so the edge of the list does not cut it off. */
  .photo.current::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 0 0 var(--focus-width) var(--focus-ring),
      inset 0 0 0 calc(var(--focus-width) + 1px) var(--surface);
  }
</style>
