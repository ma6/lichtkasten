<script module lang="ts">
  /** Live Photos play with sound (#121); off until switched on, for this run of the app. */
  const liveSound = $state({ on: false });
</script>

<script lang="ts">
  // One photo large, in place of the grid (#7). ← and → leaf through the
  // folder in the grid's order; Esc, Space or "Back" return to the grid;
  // on a Live Photo Space plays and stops its motion instead (#121).
  // Photos come over lk-image (thumbs/mod.rs): JPEG, PNG, GIF and WebP as
  // they are, the other formats at screen size and, once zoomed in past
  // that, at full size. Videos play over lk-video (video.rs, #15) with a
  // plain control bar; Space plays and pauses them.
  import ViewHead from "./ViewHead.svelte";
  import ShareIcon from "./ShareIcon.svelte";
  import { pressToDrag, type DragSource } from "$lib/drag.svelte";
  import type { Person } from "$lib/components/PeopleView.svelte";
  import { untrack } from "svelte";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import type { Entry } from "$lib/folder/folder.svelte";
  import PhotoInfo, { type Captioning, type Tagging } from "$lib/components/PhotoInfo.svelte";
  import StarRating from "$lib/components/StarRating.svelte";
  import TrimBar from "$lib/components/TrimBar.svelte";
  import { canTrim, type TrimRange } from "$lib/view/trim";
  import { motionSrc } from "$lib/view/motion";
  import { anchorOf, isMenuKey, isTextField, type ViewMenu } from "$lib/contextmenu";
  import {
    clampPan,
    containSize,
    displaySize,
    fitRatio,
    panAfterZoom,
    percent,
    pinch,
    ratioOf,
    renditionSize,
    toggle,
    zoomIn,
    zoomOut,
    type Size,
    type Zoom,
  } from "$lib/view/zoom";

  interface Props {
    path: string;
    entries: Entry[];
    /** The photo shown: the grid's current photo. */
    name: string;
    /** The details panel beside the photo (#8). */
    showInfo: boolean;
    /** Stars may be set (the folder may be written). */
    writable: boolean;
    onshow: (name: string) => void;
    /** Back to where the photo was opened (#97). */
    onclose: () => void;
    /** What that is called, for the tooltip. */
    backTo?: string;
    /** No photo is left to show. */
    onempty: () => void;
    /** The share menu below the button (#116); no button without it. */
    onshare?: (event: MouseEvent) => void;
    /** Stars for the photo shown (#12). */
    onrate: (stars: number) => void;
    /** Right-click or ⇧F10 on the photo (#38); the page builds the menu. */
    onmenu: (menu: ViewMenu) => void;
    /** The tags field in the details panel (#16). */
    tagging?: Tagging | null;
    /** The caption field in the details panel (#80). */
    captioning?: Captioning | null;
    /** A click on the caption under the photo: into the caption field. */
    oncaption?: () => void;
    /** Key A: the photo shown into the tray (#18). */
    ontray?: () => void;
    /** The photo dragged out of the view (#73); null: nothing to drag. */
    ondrag?: () => DragSource | null;
    /** "Edit": the photo shown into the edit view (#20). */
    onedit?: () => void;
    /** The small map in the details (#48): the big map at this place. */
    onshowplace?: (lat: number, lon: number) => void;
    /** A click on a name in the details (#53). */
    onshowperson?: (person: Person) => void;
    /** "Save as Copy…" of the trim bar (#81); resolves true once saved. */
    ontrim?: (start: number, end: number) => Promise<boolean>;
    /** Whether the video shown can be trimmed now (for the menu). */
    ontrimmable?: (trimmable: boolean) => void;
  }

  let {
    path,
    entries,
    name,
    showInfo,
    writable,
    onshow,
    onclose,
    backTo = "",
    onempty,
    onrate,
    onmenu,
    tagging = null,
    captioning = null,
    oncaption = () => {},
    ontray = () => {},
    ondrag,
    onedit = () => {},
    onshare,
    onshowplace,
    onshowperson,
    ontrim,
    ontrimmable = () => {},
  }: Props = $props();

  /** Formats WebKit shows itself, sent unchanged (see WEB_FORMATS in Rust). */
  const WEB = /\.(jpe?g|png|gif|webp)$/i;

  let stage = $state<HTMLDivElement>();
  let viewWidth = $state(0);
  let viewHeight = $state(0);
  let zoom = $state<Zoom>("fit");
  let panX = $state(0);
  let panY = $state(0);
  /** The photo's size as shown, from Rust (header) or the loaded image. */
  let photo = $state<Size | null>(null);
  /** The full-size rendition has loaded (HEIC, TIFF, RAW only). */
  let fullLoaded = $state(false);
  let failed = $state(false);
  let dragging = $state(false);
  let player = $state<HTMLVideoElement>();
  let playing = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  /** The video's own size, once its metadata has loaded. */
  let videoSize = $state<Size | null>(null);
  /** WebKit cannot play this video (codec): offer the default app. */
  let unplayable = $state(false);
  /** The trim bar is open (#81). */
  let trimming = $state(false);
  /** The trimmed copy is being written. */
  let trimBusy = $state(false);

  const dpr = typeof window === "undefined" ? 1 : window.devicePixelRatio;
  const index = $derived(entries.findIndex((e) => e.name === name));
  const entry = $derived(index >= 0 ? entries[index] : undefined);
  const isVideo = $derived(entry?.kind === "video");
  const view = $derived({ width: viewWidth, height: viewHeight });
  const fit = $derived(photo ? fitRatio(photo, view, dpr) : 1);
  const ratio = $derived(ratioOf(zoom, fit));
  const shown = $derived(photo ? displaySize(photo, ratio, dpr) : null);
  const zoomed = $derived(zoom !== "fit");
  const screenSize = $derived(renditionSize(view, dpr));
  /** HEIC and the like need the full-size copy once the photo is shown
   * with more pixels than the screen-size copy has. */
  const wantsFull = $derived(
    !isVideo &&
      (!WEB.test(name) || entry?.edit) &&
      photo !== null &&
      screenSize !== "full" &&
      Math.max(photo.width, photo.height) * ratio > screenSize,
  );
  const position = $derived(
    t("view.position", {
      n: formatNumber(index + 1, i18n.locale),
      total: formatNumber(entries.length, i18n.locale),
    }),
  );

  function fullPath(file: string): string {
    return path.endsWith("/") ? path + file : `${path}/${file}`;
  }

  // --- Live and Motion Photos (#86) ---

  /** The motion of the photo shown is playing, in a loop (#121). */
  let moving = $state(false);
  /** The size of that video, once its metadata has loaded. */
  let motionSize = $state<Size | null>(null);
  const isLive = $derived(!!entry && (!!entry.live || !!entry.motion));
  // Only on request (#89): the button in the photo's corner or L.
  // Leafing through stays calm.
  $effect(() => {
    void entry?.name;
    moving = false;
  });
  $effect(() => {
    if (!moving || zoomed) motionSize = null;
  });

  /** The Live Photo button sits in the top left corner of the photo itself,
   * not of the window, so it is in view also beside a portrait photo. */
  const badgeAt = $derived.by(() => {
    const inset = 12;
    if (!shown) return { x: inset, y: inset };
    return {
      x: Math.max(inset, (viewWidth - shown.width) / 2 + panX + inset),
      y: Math.max(inset, (viewHeight - shown.height) / 2 + panY + inset),
    };
  });

  /** The video of a Live Photo next to it, or the one inside a Motion Photo. */
  function motionUrl(target: Entry): string | undefined {
    return isTauri() ? motionSrc(fullPath(target.name), target) : undefined;
  }

  function urlOf(target: Entry, size: number | "full"): string | undefined {
    if (!isTauri()) return undefined;
    const base = convertFileSrc(fullPath(target.name), target.kind === "video" ? "lk-thumb" : "lk-image");
    const s = target.kind === "video" ? 640 : size;
    const edit = target.edit && target.kind !== "video" ? `&e=${target.edit}` : "";
    return `${base}?s=${s}&m=${target.modified ?? 0}${edit}`;
  }

  // Another photo: back to fit, ask Rust for its size, warm up the neighbours.
  $effect(() => {
    const current = entry;
    if (!current) return;
    untrack(() => {
      zoom = "fit";
      panX = 0;
      panY = 0;
      photo = null;
      fullLoaded = false;
      failed = false;
      playing = false;
      currentTime = 0;
      duration = 0;
      videoSize = null;
      unplayable = false;
      trimming = false;
      announce(`${current.name}, ${position}`);
      if (current.kind !== "video" && isTauri()) {
        void invoke<[number, number] | null>("photo_size", { path: fullPath(current.name) }).then((size) => {
          if (size && entry === current) photo = { width: size[0], height: size[1] };
        });
      }
      for (const near of [entries[index + 1], entries[index - 1]]) {
        const url = near && urlOf(near, screenSize);
        if (url) new Image().src = url;
      }
    });
  });

  const trimmable = $derived(isVideo && !unplayable && !!ontrim && canTrim(duration));
  $effect(() => ontrimmable(trimmable));

  /** ⌘T and the scissors button: the trim bar for the video shown. */
  export function startTrim() {
    if (!trimmable) return;
    player?.pause();
    trimming = true;
  }

  async function saveTrim(range: TrimRange) {
    if (!ontrim || trimBusy) return;
    trimBusy = true;
    try {
      if (await ontrim(range.start, range.end)) trimming = false;
    } finally {
      trimBusy = false;
    }
  }

  // The grid's current photo was removed (Trash) and nothing is left.
  $effect(() => {
    if (index < 0) onempty();
  });

  function onload(event: Event) {
    const img = event.currentTarget as HTMLImageElement;
    // Videos and photos Rust could not measure: the image tells.
    if (photo === null) photo = { width: img.naturalWidth, height: img.naturalHeight };
  }

  function videoUrl(target: Entry): string | undefined {
    return isTauri() ? convertFileSrc(fullPath(target.name), "lk-video") : undefined;
  }

  function sizeOf(event: Event): Size {
    const video = event.currentTarget as HTMLVideoElement;
    return { width: video.videoWidth, height: video.videoHeight };
  }

  /** The video element as large as its picture, so the corners round the
   * picture. Until the size is known it fills the stage (CSS). */
  function videoStyle(size: Size | null): string | undefined {
    const box = size && containSize(size, view);
    return box ? `inset:0;margin:auto;width:${box.width}px;height:${box.height}px` : undefined;
  }

  function togglePlay() {
    if (!player || unplayable) return;
    if (player.paused) void player.play().catch(() => (unplayable = true));
    else player.pause();
  }

  function clock(seconds: number): string {
    if (!Number.isFinite(seconds)) return "0:00";
    const s = Math.floor(seconds % 60);
    const m = Math.floor(seconds / 60) % 60;
    const h = Math.floor(seconds / 3600);
    const ss = String(s).padStart(2, "0");
    return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
  }

  function go(delta: number) {
    const next = entries[index + delta];
    if (next) onshow(next.name);
  }

  /** Zooms, keeping the point under `at` (from the stage's centre) in place. */
  function setZoom(next: Zoom, at = { x: 0, y: 0 }) {
    if (!photo || isVideo) return;
    const before = ratio;
    const after = ratioOf(next, fit);
    zoom = next;
    if (next === "fit") {
      panX = 0;
      panY = 0;
      return;
    }
    const size = displaySize(photo, after, dpr);
    panX = clampPan(panAfterZoom(panX, at.x, before, after), size.width, viewWidth);
    panY = clampPan(panAfterZoom(panY, at.y, before, after), size.height, viewHeight);
  }

  /** From the menu (⌘+, ⌘−, ⌘0, ⌘9) and the buttons. */
  export function zoomStep(step: string) {
    if (step === "in") setZoom(zoomIn(zoom, fit));
    else if (step === "out") setZoom(zoomOut(zoom, fit));
    else if (step === "actual") setZoom(1);
    else if (step === "fit") setZoom("fit");
  }

  function fromCentre(event: MouseEvent): { x: number; y: number } {
    const box = stage?.getBoundingClientRect();
    if (!box) return { x: 0, y: 0 };
    return { x: event.clientX - box.left - box.width / 2, y: event.clientY - box.top - box.height / 2 };
  }

  function openMenu(event: MouseEvent | KeyboardEvent) {
    event.preventDefault();
    onmenu({ anchor: anchorOf(event, stage), zoomable: !isVideo && !!entry, fitted: zoom === "fit" });
  }

  function onkeydown(event: KeyboardEvent) {
    // Typing in the panel (tags, #16) is text, not keys for the view.
    if (isTextField(event.target)) return;
    // The video's position slider keeps its arrow keys.
    if (event.target instanceof HTMLInputElement && event.target.type === "range") return;
    if (isMenuKey(event)) {
      openMenu(event);
      return;
    }
    if (event.metaKey && (event.key === "+" || event.key === "=")) {
      // ⌘+ on keyboards where + is not on the = key (the menu has ⌘=).
      event.preventDefault();
      zoomStep("in");
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    // Space on the focused sound button is about the sound.
    if (event.key === " " && (event.target as Element).closest?.(".live-tools")) return;
    if (event.key === "Escape" && trimming) {
      event.preventDefault();
      trimming = false;
      return;
    }
    if (/^[0-5]$/.test(event.key)) {
      event.preventDefault();
      onrate(Number(event.key));
      return;
    }
    if (event.key === "a" || event.key === "A") {
      event.preventDefault();
      ontray();
      return;
    }
    if ((event.key === "l" || event.key === "L") && isLive) {
      event.preventDefault();
      moving = !moving;
      return;
    }
    const keys: Record<string, () => void> = {
      ArrowLeft: () => go(-1),
      ArrowRight: () => go(1),
      ArrowUp: () => go(-1),
      ArrowDown: () => go(1),
      Home: () => go(-index),
      End: () => go(entries.length - 1 - index),
      Escape: onclose,
      " ": isVideo ? togglePlay : isLive && !failed ? () => (moving = !moving) : onclose,
    };
    const action = keys[event.key];
    if (!action) return;
    event.preventDefault();
    action();
  }

  function ondblclick(event: MouseEvent) {
    setZoom(toggle(zoom, fit), fromCentre(event));
  }

  /** Two fingers move a zoomed photo; pinching (⌃ + wheel in WebKit) zooms. */
  function onwheel(event: WheelEvent) {
    event.preventDefault();
    if (event.ctrlKey) {
      setZoom(pinch(zoom, fit, Math.exp(-event.deltaY / 100)), fromCentre(event));
    } else if (zoomed && shown) {
      panX = clampPan(panX - event.deltaX, shown.width, viewWidth);
      panY = clampPan(panY - event.deltaY, shown.height, viewHeight);
    }
  }

  // Safari's own pinch events (WKWebView on macOS).
  let gestureStart: Zoom = "fit";
  function ongesturestart(event: Event) {
    event.preventDefault();
    gestureStart = zoom;
  }
  function ongesturechange(event: Event & { scale?: number; clientX?: number; clientY?: number }) {
    event.preventDefault();
    const at = fromCentre(event as unknown as MouseEvent);
    setZoom(pinch(gestureStart, fit, event.scale ?? 1), at);
  }

  let dragFrom = { x: 0, y: 0, panX: 0, panY: 0 };
  function onpointerdown(event: PointerEvent) {
    if (event.button !== 0 || event.ctrlKey) return;
    // Not zoomed, dragging takes the photo somewhere else (#73).
    if (!zoomed) {
      if (ondrag && !isVideo && (event.target as Element).closest("img")) pressToDrag(event, event.currentTarget as HTMLElement, ondrag);
      return;
    }
    dragging = true;
    dragFrom = { x: event.clientX, y: event.clientY, panX, panY };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function onpointermove(event: PointerEvent) {
    if (!dragging || !shown) return;
    panX = clampPan(dragFrom.panX + event.clientX - dragFrom.x, shown.width, viewWidth);
    panY = clampPan(dragFrom.panY + event.clientY - dragFrom.y, shown.height, viewHeight);
  }
  function onpointerup() {
    dragging = false;
  }

  // Keep a zoomed photo over the stage when the window changes size.
  $effect(() => {
    if (!shown) return;
    const width = viewWidth;
    const height = viewHeight;
    untrack(() => {
      panX = clampPan(panX, shown.width, width);
      panY = clampPan(panY, shown.height, height);
    });
  });

  // Gesture events are not in Svelte's typings: attach them by hand.
  $effect(() => {
    const el = stage;
    if (!el) return;
    el.addEventListener("gesturestart", ongesturestart);
    el.addEventListener("gesturechange", ongesturechange);
    el.addEventListener("wheel", onwheel, { passive: false });
    return () => {
      el.removeEventListener("gesturestart", ongesturestart);
      el.removeEventListener("gesturechange", ongesturechange);
      el.removeEventListener("wheel", onwheel);
    };
  });

  let root = $state<HTMLElement>();
  $effect(() => {
    root?.focus({ preventScroll: true });
  });

  const imgStyle = $derived(
    shown
      ? `width:${shown.width}px;height:${shown.height}px;transform:translate(calc(-50% + ${panX}px), calc(-50% + ${panY}px))`
      : "max-width:100%;max-height:100%;transform:translate(-50%,-50%)",
  );
</script>

<!-- The keys work anywhere in the view, also with a button focused. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="single"
  aria-label={entry ? `${entry.name}, ${position}` : ""}
  tabindex="-1"
  bind:this={root}
  {onkeydown}
>
  <ViewHead title={name.slice(name.lastIndexOf("/") + 1)} hint={name} subtitle={position} onback={onclose} {backTo}>
    {#snippet beside()}
      {#if entry && !isVideo}
        <StarRating stars={entry.rating} disabled={!writable} hint={t("stars.readOnly")} {onrate} />
      {/if}
    {/snippet}
    {#snippet tools()}
    {#if entry && !isVideo}
      <button
        class="button"
        type="button"
        disabled={!writable}
        title={writable ? t("edit.editHint") : t("edit.readOnly")}
        onclick={onedit}
      >
        {t("edit.editShort")}
      </button>
    {/if}
    {#if entry && onshare}
      <button class="button share" type="button" aria-haspopup="menu" aria-label={t("handover.share")} title={t("handover.share")} onclick={onshare}>
        <ShareIcon />
      </button>
    {/if}
    <div class="zoom" role="group" aria-label={t("view.zoom")}>
      <button class="button" type="button" disabled={isVideo || zoom === "fit"} title={t("view.zoomOut")} aria-label={t("view.zoomOut")} onclick={() => zoomStep("out")}>−</button>
      <button class="button percent" type="button" disabled={isVideo} title={zoomed ? t("view.zoomToFit") : t("view.actualSize")} onclick={() => zoomStep(zoomed ? "fit" : "actual")}>
        {zoomed ? `${percent(ratio)} %` : t("view.fit")}
      </button>
      <button class="button" type="button" disabled={isVideo} title={t("view.zoomIn")} aria-label={t("view.zoomIn")} onclick={() => zoomStep("in")}>+</button>
    </div>
    {/snippet}
  </ViewHead>

  <div class="body">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={["stage", { zoomed, dragging, covered: motionSize !== null && !zoomed }]}
    bind:this={stage}
    bind:clientWidth={viewWidth}
    bind:clientHeight={viewHeight}
    {ondblclick}
    oncontextmenu={openMenu}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
  >
    {#if entry}
      {#if failed}
        <p class="text-secondary unreadable">{t("grid.unreadable", { name: entry.name })}</p>
      {:else}
        {#if isVideo}
          {#key entry.name}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              class="player"
              bind:this={player}
              style={videoStyle(videoSize)}
              src={videoUrl(entry)}
              poster={urlOf(entry, 640)}
              preload="metadata"
              playsinline
              onplay={() => (playing = true)}
              onpause={() => (playing = false)}
              onended={() => (playing = false)}
              ontimeupdate={(e) => (currentTime = e.currentTarget.currentTime)}
              onloadedmetadata={(e) => {
                duration = e.currentTarget.duration;
                videoSize = sizeOf(e);
              }}
              onerror={() => (unplayable = true)}
              onclick={togglePlay}
            ></video>
          {/key}
          {#if unplayable}
            <div class="unplayable">
              <p>{t("video.unplayable")}</p>
              <button class="button" type="button" onclick={() => void invoke("open_with_default_app", { paths: [fullPath(entry.name)] })}>
                {t("menu.openDefault")}
              </button>
            </div>
          {:else}
            <div class="controls" role="group" aria-label={t("video.controls")}>
              <button class="button" type="button" onclick={togglePlay} aria-label={playing ? t("video.pause") : t("video.play")} title={playing ? t("video.pause") : t("video.play")}>
                {#if playing}
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 3h2.5v10H4.5zM9 3h2.5v10H9z" fill="currentColor" /></svg>
                {:else}
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3v10l8-5z" fill="currentColor" /></svg>
                {/if}
              </button>
              <span class="time">{clock(currentTime)}</span>
              <input
                type="range"
                min="0"
                max={duration || 0}
                step="0.1"
                value={currentTime}
                aria-label={t("video.position")}
                oninput={(e) => {
                  if (player) player.currentTime = Number(e.currentTarget.value);
                }}
              />
              <span class="time">{clock(duration)}</span>
              {#if trimmable && !trimming}
                <button class="button" type="button" onclick={startTrim} aria-label={t("trim.open")} title={t("trim.open")}>
                  <svg viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="4" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.4" />
                    <circle cx="12" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.4" />
                    <path d="M5.4 10.6 12 2.5M10.6 10.6 4 2.5" fill="none" stroke="currentColor" stroke-width="1.4" />
                  </svg>
                </button>
              {/if}
            </div>
            {#if trimming}
              <div class="controls trimbar">
                <TrimBar {duration} {player} busy={trimBusy} onsave={(range) => void saveTrim(range)} oncancel={() => (trimming = false)} />
              </div>
            {/if}
          {/if}
        {:else}
        {#key entry.name}
          <img
            src={urlOf(entry, screenSize)}
            alt={entry.name}
            style={imgStyle}
            draggable="false"
            {onload}
            onerror={() => (failed = true)}
          />
          {#if wantsFull || fullLoaded}
            <img
              class={["full", { ready: fullLoaded }]}
              src={urlOf(entry, "full")}
              alt=""
              style={imgStyle}
              draggable="false"
              onload={() => (fullLoaded = true)}
            />
          {/if}
        {/key}
        {/if}
      {/if}
    {/if}

    {#if entry && isLive && !isVideo && !failed}
      {#if moving && !zoomed}
        {#key entry.name}
          <video
            class="motion"
            style={videoStyle(motionSize)}
            src={motionUrl(entry)}
            muted={!liveSound.on}
            loop
            playsinline
            autoplay
            onloadedmetadata={(e) => (motionSize = sizeOf(e))}
            onerror={() => (moving = false)}
          ></video>
        {/key}
      {/if}
      <div class="live-tools" style:left="{badgeAt.x}px" style:top="{badgeAt.y}px">
        <button
          class={["live-badge", { moving }]}
          type="button"
          title={moving ? t("live.stop") : t("live.play")}
          aria-pressed={moving}
          onclick={() => (moving = !moving)}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2" fill="currentColor" /><circle cx="8" cy="8" r="4.5" fill="none" stroke="currentColor" stroke-width="1.2" /><circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.4 1.4" /></svg>
          {t("live.label")}
          {#if moving}
            <svg class="state" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 3h2.5v10H4.5zM9 3h2.5v10H9z" fill="currentColor" /></svg>
          {:else}
            <svg class="state" viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3v10l8-5z" fill="currentColor" /></svg>
          {/if}
        </button>
        {#if moving && !zoomed}
          <button
            class="live-badge sound"
            type="button"
            title={liveSound.on ? t("live.soundOff") : t("live.soundOn")}
            aria-label={t("live.sound")}
            aria-pressed={liveSound.on}
            onclick={() => (liveSound.on = !liveSound.on)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M2.5 6v4H5l3.5 3V3L5 6z" fill="currentColor" />
              {#if liveSound.on}
                <path d="M10.5 5.8a3 3 0 0 1 0 4.4M12.2 4a5.6 5.6 0 0 1 0 8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
              {:else}
                <path d="m10.8 6.2 3.6 3.6M14.4 6.2l-3.6 3.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
              {/if}
            </svg>
          </button>
        {/if}
      </div>
    {/if}

    {#if entry && !isVideo && entry.caption && !zoomed}
      <button class="caption-overlay" type="button" title={t("caption.edit")} onclick={oncaption}>{entry.caption}</button>
    {/if}

    {#if index > 0}
      <button class="side previous" type="button" aria-label={t("view.previous")} title={t("view.previous")} onclick={() => go(-1)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
    {/if}
    {#if index < entries.length - 1}
      <button class="side next" type="button" aria-label={t("view.next")} title={t("view.next")} onclick={() => go(1)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3 5 5-5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
    {/if}
  </div>
  {#if showInfo && entry}
    <PhotoInfo path={fullPath(entry.name)} {entry} {tagging} {captioning} {onshowplace} {onshowperson} />
  {/if}
  </div>
</section>

<style>
  .single {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .zoom {
    display: flex;
    gap: var(--space-1);
  }

  /* A narrow window: ⌘+, ⌘− and a double-click still zoom. */
  @container view-head (max-width: 520px) {
    .zoom {
      display: none;
    }
  }

  .share {
    flex: none;
    padding-inline: var(--space-2);
  }

  .percent {
    min-width: 7em;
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

  .motion {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: var(--window);
  }

  /* Over the photo, light and dark alike: white on a dark glass, as the
     overlays of a video player, so it stands out on any photo. */
  .live-tools {
    position: absolute;
    display: flex;
    gap: var(--space-2);
  }

  .live-badge {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: 36px;
    padding: 0 var(--space-4) 0 var(--space-3);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
    color: var(--slideshow-text);
    background: color-mix(in srgb, var(--slideshow) 60%, transparent);
    border: 0;
    border-radius: 999px;
    box-shadow: 0 1px 6px color-mix(in srgb, var(--slideshow) 40%, transparent);
    backdrop-filter: blur(8px);
    cursor: default;
    transition: background var(--duration-fast) var(--easing);
  }

  .live-badge:hover {
    background: color-mix(in srgb, var(--slideshow) 75%, transparent);
  }

  .live-badge svg {
    width: 20px;
    height: 20px;
  }

  .live-badge svg.state {
    width: 13px;
    height: 13px;
  }

  .live-badge.sound {
    justify-content: center;
    width: 36px;
    padding: 0;
  }

  .live-badge.moving {
    background: var(--accent);
    color: var(--accent-text);
  }

  .live-badge:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .caption-overlay {
    position: absolute;
    left: 50%;
    bottom: var(--space-4);
    transform: translateX(-50%);
    max-width: min(80%, 60ch);
    padding: var(--space-1) var(--space-3);
    font: inherit;
    text-align: center;
    color: var(--text);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius);
    cursor: default;
  }

  .caption-overlay:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .stage.zoomed {
    cursor: grab;
  }

  .stage.dragging {
    cursor: grabbing;
  }

  .stage img {
    position: absolute;
    left: 50%;
    top: 50%;
    max-width: none;
    user-select: none;
  }

  /* Zoomed in, the corners stay square: everything can be looked at. */
  .stage:not(.zoomed) img,
  .player,
  .motion {
    border-radius: var(--radius-photo);
  }

  /* A Live Photo's video of another shape would leave the photo in view. */
  .stage.covered img {
    visibility: hidden;
  }

  .stage img.full {
    opacity: 0;
  }

  .stage img.full.ready {
    opacity: 1;
  }

  .unreadable {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }

  .player {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    cursor: pointer;
  }

  .controls {
    position: absolute;
    left: 50%;
    bottom: var(--space-4);
    transform: translateX(-50%);
    width: min(560px, calc(100% - 2 * var(--space-6)));
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
    border: var(--border-width) solid var(--separator);
  }

  /* Above the playback controls while trimming. */
  .controls.trimbar {
    bottom: calc(var(--space-4) + var(--control-height) + 2 * var(--space-2) + var(--space-2) + 2 * var(--border-width));
    width: min(720px, calc(100% - 2 * var(--space-6)));
  }

  .controls svg {
    width: 14px;
    height: 14px;
  }

  .controls input {
    flex: 1;
    accent-color: var(--accent);
  }

  .time {
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
  }

  .unplayable {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-3);
    background: color-mix(in srgb, var(--surface-sunken) 80%, transparent);
  }

  /* The arrows at the sides appear when the pointer is over the photo. */
  .side {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border: 0;
    border-radius: 50%;
    color: var(--surface);
    background: color-mix(in srgb, var(--text) 55%, transparent);
    opacity: 0;
    transition: opacity 0.15s;
    cursor: pointer;
  }

  .side svg {
    width: 16px;
    height: 16px;
  }

  .stage:hover .side,
  .side:focus-visible {
    opacity: 1;
  }

  .side:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .previous {
    left: var(--space-3);
  }

  .next {
    right: var(--space-3);
  }

  @media (prefers-reduced-motion: reduce) {
    .side {
      transition: none;
    }
  }
</style>
