<script lang="ts">
  // The trim bar of a video (#81): two handles for the start and the end,
  // moved with the pointer or the arrow keys (⇧ for whole seconds). The
  // video jumps to the handle moved; "Preview" plays only the range.
  // "Save as Copy…" hands the range to the page, which asks where.
  import { onDestroy } from "svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { arrowStep, isWhole, moveHandle, preciseClock, wholeVideo, type TrimRange } from "$lib/view/trim";

  interface Props {
    duration: number;
    player: HTMLVideoElement | undefined;
    /** Busy writing the copy: the buttons wait. */
    busy: boolean;
    onsave: (range: TrimRange) => void;
    oncancel: () => void;
  }

  let { duration, player, busy, onsave, oncancel }: Props = $props();

  let range = $state<TrimRange>(wholeVideo(0));
  let track = $state<HTMLDivElement>();
  let dragging = $state<"start" | "end" | null>(null);
  let previewing = $state(false);
  let frame = 0;

  // The whole video once its length is known.
  $effect(() => {
    if (duration > 0 && range.end === 0) range = wholeVideo(duration);
  });

  const percent = (seconds: number) => (duration > 0 ? (seconds / duration) * 100 : 0);

  function move(handle: "start" | "end", to: number) {
    range = moveHandle(range, handle, to, duration);
    stopPreview();
    if (player) {
      player.pause();
      player.currentTime = handle === "start" ? range.start : range.end;
    }
  }

  function secondsAt(event: PointerEvent): number {
    const box = track?.getBoundingClientRect();
    if (!box || box.width === 0) return 0;
    return ((event.clientX - box.left) / box.width) * duration;
  }

  function onpointerdown(event: PointerEvent, handle: "start" | "end") {
    if (event.button !== 0) return;
    event.stopPropagation();
    dragging = handle;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onpointermove(event: PointerEvent) {
    if (dragging) move(dragging, secondsAt(event));
  }

  function onpointerup() {
    dragging = null;
  }

  function onkeydown(event: KeyboardEvent, handle: "start" | "end") {
    const step = arrowStep(event.shiftKey);
    const now = range[handle];
    const to =
      event.key === "ArrowLeft" || event.key === "ArrowDown"
        ? now - step
        : event.key === "ArrowRight" || event.key === "ArrowUp"
          ? now + step
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? duration
              : null;
    if (to === null) return;
    // The view's arrow keys go to the next photo: not while on a handle.
    event.preventDefault();
    event.stopPropagation();
    move(handle, to);
  }

  /** Plays from the start handle and stops at the end handle. */
  function preview() {
    if (!player) return;
    if (previewing) {
      stopPreview();
      player.pause();
      return;
    }
    player.currentTime = range.start;
    previewing = true;
    void player.play().catch(stopPreview);
    const watch = () => {
      if (!previewing || !player) return;
      if (player.currentTime >= range.end || player.paused) {
        player.pause();
        player.currentTime = range.end;
        stopPreview();
        return;
      }
      frame = requestAnimationFrame(watch);
    };
    frame = requestAnimationFrame(watch);
  }

  function stopPreview() {
    previewing = false;
    cancelAnimationFrame(frame);
  }

  onDestroy(stopPreview);
</script>

<div class="trim" role="group" aria-label={t("trim.label")}>
  <div class="track" bind:this={track}>
    <div class="kept" style:left="{percent(range.start)}%" style:width="{percent(range.end - range.start)}%"></div>
    {#each ["start", "end"] as const as handle (handle)}
      <button
        type="button"
        class={["handle", handle, { dragging: dragging === handle }]}
        style:left="{percent(range[handle])}%"
        role="slider"
        aria-label={t(handle === "start" ? "trim.start" : "trim.end")}
        aria-valuemin={0}
        aria-valuemax={Math.round(duration * 10) / 10}
        aria-valuenow={Math.round(range[handle] * 10) / 10}
        aria-valuetext={preciseClock(range[handle])}
        title={preciseClock(range[handle])}
        onpointerdown={(e) => onpointerdown(e, handle)}
        {onpointermove}
        {onpointerup}
        onpointercancel={onpointerup}
        onkeydown={(e) => onkeydown(e, handle)}
      ></button>
    {/each}
  </div>
  <div class="row">
    <span class="time">{preciseClock(range.start)} – {preciseClock(range.end)}</span>
    <span class="length text-secondary">{t("trim.length", { time: preciseClock(range.end - range.start) })}</span>
    <span class="spacer"></span>
    <button class="button" type="button" onclick={preview} aria-pressed={previewing}>
      {previewing ? t("trim.stop") : t("trim.preview")}
    </button>
    <button class="button" type="button" onclick={oncancel}>{t("trim.cancel")}</button>
    <button class="button button--primary" type="button" disabled={busy || isWhole(range, duration)} onclick={() => onsave(range)}>
      {t("trim.save")}
    </button>
  </div>
</div>

<style>
  .trim {
    display: grid;
    gap: var(--space-2);
    width: 100%;
  }

  .track {
    position: relative;
    height: 22px;
    margin: 0 7px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--text) 15%, transparent);
  }

  .kept {
    position: absolute;
    top: 0;
    bottom: 0;
    border-block: 2px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 20%, transparent);
  }

  .handle {
    position: absolute;
    top: -3px;
    bottom: -3px;
    width: 14px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--accent);
    cursor: ew-resize;
    touch-action: none;
  }

  .handle.start {
    transform: translateX(-100%);
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }

  .handle.end {
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }

  .handle::after {
    content: "";
    position: absolute;
    top: 30%;
    bottom: 30%;
    left: calc(50% - 1px);
    width: 2px;
    border-radius: 1px;
    background: var(--accent-text);
  }

  .handle:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .time,
  .length {
    font-variant-numeric: tabular-nums;
  }

  .spacer {
    flex: 1;
  }
</style>
