<script lang="ts">
  // File › Sort In › Sort In Folder… (#59): says what will happen, sorts the folder
  // in on request, shows the progress and at the end what came of it.
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import {
    folderName,
    INTAKE_DONE_EVENT,
    INTAKE_PROGRESS_EVENT,
    type IntakeDone,
    type IntakePreview,
    type IntakeProgress,
    type IntakeReason,
    trashOriginals,
    intakeAgain,
  } from "$lib/intake.svelte";

  interface Props {
    source: string;
    /** A target chosen for this run (#69), else the settings'. */
    to?: string | null;
    preview: IntakePreview;
    /** Opens a folder in Lichtkasten. */
    onopen: (path: string) => void;
    onreveal: (path: string) => void;
    onclose: () => void;
  }

  let { source, to = null, preview, onopen, onreveal, onclose }: Props = $props();

  let phase = $state<"ask" | "running" | "done">("ask");
  let progress = $state({ done: 0, total: 0 });
  let result = $state<IntakeDone | null>(null);
  let dialog = $state<HTMLDialogElement>();

  const n = (value: number) => formatNumber(value, i18n.locale);
  const files = $derived(preview.photos + preview.videos);
  const ownVideos = $derived(preview.videoTarget !== preview.photoTarget);
  /** Where to look afterwards: the first folder that got files, else the target. */
  const lookAt = $derived(result?.targets[0] ?? preview.photoTarget);

  $effect(() => {
    dialog?.showModal();
  });

  onMount(() => {
    if (!isTauri()) return;
    const stops = [
      listen<IntakeProgress>(INTAKE_PROGRESS_EVENT, (event) => {
        if (event.payload.source === source) progress = { done: event.payload.done, total: event.payload.total };
      }),
      listen<IntakeDone>(INTAKE_DONE_EVENT, (event) => {
        if (event.payload.source !== source || event.payload.auto) return;
        result = event.payload;
        phase = "done";
        announce(summary(event.payload));
      }),
    ];
    return () => stops.forEach((stop) => void stop.then((f) => f()));
  });

  function start(event: SubmitEvent) {
    event.preventDefault();
    phase = "running";
    announce(t("intake.running"));
    void invoke("intake_start", { folder: source, to });
  }

  /** After "Move Originals to Trash": what it did. */
  let trashedText = $state<string | null>(null);

  /** While the originals go to the Trash: the button waits. */
  let trashing = $state(false);

  async function trashKept(paths: string[]) {
    if (trashing) return;
    trashing = true;
    trashedText = t("intake.trashing");
    announce(trashedText);
    const done = await trashOriginals(paths).finally(() => (trashing = false));
    const parts = done.trashed > 0 ? [t("intake.trashed", { count: done.trashed, n: n(done.trashed) })] : [];
    const counts = new Map<IntakeReason, number>();
    for (const k of done.kept) counts.set(k.reason, (counts.get(k.reason) ?? 0) + 1);
    for (const [reason, count] of counts) parts.push(t(`intake.kept.${reason}`, { count, n: n(count) }));
    trashedText = parts.join(" ");
    announce(trashedText);
  }

  /** After "Sort In Anyway" (#88): what it did; the button waits meanwhile. */
  let againText = $state<string | null>(null);
  let againRunning = $state(false);

  async function sortInAnyway(paths: string[]) {
    if (againRunning) return;
    againRunning = true;
    againText = t("intake.running");
    announce(againText);
    const done = await intakeAgain(source, paths, to).finally(() => (againRunning = false));
    againText = done ? summary(done) : null;
    if (againText) announce(againText);
  }

  function summary(done: IntakeDone): string {
    if (done.problem) return t(`intake.problem.${done.problem}`);
    const parts = [t("intake.copied", { count: done.copied, n: n(done.copied) })];
    if (done.same > 0) parts.push(t("intake.same", { count: done.same, n: n(done.same) }));
    if (done.trashed > 0) parts.push(t("intake.trashed", { count: done.trashed, n: n(done.trashed) }));
    if (done.known.length > 0) parts.push(t("intake.known", { count: done.known.length, n: n(done.known.length) }));
    return parts.join(" ");
  }

  /** The files that stayed, counted by reason. */
  const kept = $derived.by(() => {
    const counts = new Map<IntakeReason, number>();
    for (const k of result?.kept ?? []) counts.set(k.reason, (counts.get(k.reason) ?? 0) + 1);
    return [...counts];
  });
