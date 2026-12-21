<script lang="ts">
  // Main window: sidebar on the macOS vibrancy material, content on an
  // opaque surface. Shows the open folder, or the start screen with the
  // recent folders. Opens Settings and About for the native menu, because
  // only the frontend knows the translated window titles.
  import { onMount, tick } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatFileSize, formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import { loadSettings, settings } from "$lib/settings.svelte";
  import { UPDATE_FOUND, UPDATE_INSTALL, updater } from "$lib/update/updater.svelte";
  import { closeFolder, folder, openFolder, type RecentFolder } from "$lib/folder/folder.svelte";
  import { openRoot, resetTree, tree } from "$lib/folder/tree.svelte";
  import UpdateNotice from "$lib/components/UpdateNotice.svelte";
  import FolderTree from "$lib/components/FolderTree.svelte";

  let recent = $state<RecentFolder[]>([]);
  /** Something is being dragged over the window. */
  let dropping = $state(false);
  /** Shown for a few seconds when a drop held nothing to open. */
  let dropNotice = $state("");
  let dropNoticeTimer: ReturnType<typeof setTimeout> | undefined;
  let appTitle = "";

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

  async function loadRecent() {
    recent = await invoke<RecentFolder[]>("recent_folders");
  }

  /** Picks up a folder Rust has opened (menu, dialog, later drag and drop). */
  async function takePending() {
    const pending = await invoke<{ path: string; select: string | null } | null>("take_pending_open");
    if (pending === null) return;
    void loadRecent();
    await openRoot(pending.path, pending.select);
  }

  /** A recent folder from the start screen: through Rust, like the menu. */
  function openRecent(path: string) {
    void invoke("open_recent_folder", { path });
  }

  async function removeFromRecent() {
    await invoke("remove_recent_folder", { path: folder.path });
    closeFolder();
    resetTree();
    await loadRecent();
  }

  async function clearRecent() {
    await invoke("clear_recent_folders");
    await loadRecent();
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

  function summary(): string {
    const parts: string[] = [];
    const count = (key: string, n: number) => t(key, { count: n, n: formatNumber(n, i18n.locale) });
    if (folder.images > 0 || folder.videos === 0) parts.push(count("folder.images", folder.images));
    if (folder.videos > 0) parts.push(count("folder.videos", folder.videos));
    return parts.join(", ");
  }

  // A photo opened from outside: show where it is in its folder.
  let filesList = $state<HTMLUListElement>();
  $effect(() => {
    if (folder.status !== "done" || !folder.selected) return;
    const name = folder.selected;
    void tick().then(() =>
      filesList?.querySelector(`[data-name="${CSS.escape(name)}"]`)?.scrollIntoView({ block: "center" }),
    );
  });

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
      listen("recent://changed", () => void loadRecent()),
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
    void loadRecent();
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
    {#if tree.root && folder.status !== "idle"}
      <FolderTree />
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
        {#if recent.length > 0}
          <section class="recent" aria-labelledby="recent-title">
            <h2 id="recent-title">{t("recent.title")}</h2>
            <ul>
              {#each recent as item (item.path)}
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
          {#if folder.reason === "notFound" && folder.path === tree.root}
            <button class="button" type="button" onclick={removeFromRecent}>{t("folder.removeRecent")}</button>
          {/if}
        </div>
      </div>
    {:else}
      <header class="folder-head">
        <h1>{folder.name}</h1>
        <p class="text-secondary path selectable">{folder.path}</p>
        {#if folder.status === "loading"}
          <p class="text-secondary">{t("folder.loading", { name: folder.name })}</p>
        {:else}
          <p class="text-secondary">{summary()}</p>
        {/if}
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
        <!-- Placeholder until the grid with thumbnails (#6). -->
        <ul class="files" aria-label={t("folder.listLabel", { name: folder.name })} bind:this={filesList}>
          {#each folder.entries as entry (entry.name)}
            <li
              data-name={entry.name}
              class={{ selected: entry.name === folder.selected }}
              aria-current={entry.name === folder.selected ? "true" : undefined}
            >
              <span class="file-name">{entry.name}</span>
              <span class="text-secondary">{formatFileSize(entry.size, i18n.locale)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </main>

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

  .drop-notice {
    margin: var(--space-3) var(--space-6) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    color: var(--status-info);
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

  .files {
    list-style: none;
    margin: 0;
    padding: var(--space-2) var(--space-6) var(--space-5);
    overflow-y: auto;
    min-height: 0;
    flex: 1;
  }

  .files li {
    display: flex;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-1) 0;
    border-bottom: var(--border-width) solid var(--separator);
    /* Keeps 50,000 rows cheap until the virtual grid arrives (#6). */
    content-visibility: auto;
    contain-intrinsic-size: auto 28px;
  }

  .files li.selected {
    background: var(--selection);
  }

  .file-name {
    overflow-wrap: anywhere;
  }
</style>
