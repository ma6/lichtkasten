<script lang="ts">
  // Main window: sidebar on the macOS vibrancy material, content on an
  // opaque surface. Shows the open folder, or the start screen with the
  // recent folders. Opens Settings and About for the native menu, because
  // only the frontend knows the translated window titles.
  import { onMount, untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import { loadSettings, setSetting, settings } from "$lib/settings.svelte";
  import { UPDATE_FOUND, UPDATE_INSTALL, updater } from "$lib/update/updater.svelte";
  import {
    closeFolder,
    folder,
    openFolder,
    refreshFolder,
    selection,
    setSelection,
    trashSelected,
    undoTrash,
    type TrashResult,
  } from "$lib/folder/folder.svelte";
  import { isSaved, loadSidebar, openRoot, refreshStats, refreshTree, tree } from "$lib/folder/tree.svelte";
  import UpdateNotice from "$lib/components/UpdateNotice.svelte";
  import FolderTree from "$lib/components/FolderTree.svelte";
  import PhotoGrid from "$lib/components/PhotoGrid.svelte";
  import SingleView from "$lib/components/SingleView.svelte";
  import { CELL_DEFAULT, CELL_MAX, CELL_MIN, clampCell } from "$lib/grid/layout";
  import { all, only } from "$lib/grid/selection";

  /** Something is being dragged over the window. */
  let dropping = $state(false);
  /** Shown for a few seconds when a drop held nothing to open. */
  let dropNotice = $state("");
  let dropNoticeTimer: ReturnType<typeof setTimeout> | undefined;
  let appTitle = "";
  /** After a move to the Trash or its undo: what happened, with Undo if it can be undone. */
  let trashNotice = $state<{ text: string; canUndo: boolean } | null>(null);
  let trashNoticeTimer: ReturnType<typeof setTimeout> | undefined;
  /** One photo large instead of the grid (#7): the folder's current photo. */
  let viewing = $state(false);
  let singleView = $state<ReturnType<typeof SingleView>>();

  function openSettings() {
    void invoke("open_settings", { title: t("settings.title") });
  }

  function openAbout() {
    void invoke("open_about", { title: t("about.title") });
  }

  /** "Install" in Settings: come to the front, then install as usual. */
  async function installFromSettings() {
    const win = getCurrentWindow();
    await win.unminimize();
    await win.show();
    await win.setFocus();
    await updater.installRequested();
  }

  function chooseFolder() {
    void invoke("choose_folder");
  }


  /** Picks up a folder Rust has opened (menu, dialog, later drag and drop). */
  async function takePending() {
    const pending = await invoke<{ path: string; select: string | null; view: boolean } | null>("take_pending_open");
    if (pending === null) return;
    viewing = false;
    void loadSidebar();
    await openRoot(pending.path, pending.select);
    if (pending.view && folder.selected !== null) viewing = true;
  }

  /** A recent folder from the start screen: through Rust, like the menu. */
  function openRecent(path: string) {
    void invoke("open_recent_folder", { path });
  }

  async function removeFromRecent() {
    await invoke("remove_recent_folder", { path: folder.path });
    closeFolder();
  }

  async function clearRecent() {
    await invoke("clear_recent_folders");
  }

  /** File › Save Folder: the folder the content shows. */
  function toggleSaved() {
    if (folder.status === "idle") return;
    const path = folder.path;
    void invoke(isSaved(path) ? "unsave_folder" : "save_folder", { path });
  }

  async function onDrop(paths: string[]) {
    if (paths.length === 0) return;
    const opened = await invoke<boolean>("open_paths", { paths });
    clearTimeout(dropNoticeTimer);
    if (opened) {
      dropNotice = "";
      return;
    }
    dropNotice = t("drop.unsupported");
    announce(dropNotice);
    dropNoticeTimer = setTimeout(() => (dropNotice = ""), 5000);
  }

  function showTrashNotice(text: string, canUndo: boolean) {
    clearTimeout(trashNoticeTimer);
    trashNotice = { text, canUndo };
    announce(text);
    trashNoticeTimer = setTimeout(() => (trashNotice = null), 8000);
  }

  /** `kind` is "done" (moved to the Trash) or "restored". */
  function afterTrash(result: TrashResult, kind: "done" | "restored") {
    if (result.ok) {
      const n = result.names.length;
      const text =
        n === 1
          ? t(`trash.${kind}`, { name: result.names[0] })
          : t(`trash.${kind}Many`, { count: n, n: formatNumber(n, i18n.locale) });
      showTrashNotice(text, kind === "done");
      refreshStats(folder.path);
    } else {
      showTrashNotice(t(`trash.error.${result.error}`), false);
    }
  }

  async function moveToTrash() {
    // The single view trashes the photo it shows, nothing else.
    if (viewing) setSelection(only(folder.selected));
    const result = await trashSelected();
    if (result) afterTrash(result, "done");
  }

  async function undo() {
    afterTrash(await undoTrash(), "restored");
  }

  /** Whether a text field has the focus: then ⌘Z and ⌘A are about its text. */
  function editingText(): boolean {
    const active = document.activeElement;
    return (
      (active instanceof HTMLInputElement && !["range", "checkbox", "radio", "button"].includes(active.type)) ||
      active instanceof HTMLTextAreaElement ||
      (active instanceof HTMLElement && active.isContentEditable)
    );
  }

  /** ⌘Z: text in a field first, as everywhere on the Mac; else the last move to the Trash. */
  function onUndo() {
    if (editingText()) document.execCommand("undo");
    else void undo();
  }

  /** ⌘A: text in a field, else all photos of the folder. */
  function onSelectAll() {
    if (editingText()) document.execCommand("selectAll");
    else if (folder.status === "done" && !viewing) setSelection(all(selection(), folder.entries.map((e) => e.name)));
  }

  // With several photos selected, say how many, once the clicking settles.
  let chosenTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const n = folder.chosen.size;
    clearTimeout(chosenTimer);
    if (n > 1) chosenTimer = setTimeout(() => announce(chosenText()), 400);
  });

  function chosenText(): string {
    const total = folder.entries.length;
    return t("folder.chosen", {
      n: formatNumber(folder.chosen.size, i18n.locale),
      total: formatNumber(total, i18n.locale),
    });
  }

  // "Move to Trash" in the menu only when there is something to move.
  $effect(() => {
    const state = {
      trashEnabled: folder.status === "done" && folder.writable && folder.selected !== null,
      infoShown: settings.showInfo,
      folderOpen: folder.status !== "idle",
      folderSaved: folder.status !== "idle" && isSaved(folder.path),
    };
    if (isTauri()) void invoke("set_photo_menu", { state });
  });

  // Watch the folder shown (#11); the saved ones Rust watches anyway.
  /** The open folder as FSEvents names it (links resolved). */
  let watchedPath = "";
  $effect(() => {
    const path = folder.status === "idle" ? null : folder.path;
    if (!isTauri()) return;
    void invoke<string | null>("watch_folder", { path }).then((real) => {
      if (path === (folder.status === "idle" ? null : folder.path)) watchedPath = real ?? "";
    });
  });

  /** The Finder or another app changed these folders (watch.rs). */
  function onFsChanged(dirs: string[]) {
    if (dirs.includes(folder.path) || (watchedPath !== "" && dirs.includes(watchedPath))) void refreshFolder();
    void refreshTree(dirs);
  }

  /** ⌘I: details beside the photo; remembered for the next single view. */
  function toggleInfo() {
    void setSetting("showInfo", !settings.showInfo);
  }

  function summary(): string {
    const parts: string[] = [];
    const count = (key: string, n: number) => t(key, { count: n, n: formatNumber(n, i18n.locale) });
    if (folder.images > 0 || folder.videos === 0) parts.push(count("folder.images", folder.images));
    if (folder.videos > 0) parts.push(count("folder.videos", folder.videos));
    return parts.join(", ");
  }

  /** Shows one photo large; the grid keeps it selected for the way back. */
  function openView(name: string) {
    setSelection(only(name));
    viewing = true;
  }

  function closeView() {
    viewing = false;
    // Back to the grid with the keyboard where it was.
    queueMicrotask(() => document.querySelector<HTMLElement>(".grid")?.focus({ preventScroll: true }));
  }

  // Another folder: back to the grid. (An emptied folder closes the view
  // from inside, see SingleView.)
  $effect(() => {
    void folder.path;
    untrack(() => (viewing = false));
  });

  /** ⌘+ ⌘− ⌘0 ⌘9: the photo in the single view, the thumbnails in the grid. */
  function onZoom(step: string) {
    if (viewing) {
      singleView?.zoomStep(step);
      return;
    }
    if (folder.status === "idle") return;
    const factor = step === "in" ? 1.25 : step === "out" ? 0.8 : 0;
    const size = factor === 0 ? CELL_DEFAULT : clampCell(Math.round(settings.thumbSize * factor));
    if (size === settings.thumbSize) return;
    settings.thumbSize = size;
    void setSetting("thumbSize", size);
  }

  /** The slider: resizes while dragging, stores the size when let go. */
  function onSizeInput(event: Event) {
    settings.thumbSize = clampCell(Number((event.currentTarget as HTMLInputElement).value));
  }

  function onSizeChange() {
    void setSetting("thumbSize", settings.thumbSize);
  }

  // Window title: the folder's name, for the Window menu and Mission Control.
  $effect(() => {
    if (!isTauri() || appTitle === "") return;
    void getCurrentWindow().setTitle(folder.status === "idle" ? appTitle : folder.name);
  });

  $effect(() => {
    if (folder.status === "loading") announce(t("folder.loading", { name: folder.name }));
    else if (folder.status === "done") announce(t("folder.loaded", { name: folder.name, summary: summary() }));
    else if (folder.status === "failed" && folder.reason)
      announce(t(`folder.error.${folder.reason}.title`, { name: folder.name }));
  });

  onMount(() => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .title()
      .then((title) => (appTitle = title));
    const stops = [
      listen("menu://open-settings", openSettings),
      listen("menu://open-about", openAbout),
      listen("folder://pending", () => void takePending()),
      listen("recent://changed", () => void loadSidebar()),
      listen("saved://changed", () => void loadSidebar()),
      listen("menu://save-folder", toggleSaved),
      listen<string[]>("fs://changed", (event) => onFsChanged(event.payload)),
      listen("menu://trash", () => void moveToTrash()),
      listen("menu://undo", onUndo),
      listen("menu://select-all", onSelectAll),
      listen<string>("menu://zoom", (event) => onZoom(event.payload)),
      listen("menu://info", toggleInfo),
      getCurrentWebview().onDragDropEvent((event) => {
        const drag = event.payload;
        if (drag.type === "enter" || drag.type === "over") dropping = true;
        else if (drag.type === "leave") dropping = false;
        else {
          dropping = false;
          void onDrop(drag.paths);
        }
      }),
      listen(UPDATE_FOUND, () => void updater.check(true)),
      listen(UPDATE_INSTALL, () => void installFromSettings()),
    ];
    void loadSidebar();
    void takePending();
    // Once, quietly, and never in development builds.
    void loadSettings().then(() => {
      if (settings.checkForUpdates && !import.meta.env.DEV) void updater.check(true);
    });
    return () => stops.forEach((stop) => void stop.then((f) => f()));
  });

  // Tell the updater about work a restart would lose:
  // updater.busy = () => (running ? "running" : unsaved ? "unsaved" : null);
  // updater.beforeRestart = async () => { await save(); };
