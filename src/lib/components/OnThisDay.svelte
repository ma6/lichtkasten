<script lang="ts">
  // "On This Day" above the timeline (#83): photos taken on today's day in
  // earlier years, a row per year. Shown only when there are some; folds
  // away with the arrow and remembers that. A click opens the photo large,
  // with the photos of all these years as its neighbours.
  import { convertFileSrc, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import type { Entry } from "$lib/folder/folder.svelte";
  import type { DayYear } from "$lib/timeline";

  interface Props {
    years: DayYear<Entry>[];
    /** Full path of an entry of the timeline. */
    pathOf: (name: string) => string;
    open: boolean;
    ontoggle: (open: boolean) => void;
    /** A photo clicked: all photos of the section, and the one clicked. */
    onshow: (paths: string[], path: string) => void;
  }

  let { years, pathOf, open, ontoggle, onshow }: Props = $props();

  const count = $derived(years.reduce((n, y) => n + y.entries.length, 0));
  const paths = $derived(years.flatMap((y) => y.entries.map((e) => pathOf(e.name))));

  function thumb(entry: Entry): string | undefined {
    if (!isTauri()) return undefined;
    const edit = entry.edit ? `&e=${entry.edit}` : "";
    return `${convertFileSrc(pathOf(entry.name), "lk-thumb")}?s=320&m=${entry.modified ?? 0}${edit}`;
  }

  function yearLabel(y: DayYear<Entry>): string {
    return t("onThisDay.ago", { count: y.ago, n: formatNumber(y.ago, i18n.locale) });
  }
</script>

<section class="on-this-day" aria-label={t("onThisDay.title")}>
  <h2>
    <button class="toggle" type="button" aria-expanded={open} onclick={() => ontoggle(!open)}>
      <svg class={["chevron", { open }]} viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3 5 5-5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
      {t("onThisDay.title")}
      <span class="text-secondary count">{t("onThisDay.count", { count, n: formatNumber(count, i18n.locale) })}</span>
    </button>
  </h2>
  {#if open}
    {#each years as y (y.year)}
      <div class="year">
        <h3 class="text-secondary">{yearLabel(y)} · {y.year}</h3>
        <ul class="strip">
          {#each y.entries as entry (entry.name)}
            <li>
              <button class="photo" type="button" title={entry.name} onclick={() => onshow(paths, pathOf(entry.name))}>
                <img src={thumb(entry)} alt={entry.caption ?? entry.name.slice(entry.name.lastIndexOf("/") + 1)} draggable="false" loading="lazy" />
                {#if entry.kind === "video"}<span class="video-mark" aria-hidden="true">▶</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/each}
  {/if}
</section>

<style>
  .on-this-day {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4) var(--space-3);
    border-bottom: var(--border-width) solid var(--separator);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-md);
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0;
    font: inherit;
    font-weight: var(--font-weight-semibold);
    color: var(--text);
    background: none;
    border: 0;
    cursor: default;
  }

  .toggle:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .count {
    font-weight: normal;
    font-size: var(--font-size-sm);
  }

  .chevron {
    width: 12px;
    height: 12px;
    transition: transform var(--duration-fast) var(--easing);
  }

  .chevron.open {
    transform: rotate(90deg);
  }

  .year {
    display: grid;
    gap: var(--space-1);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: normal;
  }

  .strip {
    display: flex;
    gap: var(--space-2);
    margin: 0;
    padding: 0 0 var(--space-1);
    list-style: none;
    overflow-x: auto;
  }

  .photo {
    position: relative;
    display: block;
    width: 96px;
    height: 96px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface-sunken);
    cursor: default;
  }

  .photo:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .photo img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .video-mark {
    position: absolute;
    right: 4px;
    bottom: 2px;
    font-size: 10px;
    color: var(--slideshow-text);
    text-shadow: 0 0 2px var(--slideshow);
  }
</style>
