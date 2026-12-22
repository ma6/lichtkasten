<script lang="ts" module>
  /** A group of similar shots (src-tauri/src/cleanup/mod.rs). */
  export interface CleanupGroup {
    paths: string[];
    keep: string;
    reason: "mostStars" | "sharpest" | "bestExposure" | "bestFaces" | "bestOverall";
  }
  export interface CleanupFailed {
    path: string;
    flaw: "blurry" | "tooDark" | "tooBright";
  }
  export interface CleanupPlan {
    groups: CleanupGroup[];
    failed: CleanupFailed[];
  }
</script>

<script lang="ts">
  // "Tidy Up" (#42, #43): similar shots with the one to keep suggested, and
  // blurry or badly exposed photos. Rust measures on the device and caches
  // the results; this view only proposes. Nothing goes to the Trash before
  // the button at the bottom is clicked, and ⌘Z brings it all back.
  import { onDestroy, onMount, untrack } from "svelte";
  import { Channel, convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatDateTime, formatNumber } from "$lib/format";
  import type { Entry } from "$lib/folder/folder.svelte";

  interface Props {
    /** Name of the folder, for the title. */
    title: string;
    /** The photos to tidy up (no videos). */
    entries: Entry[];
    pathOf: (name: string) => string;
    writable: boolean;
    ondone: () => void;
    /** Moves these names to the Trash; resolves when done. */
    ontrash: (names: string[]) => Promise<void>;
  }

  let { title, entries, pathOf, writable, ondone, ontrash }: Props = $props();

  type AnalysisEvent =
    | { event: "progress"; data: { done: number; total: number } }
    | { event: "finished"; data: { cancelled: boolean } };

  /** Name by path and entry by name, fixed for this visit. */
  const byPath = untrack(() => new Map(entries.map((entry) => [pathOf(entry.name), entry])));

  let progress = $state<{ done: number; total: number } | null>(null);
  let finished = $state(false);
  let unsupported = $state(false);
  let plan = $state<CleanupPlan>({ groups: [], failed: [] });
  /** Paths marked to go to the Trash. */
  let marked = $state(new Set<string>());
  /** Paths whose mark was set by hand: a new plan does not change them. */
  const touched = new Set<string>();
  /** Paths a plan has offered already, so only new ones get preselected. */
  const offered = new Set<string>();
  let preview = $state<string | null>(null);
  let busy = $state(false);

  /** Why a photo is never preselected, or null. */
  function protection(entry: Entry | undefined): string | null {
    if (!entry) return null;
    if (entry.rating > 0) return "stars";
    if (entry.tags.length > 0) return "tags";
    if (entry.albums.length > 0) return "albums";
    if (entry.edit) return "edit";
    return null;
  }

  function adopt(next: CleanupPlan) {
    const marks = new Set(marked);
    const preselect = (path: string, remove: boolean) => {
      if (offered.has(path) || touched.has(path)) return;
      offered.add(path);
      if (remove && protection(byPath.get(path)) === null) marks.add(path);
      else marks.delete(path);
    };
    for (const group of next.groups) {
      // The suggestion may change while measuring goes on.
      if (!touched.has(group.keep)) {
        marks.delete(group.keep);
        offered.add(group.keep);
      }
      for (const path of group.paths) preselect(path, path !== group.keep);
    }
    for (const failed of next.failed) preselect(failed.path, true);
    // Photos no longer in the plan lose their mark.
    const shown = new Set([...next.groups.flatMap((g) => g.paths), ...next.failed.map((f) => f.path)]);
    for (const path of marks) if (!shown.has(path)) marks.delete(path);
    plan = next;
    marked = marks;
  }

  let asking = false;
  let again = false;
  async function refreshPlan() {
    if (asking) {
      again = true;
      return;
    }
    asking = true;
    try {
      const photos = entries.map((e) => ({ path: pathOf(e.name), rating: e.rating, taken: e.taken, modified: e.modified }));
      adopt(await invoke<CleanupPlan>("cleanup_plan", { photos }));
    } finally {
      asking = false;
      if (again) {
        again = false;
        void refreshPlan();
      }
    }
  }

  let lastAsked = 0;
  onMount(() => {
    if (!isTauri()) return;
    const onEvent = new Channel<AnalysisEvent>();
    onEvent.onmessage = (message) => {
      if (message.event === "progress") {
        progress = message.data;
        // New groups show while measuring goes on, at most once a second.
        if (Date.now() - lastAsked > 1000) {
          lastAsked = Date.now();
          void refreshPlan();
        }
      } else {
        finished = true;
        void refreshPlan();
      }
    };
    const paths = entries.map((e) => pathOf(e.name));
    invoke("analyze_photos", { paths, onEvent }).catch(() => {
      unsupported = true;
      finished = true;
    });
  });

  onDestroy(() => {
    if (isTauri() && !finished) void invoke("cancel_analysis");
  });

  function toggle(path: string) {
    touched.add(path);
    const marks = new Set(marked);
    if (marks.has(path)) marks.delete(path);
    else marks.add(path);
    marked = marks;
  }

  function thumb(path: string, size = 320): string | undefined {
    const entry = byPath.get(path);
    if (!isTauri() || !entry) return undefined;
    const edit = entry.edit ? `&e=${entry.edit}` : "";
    return `${convertFileSrc(path, "lk-thumb")}?s=${size}&m=${entry.modified ?? 0}${edit}`;
  }

  function large(path: string): string | undefined {
    const entry = byPath.get(path);
    if (!isTauri() || !entry) return undefined;
    const edit = entry.edit ? `&e=${entry.edit}` : "";
    return `${convertFileSrc(path, "lk-image")}?m=${entry.modified ?? 0}${edit}`;
  }

  function nameOf(path: string): string {
    return byPath.get(path)?.name ?? path;
  }

  function timeOf(group: CleanupGroup): string | null {
    const taken = byPath.get(group.paths[0])?.taken;
    return taken ? formatDateTime(taken, i18n.locale) : null;
  }

  /** Every photo shown, in order, for ←/→ in the large view. */
  const order = $derived([...plan.groups.flatMap((g) => g.paths), ...plan.failed.map((f) => f.path)]);
  const count = $derived(marked.size);

  async function trash() {
    if (count === 0 || !writable || busy) return;
    busy = true;
    const names = order.filter((p) => marked.has(p)).map(nameOf);
    try {
      await ontrash(names);
    } finally {
      busy = false;
    }
  }

  function step(delta: number) {
    if (preview === null) return;
    const i = order.indexOf(preview);
    const next = order[i + delta];
    if (next) preview = next;
  }

  function onKey(event: KeyboardEvent) {
    if (preview !== null) {
      if (event.key === "Escape" || event.key === " ") preview = null;
      else if (event.key === "ArrowLeft") step(-1);
      else if (event.key === "ArrowRight") step(1);
      else if (event.key === "Enter") toggle(preview);
      else return;
      event.preventDefault();
      return;
    }
    const tile = (event.target as HTMLElement | null)?.closest<HTMLElement>("[data-path]");
    if (event.key === " " && tile) {
      event.preventDefault();
      preview = tile.dataset.path ?? null;
    } else if (event.key === "Escape") {
      event.preventDefault();
      ondone();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet tile(path: string, label: string | null, keep: boolean)}
  <button
    class={["tile", { removing: marked.has(path), keep }]}
    type="button"
    data-path={path}
    aria-pressed={marked.has(path)}
    aria-label={`${nameOf(path)}, ${marked.has(path) ? t("cleanup.remove") : t("cleanup.keep")}${label ? `, ${label}` : ""}`}
    title={nameOf(path)}
    onclick={() => toggle(path)}
    ondblclick={() => (preview = path)}
  >
    <span class="tile__image">
      <img src={thumb(path)} alt="" loading="lazy" draggable="false" />
      {#if marked.has(path)}
        <span class="tile__mark" aria-hidden="true">✕</span>
      {:else if keep}
        <span class="tile__keep">{t("cleanup.suggested")}</span>
      {/if}
    </span>
    <span class="tile__state">{marked.has(path) ? t("cleanup.remove") : t("cleanup.keep")}</span>
    {#if label}<span class="tile__label">{label}</span>{/if}
    {#if protection(byPath.get(path))}
      <span class="tile__label">{t(`cleanup.protected.${protection(byPath.get(path))}`)}</span>
    {/if}
  </button>
{/snippet}

<div class="cleanup">
  <div class="bar">
    <h2 class="title">{t("cleanup.title")} · {title}</h2>
    <div class="status" role="status">
      {#if progress && !finished}
        <span>{t("cleanup.checking", { done: formatNumber(progress.done, i18n.locale), total: formatNumber(progress.total, i18n.locale) })}</span>
        <progress value={progress.done} max={progress.total || 1}></progress>
        <button class="button" type="button" onclick={() => void invoke("cancel_analysis")}>{t("cleanup.cancel")}</button>
      {/if}
    </div>
    <button class="button button--primary done" type="button" onclick={ondone}>{t("cleanup.done")}</button>
  </div>

  <div class="content">
    {#if unsupported}
      <p class="empty">{t("cleanup.unsupported")}</p>
    {:else}
      <section class="section">
        <h3>{t("cleanup.similar")}</h3>
        {#if plan.groups.length > 0}
          <p class="hint">{t("cleanup.similarHint")}</p>
          {#each plan.groups as group (group.paths[0])}
            <div class="group">
              <div class="group__head">
                {#if timeOf(group)}<span>{timeOf(group)}</span>{/if}
                <span class="muted">{t("cleanup.groupCount", { n: formatNumber(group.paths.length, i18n.locale) })}</span>
              </div>
              <div class="tiles">
                {#each group.paths as path (path)}
                  {@render tile(path, path === group.keep ? t(`cleanup.reasons.${group.reason}`) : null, path === group.keep)}
                {/each}
              </div>
            </div>
          {/each}
        {:else}
          <p class="empty">{finished ? t("cleanup.noSimilar") : t("cleanup.nothingYet")}</p>
        {/if}
      </section>

      <section class="section">
        <h3>{t("cleanup.failed")}</h3>
        {#if plan.failed.length > 0}
          <p class="hint">{t("cleanup.failedHint")}</p>
          <div class="tiles">
            {#each plan.failed as failed (failed.path)}
              {@render tile(failed.path, t(`cleanup.flaws.${failed.flaw}`), false)}
            {/each}
          </div>
        {:else}
          <p class="empty">{finished ? t("cleanup.noFailed") : t("cleanup.nothingYet")}</p>
        {/if}
      </section>
    {/if}
  </div>

  <div class="footer">
    {#if !writable}<p class="note">{t("cleanup.readOnly")}</p>{/if}
    <button class="button button--primary" type="button" disabled={count === 0 || !writable || busy} onclick={() => void trash()}>
      {t("cleanup.trash", { count, n: formatNumber(count, i18n.locale) })}
    </button>
  </div>

  {#if preview !== null}
    <div class="preview" role="dialog" aria-modal="true" aria-label={nameOf(preview)}>
      <img src={large(preview)} alt={nameOf(preview)} />
      <div class="preview__bar">
        <button class="button" type="button" onclick={() => step(-1)} aria-label={t("cleanup.previous")}>←</button>
        <span>{nameOf(preview)}</span>
        <button class={["button", { "button--primary": marked.has(preview) }]} type="button" onclick={() => preview && toggle(preview)}>
          {marked.has(preview) ? t("cleanup.remove") : t("cleanup.keep")}
        </button>
        <button class="button" type="button" onclick={() => step(1)} aria-label={t("cleanup.next")}>→</button>
        <button class="button" type="button" onclick={() => (preview = null)}>{t("cleanup.close")}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .cleanup {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .bar {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-2) var(--space-4);
    border-bottom: var(--border-width) solid var(--separator);
  }

  .title {
    margin: 0;
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .status progress {
    width: 140px;
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-4);
    display: grid;
    align-content: start;
    gap: var(--space-6);
  }

  .section {
    display: grid;
    gap: var(--space-3);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }

  .hint,
  .empty {
    margin: 0;
    color: var(--text-secondary);
  }

  .group {
    display: grid;
    gap: var(--space-2);
    padding-bottom: var(--space-3);
    border-bottom: var(--border-width) solid var(--separator);
  }

  .group__head {
    display: flex;
    gap: var(--space-3);
    font-weight: var(--font-weight-medium);
  }

  .muted {
    color: var(--text-secondary);
    font-weight: var(--font-weight-regular);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: var(--space-3);
  }

  .tile {
    display: grid;
    gap: var(--space-1);
    align-content: start;
    padding: var(--space-1);
    font: inherit;
    font-size: var(--font-size-sm);
    text-align: left;
    color: var(--text);
    background: transparent;
    border: 2px solid transparent;
    border-radius: var(--radius);
    cursor: pointer;
  }

  .tile:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .tile.keep {
    border-color: var(--accent);
  }

  .tile__image {
    position: relative;
    display: block;
    aspect-ratio: 1;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--surface-sunken);
  }

  .tile__image img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: opacity var(--duration-fast) var(--easing);
  }

  .tile.removing .tile__image img {
    opacity: 0.35;
  }

  .tile__mark {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 2.2rem;
    color: var(--status-error);
  }

  .tile__keep {
    position: absolute;
    left: var(--space-1);
    top: var(--space-1);
    padding: 1px var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-text);
    font-weight: var(--font-weight-medium);
  }

  .tile__state {
    font-weight: var(--font-weight-medium);
  }

  .tile.removing .tile__state {
    color: var(--status-error);
  }

  .tile__label {
    color: var(--text-secondary);
  }

  .footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-top: var(--border-width) solid var(--separator);
  }

  .note {
    margin: 0;
    color: var(--status-info);
  }

  .preview {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: grid;
    grid-template-rows: 1fr auto;
    background: var(--slideshow);
    color: var(--slideshow-text);
  }

  .preview img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
  }

  .preview__bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-3);
  }
</style>
