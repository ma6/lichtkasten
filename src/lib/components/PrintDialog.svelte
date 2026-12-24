<script lang="ts">
  // "Print…" (#82): layout, orientation and margins, with a preview of the
  // pages. The orientation starts as most photos suit; their shapes come
  // from the preview thumbnails. "Print…" hands over to the system print dialog, which has
  // printer, paper, copies and its own preview.
  import { untrack } from "svelte";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import PrintPage, { type PrintPhoto } from "./PrintPage.svelte";
  import { PRINT_LAYOUTS, gridFor, orientationFor, paginate, type Orientation, type PrintLayout } from "$lib/print/layout";

  export interface PrintChoice {
    layout: PrintLayout;
    margins: boolean;
    orientation: Orientation;
  }

  interface Props {
    photos: PrintPhoto[];
    initial: { layout: PrintLayout; margins: boolean };
    /** The preview thumbnail of a photo. */
    thumb: (photo: PrintPhoto) => string;
    onprint: (choice: PrintChoice) => void;
    oncancel: () => void;
  }

  let { photos, initial, thumb, onprint, oncancel }: Props = $props();

  let layout = $state<PrintLayout>(untrack(() => initial.layout));
  let margins = $state(untrack(() => initial.margins));
  let page = $state(0);
  let dialog = $state<HTMLDialogElement>();
  /** Width / height of each photo, once its thumbnail is known. */
  let aspects = $state<Record<string, number>>({});

  const pages = $derived(paginate(photos, layout));
  /** Chosen by hand; else what suits most photos. */
  let turned = $state<Orientation | null>(null);
  const orientation = $derived(turned ?? orientationFor(Object.values(aspects), layout));
  const grid = $derived(gridFor(layout, orientation));
  const shown = $derived(Math.min(page, pages.length - 1));
  /** A4 in millimetres; other papers are close enough for a preview. */
  const paper = $derived(orientation === "portrait" ? "210 / 297" : "297 / 210");

  $effect(() => {
    dialog?.showModal();
  });

  // Measure every photo once from its thumbnail, also those not on the page shown.
  $effect(() => {
    for (const photo of photos) {
      const image = new Image();
      image.onload = () => {
        if (image.naturalHeight > 0) aspects[photo.path] = image.naturalWidth / image.naturalHeight;
      };
      image.src = thumb(photo);
    }
  });

  function choose(next: PrintLayout) {
    layout = next;
    page = 0;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    onprint({ layout, margins, orientation });
  }

  /** The small page of a layout button: its cells on a 20 × 28 sheet. */
  function icon(choice: PrintLayout) {
    const g = gridFor(choice, "portrait");
    return Array.from({ length: g.cols * g.rows }, (_, k) => ({
      x: 3.5 + (k % g.cols) * (14 / g.cols),
      y: 3.5 + Math.floor(k / g.cols) * (22 / g.rows),
      w: 14 / g.cols - 1,
      h: 22 / g.rows - 1,
    }));
  }

  const n = (v: number) => formatNumber(v, i18n.locale);
</script>