</script>

<dialog
  class="intake"
  bind:this={dialog}
  aria-labelledby="intake-dialog-title"
  oncancel={(e) => {
    e.preventDefault();
    if (phase !== "running") onclose();
  }}
>
  <form onsubmit={start}>
    <h2 id="intake-dialog-title">{t("intake.dialogTitle", { name: folderName(source) })}</h2>

    {#if phase === "ask"}
      {#if files === 0}
        <p>{t("intake.empty", { name: folderName(source) })}</p>
      {:else}
        <p>
          {t("intake.what", {
            photos: t("intake.photos", { count: preview.photos, n: n(preview.photos) }),
            videos: t("intake.videos", { count: preview.videos, n: n(preview.videos) }),
            target: folderName(preview.photoTarget),
          })}
          {#if ownVideos && preview.videos > 0}
            {t("intake.videosTo", { target: folderName(preview.videoTarget) })}
          {/if}
        </p>
        <p class="text-secondary">
          {preview.trashOriginals ? t("intake.originalsGo") : t("intake.originalsStay")}
        </p>
      {/if}
      <div class="buttons">
        {#if files === 0}
          <button class="button button--primary" type="button" onclick={onclose}>{t("intake.close")}</button>
        {:else}
          <button class="button" type="button" onclick={onclose}>{t("intake.cancel")}</button>
          <button class="button button--primary" type="submit">{t("intake.start")}</button>
        {/if}
      </div>
    {:else if phase === "running"}
      <p>{t("intake.running")}</p>
      <progress max={progress.total || 1} value={progress.done}></progress>
    {:else if result}
      <p>{summary(result)}</p>
      {#if kept.length > 0}
        <ul class="kept">
          {#each kept as [reason, count] (reason)}
            <li>{t(`intake.kept.${reason}`, { count, n: n(count) })}</li>
          {/each}
        </ul>
      {/if}
      {#if trashedText}
        <p>{trashedText}</p>
      {/if}
      {#if againText}
        <p>{againText}</p>
      {/if}
      <div class="buttons">
        {#if !result.problem && result.known.length > 0 && (againText === null || againRunning)}
          <button class="button" type="button" disabled={againRunning} onclick={() => void sortInAnyway(result?.known ?? [])}>{t("intake.again")}</button>
        {/if}
        {#if !result.problem && result.originals.length > 0 && (trashedText === null || trashing)}
          <button class="button" type="button" disabled={trashing} onclick={() => void trashKept(result?.originals ?? [])}>{t("intake.trashOriginals")}</button>
        {/if}
        {#if !result.problem}
          <button class="button" type="button" onclick={() => onreveal(lookAt)}>{t("files.showInFinder")}</button>
          <button class="button" type="button" onclick={() => onopen(lookAt)}>{t("intake.open")}</button>
        {/if}
        <button class="button button--primary" type="button" onclick={onclose}>{t("intake.close")}</button>
      </div>
    {/if}
  </form>
</dialog>

<style>
  .intake {
    width: min(460px, calc(100vw - 2 * var(--space-6)));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .intake::backdrop {
    background: color-mix(in srgb, var(--window) 50%, transparent);
  }

  form {
    display: grid;
    gap: var(--space-3);
  }

  p {
    margin: 0;
  }

  progress {
    width: 100%;
  }

  .kept {
    margin: 0;
    padding-left: var(--space-4);
    color: var(--text-secondary);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: var(--space-2);
  }
</style>
