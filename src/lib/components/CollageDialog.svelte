<script lang="ts">
  // "Collage…" (#30): 2 to 9 photos on one new picture. The preview is
  // built from the thumbnails with the same cells Rust draws
  // (lib/edit/collage.ts); drag a photo onto another to swap them.
  // "Save…" asks where, then Rust draws the full picture.
  import { untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber, formatPercent } from "$lib/format";
  import {
    COLLAGE_FORMATS,
    collageCells,
    layoutsFor,
    swapped,
    today,
    type CollageFormat,
    type CollageLayout,
  } from "$lib/edit/collage";

  export interface CollagePhoto {
    path: string;
    /** The thumbnail URL. */
    src: string;
  }

  interface Props {
    photos: CollagePhoto[];
    /** The new file was saved. */
    onsaved: (path: string) => void;
    /** Saving failed; the page says why. */
    onerror: (error: string) => void;
    oncancel: () => void;
  }

  let { photos: initial, onsaved, onerror, oncancel }: Props = $props();

  let photos = $state(untrack(() => [...initial]));
  let layout = $state<CollageLayout>("grid");
  let format = $state<CollageFormat>("3_2");
  /** Percent of the short edge, 0 to 5. */
  let gap = $state(1.5);
  let backgroundMode = $state<"white" | "black" | "custom">("white");
  let custom = $state("#f2e8d5");
  let longEdge = $state<2048 | 4096>(2048);
  let saving = $state(false);
  let dialog = $state<HTMLDialogElement>();

  const layouts = $derived(layoutsFor(photos.length));
  const aspect = $derived(COLLAGE_FORMATS.find((f) => f.id === format)?.aspect ?? 1);
  const background = $derived(backgroundMode === "white" ? "#ffffff" : backgroundMode === "black" ? "#000000" : custom);
  /** The preview in its own units: 1000 on the long edge. */
  const box = $derived(aspect >= 1 ? { w: 1000, h: 1000 / aspect } : { w: 1000 * aspect, h: 1000 });
  const cells = $derived(collageCells(layout, photos.length, box.w, box.h, (gap / 100) * Math.min(box.w, box.h)));

  $effect(() => {
    dialog?.showModal();
  });

  const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

  // --- Swapping by dragging --------------------------------------------------

  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  function indexAt(event: PointerEvent): number | null {
    const element = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-cell]");
    return element ? Number(element.dataset.cell) : null;
  }

  function onpointerdown(event: PointerEvent, index: number) {
    if (event.button !== 0) return;
    dragFrom = index;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onpointermove(event: PointerEvent) {
    if (dragFrom !== null) dragOver = indexAt(event);
  }

  function onpointerup(event: PointerEvent) {
    const to = indexAt(event);
    if (dragFrom !== null && to !== null && to !== dragFrom) photos = swapped(photos, dragFrom, to);
    dragFrom = null;
    dragOver = null;
  }

  /** Keyboard: the photo one place on. */
  function onkeydown(event: KeyboardEvent, index: number) {
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (step === 0 || !event.altKey) return;
    event.preventDefault();
    const to = (index + step + photos.length) % photos.length;
    photos = swapped(photos, index, to);
    queueMicrotask(() => document.querySelector<HTMLElement>(`[data-cell="${to}"]`)?.focus());
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!isTauri() || saving) return;
    saving = true;
    try {
      const path = await invoke<string | null>("save_collage", {
        paths: photos.map((p) => p.path),
        options: { layout, aspect, gap: gap / 100, background, longEdge },
        date: today(),
        title: t("collage.saveTitle"),
      });
      if (path !== null) onsaved(path);
    } catch (error) {
      onerror(String(error));
    } finally {
      saving = false;
    }
  }
</script>