<dialog
  class="print"
  bind:this={dialog}
  aria-labelledby="print-title"
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
>
  <form onsubmit={submit}>
    <h2 id="print-title">{t("print.title", { count: photos.length, n: n(photos.length) })}</h2>

    <div class="body">
      <div class="stage">
        <div class="paper" style:aspect-ratio={paper} role="img" aria-label={t("print.preview")}>
          <div class={["inner", { margins }]}>
            {#if pages[shown]}
              <PrintPage photos={pages[shown]} {grid} names={layout === "sheet"} src={thumb} />
            {/if}
          </div>
        </div>
        <div class="pager">
          <button class="button" type="button" disabled={shown <= 0} onclick={() => (page = shown - 1)} aria-label={t("print.previous")}>‹</button>
          <span class="text-secondary">{t("print.page", { page: n(shown + 1), pages: n(pages.length) })}</span>
          <button
            class="button"
            type="button"
            disabled={shown >= pages.length - 1}
            onclick={() => (page = shown + 1)}
            aria-label={t("print.next")}>›</button
          >
        </div>
      </div>

      <div class="options">
        <fieldset class="field">
          <legend class="field__label">{t("print.layout")}</legend>
          <div class="choices">
            {#each PRINT_LAYOUTS as choice (choice)}
              <button
                type="button"
                class={["choice", { pressed: layout === choice }]}
                aria-pressed={layout === choice}
                onclick={() => choose(choice)}
              >
                <svg viewBox="0 0 20 28" aria-hidden="true">
                  <rect class="sheet-outline" x="0.5" y="0.5" width="19" height="27" rx="1" />
                  {#each icon(choice) as r, k (k)}
                    <rect x={r.x} y={r.y} width={r.w} height={r.h} rx="0.5" />
                  {/each}
                </svg>
                <span>{t(`print.layouts.${choice}`)}</span>
              </button>
            {/each}
          </div>
        </fieldset>

        <label class="check">
          <input type="checkbox" bind:checked={margins} />
          <span>
            {t("print.margins")}
            <span class="field__hint">{t("print.marginsHint")}</span>
          </span>
        </label>

        <fieldset class="field">
          <legend class="field__label">{t("print.orientation")}</legend>
          <div class="segmented">
            {#each ["portrait", "landscape"] as const as o (o)}
              <label>
                <input type="radio" name="orientation" value={o} checked={orientation === o} onchange={() => (turned = o)} />
                {t(`print.${o}`)}
              </label>
            {/each}
          </div>
          <span class="field__hint">{t("print.orientationHint")}</span>
        </fieldset>
      </div>
    </div>

    <div class="buttons">
      <button class="button" type="button" onclick={oncancel}>{t("print.cancel")}</button>
      <button class="button button--primary" type="submit">{t("print.run")}</button>
    </div>
  </form>
</dialog>

<style>
  .print {
    width: min(760px, calc(100vw - 2 * var(--space-6)));
    max-height: calc(100vh - 2 * var(--space-6));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .print::backdrop {
    background: color-mix(in srgb, var(--window) 50%, transparent);
  }

  form {
    display: grid;
    gap: var(--space-4);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }

  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: var(--space-5);
    align-items: start;
  }

  .stage {
    display: grid;
    gap: var(--space-2);
    justify-items: center;
  }

  .paper {
    height: min(420px, calc(100vh - 240px));
    max-width: 100%;
    background: var(--paper);
    border: var(--border-width) solid var(--separator);
    box-shadow: 0 1px 4px color-mix(in srgb, var(--text) 20%, transparent);
  }

  .inner {
    box-sizing: border-box;
    width: 100%;
    height: 100%;
  }

  /* 12 mm of 210 mm, as printed. */
  .inner.margins {
    padding: 5.7%;
  }

  .pager {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    font-variant-numeric: tabular-nums;
  }

  .options {
    display: grid;
    gap: var(--space-4);
  }

  .choices {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-1);
  }

  .choice {
    display: grid;
    justify-items: center;
    gap: var(--space-1);
    min-width: 0;
    padding: var(--space-2) var(--space-1);
    font: inherit;
    font-size: var(--font-size-sm);
    line-height: 1.2;
    text-align: center;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
    cursor: default;
  }

  .choice.pressed {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .choice:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .choice svg {
    width: 20px;
    height: 28px;
    fill: var(--text-secondary);
  }

  .choice .sheet-outline {
    fill: none;
    stroke: var(--text-secondary);
    stroke-width: 1;
  }

  .choice.pressed svg {
    fill: var(--accent);
  }

  .choice.pressed .sheet-outline {
    stroke: var(--accent);
  }

  .check {
    display: flex;
    gap: var(--space-2);
    align-items: start;
  }

  .check input {
    margin-top: 3px;
    accent-color: var(--accent);
  }

  .check .field__hint {
    display: block;
  }

  .buttons {
    display: flex;
    justify-content: end;
    gap: var(--space-2);
  }
</style>