</script>

<div class="layout">
  <nav class="sidebar" aria-label={t("sidebar.label")}>
    <div class="titlebar" data-tauri-drag-region></div>
    {#if tree.saved.length > 0}
      <section class="sidebar-section" aria-labelledby="saved-title">
        <h2 id="saved-title">{t("sidebar.saved")}</h2>
        <FolderTree roots={tree.saved} label={t("sidebar.saved")} kind="saved" />
      </section>
    {/if}
    {#if tree.recent.length > 0}
      <section class="sidebar-section" aria-labelledby="recent-side-title">
        <h2 id="recent-side-title">{t("recent.title")}</h2>
        <FolderTree roots={tree.recent} label={t("recent.title")} kind="recent" />
      </section>
    {/if}
    <div class="sidebar-end">
      <UpdateNotice />
    </div>
  </nav>

  <main class="content">
    <div class="titlebar" data-tauri-drag-region></div>

    {#if dropNotice}
      <p class="drop-notice" role="status">{dropNotice}</p>
    {/if}

    {#if folder.status === "idle"}
      <div class="start">
        <h1>{t("home.title")}</h1>
        <p class="text-secondary">{t("home.empty")}</p>
        <div class="actions">
          <button class="button button--primary" type="button" onclick={chooseFolder}>{t("home.openFolder")}</button>
          <button class="button" type="button" onclick={openSettings}>{t("home.openSettings")}</button>
        </div>
        {#if tree.saved.length > 0}
          <section class="recent" aria-labelledby="saved-start-title">
            <h2 id="saved-start-title">{t("sidebar.saved")}</h2>
            <ul>
              {#each tree.saved as item (item.path)}
                <li>
                  <button class="link" type="button" title={item.path} onclick={() => openRecent(item.path)}>
                    {item.label}
                  </button>
                  {#if !item.available}
                    <span class="text-secondary">({t("recent.unavailable")})</span>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/if}
        {#if tree.recent.length > 0}
          <section class="recent" aria-labelledby="recent-title">
            <h2 id="recent-title">{t("recent.title")}</h2>
            <ul>
              {#each tree.recent as item (item.path)}
                <li>
                  <button class="link" type="button" title={item.path} onclick={() => openRecent(item.path)}>
                    {item.label}
                  </button>
                  {#if !item.available}
                    <span class="text-secondary">({t("recent.unavailable")})</span>
                  {/if}
                </li>
              {/each}
            </ul>
            <button class="button" type="button" onclick={clearRecent}>{t("recent.clear")}</button>
          </section>
        {/if}
      </div>
    {:else if folder.status === "failed" && folder.reason}
      <div class="start" role="alert">
        <h1>{t(`folder.error.${folder.reason}.title`, { name: folder.name })}</h1>
        <p class="text-secondary">{t(`folder.error.${folder.reason}.text`)}</p>
        <div class="actions">
          {#if folder.reason === "deniedByMacos"}
            <button class="button button--primary" type="button" onclick={() => void invoke("open_privacy_settings")}>
              {t("folder.openPrivacySettings")}
            </button>
          {:else if folder.reason === "other"}
            <button class="button button--primary" type="button" onclick={() => void openFolder(folder.path)}>
              {t("folder.retry")}
            </button>
          {/if}
          <button class="button" type="button" onclick={chooseFolder}>{t("folder.openOther")}</button>
          {#if folder.reason === "notFound" && tree.recent.some((r) => r.path === folder.path)}
            <button class="button" type="button" onclick={removeFromRecent}>{t("folder.removeRecent")}</button>
          {/if}
        </div>
      </div>
    {:else if viewing && folder.selected !== null}
      <SingleView
        bind:this={singleView}
        path={folder.path}
        entries={folder.entries}
        name={folder.selected}
        showInfo={settings.showInfo}
        onshow={(name) => setSelection(only(name))}
        onclose={closeView}
      />
    {:else}
      <header class="folder-head">
        <h1>{folder.name}</h1>
        <p class="text-secondary path selectable">{folder.path}</p>
        <div class="toolbar">
          {#if folder.status === "loading"}
            <p class="text-secondary">{t("folder.loading", { name: folder.name })}</p>
          {:else}
            <p class="text-secondary">{folder.chosen.size > 1 ? `${summary()} · ${chosenText()}` : summary()}</p>
          {/if}
          <input
            class="size"
            type="range"
            min={CELL_MIN}
            max={CELL_MAX}
            step="1"
            value={settings.thumbSize}
            aria-label={t("grid.size")}
            title={t("grid.size")}
            oninput={onSizeInput}
            onchange={onSizeChange}
          />
        </div>
        {#if !folder.writable}
          <p class="note">{t("folder.readOnly")}</p>
        {/if}
      </header>

      {#if folder.status === "done" && folder.entries.length === 0}
        <div class="start">
          <p class="text-secondary">
            {folder.folders > 0
              ? t("folder.emptyWithFolders", { count: folder.folders, n: formatNumber(folder.folders, i18n.locale) })
              : t("folder.empty")}
          </p>
          <div class="actions">
            <button class="button" type="button" onclick={chooseFolder}>{t("folder.openOther")}</button>
          </div>
        </div>
      {:else}
        <PhotoGrid
          path={folder.path}
          entries={folder.entries}
          selection={selection()}
          cell={settings.thumbSize}
          label={t("folder.listLabel", { name: folder.name })}
          onselect={setSelection}
          onopen={openView}
        />
      {/if}
    {/if}
  </main>

  {#if trashNotice}
    <div class="toast" role="status">
      <p>{trashNotice.text}</p>
      {#if trashNotice.canUndo}
        <button class="button" type="button" onclick={() => void undo()}>{t("trash.undo")}</button>
      {/if}
    </div>
  {/if}

  {#if dropping}
    <div class="drop-overlay" aria-hidden="true">
      <p>{t("drop.release")}</p>
    </div>
  {/if}
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    height: 100vh;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: 0 var(--space-3) var(--space-4);
    background: var(--sidebar);
    border-right: var(--border-width) solid var(--separator);
    min-height: 0;
    overflow-y: auto;
  }

  .layout {
    position: relative;
  }

  .drop-overlay {
    position: absolute;
    inset: var(--space-2);
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--surface) 85%, transparent);
    pointer-events: none;
  }

  .drop-overlay p {
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-medium);
    color: var(--accent-ink);
  }

  .toast {
    position: absolute;
    left: calc(var(--sidebar-width) + var(--space-6));
    right: var(--space-6);
    bottom: var(--space-4);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    max-width: var(--measure);
    margin-inline: auto;
    padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface-raised);
    color: var(--text);
  }

  .drop-notice {
    margin: var(--space-3) var(--space-6) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    color: var(--status-info);
  }

  .sidebar-section {
    display: grid;
    gap: var(--space-1);
  }

  .sidebar-section h2 {
    padding-inline: var(--space-2);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
    color: var(--text-secondary);
  }

  .sidebar-end {
    margin-top: auto;
  }

  .titlebar {
    height: var(--titlebar-height);
    flex: none;
  }

  .content {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
  }

  .start {
    display: grid;
    justify-items: start;
    align-content: start;
    gap: var(--space-3);
    padding: var(--space-5) var(--space-6);
    max-width: var(--measure);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .recent {
    display: grid;
    justify-items: start;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .recent h2 {
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
  }

  .recent ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--space-1);
  }

  .link {
    font: inherit;
    color: var(--accent-ink);
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
    text-align: start;
  }

  .link:hover {
    text-decoration: underline;
  }

  .folder-head {
    display: grid;
    gap: var(--space-1);
    padding: var(--space-4) var(--space-6) var(--space-3);
    border-bottom: var(--border-width) solid var(--separator);
  }

  .path {
    overflow-wrap: anywhere;
  }

  .note {
    margin-top: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    color: var(--status-info);
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .size {
    width: 140px;
    flex: none;
  }
</style>