<dialog
  class="collage"
  bind:this={dialog}
  aria-labelledby="collage-title"
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
>
  <form onsubmit={save}>
    <h2 id="collage-title">{t("collage.title", { count: photos.length, n: formatNumber(photos.length, i18n.locale) })}</h2>

    <div class="body">
      <div class="stage">
        <div
          class="preview"
          style:aspect-ratio="{box.w} / {box.h}"
          style:background
          role="group"
          aria-label={t("collage.preview")}
        >
          {#each cells as cell, i (i)}
            <button
              type="button"
              class={["cell", { dragging: dragFrom === i, over: dragOver === i && dragFrom !== i }]}
              data-cell={i}
              style:left="{(cell.x / box.w) * 100}%"
              style:top="{(cell.y / box.h) * 100}%"
              style:width="{(cell.w / box.w) * 100}%"
              style:height="{(cell.h / box.h) * 100}%"
              aria-label={t("collage.photo", { n: i + 1, name: nameOf(photos[i].path) })}
              onpointerdown={(e) => onpointerdown(e, i)}
              {onpointermove}
              {onpointerup}
              onkeydown={(e) => onkeydown(e, i)}
            >
              <img src={photos[i].src} alt="" draggable="false" />
            </button>
          {/each}
        </div>
        <p class="hint text-secondary">{t("collage.swapHint")}</p>
      </div>

      <div class="options">
        <fieldset class="field">
          <legend class="field__label">{t("collage.layout")}</legend>
          <div class="choices">
            {#each layouts as choice (choice)}
              <button
                type="button"
                class={["choice", { pressed: layout === choice }]}
                aria-pressed={layout === choice}
                onclick={() => (layout = choice)}
              >
                <svg viewBox="0 0 36 24" aria-hidden="true">
                  {#each collageCells(choice, photos.length, 36, 24, 2) as c, k (k)}
                    <rect x={c.x} y={c.y} width={c.w} height={c.h} rx="1" />
                  {/each}
                </svg>
                <span>{t(`collage.layouts.${choice}`)}</span>
              </button>
            {/each}
          </div>
        </fieldset>

        <fieldset class="field">
          <legend class="field__label">{t("collage.format")}</legend>
          <div class="choices">
            {#each COLLAGE_FORMATS as f (f.id)}
              <button
                type="button"
                class={["choice", { pressed: format === f.id }]}
                aria-pressed={format === f.id}
                onclick={() => (format = f.id)}
              >
                <span class="shape-box" aria-hidden="true">
                  <span class="shape" style:width="{f.aspect >= 1 ? 22 : 22 * f.aspect}px" style:height="{f.aspect >= 1 ? 22 / f.aspect : 22}px"
                  ></span>
                </span>
                <span>{t(`collage.formats.${f.id}`)}</span>
              </button>
            {/each}
          </div>
        </fieldset>

        <label class="field">
          <span class="field__label row">{t("collage.gap")}<output>{formatPercent(gap / 100, i18n.locale)}</output></span>
          <input type="range" min="0" max="5" step="0.5" bind:value={gap} />
        </label>

        <fieldset class="field">
          <legend class="field__label">{t("collage.background")}</legend>
          <div class="background">
            <div class="segmented">
              <label><input type="radio" name="background" value="white" bind:group={backgroundMode} />{t("collage.white")}</label>
              <label><input type="radio" name="background" value="black" bind:group={backgroundMode} />{t("collage.black")}</label>
              <label><input type="radio" name="background" value="custom" bind:group={backgroundMode} />{t("collage.custom")}</label>
            </div>
            {#if backgroundMode === "custom"}
              <input class="colour" type="color" bind:value={custom} aria-label={t("collage.customColour")} />
            {/if}
          </div>
        </fieldset>

        <fieldset class="field">
          <legend class="field__label">{t("collage.size")}</legend>
          <div class="segmented">
            {#each [2048, 4096] as const as edge (edge)}
              <label>
                <input type="radio" name="edge" value={edge} bind:group={longEdge} />
                {t("collage.edge", { n: formatNumber(edge, i18n.locale) })}
              </label>
            {/each}
          </div>
        </fieldset>
      </div>
    </div>

    <div class="buttons">
      <button class="button" type="button" onclick={oncancel}>{t("collage.cancel")}</button>
      <button class="button button--primary" type="submit" disabled={saving}>{t("collage.save")}</button>
    </div>
  </form>
</dialog>

<style>
  .collage {
    width: min(960px, calc(100vw - 2 * var(--space-6)));
    max-height: calc(100vh - 2 * var(--space-6));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .collage::backdrop {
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
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: var(--space-5);
    align-items: start;
  }

  .stage {
    display: grid;
    gap: var(--space-2);
    justify-items: center;
  }

  .preview {
    position: relative;
    width: 100%;
    max-height: calc(100vh - 220px);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .cell {
    position: absolute;
    padding: 0;
    overflow: hidden;
    border: 0;
    background: var(--surface-sunken);
    cursor: grab;
    touch-action: none;
  }

  .cell img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
  }

  .cell.dragging {
    opacity: 0.6;
    cursor: grabbing;
  }

  .cell.over,
  .cell:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--focus-width));
  }

  .hint {
    margin: 0;
    font-size: var(--font-size-sm);
  }

  .options {
    display: grid;
    gap: var(--space-4);
  }

  .choices {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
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
    width: 36px;
    height: 24px;
    fill: var(--text-secondary);
  }

  .choice.pressed svg,
  .choice.pressed .shape {
    fill: var(--accent);
    border-color: var(--accent);
  }

  .shape-box {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
  }

  .shape {
    border: 1.5px solid var(--text-secondary);
    border-radius: 2px;
  }

  .row {
    display: flex;
    justify-content: space-between;
  }

  output {
    color: var(--text-secondary);
    font-weight: var(--font-weight-regular);
    font-variant-numeric: tabular-nums;
  }

  input[type="range"] {
    width: 100%;
    accent-color: var(--accent);
  }

  .background {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .colour {
    width: 32px;
    height: var(--control-height);
    padding: 0;
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
    background: none;
  }

  .buttons {
    display: flex;
    justify-content: end;
    gap: var(--space-2);
  }

  .button:disabled {
    opacity: 0.5;
  }
</style>
