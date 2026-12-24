<script lang="ts">
  // The details of the photo in the single view (#8), in a column beside
  // it. What a hobby photographer asks first (when, with what, where) is
  // on top; aperture, exposure and the like fold out under "Details".
  // Nothing missing is filled in with "unknown": it is left out. A note
  // that the file says it was made or edited with AI comes first (#39).
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import {
    formatAperture,
    formatCoordinates,
    formatDateTime,
    formatExposure,
    formatFileSize,
    formatFocalLength,
    formatMegapixels,
    formatNumber,
    formatPlace,
    NNBSP,
  } from "$lib/format";
  import type { Entry } from "$lib/folder/folder.svelte";
  import TagField from "$lib/components/TagField.svelte";
  import CaptionField from "$lib/components/CaptionField.svelte";
  import MiniMap from "$lib/components/MiniMap.svelte";
  import type { Person } from "$lib/components/PeopleView.svelte";
  import { namesInPhoto, type NameInPhoto } from "$lib/people";
  import { peopleIn, watchPeople } from "$lib/people.svelte";

  /** Tags of the photo or the selected photos (#16), and what to do with them. */
  export interface Tagging {
    tags: string[];
    partial: boolean;
    writable: boolean;
    onadd: (tag: string) => void;
    onremove: (tag: string) => void;
  }

  /** The caption of the one photo shown or chosen (#80). */
  export interface Captioning {
    caption: string;
    writable: boolean;
    onsave: (text: string) => void;
  }

  /** What photo_info sends (thumbs/backend.rs PhotoInfo). */
  interface Info {
    make: string | null;
    model: string | null;
    lens: string | null;
    taken: string | null;
    offset: string | null;
    fNumber: number | null;
    exposure: number | null;
    iso: number | null;
    focalLength: number | null;
    focalLength35: number | null;
    latitude: number | null;
    longitude: number | null;
    width: number | null;
    height: number | null;
    /** ai.rs AiInfo: what the file says about AI, if anything. */
    ai: { kind: "generated" | "edited"; tool: string | null } | null;
  }

  interface Props {
    /** Full path of the photo. */
    path: string;
    /** The photo, or null in the grid with nothing selected. */
    entry: Entry | null;
    /** Above the details, e.g. "3 of 40 selected" in the grid. */
    note?: string;
    /** The tags field (#16); none for videos. */
    tagging?: Tagging | null;
    /** The caption field (#80); none for videos or several photos. */
    captioning?: Captioning | null;
    /** A click on the small map (#48): the big map at this place. */
    onshowplace?: (lat: number, lon: number) => void;
    /** A click on a name (#53): that person's photos. */
    onshowperson?: (person: Person) => void;
  }

  let { path, entry, note, tagging = null, captioning = null, onshowplace, onshowperson }: Props = $props();

  $effect(() => watchPeople());

  /** Holding an arrow key in the grid: ask Rust only once it rests. */
  const ASK_DELAY_MS = 120;

  let info = $state<Info | null>(null);
  // Only the kind: a new entry object for the same photo (stars changed)
  // must not ask again.
  const entryKind = $derived(entry?.kind);

  $effect(() => {
    const target = path;
    const kind = entryKind;
    info = null;
    if (!kind || kind === "video" || !isTauri()) return;
    const timer = setTimeout(() => {
      void invoke<Info | null>("photo_info", { path: target }).then((result) => {
        if (target === path) info = result;
      });
    }, ASK_DELAY_MS);
    return () => clearTimeout(timer);
  });

  /** "Apple iPhone 14" reads twice as "Apple"; cameras often repeat the make. */
  function camera(i: Info): string | null {
    if (!i.model) return i.make;
    if (!i.make || i.model.toLowerCase().startsWith(i.make.toLowerCase().split(" ")[0])) return i.model;
    return `${i.make} ${i.model}`;
  }

  type Row = { label: string; value: string; note?: string; names?: NameInPhoto[] };

  const main = $derived.by((): Row[] => {
    const locale = i18n.locale;
    const rows: Row[] = [];
    if (!entry) return rows;
    if (info?.taken) {
      rows.push({
        label: t("info.taken"),
        value: formatDateTime(info.taken, locale),
        note: info.offset ? `UTC${info.offset}` : undefined,
      });
    } else if (entry.modified !== null) {
      rows.push({ label: t("info.modified"), value: formatDateTime(localIso(entry.modified), locale) });
    }
    const cam = info ? camera(info) : null;
    if (cam) rows.push({ label: t("info.camera"), value: cam });
    if (info?.lens) rows.push({ label: t("info.lens"), value: info.lens });
    if (info?.width && info.height) {
      rows.push({
        label: t("info.dimensions"),
        value: `${formatNumber(info.width, locale, 0)}${NNBSP}×${NNBSP}${formatNumber(info.height, locale, 0)}`,
        note: formatMegapixels(info.width, info.height, locale),
      });
    }
    rows.push({ label: t("info.size"), value: formatFileSize(entry.size, locale) });
    if (info?.latitude != null && info.longitude != null) {
      const coordinates = formatCoordinates(info.latitude, info.longitude, locale);
      const name = entry.place ? formatPlace(entry.place, locale) : "";
      rows.push(name ? { label: t("info.place"), value: name, note: coordinates } : { label: t("info.place"), value: coordinates });
    }
    const names = namesInPhoto(entry.people ?? [], peopleIn(path));
    if (names.length > 0) {
      const value = new Intl.ListFormat(locale, { type: "conjunction" }).format(names.map((n) => n.name));
      rows.push({ label: t("info.people"), value, names });
    }
    return rows;
  });

  const details = $derived.by((): Row[] => {
    const locale = i18n.locale;
    const rows: Row[] = [];
    if (!info) return rows;
    if (info.fNumber) rows.push({ label: t("info.aperture"), value: formatAperture(info.fNumber, locale) });
    if (info.exposure) rows.push({ label: t("info.exposure"), value: formatExposure(info.exposure, locale) });
    if (info.iso) rows.push({ label: t("info.iso"), value: formatNumber(info.iso, locale, 0) });
    if (info.focalLength) {
      rows.push({
        label: t("info.focalLength"),
        value: formatFocalLength(info.focalLength, locale),
        note: info.focalLength35
          ? t("info.focalLength35", { mm: formatFocalLength(info.focalLength35, locale) })
          : undefined,
      });
    }
    return rows;
  });

  /** The names with "," and "and" between them, each name with its person. */
  function listParts(names: NameInPhoto[]): { text: string; person: Person | null }[] {
    let k = 0;
    return new Intl.ListFormat(i18n.locale, { type: "conjunction" })
      .formatToParts(names.map((n) => n.name))
      .map((p) => (p.type === "element" ? { text: p.value, person: names[k++].person } : { text: p.value, person: null }));
  }

  /** A file's modification time as a wall-clock ISO string in this time zone. */
  function localIso(ms: number): string {
    const d = new Date(ms);
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
</script>

<aside class="info" aria-label={t("info.title")}>
  {#if note}<p class="text-secondary hint">{note}</p>{/if}
  {#if !entry}
    <p class="text-secondary hint">{t("info.nothingSelected")}</p>
  {:else}
    <h2 class="name selectable" title={entry.name}>{entry.name}</h2>
    {#if info?.ai}
      <div class="ai">
        <svg class="ai-symbol" viewBox="0 0 20 20" aria-hidden="true">
          <path d="M8 2.5c.5 3.2 2.3 5 5.5 5.5-3.2.5-5 2.3-5.5 5.5-.5-3.2-2.3-5-5.5-5.5 3.2-.5 5-2.3 5.5-5.5z" />
          <path d="M15 11.5c.3 1.8 1.2 2.7 3 3-1.8.3-2.7 1.2-3 3-.3-1.8-1.2-2.7-3-3 1.8-.3 2.7-1.2 3-3z" />
        </svg>
        <div>
          <p class="ai-title">{info.ai.kind === "generated" ? t("info.aiGenerated") : t("info.aiEdited")}</p>
          {#if info.ai.tool}<p class="text-secondary selectable">{t("info.aiTool", { tool: info.ai.tool })}</p>{/if}
          <p class="text-secondary ai-hint">{t("info.aiHint")}</p>
        </div>
      </div>
    {/if}
    <dl>
      {#each main as row (row.label)}
        <div class="row">
          <dt>{row.label}</dt>
          <dd class="selectable">
            {#if row.names}
              {#each listParts(row.names) as part, i (i)}
                {#if part.person && onshowperson}
                  <button
                    class="person-link"
                    type="button"
                    aria-label={t("info.showPerson", { name: part.text })}
                    onclick={() => part.person && onshowperson?.(part.person)}>{part.text}</button
                  >
                {:else}{part.text}{/if}
              {/each}
            {:else}
              {row.value}
            {/if}
            {#if row.note}<span class="text-secondary">{row.note}</span>{/if}
          </dd>
        </div>
      {/each}
    </dl>

    {#if info?.latitude != null && info.longitude != null}
      <MiniMap lat={info.latitude} lon={info.longitude} onopen={() => onshowplace?.(info!.latitude!, info!.longitude!)} />
    {/if}

    {#if captioning}
      <CaptionField {...captioning} />
    {/if}

    {#if tagging}
      <TagField {...tagging} />
    {/if}

    {#if details.length > 0}
      <details>
        <summary>{t("info.details")}</summary>
        <p class="text-secondary hint">{t("info.detailsHint")}</p>
        <dl>
          {#each details as row (row.label)}
            <div class="row">
              <dt>{row.label}</dt>
              <dd class="selectable">
                {row.value}
                {#if row.note}<span class="text-secondary">{row.note}</span>{/if}
              </dd>
            </div>
          {/each}
        </dl>
      </details>
    {:else if info && entry.kind !== "video" && !info.make && !info.taken}
      <p class="text-secondary hint">{t("info.noDetails")}</p>
    {/if}
  {/if}
</aside>

<style>
  .info {
    width: 260px;
    flex: none;
    overflow-y: auto;
    padding: var(--space-4);
    border-left: var(--border-width) solid var(--separator);
    background: var(--surface);
    display: grid;
    align-content: start;
    gap: var(--space-3);
  }

  .person-link {
    padding: 0;
    font: inherit;
    color: var(--accent-ink);
    background: none;
    border: 0;
    cursor: default;
  }

  .person-link:hover {
    text-decoration: underline;
  }

  .name {
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
    overflow-wrap: anywhere;
  }

  .ai {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    border: var(--border-width) solid var(--separator);
  }

  .ai p {
    margin: 0;
  }

  .ai-symbol {
    width: 20px;
    height: 20px;
    fill: var(--accent-ink);
  }

  .ai-title {
    font-weight: var(--font-weight-semibold);
  }

  .ai .ai-hint {
    font-size: var(--font-size-sm);
    margin-top: var(--space-1);
  }

  dl {
    margin: 0;
    display: grid;
    gap: var(--space-2);
  }

  .row {
    display: grid;
    gap: 2px;
  }

  dt {
    font-size: var(--font-size-sm);
    color: var(--text-secondary);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  dd span {
    margin-left: var(--space-1);
  }

  details {
    display: grid;
    gap: var(--space-2);
  }

  summary {
    cursor: default;
    font-weight: var(--font-weight-medium);
    margin-bottom: var(--space-2);
  }

  summary:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }

  .hint {
    font-size: var(--font-size-sm);
    margin-bottom: var(--space-2);
  }
</style>
