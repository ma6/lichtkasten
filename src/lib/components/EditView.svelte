<script lang="ts">
  // The edit view (#20): the photo with its recipe applied, live, and the
  // tools beside it. Nothing is written until "Done"; then the recipe goes
  // into the sidecar and the original stays as it is. Rust renders every
  // preview (edit_preview) from a decoded copy it keeps, so what you see
  // here is what the grid, the single view and an export show.
  import { onDestroy, untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { t } from "$lib/i18n/index.svelte";
  import { announce } from "$lib/announcer.svelte";
  import { formatNumber } from "$lib/format";
  import { i18n } from "$lib/i18n/index.svelte";
  import type { Entry } from "$lib/folder/folder.svelte";
  import { isTextField } from "$lib/contextmenu";
  import {
    ASPECT_GROUPS,
    Steps,
    aspectOf,
    turnable,
    complete,
    coverScale,
    dragCrop,
    fitAspect,
    isOriginal,
    rotated,
    toOriginal,
    toResult,
    type AspectChoice,
    type Crop,
    type Handle,
    type Recipe,
  } from "$lib/edit/recipe";

  interface Props {
    /** The photo's full path. */
    path: string;
    entry: Entry;
    /** What the sidecar holds now; null if unedited. */
    before: Recipe | null;
    /** "Done": the recipe to write, null for the original. */
    ondone: (recipe: Recipe | null) => void;
    oncancel: () => void;
  }

  let { path, entry, before, ondone, oncancel }: Props = $props();

  const WHOLE: Crop = { x: 0, y: 0, w: 1, h: 1 };
  const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

  let recipe = $state<Recipe>(untrack(() => complete(before)));
  const steps = new Steps(untrack(() => complete(before)));
  /** Bumped with every step, so the Undo state is reactive. */
  let stepCount = $state(0);
  let tool = $state<"none" | "crop" | "redEye">("none");
  /** Size of the circle a click with the red-eye tool sets, in CSS pixels. */
  let eyeSize = $state(14);
  let aspectChoice = $state<AspectChoice>("free");
  let portrait = $state(false);
  /** The crop while a handle is dragged. */
  let liveCrop = $state<Crop | null>(null);
  /** The thirds show while something about the geometry moves. */
  let adjusting = $state(false);

  let stageWidth = $state(0);
  let stageHeight = $state(0);
  let previewUrl = $state<string | null>(null);
  let natural = $state<{ width: number; height: number } | null>(null);
  /** The recipe of the preview on screen (it lags behind while Rust renders). */
  let shown = $state<Recipe | null>(null);
  let failed = $state(false);

  const dpr = typeof window === "undefined" ? 1 : window.devicePixelRatio;
  const cropping = $derived(tool === "crop");
  /** The crop tool shows the whole frame with the crop drawn on top. */
  const previewRecipe = $derived(cropping ? { ...recipe, crop: null } : recipe);
  /** Long edge of the preview Rust renders: the stage in device pixels, in steps. */
  const previewSize = $derived(
    Math.min(2560, Math.max(512, Math.ceil((Math.max(stageWidth, stageHeight) * dpr) / 256) * 256)),
  );
  const pad = $derived(cropping ? 28 : 0);
  /** Where the preview sits on the stage, in CSS pixels. */
  const box = $derived.by(() => {
    if (!natural || stageWidth === 0) return null;
    const scale = Math.min((stageWidth - 2 * pad) / natural.width, (stageHeight - 2 * pad) / natural.height);
    const width = natural.width * scale;
    const height = natural.height * scale;
    return { x: (stageWidth - width) / 2, y: (stageHeight - height) / 2, width, height };
  });
  /** Width / height of the frame (turned, straightened photo), known while cropping. */
  const frame = $derived(cropping && natural ? natural.width / natural.height : null);
  const aspect = $derived(frame ? aspectOf(aspectChoice, frame, portrait) : null);
  const crop = $derived(liveCrop ?? recipe.crop ?? WHOLE);
  const fixingEyes = $derived(tool === "redEye");
  /** Width / height of the turned photo, from the preview on screen. */
  const shownFrame = $derived.by(() => {
    if (!natural || !shown) return null;
    const c = shown.crop ?? WHOLE;
    return natural.width / c.w / (natural.height / c.h);
  });
  /** CSS pixels per unit of the original's long edge, on screen. */
  const pxPerUnit = $derived.by(() => {
    if (!box || !shown || shownFrame === null) return null;
    const c = shown.crop ?? WHOLE;
    const frameWidth = shownFrame >= 1 ? 1 : shownFrame;
    const zoom = coverScale(shownFrame, 1, shown.straighten);
    return box.width / ((c.w * frameWidth) / zoom);
  });
  /** The manual red-eye circles where they show on screen. */
  const eyeMarks = $derived.by(() => {
    if (!fixingEyes || !box || !shown || shownFrame === null || pxPerUnit === null) return [];
    return recipe.redEyes.map((eye, i) => {
      const p = toResult(eye, shown as Recipe, shownFrame as number);
      return { i, x: box.x + p.x * box.width, y: box.y + p.y * box.height, r: eye.r * (pxPerUnit as number) };
    });
  });
  const changed = $derived.by(() => {
    void stepCount;
    return JSON.stringify(recipe) !== JSON.stringify(complete(before));
  });

  // A new preview whenever what it shows changes; at most one request runs,
  // and the newest wish follows when it returns.
  let busy = false;
  let again = false;
  async function refresh() {
    if (!isTauri()) return;
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    do {
      again = false;
      try {
        const asked = $state.snapshot(previewRecipe) as Recipe;
        const bytes = await invoke<ArrayBuffer>("edit_preview", {
          path,
          recipe: asked,
          maxPx: previewSize,
        });
        const url = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
        const img = new Image();
        img.src = url;
        await img.decode();
        if (previewUrl) URL.revokeObjectURL(previewUrl);
        previewUrl = url;
        natural = { width: img.naturalWidth, height: img.naturalHeight };
        shown = asked;
        failed = false;
      } catch {
        failed = true;
      }
    } while (again);
    busy = false;
  }

  $effect(() => {
    void JSON.stringify(previewRecipe);
    void previewSize;
    untrack(() => void refresh());
  });

  onDestroy(() => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
    if (isTauri()) void invoke("edit_preview_done");
  });

  /** A finished change: one step for ⌘Z. */
  function commit(next: Recipe = recipe) {
    recipe = next;
    steps.push($state.snapshot(next) as Recipe);
    stepCount++;
  }

  export function undo() {
    if (!steps.canUndo) return;
    recipe = complete(steps.undo());
    stepCount++;
    announce(t("edit.undone"));
  }

  export function redo() {
    if (!steps.canRedo) return;
    recipe = complete(steps.redo());
    stepCount++;
  }

  /** ⌘R, ⌥⌘R and the buttons. */
  export function rotate(quarters: number) {
    commit(rotated(recipe, quarters));
    announce(quarters > 0 ? t("edit.rotatedRight") : t("edit.rotatedLeft"));
  }

  function reset() {
    commit(complete(null));
    tool = "none";
    announce(t("edit.resetDone"));
  }

  function toggleCrop() {
    tool = cropping ? "none" : "crop";
  }

  function toggleRedEye() {
    tool = fixingEyes ? "none" : "redEye";
    if (fixingEyes) announce(t("edit.redEyeToolHint"));
  }

  /** A click with the red-eye tool: a circle there, on the original. */
  function addEye(event: MouseEvent) {
    if (!fixingEyes || !box || !shown || shownFrame === null || pxPerUnit === null) return;
    const stageBox = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const p = {
      x: (event.clientX - stageBox.left - box.x) / box.width,
      y: (event.clientY - stageBox.top - box.y) / box.height,
    };
    if (p.x < 0 || p.x > 1 || p.y < 0 || p.y > 1) return;
    const at = toOriginal(p, shown, shownFrame);
    const r = Math.min(0.2, Math.max(0.001, eyeSize / pxPerUnit));
    commit({ ...recipe, redEyes: [...recipe.redEyes, { x: at.x, y: at.y, r }] });
    announce(t("edit.redEyeAdded"));
  }

  function removeEye(index: number) {
    commit({ ...recipe, redEyes: recipe.redEyes.filter((_, i) => i !== index) });
    announce(t("edit.redEyeRemoved"));
  }

  function chooseAspect(choice: AspectChoice, upright = portrait) {
    aspectChoice = choice;
    portrait = upright;
    if (!frame) return;
    const next = fitAspect(recipe.crop ?? WHOLE, aspectOf(choice, frame, upright));
    commit({ ...recipe, crop: isWhole(next) ? null : next });
  }

  /** The i18n key of a format: no dots, they separate key parts. */
  function aspectKey(choice: AspectChoice): string {
    return choice.replace(/[.:]/g, "_");
  }

  /** "1,91:1" in German, "1.91:1" in English. */
  function ratioText(choice: AspectChoice): string {
    return i18n.locale === "de" ? choice.replace(".", ",") : choice;
  }

  /** The little shape on a format button: width and height in px inside a 30 × 22 box. */
  function shapeOf(choice: AspectChoice): { w: number; h: number } {
    const photo = frame ?? 1.5;
    const ratio = choice === "free" || choice === "original" ? photo : (aspectOf(choice, 1, portrait) ?? photo);
    const w = ratio >= 30 / 22 ? 30 : 22 * ratio;
    return { w: Math.round(w), h: Math.round(w / ratio) };
  }

  function isWhole(c: Crop): boolean {
    return c.x <= 0.0005 && c.y <= 0.0005 && c.w >= 0.999 && c.h >= 0.999;
  }

  // Dragging the crop box or one of its handles.
  let dragFrom: { x: number; y: number; crop: Crop; handle: Handle } | null = null;
  function startDrag(event: PointerEvent, handle: Handle) {
    if (event.button !== 0 || !box) return;
    event.preventDefault();
    event.stopPropagation();
    dragFrom = { x: event.clientX, y: event.clientY, crop: { ...crop }, handle };
    adjusting = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function onDrag(event: PointerEvent) {
    if (!dragFrom || !box) return;
    const dx = (event.clientX - dragFrom.x) / box.width;
    const dy = (event.clientY - dragFrom.y) / box.height;
    liveCrop = dragCrop(dragFrom.crop, dragFrom.handle, dx, dy, aspect);
  }
  function endDrag() {
    if (!dragFrom) return;
    dragFrom = null;
    adjusting = false;
    if (liveCrop) commit({ ...recipe, crop: isWhole(liveCrop) ? null : liveCrop });
    liveCrop = null;
  }

  /** Arrow keys move the crop box, with ⇧ in bigger steps. */
  function onCropKey(event: KeyboardEvent) {
    const step = event.shiftKey ? 0.05 : 0.01;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    event.stopPropagation();
    commit({ ...recipe, crop: dragCrop(crop, "move", move[0], move[1], null) });
  }

  function onkeydown(event: KeyboardEvent) {
    if (isTextField(event.target)) return;
    if (event.key === "Escape" || (event.key === "Enter" && cropping)) {
      if (tool !== "none") {
        event.preventDefault();
        tool = "none";
      }
    }
  }

  /** A slider: shown live while dragged, one step when let go; double-click resets. */
  function slide(key: keyof Recipe, value: number) {
    recipe = { ...recipe, [key]: value };
  }

  type SliderKey = "exposure" | "highlights" | "shadows" | "contrast" | "saturation" | "warmth" | "sepia" | "sharpen";

  /** −100 to +100 as people read a slider; 0 without sign. */
  function signed(value: number): string {
    const n = Math.round(value * 100);
    const text = formatNumber(Math.abs(n), i18n.locale);
    return n > 0 ? `+${text}` : n < 0 ? `\u2212${text}` : text;
  }

  function toggleAuto() {
    commit({ ...recipe, auto: !recipe.auto });
    announce(recipe.auto ? t("edit.autoOn") : t("edit.autoOff"));
  }

  function degrees(value: number): string {
    return `${formatNumber(Math.round(value * 10) / 10, i18n.locale)}\u202f°`;
  }

  let root = $state<HTMLElement>();
  $effect(() => {
    root?.focus({ preventScroll: true });
  });
</script>

{#snippet slider(key: SliderKey, label: string, min = -1)}
  <label class="slider">
    <span class="label">{label}<output>{min === 0 ? formatNumber(Math.round(recipe[key] * 100), i18n.locale) : signed(recipe[key])}</output></span>
    <input
      type="range"
      {min}
      max="1"
      step="0.01"
      value={recipe[key]}
      title={t("edit.sliderHint")}
      oninput={(e) => slide(key, Number(e.currentTarget.value))}
      onchange={() => commit()}
      ondblclick={() => commit({ ...recipe, [key]: 0 })}
    />
  </label>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="edit" aria-label={t("edit.title", { name: entry.name })} tabindex="-1" bind:this={root} {onkeydown}>
  <div class="bar">
    <span></span>
    <div class="title">
      <span class="name" title={entry.name}>{entry.name}</span>
      {#if changed}<span class="text-secondary">{t("edit.unsaved")}</span>{/if}
    </div>
    <!-- Cancel beside Done, as in macOS dialogs: both where the eye is. -->
    <div class="actions">
      <button class="button" type="button" onclick={oncancel}>{t("edit.cancel")}</button>
      <button class="button button--primary" type="button" onclick={() => ondone(isOriginal(recipe) ? null : $state.snapshot(recipe))}>
        {t("edit.done")}
      </button>
    </div>
  </div>

  <div class="body">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class={["stage", { "fixing-eyes": fixingEyes }]}
      bind:clientWidth={stageWidth}
      bind:clientHeight={stageHeight}
      onclick={addEye}
    >
      {#if failed && !previewUrl}
        <p class="text-secondary unreadable">{t("grid.unreadable", { name: entry.name })}</p>
      {:else if previewUrl && box}
        <img
          src={previewUrl}
          alt={entry.name}
          draggable="false"
          style:left="{box.x}px"
          style:top="{box.y}px"
          style:width="{box.width}px"
          style:height="{box.height}px"
        />
        {#each eyeMarks as mark (mark.i)}
          <button
            class="eye"
            type="button"
            aria-label={t("edit.redEyeRemove")}
            title={t("edit.redEyeRemove")}
            style:left="{mark.x - mark.r}px"
            style:top="{mark.y - mark.r}px"
            style:width="{mark.r * 2}px"
            style:height="{mark.r * 2}px"
            onclick={(e) => {
              e.stopPropagation();
              removeEye(mark.i);
            }}
          ></button>
        {/each}
        {#if cropping}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div
            class={["crop", { adjusting }]}
            role="group"
            tabindex="0"
            aria-label={t("edit.cropBox")}
            style:left="{box.x + crop.x * box.width}px"
            style:top="{box.y + crop.y * box.height}px"
            style:width="{crop.w * box.width}px"
            style:height="{crop.h * box.height}px"
            onpointerdown={(e) => startDrag(e, "move")}
            onpointermove={onDrag}
            onpointerup={endDrag}
            onpointercancel={endDrag}
            onkeydown={onCropKey}
          >
            <span class="third v1"></span><span class="third v2"></span>
            <span class="third h1"></span><span class="third h2"></span>
            {#each HANDLES as handle (handle)}
              {#if aspect === null || handle.length === 2}
                <span
                  class="handle {handle}"
                  aria-hidden="true"
                  onpointerdown={(e) => startDrag(e, handle)}
                  onpointermove={onDrag}
                  onpointerup={endDrag}
                  onpointercancel={endDrag}
                ></span>
              {/if}
            {/each}
          </div>
        {/if}
      {/if}
    </div>

    <aside class="tools" aria-label={t("edit.tools")}>
      <section class="group">
        <h3>{t("edit.geometry")}</h3>
        <div class="row">
          <button class="button" type="button" onclick={() => rotate(-1)} title={t("edit.rotateLeft")}>
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 7.5a5 5 0 1 0 1.6-3.7M3 1.8v3h3" fill="none" stroke="currentColor" stroke-width="1.5" /></svg>
            {t("edit.rotateLeftShort")}
          </button>
          <button class="button" type="button" onclick={() => rotate(1)} title={t("edit.rotateRight")}>
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M12.5 7.5a5 5 0 1 1-1.6-3.7M13 1.8v3h-3" fill="none" stroke="currentColor" stroke-width="1.5" /></svg>
            {t("edit.rotateRightShort")}
          </button>
        </div>
        <button class={["button", "wide", { pressed: cropping }]} type="button" aria-pressed={cropping} onclick={toggleCrop}>
          {t("edit.crop")}
        </button>
        {#if cropping}
          <div class="formats" role="group" aria-label={t("edit.aspect")}>
            <span class="label">{t("edit.aspect")}</span>
            {#each ASPECT_GROUPS as { group, choices } (group)}
              <span class="formats__group">{t(`edit.aspectGroups.${group}`)}</span>
              <div class="formats__grid">
                {#each choices as choice (choice)}
                  <button
                    class={["format", { pressed: aspectChoice === choice, wide: group === "film" }]}
                    type="button"
                    aria-pressed={aspectChoice === choice}
                    onclick={() => chooseAspect(choice)}
                  >
                    <span class="format__box" aria-hidden="true">
                      <span class={["format__shape", { free: choice === "free" }]} style:width="{shapeOf(choice).w}px"
                        style:height="{shapeOf(choice).h}px"></span>
                    </span>
                    <span class="format__name">{t(`edit.aspects.${aspectKey(choice)}`)}</span>
                    {#if group !== "general"}
                      <span class="format__ratio">{ratioText(choice)}</span>
                    {/if}
                  </button>
                {/each}
              </div>
            {/each}
          </div>
          {#if turnable(aspectChoice)}
            <div class="segmented" role="radiogroup" aria-label={t("edit.orientation")}>
              <label><input type="radio" name="orientation" checked={!portrait} onchange={() => chooseAspect(aspectChoice, false)} />{t("edit.landscape")}</label>
              <label><input type="radio" name="orientation" checked={portrait} onchange={() => chooseAspect(aspectChoice, true)} />{t("edit.portrait")}</label>
            </div>
          {/if}
        {/if}
        <label class="slider">
          <span class="label">{t("edit.straighten")}<output>{degrees(recipe.straighten)}</output></span>
          <input
            type="range"
            min="-45"
            max="45"
            step="0.5"
            value={recipe.straighten}
            oninput={(e) => {
              adjusting = true;
              slide("straighten", Number(e.currentTarget.value));
            }}
            onchange={() => {
              adjusting = false;
              commit();
            }}
            ondblclick={() => commit({ ...recipe, straighten: 0 })}
          />
        </label>
      </section>

      <section class="group">
        <h3>{t("edit.light")}</h3>
        <button class={["button", "wide", { pressed: recipe.auto }]} type="button" aria-pressed={recipe.auto} onclick={toggleAuto}>
          {t("edit.auto")}
        </button>
        {@render slider("exposure", t("edit.exposure"))}
        {@render slider("highlights", t("edit.highlights"))}
        {@render slider("shadows", t("edit.shadows"))}
        {@render slider("contrast", t("edit.contrast"))}
        {@render slider("saturation", t("edit.saturation"))}
        {@render slider("warmth", t("edit.warmth"))}
      </section>

      <section class="group">
        <h3>{t("edit.effects")}</h3>
        <label class="check">
          <input type="checkbox" checked={recipe.mono} onchange={(e) => commit({ ...recipe, mono: e.currentTarget.checked })} />
          {t("edit.mono")}
        </label>
        {@render slider("sepia", t("edit.sepia"), 0)}
        {@render slider("sharpen", t("edit.sharpen"), 0)}
      </section>

      <section class="group">
        <h3>{t("edit.redEye")}</h3>
        <label class="check">
          <input
            type="checkbox"
            checked={recipe.redEyeAuto}
            onchange={(e) => commit({ ...recipe, redEyeAuto: e.currentTarget.checked })}
          />
          {t("edit.redEyeAuto")}
        </label>
        <button class={["button", "wide", { pressed: fixingEyes }]} type="button" aria-pressed={fixingEyes} onclick={toggleRedEye}>
          {t("edit.redEyeTool")}
        </button>
        {#if fixingEyes}
          <p class="hint text-secondary">{t("edit.redEyeToolHint")}</p>
          <label class="slider">
            <span class="label">{t("edit.redEyeSize")}</span>
            <input type="range" min="4" max="48" step="1" bind:value={eyeSize} />
          </label>
        {/if}
        {#if recipe.redEyes.length > 0}
          <button class="button wide" type="button" onclick={() => commit({ ...recipe, redEyes: [] })}>
            {t("edit.redEyeClear", { n: formatNumber(recipe.redEyes.length, i18n.locale) })}
          </button>
        {/if}
      </section>

      <button class="button wide reset" type="button" disabled={isOriginal(recipe)} onclick={reset}>
        {t("edit.reset")}
      </button>
    </aside>
  </div>
</section>

<style>
  .edit {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .bar {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: var(--border-width) solid var(--separator);
  }

  .actions {
    justify-self: end;
    display: flex;
    gap: var(--space-2);
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .name {
    font-weight: var(--font-weight-medium);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--surface-sunken);
    touch-action: none;
  }

  .stage img {
    position: absolute;
    max-width: none;
    user-select: none;
  }

  .unreadable {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }

  /* The crop box: what is cut away fades into the stage. */
  .crop {
    position: absolute;
    box-shadow: 0 0 0 100vmax color-mix(in srgb, var(--surface-sunken) 75%, transparent);
    outline: 1px solid var(--surface);
    cursor: move;
  }

  .crop:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .third {
    position: absolute;
    background: color-mix(in srgb, var(--surface) 70%, transparent);
    opacity: 0;
    pointer-events: none;
  }

  .crop.adjusting .third {
    opacity: 1;
  }

  .third.v1,
  .third.v2 {
    top: 0;
    bottom: 0;
    width: 1px;
  }

  .third.v1 {
    left: 33.333%;
  }

  .third.v2 {
    left: 66.667%;
  }

  .third.h1,
  .third.h2 {
    left: 0;
    right: 0;
    height: 1px;
  }

  .third.h1 {
    top: 33.333%;
  }

  .third.h2 {
    top: 66.667%;
  }

  .handle {
    position: absolute;
    width: 14px;
    height: 14px;
    margin: -7px;
    border-radius: 50%;
    background: var(--surface);
    border: 2px solid var(--accent);
  }

  .handle.nw {
    left: 0;
    top: 0;
    cursor: nwse-resize;
  }

  .handle.n {
    left: 50%;
    top: 0;
    cursor: ns-resize;
  }

  .handle.ne {
    left: 100%;
    top: 0;
    cursor: nesw-resize;
  }

  .handle.e {
    left: 100%;
    top: 50%;
    cursor: ew-resize;
  }

  .handle.se {
    left: 100%;
    top: 100%;
    cursor: nwse-resize;
  }

  .handle.s {
    left: 50%;
    top: 100%;
    cursor: ns-resize;
  }

  .handle.sw {
    left: 0;
    top: 100%;
    cursor: nesw-resize;
  }

  .handle.w {
    left: 0;
    top: 50%;
    cursor: ew-resize;
  }

  .tools {
    width: 260px;
    flex: none;
    overflow-y: auto;
    padding: var(--space-4);
    border-left: var(--border-width) solid var(--separator);
    background: var(--surface);
    display: grid;
    align-content: start;
    gap: var(--space-5);
  }

  .group {
    display: grid;
    gap: var(--space-3);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
  }

  .row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-2);
  }

  .row svg {
    width: 14px;
    height: 14px;
  }

  .wide {
    width: 100%;
  }

  .pressed {
    background: var(--selection);
  }

  .field {
    display: grid;
    gap: var(--space-1);
  }

  .formats {
    display: grid;
    gap: var(--space-1);
  }

  .formats__group {
    margin-top: var(--space-1);
    font-size: var(--font-size-sm);
    color: var(--text-secondary);
  }

  .formats__grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--space-1);
  }

  .format {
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
    cursor: pointer;
  }

  .format:hover {
    background: var(--surface-sunken);
  }

  .format.pressed {
    background: var(--selection);
    border-color: var(--accent);
  }

  .format:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .format.wide {
    grid-column: span 2;
  }

  .format__name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .format__ratio {
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .format.pressed .format__ratio {
    color: inherit;
  }

  .format__box {
    display: grid;
    place-items: center;
    width: 30px;
    height: 22px;
  }

  .format__shape {
    border: 1.5px solid currentColor;
    border-radius: 2px;
  }

  .format__shape.free {
    border-style: dashed;
  }

  .slider {
    display: grid;
    gap: var(--space-1);
  }

  .label {
    display: flex;
    justify-content: space-between;
    gap: var(--space-2);
  }

  output {
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  input[type="range"] {
    width: 100%;
    accent-color: var(--accent);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .check input {
    accent-color: var(--accent);
  }

  .stage.fixing-eyes {
    cursor: crosshair;
  }

  .eye {
    position: absolute;
    padding: 0;
    border: 2px solid var(--accent);
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  .eye:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .hint {
    margin: 0;
    font-size: var(--font-size-sm);
  }

  .reset:disabled {
    opacity: 0.5;
  }
</style>
