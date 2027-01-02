<script lang="ts">
  // Settings › Sort In (#59): where photos and videos from a memory card
  // or another folder are copied to, how they are named, whether the
  // originals go to the Trash afterwards (off unless chosen) and which
  // folders are sorted in on their own (#60).
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { t } from "$lib/i18n/index.svelte";
  import { detectPlatform } from "$lib/platform";
  import {
    chooseFolder,
    exampleTarget,
    folderName,
    forgetIntake,
    intake,
    INTAKE_FOLDERS,
    INTAKE_NAMINGS,
    INTAKE_SETTINGS_EVENT,
    loadIntake,
    repairStartWithMac,
    saveIntake,
    startsWithMac,
    type IntakeFolders,
    type IntakeProblem,
    type IntakeNaming,
    type IntakeSettings,
  } from "$lib/intake.svelte";

  const s = $derived(intake.settings);
  const mac = detectPlatform() === "macos";
  const canBackground = $derived(s.watching && s.watched.length > 0);
  const inBackground = $derived(s.background && canBackground);

  /** Switched on, but System Settings keeps it from starting with the Mac (#119). */
  let loginOff = $state(false);

  async function checkLogin() {
    loginOff = inBackground && (await startsWithMac()) === false;
  }

  async function saveBackground(change: Partial<IntakeSettings>) {
    await saveIntake(change);
    await checkLogin();
  }

  async function repairLogin() {
    await repairStartWithMac();
    await checkLogin();
  }
  let ownVideos = $state(false);
  const example = $derived(exampleTarget(s.folders, s.naming, new Date(2026, 11, 13, 9, 56, 20)));

  onMount(() => {
    void loadIntake().then(() => {
      ownVideos = intake.settings.videoTarget !== null;
      void checkLogin();
    });
    if (!isTauri()) return;
    const stop = listen<IntakeSettings>(INTAKE_SETTINGS_EVENT, (event) => {
      intake.settings = event.payload;
      if (event.payload.videoTarget !== null) ownVideos = true;
    });
    return () => void stop.then((f) => f());
  });

  /** After "Forget…" (#88): what happened. */
  let forgotText = $state<string | null>(null);

  async function forget() {
    const sure = await ask(t("intake.memory.confirm"), {
      title: t("intake.memory.confirmTitle"),
      kind: "warning",
      okLabel: t("intake.memory.confirmOk"),
      cancelLabel: t("intake.memory.cancel"),
    });
    if (!sure) return;
    const count = await forgetIntake();
    forgotText = t(count > 0 ? "intake.memory.forgotten" : "intake.memory.nothing");
  }

  async function choosePhotoTarget() {
    const path = await chooseFolder(t("intake.choosePhotoTarget"), s.photoTarget);
    if (path) await saveIntake({ photoTarget: path });
  }

  async function chooseVideoTarget() {
    const path = await chooseFolder(t("intake.chooseVideoTarget"), s.videoTarget ?? s.photoTarget);
    if (path) await saveIntake({ videoTarget: path });
  }

  /** Why the folder last chosen cannot be watched, if it cannot. */
  let watchProblem = $state<IntakeProblem | null>(null);

  async function addWatched() {
    const path = await chooseFolder(t("intake.chooseWatched"));
    if (!path) return;
    watchProblem = isTauri() ? await invoke<IntakeProblem | null>("intake_check", { folder: path }) : null;
    if (watchProblem && watchProblem !== "noTarget") return;
    if (!s.watched.includes(path)) await saveIntake({ watched: [...s.watched, path] });
  }

  function setOwnVideos(on: boolean) {
    ownVideos = on;
    if (!on) void saveIntake({ videoTarget: null });
    else void chooseVideoTarget();
  }
</script>

<!-- Back from System Settings. -->
<svelte:window onfocus={() => void checkLogin()} />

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
          class="switch"
          role="switch"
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
      <li class="row">
        <div class="row__text">
          <span class="row__label">{t("intake.memory.label")}</span>
          <p class="row__hint">{t("intake.memory.hint")}</p>
          {#if forgotText}
            <p class="row__hint" role="status">{forgotText}</p>
          {/if}
        </div>
        <div class="row__actions">
          <button class="button" type="button" onclick={() => void forget()}>{t("intake.memory.forget")}</button>
        </div>
      </li>
    </ul>
  </div>

  <div class="rows-group">
    <h3 class="rows__title">{t("intake.auto.title")}</h3>
    <ul class="rows">
      <li class="row">
        <div class="row__text">
          <label class="row__label" for="intake-watching">{t("intake.auto.label")}</label>
          <p class="row__hint" id="intake-watching-hint">{t("intake.auto.hint")}</p>
        </div>
        <input
          id="intake-watching"
          type="checkbox"
          class="switch"
          role="switch"
          checked={s.watching}
          aria-describedby="intake-watching-hint"
          onchange={(e) => void saveBackground({ watching: e.currentTarget.checked })}
        />
      </li>
      {#if mac}
        <li class="row">
          <div class="row__text">
            <label class="row__label" for="intake-background">{t("intake.background.label")}</label>
            <p class="row__hint" id="intake-background-hint">
              {t("intake.background.hint")}
              {#if s.trashOriginals}{t("intake.background.trash")}{/if}
            </p>
            {#if loginOff}
              <p class="row__hint" role="status">{t("intake.background.loginOff")}</p>
            {/if}
          </div>
          {#if loginOff}
            <div class="row__actions">
              <button class="button" type="button" onclick={() => void repairLogin()}>
                {t("intake.background.loginOn")}
              </button>
            </div>
          {/if}
          <input
            id="intake-background"
            type="checkbox"
            class="switch"
            role="switch"
            checked={s.background}
            disabled={!canBackground}
            aria-describedby="intake-background-hint"
            onchange={(e) => void saveBackground({ background: e.currentTarget.checked })}
          />
        </li>
        {#if inBackground}
          <li class="row">
            <div class="row__text">
              <label class="row__label" for="intake-quit">{t("intake.background.quit")}</label>
              <p class="row__hint" id="intake-quit-hint">{t("intake.background.quitHint")}</p>
            </div>
            <input
              id="intake-quit"
              type="checkbox"
              class="switch"
              role="switch"
              checked={s.quitKeeps}
              aria-describedby="intake-quit-hint"
              onchange={(e) => void saveIntake({ quitKeeps: e.currentTarget.checked })}
            />
          </li>
        {/if}
      {/if}
      {#each s.watched as path (path)}
        <li class="row">
          <div class="row__text">
            <span class="row__label">{folderName(path)}</span>
            <p class="row__hint">{path}</p>
          </div>
          <div class="row__actions">
            <button
              class="button"
              type="button"
              aria-label={t("intake.auto.removeNamed", { name: folderName(path) })}
              onclick={() => void saveIntake({ watched: s.watched.filter((p) => p !== path) })}
            >
              {t("intake.auto.remove")}
            </button>
          </div>
        </li>
      {/each}
    </ul>
    {#if watchProblem && watchProblem !== "noTarget"}
      <p class="rows__note" role="alert">{t(`intake.problem.${watchProblem}`)}</p>
    {:else if s.watched.length === 0}
      <p class="rows__note">{t("intake.auto.none")}</p>
    {/if}
    <div>
      <button class="button" type="button" onclick={() => void addWatched()}>{t("intake.auto.add")}</button>
    </div>
  </div>
</section>

<style>
  .row > select {
    flex: none;
    min-width: 14rem;
    margin-left: auto;
  }
</style>
