<script lang="ts" module>
  /** Where the grid was scrolled when it went away (for the single view),
   * so it comes back at the same place. */
  let left: { place: string; top: number } | null = null;

  /** Where the grid of `place` starts when it comes back (#97). */
  export function returnGridTo(place: string, top: number): void {
    left = { place, top };
  }
</script>

<script lang="ts">
  // The photos of the open folder as a virtual grid (#6). Only the rows on
  // screen plus a small buffer are in the DOM, so 50,000 photos cost no
  // more than fifty. Thumbnails come over the lk-thumb scheme; the grid
  // tells Rust what it shows so those are made first.
  //
  // Focus stays on the grid itself and the selected cell is announced via
  // aria-activedescendant: cells come and go while scrolling, the focus
  // must not go with them.
  import { onDestroy, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { t } from "$lib/i18n/index.svelte";
  import type { Entry } from "$lib/folder/folder.svelte";
  import {
    cachedSize,
    moveSelection,
    photoRowOf,
    returnScrollTop,
    scrollTopFor,
    sectionLayout,
    stickyHeading,
    visibleRows,
    MONTH_HEADING_HEIGHT,
    HEADING_HEIGHT,
    type Group,
    type Row,
  } from "$lib/grid/layout";
  import { EMPTY, click, forMenu, moveTo, type Selection } from "$lib/grid/selection";
  import { anchorOf, isMenuKey, type GridMenu } from "$lib/contextmenu";
  import { markAt, yearMarks } from "$lib/timeline";
  import { drag, pressToDrag } from "$lib/drag.svelte";
  import { motionSrc, playsOnSelect } from "$lib/view/motion";

  interface Props {
    /** Folder path the entries are in. */
    path: string;
    /** What is shown, if the path does not tell: every collection is in "/". */
    place?: string;
    entries: Entry[];
    /** The selected photos and the current one (grid/selection.ts). */
    selection: Selection;
    /** Cell edge in CSS pixels, from the slider. */
    cell: number;
    label: string;
    onselect: (selection: Selection) => void;
    /** Double-click or Return: show this photo large (#7). */
    onopen: (name: string) => void;
    /** Photos whose stars are not saved yet (#12). */
    pending: ReadonlySet<string>;
    /** Stars may be set (the folder may be written). */
    writable: boolean;
    /** Keys 0–5 (the selection) or a click on a cell's stars (`names`). */
    onrate: (stars: number, names?: string[]) => void;
    /** Right-click or ⇧F10 (#38); the page builds the menu. */
    onmenu: (menu: GridMenu) => void;
    /** Subfolders are shown (#14): a heading above each folder's photos. */
    headings?: boolean;
    /** The heading of the folder itself. */
    rootLabel?: string;
    /** Groups by something else than the folder, the month in the timeline (#31). */
    groupOf?: (entry: Entry) => string;
    /** The heading of such a group. */
    groupLabel?: (key: string) => string;
    /** The years at the right edge, to jump and scroll through the timeline. */
    scrubber?: boolean;
    /** The photo whose name is being edited under its thumbnail (#27). */
    renaming?: string | null;
    /** The new stem, or null when renaming was cancelled. */
    onrenamed?: (name: string, stem: string | null) => void;
    /** Photos dropped on a folder in the sidebar (#27). */
    ondropfolder?: (names: string[], folder: string) => void;
    /** Photos dropped with ⌥ on a folder in the sidebar: copied there (#74). */
    oncopyfolder?: (names: string[], folder: string) => void;
    /** Key A or photos dropped on the tray (#18); without names the selection. */
    ontray?: (names?: string[]) => void;
    /** Photos dropped on an album in the sidebar (#19). */
    ondropalbum?: (names: string[], id: string) => void;
    /** Room around the photos, in CSS pixels. */
    padding?: number;
    /** All in one row that scrolls sideways, below the map (#103): for a few hundred photos at most. */
    strip?: boolean;
    /** The photo under the pointer, or none (#101). */
    onpoint?: (name: string | null) => void;
  }

  let {
    path,
    place = path,
    entries,
    selection,
    cell,
    label,
    onselect,
    onopen,
    pending,
    writable,
    onrate,
    onmenu,
    headings = false,
    rootLabel = "",
    groupOf,
    groupLabel = (key: string) => key,
    scrubber = false,
    renaming = null,
    onrenamed = () => {},
    ondropfolder = () => {},
    oncopyfolder = () => {},
    ontray = () => {},
    ondropalbum = () => {},
    padding = 32,
    strip = false,
    onpoint,
  }: Props = $props();

  // --- Renaming (#27) -----------------------------------------------------

  /** The stem of a name, which is all the field shows: the extension stays. */
  function stemOf(name: string): string {
    const base = name.slice(name.lastIndexOf("/") + 1);
    const dot = base.lastIndexOf(".");
    return dot > 0 ? base.slice(0, dot) : base;
  }

  /** Focus and select the whole stem when the field appears. */
  function startRename(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  let renameDone = false;
  function onRenameKey(event: KeyboardEvent, name: string) {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      renameDone = true;
      onrenamed(name, (event.currentTarget as HTMLInputElement).value.trim());
      scroller?.focus({ preventScroll: true });
    } else if (event.key === "Escape") {
      event.preventDefault();
      renameDone = true;
      onrenamed(name, null);
      scroller?.focus({ preventScroll: true });
    }
  }

  function onRenameBlur(event: FocusEvent, name: string) {
    if (renameDone) {
      renameDone = false;
      return;
    }
    // Clicking elsewhere keeps what was typed, as in the Finder.
    onrenamed(name, (event.currentTarget as HTMLInputElement).value.trim());
  }

  // --- Dragging onto a sidebar folder, album or the tray (#27, #71) ----

  function onpointerdown(event: PointerEvent) {
    stopPlacing();
    if (event.button !== 0 || renaming || !scroller) return;
    const name = (event.target as Element).closest<HTMLElement>("[data-name]")?.dataset.name;
    if (!name || (event.target as Element).closest("[data-star]")) return;
    pressToDrag(event, scroller, () => {
      const dragged = selection.chosen.has(name) ? names.filter((n) => selection.chosen.has(n)) : [name];
      if (!selection.chosen.has(name)) onselect(click(selection, names, names.indexOf(name), {}));
      const base = (n: string) => n.slice(n.lastIndexOf("/") + 1);
      return {
        paths: dragged.map((n) => (path.endsWith("/") ? path + n : `${path}/${n}`)),
        title: dragged.length === 1 ? base(dragged[0]) : t("files.dragMany", { n: dragged.length }),
        movable: writable,
        ondrop: (target, copy) => {
          if (target.kind === "folder") (copy ? oncopyfolder : ondropfolder)(dragged, target.path);
          else if (target.kind === "tray") ontray(dragged);
          else ondropalbum(dragged, target.id);
        },
      };
    });
  }

  const selected = $derived(selection.selected);
  const names = $derived(entries.map((e) => e.name));

  /** Same as --space-1 in tokens.css; the layout needs numbers. */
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

  /** The folder a name is in, relative to `path`: "" or `2023/Urlaub`. */
  const dirOf = (name: string) => name.slice(0, Math.max(0, name.lastIndexOf("/")));
  /** Runs of photos in the same folder, in grid order (#14). */
  const grouped = $derived(headings || groupOf !== undefined);
  const groups = $derived.by(() => {
    if (!grouped) return [{ dir: "", count: entries.length }];
    const keyOf = groupOf ?? ((entry: Entry) => dirOf(entry.name));
    const list: Group[] = [];
    for (const entry of entries) {
      const dir = keyOf(entry);
      const last = list.at(-1);
      if (last && last.dir === dir) last.count++;
      else list.push({ dir, count: 1 });
    }
    return list;
  });
  /** The timeline (#31): larger month headings that stay at the top (#67). */
  const months = $derived(groupOf !== undefined);
  const headingHeight = $derived(months ? MONTH_HEADING_HEIGHT : HEADING_HEIGHT);
  /** A strip is a grid just wide enough for everything in one row. */
  const innerWidth = $derived(strip ? Math.max(1, entries.length) * (cell + GAP) - GAP : Math.max(0, outerWidth - 2 * padding));
  const layout = $derived(sectionLayout(innerWidth, cell, GAP, groups, grouped, headingHeight));
  const headingRows = $derived(months ? layout.list.filter((r) => r.heading !== null) : []);
  const sticky = $derived(months ? stickyHeading(headingRows, scrollTop - padding) : null);
  const range = $derived(visibleRows(scrollTop - padding, viewport, layout, BUFFER));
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

  // Live and Motion Photos (#86): resting the pointer on one plays its
  // motion in the thumbnail, once, without sound. So does choosing it with a
  // click or the arrow keys (#121), after the same pause: going through
  // quickly starts nothing.
  const HOVER_MS = 400;
  let moving = $state<string | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let selectTimer: ReturnType<typeof setTimeout> | undefined;
  /** The photo the pointer is on and has started, until it leaves. */
  let hovered: string | null = null;
  /** The motion was chosen, so it goes on when the pointer leaves. */
  let keepMoving = false;

  function hoverLive(entry: Entry) {
    if (!(entry.live || entry.motion) || !isTauri()) return;
    clearTimeout(hoverTimer);
    hoverTimer = setTimeout(() => {
      hovered = entry.name;
      if (moving === entry.name) return;
      keepMoving = false;
      moving = entry.name;
    }, HOVER_MS);
  }

  function leaveLive(entry: Entry) {
    clearTimeout(hoverTimer);
    if (hovered === entry.name) hovered = null;
    if (moving === entry.name && !keepMoving) moving = null;
  }

  /** Selects, and plays the photo selected last if it moves. */
  function choose(next: Selection, byPointer: boolean) {
    onselect(next);
    clearTimeout(selectTimer);
    const name = next.selected;
    if (moving !== null && moving !== name) moving = null;
    if (name === null || !next.chosen.has(name) || !isTauri()) return;
    const entry = entries.find((e) => e.name === name);
    if (!entry) return;
    if (moving === name) {
      keepMoving = true;
      return;
    }
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!playsOnSelect(entry, { reduced, hovered: byPointer && hovered === name })) return;
    // One pause, not two: the pointer resting on it would start it as well.
    clearTimeout(hoverTimer);
    selectTimer = setTimeout(() => {
      if (byPointer) hovered = name;
      keepMoving = true;
      moving = name;
    }, HOVER_MS);
  }

  onDestroy(() => {
    clearTimeout(hoverTimer);
    clearTimeout(selectTimer);
  });

  function src(entry: Entry): string | undefined {
    if (!isTauri()) return undefined;
    const retry = retried.has(entry.name) ? "&r=1" : "";
    const edit = entry.edit ? `&e=${entry.edit}` : "";
    return `${convertFileSrc(fullPath(entry.name), "lk-thumb")}?s=${size}&m=${entry.modified ?? 0}${edit}${retry}`;
  }

  function cellLabel(entry: Entry): string {
    if (failed.has(entry.name)) return t("grid.unreadable", { name: entry.name });
    const parts = [entry.name];
    if (entry.rating > 0) parts.push(t("stars.label", { count: entry.rating, n: entry.rating }));
    if (entry.edit) parts.push(t("edit.edited"));
    if (entry.live || entry.motion) parts.push(t("live.label"));
    if (pending.has(entry.name)) parts.push(t("stars.unsaved"));
    return parts.join(", ");
  }

  function onError(name: string) {
    if (retried.has(name)) failed.add(name);
    else retried.add(name);
  }

  /** The rows to render with their geometry. */
  const shownRows = $derived(rows.map((row): { row: number; r: Row } => ({ row, r: layout.list[row] })).filter((x) => x.r));

  function cellsOf(row: number): Entry[] {
    const r = layout.list[row];
    return r ? entries.slice(r.start, r.end) : [];
  }

  function headingText(dir: string): string {
    if (groupOf) return groupLabel(dir);
    return dir === "" ? rootLabel : dir.split("/").join(" › ");
  }

  // --- Years at the edge (#31) ---------------------------------------------

  /** Where each year's first heading sits. */
  const marks = $derived.by(() => {
    if (!scrubber) return [];
    const firsts = new Map(yearMarks(groups.map((g) => g.dir)).map((m) => [m.key, m.year]));
    const list: { year: string; top: number }[] = [];
    for (const r of layout.list) {
      const year = r.heading !== null ? firsts.get(r.heading) : undefined;
      if (year !== undefined) {
        firsts.delete(r.heading as string);
        list.push({ year, top: r.top });
      }
    }
    return list;
  });
  /** The year at the top of the grid now. */
  const currentYear = $derived.by(() => {
    let year = marks[0]?.year;
    for (const m of marks) if (m.top <= scrollTop) year = m.year;
    return year;
  });
  let scrubbing = false;

  function jumpTo(mark: { top: number } | undefined) {
    if (!mark || !scroller) return;
    stopPlacing();
    scroller.scrollTop = mark.top;
  }

  function scrubAt(event: PointerEvent) {
    const bar = event.currentTarget as HTMLElement;
    const box = bar.getBoundingClientRect();
    jumpTo(markAt(marks, (event.clientY - box.top) / Math.max(1, box.height)));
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

  // Back from the single view: the place it had, or the current photo in
  // the middle if that is elsewhere now. The grid settles over a few frames
  // (a scroll bar appears and narrows it, capture dates re-sort it), so for
  // a moment every change places it again, until the user takes over.
  let placing = true;
  let placingUntil = 0;
  let before = 0;
  const PLACING_MS = 1500;
  onDestroy(() => {
    left = { place, top: scrollTop };
  });

  function putAt(index: number, current: typeof layout, height: number) {
    if (!scroller) return;
    const from = scroller.scrollTop || before;
    const target = index < 0 ? from : returnScrollTop(index, from - padding, height, current) + padding;
    if (Math.abs(scroller.scrollTop - target) > 1) scroller.scrollTop = Math.max(0, target);
    scrollTop = scroller.scrollTop;
  }

  function startPlacing(top: number) {
    if (!scroller) return;
    placing = true;
    placingUntil = performance.now() + PLACING_MS;
    before = top;
    left = null;
    scroller.scrollTop = before;
    // Once more after the browser laid it out, for what no effect sees.
    const settle = () => {
      if (!placing || performance.now() > placingUntil) return;
      putAt(selectedIndex, layout, viewport);
      requestAnimationFrame(settle);
    };
    requestAnimationFrame(settle);
  }

  /** Where the grid is scrolled, to come back there (#97). */
  export function scrolledTo(): number {
    return scrollTop;
  }

  /** Back to this place (#97), for a grid that stayed while its photos changed. */
  export function scrollBackTo(top: number): void {
    if (strip) scroller?.scrollTo({ left: 0 });
    else startPlacing(top);
  }

  /** The user scrolls, clicks or types: the grid is theirs now. */
  function stopPlacing() {
    placing = false;
  }

  // Keep the selection in view: after a click, a key, a photo opened from
  // outside, or when the slider changes the rows.
  $effect(() => {
    const index = selectedIndex;
    const current = layout;
    const height = viewport;
    if (!scroller || height === 0 || outerWidth === 0) return;
    untrack(() => {
      if (!scroller) return;
      if (strip) {
        document.getElementById(`photo-${index}`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
        return;
      }
      if (placing && placingUntil === 0) startPlacing(left?.place === place ? left.top : 0);
      if (placing && performance.now() <= placingUntil) {
        putAt(index, current, height);
        return;
      }
      placing = false;
      if (index < 0) return;
      const top = scroller.scrollTop;
      // In the first row, show the padding above it too.
      const first = photoRowOf(current, index) === 0;
      const target = first ? 0 : scrollTopFor(index, top - padding, height, current, months ? headingHeight : 0) + padding;
      if (first ? top > padding : Math.abs(target - top) > 1) scroller.scrollTop = target;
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
    const star = (event.target as Element).closest<HTMLElement>("[data-star]");
    const cell = (event.target as Element).closest<HTMLElement>("[data-name]");
    if (star && cell?.dataset.name) {
      // A click on a cell's stars: the whole selection if the cell is in it.
      const name = cell.dataset.name;
      const n = Number(star.dataset.star);
      const current = entries.find((e) => e.name === name)?.rating ?? 0;
      const names = selection.chosen.has(name) ? undefined : [name];
      onrate(n === current ? 0 : n, names);
      return;
    }
    scroller?.focus({ preventScroll: true });
    if (!cell?.dataset.name) {
      if (!event.metaKey && !event.shiftKey) onselect(EMPTY);
      return;
    }
    const index = names.indexOf(cell.dataset.name);
    choose(click(selection, names, index, { toggle: event.metaKey, extend: event.shiftKey }), true);
  }

  function nameAt(event: Event): string | null {
    return (event.target as Element).closest<HTMLElement>("[data-name]")?.dataset.name ?? null;
  }

  function ondblclick(event: MouseEvent) {
    const cell = (event.target as Element).closest<HTMLElement>("[data-name]");
    if (cell?.dataset.name && !event.metaKey && !event.shiftKey) onopen(cell.dataset.name);
  }

  /** A right-click on a photo outside the selection selects it first, as
   * in the Finder; beside the photos the selection stays. */
  function oncontextmenu(event: MouseEvent) {
    event.preventDefault();
    scroller?.focus({ preventScroll: true });
    const name = (event.target as Element).closest<HTMLElement>("[data-name]")?.dataset.name;
    if (name) onselect(forMenu(selection, name));
    onmenu({ on: name ? "photos" : "empty", anchor: anchorOf(event) });
  }

  function onkeydown(event: KeyboardEvent) {
    stopPlacing();
    if (isMenuKey(event)) {
      event.preventDefault();
      const cell = selectedIndex >= 0 ? document.getElementById(`photo-${selectedIndex}`) : null;
      onmenu({ on: selected !== null ? "photos" : "empty", anchor: anchorOf(event, cell ?? scroller) });
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (/^[0-5]$/.test(event.key)) {
      event.preventDefault();
      onrate(Number(event.key));
      return;
    }
    if ((event.key === "Enter" || event.key === " ") && selected !== null) {
      event.preventDefault();
      onopen(selected);
      return;
    }
    if ((event.key === "a" || event.key === "A") && !event.shiftKey && selected !== null) {
      event.preventDefault();
      ontray();
      return;
    }
    const pageRows = Math.floor(viewport / layout.rowHeight);
    const next = moveSelection(selectedIndex, event.key, layout, entries.length, pageRows);
    if (next === null) return;
    event.preventDefault();
    choose(moveTo(selection, names, next, event.shiftKey), false);
  }
</script>

<div
  class={["grid", { dragging: drag.source !== null, strip }]}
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
  onwheel={stopPlacing}
  {onclick}
  {ondblclick}
  {onpointerdown}
  {oncontextmenu}
  {onkeydown}
  onpointerover={onpoint && ((event) => onpoint(nameAt(event)))}
  onpointerleave={onpoint && (() => onpoint(null))}
>
  {#if sticky}
    <!-- The month at the top (#67); the real heading is in the grid. -->
    <div class="sticky" style:height="{headingHeight}px" style:margin-bottom="-{headingHeight}px" aria-hidden="true">
      <div class="heading month" style:height="{headingHeight}px" style:transform="translateY({sticky.offset}px)">
        <h2>{headingText(sticky.heading)}</h2>
      </div>
    </div>
  {/if}
  <div class="canvas" style:height="{layout.height + 2 * padding}px" style:width={strip ? `${innerWidth + 2 * padding}px` : undefined}>
    {#each shownRows as { row, r } (row)}
      {#if r.heading !== null}
        <div
          class={["heading", { month: months }]}
          role="row"
          aria-rowindex={row + 1}
          style:height="{r.height}px"
          style:transform="translateY({padding + r.top}px)"
        >
          <div role="rowheader"><h2 class="selectable">{headingText(r.heading)}</h2></div>
        </div>
      {:else}
      <div
        class="row"
        role="row"
        aria-rowindex={row + 1}
        style:left="{padding}px"
        style:transform="translateY({padding + r.top}px)"
        style:grid-template-columns="repeat({layout.cols}, {layout.size}px)"
        style:height="{layout.size}px"
      >
        {#each cellsOf(row) as entry, col (entry.name)}
          <div
            id="photo-{r.start + col}"
            class={["cell", { selected: selection.chosen.has(entry.name), current: entry.name === selected }]}
            role="gridcell"
            aria-selected={selection.chosen.has(entry.name)}
            aria-label={cellLabel(entry)}
            title={entry.name}
            tabindex="-1"
            data-name={entry.name}
            onpointerenter={() => hoverLive(entry)}
            onpointerleave={() => leaveLive(entry)}
          >
            {#if failed.has(entry.name)}
              <svg class="unreadable" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 5h16v14H4z M4 15l4-4 3 3 3-3 6 6" fill="none" stroke="currentColor" stroke-width="1.5" />
                <path d="M3 3l18 18" stroke="currentColor" stroke-width="1.5" />
              </svg>
            {:else}
              <img src={src(entry)} alt="" decoding="async" draggable="false" onerror={() => onError(entry.name)} />
            {/if}
            {#if entry.kind !== "video"}
              <!-- Mouse only: the keyboard uses 0–5. -->
              <span class={["rating", { set: entry.rating > 0, editable: writable }]} aria-hidden="true">
                {#each [1, 2, 3, 4, 5] as n (n)}
                  <span class={["star", { on: n <= entry.rating }]} data-star={writable ? n : undefined}>
                    <svg viewBox="0 0 16 16"><path d="M8 1.5l1.9 4.1 4.5.5-3.3 3 .9 4.4L8 11.3l-4 2.2.9-4.4-3.3-3 4.5-.5z" /></svg>
                  </span>
                {/each}
                {#if pending.has(entry.name)}
                  <span class="unsaved" title={t("stars.unsaved")}>!</span>
                {/if}
              </span>
            {/if}
            {#if renaming === entry.name}
              <input
                class="rename"
                type="text"
                value={stemOf(entry.name)}
                aria-label={t("files.renameLabel", { name: entry.name })}
                spellcheck="false"
                autocomplete="off"
                {@attach startRename}
                onkeydown={(e) => onRenameKey(e, entry.name)}
                onblur={(e) => onRenameBlur(e, entry.name)}
                onclick={(e) => e.stopPropagation()}
                ondblclick={(e) => e.stopPropagation()}
              />
            {/if}
            {#if entry.edit}
              <span class="edited" title={t("edit.edited")} aria-hidden="true">
                <svg viewBox="0 0 16 16"><path d="M2 14h3l7.5-7.5-3-3L2 11z M10.5 2.5l3 3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" /></svg>
              </span>
            {/if}
            {#if moving === entry.name}
              <video
                class="motion"
                src={motionSrc(fullPath(entry.name), entry)}
                muted
                playsinline
                autoplay
                onended={() => (moving = null)}
                onerror={() => (moving = null)}
              ></video>
            {/if}
            {#if entry.live || entry.motion}
              <span class="live" title={t("live.label")} aria-hidden="true">
                <svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="2" fill="currentColor" /><circle cx="8" cy="8" r="4.5" fill="none" stroke="currentColor" stroke-width="1.2" /><circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.4 1.4" /></svg>
              </span>
            {/if}
            {#if entry.kind === "video"}
              <span class="video" aria-label={t("grid.video")} role="img">
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 2.5v11l9-5.5z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round" /></svg>
              </span>
            {/if}
          </div>
        {/each}
      </div>
      {/if}
    {/each}
  </div>
</div>

{#if scrubber && marks.length > 1}
  <div
    class="years"
    role="group"
    aria-label={t("timeline.years")}
    onpointerdown={(e) => {
      scrubbing = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      scrubAt(e);
    }}
    onpointermove={(e) => {
      if (scrubbing) scrubAt(e);
    }}
    onpointerup={() => (scrubbing = false)}
    onpointercancel={() => (scrubbing = false)}
  >
    {#each marks as mark (mark.year)}
      <button
        type="button"
        class={["year", { current: mark.year === currentYear }]}
        aria-current={mark.year === currentYear ? "true" : undefined}
        onclick={() => jumpTo(mark)}>{mark.year}</button
      >
    {/each}
  </div>
{/if}


<style>
  .grid {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    outline: none;
    /* Scrolling a tall grid repaints only what moves. */
    contain: strict;
  }

  /* As tall as its row, and a scroll bar below it where the system shows one. */
  .grid.strip {
    flex: none;
    overflow: auto hidden;
    contain: layout paint style;
  }

  .canvas {
    position: relative;
  }

  .row {
    position: absolute;
    top: 0;
    display: grid;
    gap: var(--space-1);
    will-change: transform;
  }

  .heading {
    position: absolute;
    top: 0;
    left: var(--space-6);
    right: var(--space-6);
    display: flex;
    align-items: flex-end;
    height: 40px;
    padding-bottom: var(--space-2);
    will-change: transform;
  }

  .heading [role="rowheader"] {
    min-width: 0;
  }

  .heading h2 {
    margin: 0;
    overflow: hidden;
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The timeline's months (#67): larger, as in Apple Photos. */
  .heading.month h2 {
    font-size: var(--font-size-xl);
    font-weight: var(--font-weight-semibold);
    line-height: var(--line-height-tight);
  }

  /* The month at the top stays while its photos scroll by; the next
     month pushes it up. Above the cells, on the grid's own background. */
  .sticky {
    position: sticky;
    top: 0;
    z-index: 2;
    overflow: hidden;
    background: var(--surface);
    /* Covers the pixel row a fractional grid top would leave above it. */
    box-shadow: 0 -2px 0 var(--surface);
    pointer-events: none;
  }

  .cell {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: var(--radius-thumb);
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
    transition: transform var(--duration-base) var(--easing);
  }

  /* Over a photo the pointer zooms in a little (#57); the cell stays its
     size and cuts the rest off. Not while dragging or renaming, and with
     "Reduce motion" the duration is 0 but the zoom would still jump: off. */
  @media (hover: hover) and (prefers-reduced-motion: no-preference) {
    .grid:not(.dragging) .cell:not(:has(.rename)):hover img {
      transform: scale(1.06);
    }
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

  .rename {
    position: absolute;
    left: var(--space-1);
    right: var(--space-1);
    bottom: var(--space-1);
    z-index: 1;
    min-height: var(--control-height);
    padding: 0 var(--space-2);
    font: inherit;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--accent);
    border-radius: var(--radius-sm);
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }

  .years {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-1);
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
    touch-action: none;
  }

  .year {
    padding: 0 var(--space-1);
    font: inherit;
    font-size: var(--font-size-sm);
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
    background: none;
    border: none;
    border-radius: var(--radius-sm);
    cursor: default;
  }

  .year:hover,
  .year.current {
    color: var(--accent);
  }

  .year.current {
    font-weight: var(--font-weight-semibold);
  }

  .unreadable {
    width: 40%;
    max-width: 48px;
    color: var(--text-secondary);
  }

  /* Stars: set ones always shown, all five on hover to click. */
  .rating {
    position: absolute;
    right: var(--space-1);
    bottom: var(--space-1);
    display: none;
    align-items: center;
    gap: 1px;
    padding: 2px 4px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    color: var(--accent);
  }

  .rating.set {
    display: flex;
  }

  .rating.set .star:not(.on) {
    display: none;
  }

  .cell:hover .rating.editable {
    display: flex;
  }

  .cell:hover .rating.editable .star {
    display: grid;
  }

  .star {
    display: grid;
    place-items: center;
  }

  .star svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linejoin: round;
  }

  .star.on svg {
    fill: currentColor;
  }

  .rating.editable:hover .star svg {
    fill: currentColor;
  }

  .rating.editable .star:hover ~ .star svg {
    fill: none;
  }

  .unsaved {
    margin-left: 2px;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
    color: var(--status-warning);
  }

  /* Video (#65): a large, half see-through play triangle in the middle,
     so what the video shows stays visible. Slideshow colours and a soft
     shadow keep it readable on light and dark photos in both modes. */
  .video {
    position: absolute;
    top: 50%;
    left: 50%;
    translate: -50% -50%;
    display: grid;
    place-items: center;
    width: clamp(28px, 30%, 64px);
    aspect-ratio: 1;
    color: color-mix(in srgb, var(--slideshow-text) 50%, transparent);
    filter: drop-shadow(0 1px 3px color-mix(in srgb, var(--slideshow) 45%, transparent));
    pointer-events: none;
  }

  .video svg {
    width: 100%;
    height: 100%;
  }

  .motion {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
  }

  /* Live and Motion Photos (#86): the rings in the top left corner. */
  .live {
    position: absolute;
    left: var(--space-1);
    top: var(--space-1);
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    color: var(--slideshow-text);
    filter: drop-shadow(0 1px 2px color-mix(in srgb, var(--slideshow) 60%, transparent));
    pointer-events: none;
  }

  .live svg {
    width: 100%;
    height: 100%;
  }

  /* Edited (#20): a small pencil in the top corner, clear of the stars. */
  .edited {
    position: absolute;
    right: var(--space-1);
    top: var(--space-1);
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--surface);
    background: color-mix(in srgb, var(--text) 65%, transparent);
    pointer-events: none;
  }

  .edited svg {
    width: 12px;
    height: 12px;
  }
</style>
