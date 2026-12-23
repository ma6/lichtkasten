<script lang="ts">
  // Settings › Sort In (#59): where photos and videos from a memory card
  // or another folder are copied to, how they are named, and whether the
  // originals go to the Trash afterwards (off unless chosen).
  import { onMount } from "svelte";
  import { isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { t } from "$lib/i18n/index.svelte";
  import {
    chooseFolder,
    exampleTarget,
    folderName,
    intake,
    INTAKE_FOLDERS,
    INTAKE_NAMINGS,
    INTAKE_SETTINGS_EVENT,
    loadIntake,
    saveIntake,
    type IntakeFolders,
    type IntakeNaming,
    type IntakeSettings,
  } from "$lib/intake.svelte";

  const s = $derived(intake.settings);
  let ownVideos = $state(false);
  const example = $derived(exampleTarget(s.folders, s.naming, new Date(2026, 11, 13, 9, 56, 20)));

  onMount(() => {
    void loadIntake().then(() => (ownVideos = intake.settings.videoTarget !== null));
    if (!isTauri()) return;
    const stop = listen<IntakeSettings>(INTAKE_SETTINGS_EVENT, (event) => {
      intake.settings = event.payload;
      if (event.payload.videoTarget !== null) ownVideos = true;
    });
    return () => void stop.then((f) => f());
  });

  async function choosePhotoTarget() {
    const path = await chooseFolder(t("intake.choosePhotoTarget"), s.photoTarget);
    if (path) await saveIntake({ photoTarget: path });
  }

  async function chooseVideoTarget() {
    const path = await chooseFolder(t("intake.chooseVideoTarget"), s.videoTarget ?? s.photoTarget);
    if (path) await saveIntake({ videoTarget: path });
  }

  function setOwnVideos(on: boolean) {
    ownVideos = on;
    if (!on) void saveIntake({ videoTarget: null });
    else void chooseVideoTarget();
  }
</script>

<section class="pane" aria-labelledby="intake-title">
  <h2 id="intake-title">{t("intake.title")}</h2>
  <p class="text-secondary">{t("intake.intro")}</p>

  <div class="rows-group">
    <h3 class="rows__title">{t("intake.targets")}</h3>
    <ul class="rows">
      <li class="row">
        <div class="row__text">
          <span class="row__label">{t("intake.photoTarget")}</span>
          <p class="row__hint">{s.photoTarget ?? t("intake.noTarget")}</p>
        </div>
        <div class="row__actions">
          <button class="button" type="button" onclick={() => void choosePhotoTarget()}>
            {t("intake.choose")}
          </button>
        </div>
      </li>
      <li class="row">
        <div class="row__text">
          <label class="row__label" for="intake-own-videos">{t("intake.ownVideos")}</label>
          <p class="row__hint" id="intake-own-videos-hint">
            {ownVideos && s.videoTarget ? s.videoTarget : t("intake.ownVideosHint")}
          </p>
        </div>
        {#if ownVideos && s.videoTarget}
          <div class="row__actions">
            <button
              class="button"
              type="button"
              aria-label={t("intake.chooseVideoTargetNamed", { name: folderName(s.videoTarget) })}
              onclick={() => void chooseVideoTarget()}
            >
              {t("intake.choose")}
            </button>
          </div>
        {/if}
        <input
          id="intake-own-videos"
          type="checkbox"
          checked={ownVideos}
          aria-describedby="intake-own-videos-hint"
          onchange={(e) => setOwnVideos(e.currentTarget.checked)}
        />
      </li>
    </ul>
  </div>

  <div class="rows-group">
    <h3 class="rows__title">{t("intake.order")}</h3>
    <ul class="rows">
      <li class="row">
        <label class="row__label" for="intake-folders">{t("intake.folders.label")}</label>
        <select
          id="intake-folders"
          value={s.folders}
          onchange={(e) => void saveIntake({ folders: e.currentTarget.value as IntakeFolders })}
        >
          {#each INTAKE_FOLDERS as folders (folders)}
            <option value={folders}>{t(`intake.folders.${folders}`)}</option>
          {/each}
        </select>
      </li>
      <li class="row">
        <label class="row__label" for="intake-naming">{t("intake.naming.label")}</label>
        <select
          id="intake-naming"
          value={s.naming}
          onchange={(e) => void saveIntake({ naming: e.currentTarget.value as IntakeNaming })}
        >
          {#each INTAKE_NAMINGS as naming (naming)}
            <option value={naming}>{t(`intake.naming.${naming}`)}</option>
          {/each}
        </select>
      </li>
    </ul>
    <p class="rows__note">{t("intake.example", { path: example })}</p>
  </div>

  <div class="rows-group">
    <ul class="rows">
      <li class="row">
        <div class="row__text">
          <span class="row__label" id="intake-originals-label">{t("intake.originals.label")}</span>
          <p class="row__hint" id="intake-originals-hint">{t("intake.originals.hint")}</p>
        </div>
        <div
          class="segmented"
          role="radiogroup"
          aria-labelledby="intake-originals-label"
          aria-describedby="intake-originals-hint"
        >
          <label>
            <input
              type="radio"
              name="intake-originals"
              checked={!s.trashOriginals}
              onchange={() => void saveIntake({ trashOriginals: false })}
            />
            {t("intake.originals.keep")}
          </label>
          <label>
            <input
              type="radio"
              name="intake-originals"
              checked={s.trashOriginals}
              onchange={() => void saveIntake({ trashOriginals: true })}
            />
            {t("intake.originals.trash")}
          </label>
        </div>
      </li>
    </ul>
  </div>
</section>

<style>
  .row > select {
    flex: none;
    min-width: 14rem;
    margin-left: auto;
  }
</style>
