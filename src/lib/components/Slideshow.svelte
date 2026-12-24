<script lang="ts" module>
  /** One photo or video of the slideshow, by its full path. */
  export interface Slide {
    path: string;
    video: boolean;
    modified: number | null;
    /** The edit tag (#20), so edits show. */
    edit: string | null;
    /** The caption (#80), if it has one. */
    caption?: string;
  }
</script>

<script lang="ts">
  // The slideshow (#26): the photos one after another in full screen, with a
  // crossfade. ← and → leaf, Space pauses, Esc ends. Videos play to their
  // end before the next photo. The display stays awake meanwhile.
  import { onDestroy, onMount, untrack } from "svelte";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import { SLIDE_INTERVALS } from "$lib/settings.svelte";
  import { renditionSize } from "$lib/view/zoom";

  interface Props {
    slides: Slide[];
    start: number;
    /** Seconds per photo. */
    interval: number;
    oninterval: (seconds: number) => void;
    /** Captions are shown (#80). */
    captions: boolean;
    oncaptions: (on: boolean) => void;
    onclose: () => void;
  }

  let { slides, start, interval, oninterval, captions, oncaptions, onclose }: Props = $props();
  const hasCaptions = $derived(slides.some((s) => s.caption));

  let index = $state(untrack(() => Math.min(Math.max(0, start), slides.length - 1)));
  /** The slide fading out under the current one. */
  let previous = $state<number | null>(null);
  let paused = $state(false);
  /** The bar shows after the pointer moved, for a few seconds. */
  let barShown = $state(true);
  let width = $state(typeof window === "undefined" ? 1920 : window.innerWidth);
  let height = $state(typeof window === "undefined" ? 1080 : window.innerHeight);
  let wasFullscreen = false;

  const dpr = typeof window === "undefined" ? 1 : window.devicePixelRatio;
  const size = $derived(renditionSize({ width, height }, dpr));
  const slide = $derived(slides[index]);

  function urlOf(s: Slide): string | undefined {
    if (!isTauri()) return undefined;
    if (s.video) return convertFileSrc(s.path, "lk-video");
    const edit = s.edit ? `&e=${s.edit}` : "";
    return `${convertFileSrc(s.path, "lk-image")}?s=${size}&m=${s.modified ?? 0}${edit}`;
  }

  function show(next: number) {
    if (slides.length === 0) return;
    const wrapped = (next + slides.length) % slides.length;
    if (wrapped === index) return;
    previous = index;
    index = wrapped;
    setTimeout(() => {
      if (previous !== null && previous !== index) previous = null;
    }, 900);
    // The one after next is asked for early, so it is there in time.
    const after = slides[(wrapped + 1) % slides.length];
    const url = after && !after.video ? urlOf(after) : undefined;
    if (url) new Image().src = url;
  }

  // Photos change after the interval; a video says when it ended.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void index;
    const seconds = interval;
    const still = paused || slide?.video;
    clearTimeout(timer);
    if (!still) timer = setTimeout(() => show(index + 1), seconds * 1000);
    return () => clearTimeout(timer);
  });

  function togglePause() {
    paused = !paused;
    announce(paused ? t("slideshow.paused") : t("slideshow.playing"));
    const video = document.querySelector<HTMLVideoElement>(".slideshow video.current");
    if (video) {
      if (paused) video.pause();
      else void video.play();
    }
  }

  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  function onpointermove() {
    barShown = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => (barShown = false), 2500);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const keys: Record<string, () => void> = {
      ArrowRight: () => show(index + 1),
      ArrowDown: () => show(index + 1),
      ArrowLeft: () => show(index - 1),
      ArrowUp: () => show(index - 1),
      " ": togglePause,
      Escape: onclose,
    };
    const action = keys[event.key];
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    action();
  }

  function onresize() {
    width = window.innerWidth;
    height = window.innerHeight;
  }

  let root = $state<HTMLElement>();
  onMount(() => {
    root?.focus();
    onpointermove();
    window.addEventListener("resize", onresize);
    if (isTauri()) {
      void invoke("keep_awake", { on: true });
      const win = getCurrentWindow();
      void win.isFullscreen().then((full) => {
        wasFullscreen = full;
        if (!full) void win.setFullscreen(true);
      });
    }
    announce(t("slideshow.started", { n: formatNumber(slides.length, i18n.locale) }));
  });

  onDestroy(() => {
    clearTimeout(timer);
    clearTimeout(hideTimer);
    if (typeof window !== "undefined") window.removeEventListener("resize", onresize);
    if (isTauri()) {
      void invoke("keep_awake", { on: false });
      if (!wasFullscreen) void getCurrentWindow().setFullscreen(false);
    }
  });

  function nameOf(s: Slide): string {
    return s.path.slice(s.path.lastIndexOf("/") + 1);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class={["slideshow", { idle: !barShown }]}
  aria-label={t("slideshow.label")}
  aria-roledescription={t("slideshow.label")}
  tabindex="-1"
  bind:this={root}
  {onkeydown}
  {onpointermove}
>
  {#each slides as s, i (s.path)}
    {#if i === index || i === previous}
      {#if s.video}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          class={["slide", { current: i === index }]}
          src={urlOf(s)}
          {@attach (el: HTMLVideoElement) => {
            if (i === index && !paused) void el.play().catch(() => {});
          }}
          playsinline
          onended={() => i === index && show(index + 1)}
          onerror={() => i === index && setTimeout(() => show(index + 1), 1000)}
        ></video>
      {:else}
        <img class={["slide", { current: i === index }]} src={urlOf(s)} alt={i === index ? nameOf(s) : ""} draggable="false" />
      {/if}
    {/if}
  {/each}

  {#if captions && slide?.caption && !slide.video}
    {#key index}
      <p class="caption">{slide.caption}</p>
    {/key}
  {/if}

  <div class="bar" role="toolbar" aria-label={t("slideshow.controls")}>
    <button class="control" type="button" onclick={() => show(index - 1)} aria-label={t("view.previous")} title={t("view.previous")}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
    </button>
    <button class="control" type="button" onclick={togglePause} aria-label={paused ? t("slideshow.play") : t("slideshow.pause")} title={paused ? t("slideshow.play") : t("slideshow.pause")}>
      {#if paused}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3v10l8-5z" fill="currentColor" /></svg>
      {:else}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 3h2.5v10H4.5zM9 3h2.5v10H9z" fill="currentColor" /></svg>
      {/if}
    </button>
    <button class="control" type="button" onclick={() => show(index + 1)} aria-label={t("view.next")} title={t("view.next")}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3 5 5-5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
    </button>
    <span class="position">
      {t("view.position", { n: formatNumber(index + 1, i18n.locale), total: formatNumber(slides.length, i18n.locale) })}
    </span>
    <label class="interval">
      <span class="visually-hidden">{t("slideshow.interval")}</span>
      <select value={interval} onchange={(e) => oninterval(Number(e.currentTarget.value))}>
        {#each SLIDE_INTERVALS as seconds (seconds)}
          <option value={seconds}>{t("slideshow.seconds", { n: formatNumber(seconds, i18n.locale) })}</option>
        {/each}
      </select>
    </label>
    {#if hasCaptions}
      <button class="control" type="button" aria-pressed={captions} onclick={() => oncaptions(!captions)}>
        {t("slideshow.captions")}
      </button>
    {/if}
    <button class="control end" type="button" onclick={onclose}>{t("slideshow.end")}</button>
  </div>
</section>

<style>
  .slideshow {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: var(--slideshow);
    color: var(--slideshow-text);
    outline: none;
  }

  .slideshow.idle {
    cursor: none;
  }

  .slide {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 0;
    transition: opacity var(--duration-slide) var(--easing);
    user-select: none;
  }

  .slide.current {
    opacity: 1;
    animation: fade-in var(--duration-slide) var(--easing);
  }

  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }

  /* Above the bar, so both can show at once. */
  .caption {
    position: absolute;
    left: 50%;
    bottom: calc(var(--space-6) + var(--control-height) + var(--space-6));
    transform: translateX(-50%);
    max-width: min(80%, 60ch);
    margin: 0;
    padding: var(--space-2) var(--space-3);
    text-align: center;
    font-size: var(--font-size-md);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--slideshow) 60%, transparent);
    animation: fade-in var(--duration-slide) var(--easing);
  }

  .control[aria-pressed="true"] {
    background: color-mix(in srgb, var(--slideshow-text) 22%, transparent);
  }

  .bar {
    position: absolute;
    left: 50%;
    bottom: var(--space-6);
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--slideshow) 70%, transparent);
    border: var(--border-width) solid color-mix(in srgb, var(--slideshow-text) 25%, transparent);
    transition: opacity var(--duration-base) var(--easing);
  }

  .idle .bar {
    opacity: 0;
  }

  .bar:focus-within {
    opacity: 1;
  }

  .control {
    display: inline-grid;
    place-items: center;
    min-width: var(--control-height);
    min-height: var(--control-height);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius);
    font: inherit;
    color: var(--slideshow-text);
    background: transparent;
    cursor: pointer;
  }

  .control:hover {
    background: color-mix(in srgb, var(--slideshow-text) 15%, transparent);
  }

  .control:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .control svg {
    width: 16px;
    height: 16px;
  }

  .position {
    padding: 0 var(--space-2);
    font-variant-numeric: tabular-nums;
  }

  .interval select {
    color: var(--slideshow-text);
    background: transparent;
    border-color: color-mix(in srgb, var(--slideshow-text) 35%, transparent);
  }

  .interval option {
    color: var(--text);
    background: var(--surface);
  }
</style>
