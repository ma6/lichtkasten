<script lang="ts">
  // Main window: sidebar on the macOS vibrancy material, content on an
  // opaque surface. Shows the open folder, or the start screen with the
  // recent folders. Opens Settings and About for the native menu, because
  // only the frontend knows the translated window titles.
  import { onMount, tick, untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber, formatPercent } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import { DAY_RANGES, DEFAULT_SETTINGS, loadSettings, setSetting, settings, settingsMeta } from "$lib/settings.svelte";
  import { UPDATE_FOUND, UPDATE_INSTALL, updater } from "$lib/update/updater.svelte";
  import {
    closeFolder,
    folder,
    openFolder,
    refreshFolder,
    selection,
    setSelection,
    trashNames,
    trashSelected,
    undoLast,
    rate,
    retryPending,
    discardPending,
    onIndexUpdated,
    albumRenamed,
    baseName,
    changeTags,
    setCaption,
    openAlbum,
    openCollection,
    setWithin,
    isVirtual,
    commonTags,
    movePhotos,
    movePaths,
    copyPaths,
    renamePhoto,
    renamed,
    loadRecipe,
    rotatePhotos,
    refreshCollection,
    saveEdit,
    type FileError,
    type MoveResult,
    setDeep,
    setQuery,
    setSort,
    subfolderPrefix,
    visible,
    type Entry,
    type IndexUpdate,
    type RateResult,
    type TrashResult,
  } from "$lib/folder/folder.svelte";
  import { isSaved, loadSidebar, openRoot, refreshStats, refreshTree, tree } from "$lib/folder/tree.svelte";
  import UpdateNotice from "$lib/components/UpdateNotice.svelte";
  import FolderTree from "$lib/components/FolderTree.svelte";
  import ViewHead from "$lib/components/ViewHead.svelte";
  import NextcloudDialog from "$lib/components/NextcloudDialog.svelte";
  import { covered, errorKey, linkRequest } from "$lib/nextcloud.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { INSTAGRAM_URL } from "$lib/links";
  import ShareIcon from "$lib/components/ShareIcon.svelte";
  import DayPicker from "$lib/components/DayPicker.svelte";
  import PhotoGrid, { returnGridTo } from "$lib/components/PhotoGrid.svelte";
  import SingleView from "$lib/components/SingleView.svelte";
  import EditView from "$lib/components/EditView.svelte";
  import ExportDialog from "$lib/components/ExportDialog.svelte";
  import PrintDialog, { type PrintChoice } from "$lib/components/PrintDialog.svelte";
  import PrintPages from "$lib/components/PrintPages.svelte";
  import type { PrintPhoto } from "$lib/components/PrintPage.svelte";
  import { printSize } from "$lib/print/layout";
  import Slideshow, { type Slide } from "$lib/components/Slideshow.svelte";
  import CleanupView from "$lib/components/CleanupView.svelte";
  import { cleanupRequest } from "$lib/cleanup.svelte";
  import { Channel } from "@tauri-apps/api/core";
  import type { DayRange, ExportChoice } from "$lib/settings.svelte";
  import { sameRecipe, complete, type Recipe } from "$lib/edit/recipe";
  import PhotoInfo, { type Captioning, type Tagging } from "$lib/components/PhotoInfo.svelte";
  import Tray from "$lib/components/Tray.svelte";
  import DragGhost from "$lib/components/DragGhost.svelte";
  import {
    drag as dragState,
    dragging,
    externalOver,
    listenNativeDrag,
    nativeDrop,
    nativeOver,
    unmark,
    type DragSource,
    type DropTarget,
  } from "$lib/drag.svelte";
  import AlbumList from "$lib/components/AlbumList.svelte";
  import OverviewList, { type Overview } from "$lib/components/OverviewList.svelte";
  import MapView, { mapPosition, startMapAt, startMapAtPhoto } from "$lib/components/MapView.svelte";
  import { samePlace, type Place, type Screen, type Spot } from "$lib/nav/history";
  import { arrived, backTarget, describeWith, isCurrent, leave, startOver, takeBack } from "$lib/nav/nav.svelte";
  import PeopleView, { type FaceRef, type Person } from "$lib/components/PeopleView.svelte";
  import CollageDialog, { type CollagePhoto } from "$lib/components/CollageDialog.svelte";
  import IntakeDialog from "$lib/components/IntakeDialog.svelte";
  import {
    chooseFolder as chooseIntakeFolder,
    folderName,
    intake,
    INTAKE_DONE_EVENT,
    loadIntake,
    showIntakeSettings,
    trashOriginals,
    intakeAgain,
    type IntakeDone,
    type IntakeTrashed,
    type IntakePreview,
    type IntakeProblem,
  } from "$lib/intake.svelte";
  import NamePeopleDialog from "$lib/components/NamePeopleDialog.svelte";
  import type { NameChange } from "$lib/people";
  import { COLLAGE_MAX, COLLAGE_MIN } from "$lib/edit/collage";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { DAYS_AROUND, dayLabel, dayYearKey, monthDayOf, monthKey, monthLabel, type MonthDay } from "$lib/timeline";
  import {
    addToAlbum,
    albums,
    createAlbum,
    dissolveAlbum,
    loadAlbums,
    removeFromAlbum,
    renameAlbum,
    type Album,
    type AlbumInfo,
  } from "$lib/albums.svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import type { LogicalPosition } from "@tauri-apps/api/dpi";
  import { addToTray, loadTray, tray, trayMoved } from "$lib/tray.svelte";
  import { CELL_MAX, CELL_MIN, clampCell } from "$lib/grid/layout";
  import { all, chosenInOrder, only } from "$lib/grid/selection";
  import type { SortKey } from "$lib/folder/sort";
  import { SEPARATOR, anchorOf, popup, type GridMenu, type MenuEntry, type ViewMenu } from "$lib/contextmenu";
  import { detectPlatform } from "$lib/platform";
  import {
    addPhotoFolder,
    hasPhotoFolders,
    inPhotoFolders,
    loadPhotoFolders,
    PHOTO_FOLDERS_EVENT,
  } from "$lib/photo-folders.svelte";
  import NoPhotoFolders from "$lib/components/NoPhotoFolders.svelte";

  /** Something is being dragged over the window. */
  let dropping = $state(false);
  /** Shown for a few seconds when a drop held nothing to open. */
  let dropNotice = $state("");
  let dropNoticeTimer: ReturnType<typeof setTimeout> | undefined;
  let appTitle = "";
  /** What just happened (Trash, stars, their undo), with buttons for what can follow. */
  interface NoticeAction {
    label: string;
    run: () => void;
  }
  let notice = $state<{ text: string; actions: NoticeAction[]; stay: boolean } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  /** One photo large instead of the grid (#7): the folder's current photo. */
  let viewing = $state(false);
  let singleView = $state<ReturnType<typeof SingleView>>();
  let photoGrid = $state<ReturnType<typeof PhotoGrid>>();
  /** The photo in the edit view (#20) and what its sidecar held when it opened. */
  let editing = $state<{ name: string; before: Recipe | null } | null>(null);
  let editView = $state<ReturnType<typeof EditView>>();
  /** The photos the export dialog (#25) is open for, as full paths. */
  let exporting = $state<string[] | null>(null);
  /** The video shown can be trimmed (#81): the single view says so. */
  let videoTrimmable = $state(false);
  /** The photos of the print dialog (#82), while it is open. */
  let printing = $state<PrintPhoto[] | null>(null);
  /** The pages handed to the system print dialog. */
  let printJob = $state<{ photos: PrintPhoto[]; choice: PrintChoice } | null>(null);
  /** "Tidy Up" (#42, #43): the photos it works on, fixed while it is open. */
  let cleaning = $state<Entry[] | null>(null);
  /** The slideshow (#26) and where it starts. */
  let slideshow = $state<{ slides: Slide[]; start: number } | null>(null);
  let searchField = $state<HTMLInputElement>();
  /** Photos are still being looked at for what is in them (#84). */
  let recognising = $state(false);

  /** The six orders of the dropdown, as `key` or `key-desc`. */
  const SORT_CHOICES = ["name", "name-desc", "taken", "taken-desc", "size", "size-desc"] as const;
  const sortLabel = (choice: string) => t(`grid.sortBy.${choice.replace("-desc", "Desc")}`);
  const sortChoice = $derived(`${folder.sort.key}${folder.sort.desc ? "-desc" : ""}`);

  /** The order next to the search field: the same choices as in View › Sort By. */
  function onSortButton(event: MouseEvent) {
    void popup(
      SORT_CHOICES.map((choice) => ({
        text: sortLabel(choice),
        checked: choice === sortChoice,
        action: () => {
          const [key, desc] = choice.split("-");
          void setSort({ key: key as SortKey, desc: desc === "desc" });
        },
      })),
      anchorOf(undefined, event.currentTarget as HTMLElement),
    );
  }

  /** View › Sort By in the native menu: a key, or which way round. */
  function onSortMenu(item: string) {
    if (item === "asc" || item === "desc") void setSort({ ...folder.sort, desc: item === "desc" });
    else void setSort({ key: item as SortKey, desc: folder.sort.desc });
  }

  /** ⌘F: to the search field, from the single view too. */
  function onFind() {
    if (folder.status === "idle") return;
    if (viewing) closeView();
    queueMicrotask(() => {
      searchField?.focus();
      searchField?.select();
    });
  }

  function onSearchKey(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      setQuery("");
      searchField?.blur();
    } else if (event.key === "Enter" || event.key === "ArrowDown") {
      // On to the photos found.
      event.preventDefault();
      const first = visible()[0]?.name;
      if (first && (folder.selected === null || !visible().some((e) => e.name === folder.selected)))
        setSelection(only(first));
      document.querySelector<HTMLElement>(".grid")?.focus();
    }
  }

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
  /** Opens a folder handed over (Finder, command line, Dock); whether there was one. */
  async function takePending(): Promise<boolean> {
    const pending = await invoke<{ path: string; select: string | null; view: boolean } | null>("take_pending_open");
    if (pending === null) return false;
    // A photo from the tray was jumped to; anything else is a new start (#98).
    const step = fromTray ? leave() : startOver();
    fromTray = false;
    viewing = false;
    void loadSidebar();
    await openRoot(pending.path, pending.select);
    // Back from the photo: first the grid of its folder (#97).
    if (pending.view && (await allRead(step)) && folder.selected !== null) openView(folder.selected);
    return true;
  }

  /** A recent folder from the start screen: through Rust, like the menu. */
  function openRecent(path: string) {
    void invoke("open_recent_folder", { path });
  }

  async function removeFromRecent() {
    await invoke("remove_recent_folder", { path: folder.path });
    closeFolder();
  }

  /** File › Save Folder: the folder the content shows. */
  function toggleSaved() {
    if (folder.status === "idle" || isVirtual()) return;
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

  /** Files from the Finder dropped on the tray or an album (#75). */
  async function dropFromOutside(paths: string[], target: DropTarget) {
    const media = isTauri() ? await invoke<string[]>("media_paths", { paths }) : [];
    if (media.length === 0) {
      showNotice(t("drop.onlyPhotos"));
      return;
    }
    if (target.kind === "tray") {
      const added = await addToTray(media);
      announce(added === 0 ? t("tray.already") : t("tray.added", { count: added, n: formatNumber(added, i18n.locale) }));
    } else if (target.kind === "album") {
      const album = albums.list.find((a) => a.id === target.id);
      if (album) await albumAndTell(media, album);
    }
  }

  /** `stay`: until dismissed by an action (a failed write must not vanish). */
  function showNotice(text: string, actions: NoticeAction[] = [], stay = false) {
    clearTimeout(noticeTimer);
    notice = { text, actions, stay };
    announce(text);
    if (!stay) noticeTimer = setTimeout(() => (notice = null), 8000);
  }

  const undoAction = (): NoticeAction => ({ label: t("trash.undo"), run: () => void undo() });

  /** `kind` is "done" (moved to the Trash) or "restored". */
  function afterTrash(result: TrashResult, kind: "done" | "restored") {
    if (result.ok) {
      const n = result.names.length;
      const text =
        n === 1
          ? t(`trash.${kind}`, { name: result.names[0] })
          : t(`trash.${kind}Many`, { count: n, n: formatNumber(n, i18n.locale) });
      showNotice(text, kind === "done" ? [undoAction()] : []);
      refreshStats(folder.path);
    } else {
      showNotice(t(`trash.error.${result.error}`));
    }
  }

  async function moveToTrash() {
    // The single view trashes the photo it shows, nothing else.
    if (viewing) setSelection(only(folder.selected));
    const result = await trashSelected();
    if (result) afterTrash(result, "done");
  }

  /** ⌘Z or Undo: the newest move to the Trash or change of stars. */
  async function undo() {
    const done = await undoLast();
    if (done.kind === "trash") afterTrash(done.result, "restored");
    else if (done.kind === "stars") showNotice(t("stars.undone"));
    else if (done.kind === "tags") showNotice(t("tags.undone"));
    else if (done.kind === "caption") showNotice(done.ok ? t("caption.undone") : t("caption.failed"));
    else if (done.kind === "rename")
      showNotice(done.ok ? t("files.undoneRename", { name: done.name }) : t("files.undoFailed"));
    else if (done.kind === "edit") showNotice(done.ok ? t("edit.undoneEdit") : t("edit.failed"));
    else if (done.kind === "copy") {
      refreshStats(folder.path);
      showNotice(
        done.trashed === 0
          ? t("files.error.other")
          : t("files.undoneCopy", { count: done.trashed, n: formatNumber(done.trashed, i18n.locale) }),
      );
    } else if (done.kind === "move") {
      refreshStats(folder.path);
      showNotice(
        done.failed > 0 && done.back === 0
          ? t("files.undoFailed")
          : t("files.undoneMove", { count: done.back, n: formatNumber(done.back, i18n.locale) }),
      );
    }
    else showNotice(t("trash.error.nothingToUndo"));
  }

  /** Keys 0–5, a click on stars: the selection, the photo in the single view, or `names`. */
  async function rateAndTell(stars: number, names?: string[]) {
    if (viewing) names = folder.selected ? [folder.selected] : [];
    const result: RateResult = await rate(stars, names);
    if (!result.ok) {
      if (result.error === "readOnly") showNotice(t("stars.readOnly"));
      return;
    }
    if (result.failed.length > 0) {
      showStarsFailed(result.failed.map((f) => f.name));
      return;
    }
    const n = result.names.length;
    const what = stars === 0 ? t("stars.none") : t("stars.label", { count: stars, n: stars });
    announce(
      n === 1
        ? t("stars.set", { stars: what, name: result.names[0] })
        : t("stars.setMany", { stars: what, n: formatNumber(n, i18n.locale) }),
    );
  }

  function showStarsFailed(names: string[]) {
    const text =
      names.length === 1
        ? t("stars.failed", { name: names[0] })
        : t("stars.failedMany", { n: formatNumber(names.length, i18n.locale) });
    showNotice(
      text,
      [
        {
          label: t("stars.retry"),
          run: async () => {
            const failed = await retryPending();
            if (failed.length > 0) showStarsFailed(failed.map((f) => f.name));
            else notice = null;
          },
        },
        {
          label: t("stars.discard"),
          run: async () => {
            await discardPending();
            notice = null;
          },
        },
      ],
      true,
    );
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
    else if (editing) editView?.undo();
    else void undo();
  }

  /** ⇧⌘Z: text in a field; in the edit view its last undone step. */
  function onRedo() {
    if (editingText()) document.execCommand("redo");
    else if (editing) editView?.redo();
  }

  /** ⌘A: text in a field, else all photos of the folder. */
  function onSelectAll() {
    if (editingText()) document.execCommand("selectAll");
    else if (photosReady && !viewing) setSelection(all(selection(), visible().map((e) => e.name)));
  }

  /** ⌘C: marked text or text in a field, else the photos (#115). */
  function onCopy() {
    if (editingText() || window.getSelection()?.toString()) void invoke("copy_text");
    else if (photosReady && !editing && !document.querySelector("dialog[open]")) void copyAndTell(moveTargets());
  }

  /** Puts copies of the photos on the clipboard, edited ones as they look. */
  async function copyAndTell(names: string[]) {
    if (names.length === 0 || !isTauri()) return;
    try {
      await invoke("copy_files", { paths: names.map(pathOf) });
      showNotice(t("handover.copied", { count: names.length, n: formatNumber(names.length, i18n.locale) }));
    } catch (error) {
      handoverFailed(error);
    }
  }

  /** Only macOS has a share menu for us so far (#33). */
  const sharing = detectPlatform() === "macos";

  /** "Share…" (#116): the share menu of macOS, below a button or at the pointer. */
  async function shareAndTell(names: string[], at: { x: number; y: number; width: number; height: number }) {
    if (names.length === 0 || !isTauri()) return;
    try {
      await invoke("share_files", { paths: names.map(pathOf), anchor: at });
    } catch (error) {
      handoverFailed(error);
    }
  }

  function onShareButton(event: MouseEvent) {
    const { x, y, width, height } = (event.currentTarget as HTMLElement).getBoundingClientRect();
    void shareAndTell(moveTargets(), { x, y, width, height });
  }

  /** Instagram's website takes a photo dragged onto it, but none pasted
   * (#118). An unedited RAW file goes out as it is, which it cannot read. */
  function forInstagram(names: string[]): boolean {
    const entry = names.length === 1 ? folder.entries.find((e) => e.name === names[0]) : undefined;
    return !!entry && entry.kind !== "video" && (entry.kind !== "raw" || !!entry.edit);
  }

  /** Opens the website and says how the photo gets there; the notice stays
   * for the way back from the browser. */
  async function postOnInstagram(name: string) {
    try {
      await openUrl(INSTAGRAM_URL);
      showNotice(t("handover.instagramHint", { name: baseName(name) }), [], true);
    } catch {
      showNotice(t("handover.error.other"));
    }
  }

  // --- Share link from a Nextcloud (#117) ---------------------------------

  /** Signing in for the link of this photo or folder, while the dialog is open. */
  let connecting = $state<{ path: string; guess: string } | null>(null);

  $effect(() => {
    const path = linkRequest.path;
    if (path === null) return;
    linkRequest.path = null;
    untrack(() => void linkAndTell(path));
  });

  async function linkAndTell(path: string) {
    showNotice(t("nextcloud.asking"), [], true);
    try {
      const isFolder = await invoke<boolean>("nextcloud_link", { path });
      const edited = !isFolder && folder.entries.some((e) => pathOf(e.name) === path && e.edit);
      const text = t(isFolder ? "nextcloud.copiedFolder" : "nextcloud.copied");
      showNotice(edited ? `${text} ${t("nextcloud.original")}` : text);
    } catch (error) {
      if (error === "signedOut") {
        notice = null;
        connecting = { path, guess: await invoke<string>("nextcloud_guess", { path }) };
      } else showNotice(t(errorKey(error)));
    }
  }

  function handoverFailed(error: unknown) {
    const known = ["notFound", "unreadable"].includes(error as string);
    showNotice(t(`handover.error.${known ? error : "other"}`));
  }

  // With several photos selected, say how many, once the clicking settles.
  let chosenTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const n = folder.chosen.size;
    clearTimeout(chosenTimer);
    if (n > 1) chosenTimer = setTimeout(() => announce(chosenText()), 400);
  });

  function chosenText(): string {
    const total = visible().length;
    return t("folder.chosen", {
      n: formatNumber(folder.chosen.size, i18n.locale),
      total: formatNumber(total, i18n.locale),
    });
  }

  // Watch the folder shown (#11); the saved ones Rust watches anyway.
  /** The open folder as FSEvents names it (links resolved). */
  let watchedPath = "";
  $effect(() => {
    const path = folder.status === "idle" || isVirtual() ? null : folder.path;
    const deep = folder.deep;
    if (!isTauri()) return;
    void invoke<string | null>("watch_folder", { path, deep }).then((real) => {
      if (path === (folder.status === "idle" ? null : folder.path)) watchedPath = real ?? "";
    });
  });

  /** The Finder or another app changed these folders (watch.rs). */
  function onFsChanged(dirs: string[]) {
    // With subfolders (#14) a change below the folder counts too.
    const mine = (dir: string) =>
      dir === folder.path ||
      dir === watchedPath ||
      (folder.deep &&
        (subfolderPrefix(folder.path, dir) !== null || (watchedPath !== "" && subfolderPrefix(watchedPath, dir) !== null)));
    if (dirs.some(mine)) void refreshFolder();
    void refreshTree(dirs);
  }

  // --- Albums (#19) -----------------------------------------------------

  let creatingAlbum = $state(false);
  /** Photos (full paths) waiting for the album being created. */
  let forNewAlbum: string[] = [];
  let renamingAlbum = $state<string | null>(null);

  function newAlbum(paths: string[] = []) {
    forNewAlbum = paths;
    creatingAlbum = true;
  }

  async function onCreateAlbum(name: string) {
    creatingAlbum = false;
    const album = await createAlbum(name);
    const paths = forNewAlbum;
    forNewAlbum = [];
    if (album && paths.length > 0) await albumAndTell(paths, album);
  }

  async function albumAndTell(paths: string[], album: Album) {
    const failed = await addToAlbum(paths, album);
    const n = paths.length - failed;
    if (failed > 0) showNotice(t("albums.failed", { count: failed, n: formatNumber(failed, i18n.locale) }));
    else announce(t("albums.added", { count: n, n: formatNumber(n, i18n.locale), album: album.name }));
    if (folder.album?.id === album.id) void refreshFolder();
  }

  async function removeFromAlbumAndTell(names: string[]) {
    const album = folder.album;
    if (!album) return;
    const failed = await removeFromAlbum(names.map(pathOf), album.id);
    await refreshFolder();
    const n = names.length - failed;
    if (failed > 0) showNotice(t("albums.failed", { count: failed, n: formatNumber(failed, i18n.locale) }));
    else showNotice(t("albums.removed", { count: n, n: formatNumber(n, i18n.locale) }));
  }

  async function onRenameAlbum(album: AlbumInfo, name: string) {
    renamingAlbum = null;
    if (name.trim() === "" || name.trim() === album.name) return;
    const failed = await renameAlbum(album.id, name);
    albumRenamed(album.id, name.trim());
    if (failed > 0) showNotice(t("albums.failed", { count: failed, n: formatNumber(failed, i18n.locale) }));
  }

  async function onDissolveAlbum(album: AlbumInfo) {
    const sure = await ask(t("albums.dissolveText"), {
      title: t("albums.dissolveQuestion", { name: album.name }),
      kind: "warning",
      okLabel: t("albums.dissolveConfirm"),
      cancelLabel: t("albums.dissolveCancel"),
    });
    if (!sure) return;
    const failed = await dissolveAlbum(album.id);
    if (folder.album?.id === album.id) closeFolder();
    showNotice(
      failed > 0
        ? t("albums.failed", { count: failed, n: formatNumber(failed, i18n.locale) })
        : t("albums.dissolved", { name: album.name }),
    );
  }

  function onAlbumMenu(album: AlbumInfo, anchor: LogicalPosition | undefined) {
    void popup(
      [
        { text: t("menu.open"), action: () => openAlbumView(album) },
        SEPARATOR,
        { text: t("albums.rename"), action: () => (renamingAlbum = album.id) },
        { text: t("albums.dissolve"), action: () => void onDissolveAlbum(album) },
      ],
      anchor,
    );
  }

  function openAlbumView(album: Album) {
    startOver();
    if (viewing) closeView();
    void openAlbum(album);
  }

  /** "Add to Album" with every album and "New Album…", for photos given by full path. */
  function albumMenu(paths: () => string[], enabled = true): MenuEntry {
    return {
      text: t("albums.addTo"),
      enabled,
      items: [
        ...albums.list.map((album) => ({ text: album.name, action: () => void albumAndTell(paths(), album) })),
        ...(albums.list.length > 0 ? [SEPARATOR] : []),
        { text: t("albums.newMenu"), action: () => newAlbum(paths()) },
      ],
    };
  }

  // --- Tray (#18) -------------------------------------------------------

  async function trayAndTell(names?: string[]) {
    const list = names ?? moveTargets();
    if (list.length === 0) return;
    const added = await addToTray(list.map(pathOf));
    announce(added === 0 ? t("tray.already") : t("tray.added", { count: added, n: formatNumber(added, i18n.locale) }));
  }

  /** The folder about to be opened is that of a photo in the tray. */
  let fromTray = false;

  /** A click on a photo in the tray: its folder, with it selected. */
  function showFromTray(path: string) {
    const dir = path.slice(0, path.lastIndexOf("/")) || "/";
    const name = path.slice(path.lastIndexOf("/") + 1);
    const inOpen =
      folder.status === "done" &&
      folder.entries.some((e) => pathOf(e.name) === path && (folder.within?.has(e.name) ?? true));
    if (inOpen) {
      if (viewing || showing) leave();
      showing = null;
      if (viewing) closeView();
      setSelection(only(folder.entries.find((e) => pathOf(e.name) === path)?.name ?? name));
    } else if (isTauri()) {
      fromTray = true;
      void invoke<boolean>("open_paths", { paths: [path] }).then((opened) => {
        if (!opened) fromTray = false;
      });
    } else {
      void openFolder(dir);
    }
  }

  /** The open folder chosen again in the sidebar: its grid, out of the photo or the people (#98). */
  function showCurrent() {
    if (editing || !(viewing || showing || cleaning)) return;
    startOver();
    viewing = false;
    showing = null;
    cleaning = null;
  }

  // --- Overviews (#31) -----------------------------------------------------

  /** The people (#28) instead of the content; opening anything else closes them. */
  let showing = $state<"people" | null>(null);
  /** The map (#29) is a collection like the timeline (#103), shown by MapView. */
  const onMap = $derived(folder.collection?.kind === "map");
  $effect(() => {
    if (folder.status === "loading") untrack(() => (showing = null));
  });

  /** The overview shown, if any. */
  const overview = $derived<Overview | null>(
    showing ??
      (folder.collection && folder.collection.kind !== "person" ? folder.collection.kind : null),
  );

  function openOverview(which: Overview) {
    if (editing || cleaning) return;
    startOver();
    if (viewing) closeView();
    if (which === "timeline") void openCollection({ kind: "timeline", name: t("timeline.title") });
    else if (which === "day") {
      today = new Date();
      void openCollection({ kind: "day", name: t("onThisDay.title") });
    }
    else if (which === "map") {
      showing = null;
      void openMap();
    }
    else showing = which;
  }

  // --- People (#28) -----------------------------------------------------------

  /** From the people, or from the details (#53) out of the single view. */
  function openPerson(person: Person) {
    leave();
    if (viewing) closeView();
    void openCollection({
      kind: "person",
      name: person.name ?? t("people.unnamed"),
      paths: person.paths,
      faces: person.faces,
      person: person.name,
    });
  }

  async function nameFaces(faces: FaceRef[], name: string) {
    if (!isTauri()) return;
    const results = await invoke<{ path: string; error: string | null }[]>("name_faces", { faces, name });
    const failed = results.filter((r) => r.error !== null).length;
    const done = new Set(results.filter((r) => r.error === null).map((r) => r.path)).size;
    if (failed > 0) showNotice(t("people.nameFailed", { count: failed, n: formatNumber(failed, i18n.locale) }));
    else announce(t("people.named", { name, count: done, n: formatNumber(done, i18n.locale) }));
  }

  /** Photos whose people are being named (#51). */
  let namingPeople = $state<string[] | null>(null);
  /** At most this many photos at once, as faces/mod.rs CHOSEN_MAX. */
  const NAME_PEOPLE_MAX = 500;

  async function savePeopleNames(changes: NameChange[]) {
    if (!isTauri()) return;
    let failed = 0;
    for (const change of changes) {
      const results = await invoke<{ path: string; error: string | null }[]>("name_faces", { faces: change.faces, name: change.name });
      failed += results.filter((r) => r.error !== null).length;
    }
    namingPeople = null;
    if (failed > 0) showNotice(t("people.nameFailed", { count: failed, n: formatNumber(failed, i18n.locale) }));
    else announce(t("people.marked"));
  }

  /** "Not This Person" for photos of the person shown. */
  async function notThisPerson(names: string[]) {
    const collection = folder.collection;
    if (!collection || collection.kind !== "person" || !isTauri()) return;
    const paths = new Set(names.map(pathOf));
    for (const face of (collection.faces ?? []).filter((f) => paths.has(f.path))) {
      await invoke("reject_face", { face, person: collection.person ?? null });
    }
    collection.paths = (collection.paths ?? []).filter((p) => !paths.has(p));
    collection.faces = (collection.faces ?? []).filter((f) => !paths.has(f.path));
    folder.entries = folder.entries.filter((e) => !paths.has(pathOf(e.name)));
    setSelection({ selected: null, chosen: new Set(), anchor: null });
    announce(t("people.removed", { count: paths.size, n: formatNumber(paths.size, i18n.locale) }));
  }

  /** Edge of the thumbnails in the strip below the map. */
  const STRIP_CELL = 80;
  /** The size the slider sets: the map has its own, its strip none. */
  const sizeKey = $derived(!onMap ? "thumbSize" : settings.mapLayout === "grid" ? "mapThumbSize" : null);
  /** Where the grid remembers its place: every collection is in "/". */
  const gridPlace = $derived(folder.collection ? `/ ${folder.collection.kind}` : folder.path);

  /** Counts up to have the map start anew where startMapAt says. */
  let mapVisit = $state(0);

  /** The map's photos (#103), unless they are open already. */
  async function openMap() {
    if (!onMap) await openCollection({ kind: "map", name: t("map.title") });
  }

  /** The big map at a place (from the small map in the details, #48). */
  function showPlace(lat: number, lon: number) {
    if (editing || cleaning) return;
    leave();
    if (viewing) closeView();
    startMapAtPhoto(lat, lon);
    mapVisit++;
    void openMap();
  }

  /** In the timeline, an album and the like: the photo's own folder, with it selected. */
  function showInFolder(path: string) {
    leave();
    if (viewing) closeView();
    const dir = path.slice(0, path.lastIndexOf("/")) || "/";
    void openFolder(dir, { select: path.slice(path.lastIndexOf("/") + 1) });
  }

  // --- On This Day (#83) ---------------------------------------------------

  /** The day "On This Day" shows; set again at midnight while it is open. */
  let today = $state(new Date());
  $effect(() => {
    if (overview !== "day") return;
    const now = new Date();
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime() - now.getTime();
    const timer = setTimeout(() => (today = new Date()), midnight + 1000);
    return () => clearTimeout(timer);
  });
  // A new day: "On This Day" shows that day's photos, unless another was chosen.
  let shownDay = new Date().toDateString();
  $effect(() => {
    const day = today.toDateString();
    if (day === shownDay) return;
    shownDay = day;
    untrack(() => {
      if (folder.collection?.kind === "day" && !folder.collection.day && !viewing) openOverview("day");
    });
  });

  /** The day shown: today, or the one chosen in the calendar (#112). */
  const dayShown = $derived(folder.collection?.day ?? monthDayOf(today));

  function chooseDay(day: MonthDay) {
    today = new Date();
    const now = monthDayOf(today);
    const isToday = day.month === now.month && day.day === now.day;
    void openCollection({ kind: "day", name: t("onThisDay.title"), day: isToday ? undefined : day });
  }

  /** A text of "On This Day" for today or for the chosen day. */
  function dayText(key: "note" | "empty"): string {
    if (!folder.collection?.day) return t(`onThisDay.${key}.${settings.dayRange}`);
    return t(`onThisDay.${key}On.${settings.dayRange}`, { day: dayLabel(dayShown, i18n.locale) });
  }

  /** Year headings in "On This Day" while it is sorted by date. */
  const byYear = $derived(folder.collection?.kind === "day" && folder.sort.key === "taken");

  /** The year whose anniversary a photo is nearest to (#111). */
  const dayYear = (entry: Entry) => dayYearKey(entry, dayShown);

  /** Only the day itself, or the days around it too (#111). */
  function setDayRange(range: DayRange) {
    void setSetting("dayRange", range);
    void refreshCollection();
  }

  /** "vor 3 Jahren · 2023" above a year of "On This Day". */
  function yearHeading(key: string): string {
    const year = Number(key);
    if (!year) return t("timeline.noDate");
    const ago = new Date().getFullYear() - year;
    if (ago === 0) return `${t("onThisDay.thisYear")} · ${key}`;
    return `${t("onThisDay.ago", { count: ago, n: formatNumber(ago, i18n.locale) })} · ${key}`;
  }

  /** Month headings in the timeline while it is sorted by date. */
  const byMonth = $derived(folder.collection?.kind === "timeline" && folder.sort.key === "taken");

  /** The heading of a month in the timeline. */
  function monthHeading(key: string): string {
    return monthLabel(key, i18n.locale, t("timeline.noDate"));
  }

  // --- Rename and move (#27) ---------------------------------------------

  /** The photo whose name is being edited under its thumbnail. */
  let renaming = $state<string | null>(null);

  /** File › Rename…: one photo, in the grid. */
  function startRename() {
    if (folder.status !== "done" || !folder.writable || folder.selected === null) return;
    if (folder.chosen.size > 1 && !viewing) return;
    if (viewing) closeView();
    setSelection(only(folder.selected));
    renaming = folder.selected;
  }

  async function onRenamed(name: string, stem: string | null) {
    renaming = null;
    if (stem === null || stem === "") return;
    const next = renamed(name, stem);
    if (next === baseName(name)) return;
    const result = await renamePhoto(name, next);
    if (result.ok) {
      announce(t("files.renamedTo", { name: next }));
      const dir = name.includes("/") ? name.slice(0, name.lastIndexOf("/") + 1) : "";
      void trayMoved(pathOf(name), pathOf(dir + next));
    }
    else showNotice(t(`files.error.${result.error}`));
  }

  /** The photos a move works on: the one in the single view, else the selection. */
  function moveTargets(): string[] {
    if (viewing) return folder.selected ? [folder.selected] : [];
    const names = chosenInOrder(selection(), visible().map((e) => e.name));
    return names.length > 0 ? names : folder.selected ? [folder.selected] : [];
  }

  /** File › Move To…: the system dialog, then the move. */
  async function chooseAndMove() {
    const names = moveTargets();
    if (names.length === 0 || !folder.writable || !isTauri()) return;
    const target = await invoke<string | null>("choose_target_folder", {
      title: t("files.chooseTarget"),
      start: folder.path,
    });
    if (target) await moveAndTell(names, target);
  }

  async function moveAndTell(names: string[], target: string) {
    if (!folder.writable) {
      showNotice(t("files.error.readOnly"));
      return;
    }
    if (viewing && names.includes(folder.selected ?? "")) closeView();
    const result = await movePhotos(names, target);
    for (const name of result.moved) void trayMoved(pathOf(name), `${target}/${baseName(name)}`);
    refreshStats(folder.path);
    tellMoved(result, target);
  }

  /** Photos from any folders, from the tray (#73). */
  async function movePathsAndTell(paths: string[], target: string) {
    const inOpen = folder.status === "done" && !isVirtual() && paths.every((p) => p.startsWith(pathOf("")));
    if (inOpen) return moveAndTell(paths.map((p) => p.slice(pathOf("").length)), target);
    const result = await movePaths(paths, target);
    for (const path of result.moved) {
      void trayMoved(path, `${target}/${baseName(path)}`);
      refreshStats(path.slice(0, path.lastIndexOf("/")) || "/");
    }
    tellMoved(result, target);
  }

  /** ⌥-drag onto a folder (#74): copies, the originals stay. */
  async function copyPathsAndTell(paths: string[], target: string) {
    const result = await copyPaths(paths, target);
    tellMoved(result, target, true);
  }

  /** The notice after moving or copying; `result` names photos by name or path. */
  function tellMoved(result: MoveResult, target: string, copied = false) {
    refreshStats(target);
    const where = target.slice(target.lastIndexOf("/") + 1) || target;
    const n = result.moved.length;
    if (n === 0 && result.failed.length === 0) return;
    if (n === 0) {
      const error: FileError = result.failed[0]?.error ?? "other";
      showNotice(t(`files.error.${error}`));
      return;
    }
    const reveal = { label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", [target]) };
    if (result.failed.length > 0) {
      showNotice(
        t(copied ? "files.copiedSome" : "files.movedSome", {
          n: formatNumber(n, i18n.locale),
          failed: formatNumber(result.failed.length, i18n.locale),
        }),
        [undoAction(), reveal],
      );
    } else {
      showNotice(
        t(copied ? "files.copied" : "files.moved", {
          count: n,
          n: formatNumber(n, i18n.locale),
          name: baseName(result.moved[0]),
          folder: where,
        }),
        [undoAction(), reveal],
      );
    }
  }

  /** What the tray and the single view drag (#73): photos by their paths. */
  function dragPaths(paths: string[], movable: boolean): DragSource {
    return {
      paths,
      title: paths.length === 1 ? baseName(paths[0]) : t("files.dragMany", { n: paths.length }),
      movable,
      ondrop: (target, copy) => {
        if (target.kind === "tray") void addToTray(paths);
        else if (target.kind === "album") {
          const album = albums.list.find((a) => a.id === target.id);
          if (album) void albumAndTell(paths, album);
        } else if (copy) void copyPathsAndTell(paths, target.path);
        else void movePathsAndTell(paths, target.path);
      },
    };
  }


  // --- Tags (#16) -------------------------------------------------------

  /** The photos the tags field works on: the one in the single view, else the selection. */
  function tagTargets(): string[] {
    if (viewing) return folder.selected ? [folder.selected] : [];
    const names = chosenInOrder(selection(), visible().map((e) => e.name));
    return names.length > 0 ? names : folder.selected ? [folder.selected] : [];
  }

  const tagging = $derived.by((): Tagging | null => {
    const names = new Set(tagTargets());
    const entries = folder.entries.filter((e) => names.has(e.name) && e.kind !== "video");
    if (entries.length === 0) return null;
    const { common, partial } = commonTags(entries);
    return {
      tags: common,
      partial,
      writable: folder.writable,
      onadd: (tag) => void tagAndTell({ kind: "addTag", tag }),
      onremove: (tag) => void tagAndTell({ kind: "removeTag", tag }),
    };
  });

  async function tagAndTell(change: { kind: "addTag" | "removeTag"; tag: string }) {
    const result = await changeTags(change, tagTargets());
    if (!result.ok) {
      if (result.error === "readOnly") showNotice(t("tags.readOnly"));
      return;
    }
    if (result.failed.length > 0) {
      showNotice(t("tags.failed", { count: result.failed.length, n: formatNumber(result.failed.length, i18n.locale) }));
      return;
    }
    announce(t(change.kind === "addTag" ? "tags.added" : "tags.removed", { tag: change.tag.trim() }));
  }

  // --- Caption (#80) -----------------------------------------------------

  /** The caption field: for exactly one photo, shown or chosen. */
  const captioning = $derived.by((): Captioning | null => {
    const names = tagTargets();
    if (names.length !== 1) return null;
    const entry = folder.entries.find((e) => e.name === names[0]);
    if (!entry || entry.kind === "video") return null;
    const name = entry.name;
    return {
      caption: entry.caption ?? "",
      writable: folder.writable,
      onsave: (text) => void captionAndTell(name, text),
    };
  });

  async function captionAndTell(name: string, text: string) {
    const result = await setCaption(name, text);
    if (!result.ok) {
      if (result.error === "readOnly") showNotice(t("caption.readOnly"));
      else if (result.error === "failed") showNotice(t("caption.failed"));
      return;
    }
    if (result.changed) announce(t("caption.saved"));
  }

  /** A click on the caption under the photo: the details panel, focus in the caption field. */
  function focusCaption() {
    if (!settings.showInfo) void setSetting("showInfo", true);
    setTimeout(() => document.querySelector<HTMLTextAreaElement>(".caption-input")?.focus(), 50);
  }

  /** "Tags…" in a context menu: the details panel, with the focus in the tags field. */
  function focusTags() {
    if (!settings.showInfo) void setSetting("showInfo", true);
    setTimeout(() => document.querySelector<HTMLInputElement>(".tag-input")?.focus(), 50);
  }

  // --- Edit (#20) ---------------------------------------------------------

  /** The one photo ⌘E would edit: the one shown, or the only one chosen. */
  function editTarget(): string | null {
    if (folder.status !== "done" || !folder.writable || folder.selected === null) return null;
    if (!viewing && folder.chosen.size > 1) return null;
    const entry = folder.entries.find((e) => e.name === folder.selected);
    return entry && entry.kind !== "video" ? entry.name : null;
  }

  function editedEntry(name: string | null): string | null {
    return folder.entries.find((e) => e.name === name)?.edit ?? null;
  }

  /** The photos ⌘R turns: the one shown, else the chosen ones. */
  function rotateTargets(): string[] {
    if (folder.status !== "done") return [];
    const names = viewing ? (folder.selected ? [folder.selected] : []) : chosenInOrder(selection(), visible().map((e) => e.name));
    return names.filter((n) => folder.entries.some((e) => e.name === n && e.kind !== "video"));
  }

  /** ⌘E, the button in the single view, the context menu. */
  async function startEdit(name = editTarget()) {
    if (editing || name === null) return;
    if (!folder.writable) {
      showNotice(t("edit.readOnly"));
      return;
    }
    const before = await loadRecipe(name);
    setSelection(only(name));
    editing = { name, before: before ? complete(before) : null };
  }

  async function finishEdit(recipe: Recipe | null) {
    const current = editing;
    if (!current) return;
    editing = null;
    const unchanged = recipe === null ? current.before === null : current.before !== null && sameRecipe(recipe, current.before);
    if (unchanged) return;
    const ok = await saveEdit(current.name, recipe, current.before);
    if (ok) announce(recipe === null ? t("edit.revertedTo") : t("edit.saved"));
    else showNotice(t("edit.failed"));
  }

  function cancelEdit() {
    editing = null;
    announce(t("edit.cancelled"));
  }

  /** ⌘R, ⌥⌘R: in the edit view a step there, else straight into the sidecars. */
  async function rotateAndTell(direction: string) {
    const quarters = direction === "left" ? -1 : 1;
    if (editing) {
      editView?.rotate(quarters);
      return;
    }
    const result = await rotatePhotos(quarters, rotateTargets());
    if (!result.ok) {
      if (result.error === "readOnly") showNotice(t("edit.readOnly"));
      return;
    }
    if (result.failed.length > 0) showNotice(t("edit.failed"));
    else announce(quarters > 0 ? t("edit.rotatedRight") : t("edit.rotatedLeft"));
  }

  /** Revert to Original: the recipe goes; ⌘Z brings it back. */
  async function revertAndTell(name = editTarget()) {
    if (name === null || editedEntry(name) === null) return;
    const before = await loadRecipe(name);
    const ok = await saveEdit(name, null, before ? complete(before) : null);
    showNotice(ok ? t("edit.revertedTo") : t("edit.failed"), ok ? [undoAction()] : []);
  }

  /** The photos ⇧⌘E exports: the one shown, else the chosen ones. */
  function exportTargets(): string[] {
    return rotateTargets();
  }

  // --- Slideshow (#26) -------------------------------------------------------

  function slideOf(entry: Entry): Slide {
    return {
      path: pathOf(entry.name),
      video: entry.kind === "video",
      modified: entry.modified,
      edit: entry.edit,
      caption: entry.caption,
    };
  }

  /** ⌥⌘P: the chosen photos, else the whole folder (filtered and sorted) from the current photo on. */
  function startSlideshow() {
    if (editing || folder.status !== "done") return;
    const shown = visible();
    const chosen = new Set(folder.chosen);
    const several = !viewing && chosen.size > 1;
    const list = several ? shown.filter((e) => chosen.has(e.name)) : shown;
    if (list.length === 0) return;
    const start = several ? 0 : Math.max(0, list.findIndex((e) => e.name === folder.selected));
    slideshow = { slides: list.map(slideOf), start };
  }

  function trayShow() {
    const slides = tray.items
      .filter((i) => i.exists)
      .map((i) => ({ path: i.path, video: i.video, modified: i.modified, edit: i.edit ?? null }));
    if (slides.length > 0) slideshow = { slides, start: 0 };
  }

  // --- Tidy Up (#42, #43) ----------------------------------------------------

  /** The photos "Tidy Up" looks at: those the grid shows (filtered), no videos. */
  function cleanupTargets(): Entry[] {
    return folder.status === "done" ? visible().filter((e) => e.kind !== "video") : [];
  }

  function startCleanup() {
    if (editing || cleaning) return;
    const targets = cleanupTargets();
    if (targets.length < 2) return;
    leave();
    viewing = false;
    cleaningFor = folder.path;
    cleaning = targets;
  }

  /** The folder "Tidy Up" was opened for; another folder closes it. */
  let cleaningFor = "";
  $effect(() => {
    const path = folder.path;
    untrack(() => {
      if (cleaning && path !== cleaningFor) cleaning = null;
    });
  });

  async function cleanupTrash(names: string[]) {
    const result = await trashNames(names);
    if (result) afterTrash(result, "done");
    if (result?.ok && cleaning) void goBack();
  }

  // From the folder tree: once the folder is open.
  $effect(() => {
    const path = cleanupRequest.path;
    if (path === null || folder.path !== path || folder.status !== "done") return;
    cleanupRequest.path = null;
    untrack(startCleanup);
  });

  // --- Export (#25) -----------------------------------------------------------

  /** ⇧⌘E, the context menu, the tray: opens the dialog for these photos. */
  function startExport(paths = exportTargets().map(pathOf)) {
    if (paths.length > 0 && !exporting) exporting = paths;
  }

  // --- Print (#82) ------------------------------------------------------------

  /** The photos of these names in the open folder, as printing wants them. */
  function printOf(names: string[]): PrintPhoto[] {
    return names
      .map((n) => folder.entries.find((e) => e.name === n))
      .filter((e): e is Entry => e !== undefined && e.kind !== "video")
      .map((e) => ({ path: pathOf(e.name), modified: e.modified, edit: e.edit }));
  }

  /** ⌘P, the context menu, the tray: opens the dialog for these photos. */
  function startPrint(photos = printOf(exportTargets())) {
    if (photos.length > 0 && !printing && !printJob) printing = photos;
  }

  function printThumb(photo: PrintPhoto): string {
    return thumbOf(photo.path, photo.modified, photo.edit);
  }

  /** The photo as printed: edited like an export, big enough for the layout. */
  function printImage(size: number) {
    return (photo: PrintPhoto) => {
      if (!isTauri()) return "";
      if (size <= 640) return printThumb(photo);
      const edit = photo.edit ? `&e=${photo.edit}` : "";
      return `${convertFileSrc(photo.path, "lk-image")}?s=${size}&m=${photo.modified ?? 0}${edit}`;
    };
  }

  function runPrint(choice: PrintChoice) {
    const photos = printing ?? [];
    printing = null;
    void setSetting("printLayout", choice.layout);
    void setSetting("printMargins", choice.margins);
    if (photos.length > 0) printJob = { photos, choice };
  }

  /** The system print dialog is open (or failed); the pages may go. */
  function printDone(error: string | null) {
    if (error !== null) showNotice(t("print.failed"));
    // The system dialog renders the pages while it is open: keep them until it closes.
    const clear = () => (printJob = null);
    window.addEventListener("afterprint", clear, { once: true });
    setTimeout(clear, error !== null ? 0 : 10 * 60_000);
  }

  // --- Trim (#81) -------------------------------------------------------------

  type TrimEvent = { event: "started" } | { event: "progress"; data: { fraction: number } };

  /** "Save as Copy…" of the trim bar: asks where, writes, tells. True once saved. */
  async function trimAndTell(start: number, end: number): Promise<boolean> {
    const name = folder.selected;
    if (name === null || !isTauri()) return false;
    const cancel = { label: t("trim.cancel"), run: () => void invoke("cancel_trim") };
    const onEvent = new Channel<TrimEvent>();
    // In steps of a tenth, so the screen reader is not flooded.
    let shown = -1;
    onEvent.onmessage = (message) => {
      const step = Math.floor((message.event === "progress" ? message.data.fraction : 0) * 10) / 10;
      if (step === shown) return;
      shown = step;
      showNotice(t("trim.progress", { percent: formatPercent(step, i18n.locale) }), [cancel], true);
    };
    try {
      const copy = await invoke<string | null>("trim_video", {
        path: pathOf(name),
        start,
        end,
        suffix: t("trim.suffix"),
        title: t("trim.saveTitle"),
        onEvent,
      });
      if (copy === null) return false;
      void refreshFolder();
      const reveal = { label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", [copy]) };
      showNotice(t("trim.saved", { name: baseName(copy) }), [reveal]);
      return true;
    } catch (error) {
      const known = ["notFound", "readOnly", "unreadable", "exists", "cancelled"].includes(String(error));
      showNotice(t(`trim.error.${known ? String(error) : "other"}`));
      return false;
    }
  }

  type ExportEvent =
    | { event: "progress"; data: { done: number; total: number } }
    | { event: "finished"; data: { written: string[]; failed: { path: string; error: string }[]; cancelled: boolean } };

  async function runExport(choice: ExportChoice) {
    const paths = exporting ?? [];
    exporting = null;
    void setSetting("exportChoice", choice);
    if (!isTauri() || !choice.target || paths.length === 0) return;
    const target = choice.target;
    const where = target.slice(target.lastIndexOf("/") + 1) || target;
    const cancel = { label: t("export.cancel"), run: () => void invoke("cancel_export") };
    const n = (v: number) => formatNumber(v, i18n.locale);
    showNotice(t("export.progress", { done: n(0), total: n(paths.length) }), [cancel], true);
    const onEvent = new Channel<ExportEvent>();
    onEvent.onmessage = (message) => {
      if (message.event === "progress") {
        if (message.data.done < message.data.total)
          showNotice(t("export.progress", { done: n(message.data.done), total: n(message.data.total) }), [cancel], true);
        return;
      }
      const { written, failed, cancelled } = message.data;
      const reveal = { label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", written.length > 0 ? written : [target]) };
      if (written.length === 0 && failed.length > 0) {
        const error = failed[0].error;
        showNotice(t(`export.error.${["readOnly", "notFound", "unreadable"].includes(error) ? error : "other"}`));
      } else if (cancelled) {
        showNotice(t("export.cancelled", { count: written.length, n: n(written.length) }), [reveal]);
      } else if (failed.length > 0) {
        showNotice(t("export.doneSome", { n: n(written.length), failed: n(failed.length), folder: where }), [reveal]);
      } else {
        showNotice(t("export.done", { count: written.length, n: n(written.length), folder: where }), [reveal]);
      }
      if (target === folder.path) void refreshFolder();
    };
    await invoke("export_photos", {
      paths,
      options: {
        longEdge: choice.longEdge,
        format: choice.format,
        quality: choice.quality / 100,
        stripLocation: choice.stripLocation,
        target,
      },
      onEvent,
    });
  }

  // --- Save as Copy (#24) ---------------------------------------------------

  /** The one edited photo ⇧⌘S would save as a new file. */
  function copyTarget(): string | null {
    if (folder.status !== "done" || folder.selected === null) return null;
    if (!viewing && folder.chosen.size > 1) return null;
    return editedEntry(folder.selected) !== null ? folder.selected : null;
  }

  // --- Sort in (#59) ----------------------------------------------------------

  /** The folder to sort in and what it holds, while the dialog is open. */
  let intaking = $state<{ source: string; to: string | null; preview: IntakePreview } | null>(null);

  /**
   * File › Sort In Folder…, with `chooseTarget` Sort In Folder To… (#69),
   * with `source` Sort In This Folder… (#93), which asks for no folder.
   * Without a target folder, the settings come first.
   */
  async function startIntake({ chooseTarget = false, source: given }: { chooseTarget?: boolean; source?: string } = {}) {
    if (intaking) return;
    await loadIntake();
    if (!chooseTarget && !intake.settings.photoTarget) {
      showIntakeSettings();
      return;
    }
    const source = given ?? (await chooseIntakeFolder(t("intake.chooseSource")));
    if (!source) return;
    const to = chooseTarget ? await chooseIntakeFolder(t("intake.chooseTo"), intake.settings.photoTarget) : null;
    if (chooseTarget && !to) return;
    try {
      intaking = { source, to, preview: await invoke<IntakePreview>("intake_preview", { folder: source, to }) };
    } catch (problem) {
      showNotice(t(`intake.problem.${problem as IntakeProblem}`));
    }
  }

  /** Whether the open folder can be sorted in (#93): a real folder, no album or collection. */
  function canIntakeHere(): boolean {
    return folder.status === "done" && !isVirtual();
  }

  /** File › Sort In This Folder… (#93). */
  function intakeHere() {
    if (canIntakeHere()) void startIntake({ source: folder.path });
  }

  /** A watched folder was sorted in on its own (#60): say so, quietly. */
  function intakeDoneAuto(done: IntakeDone) {
    if (!done.auto) return;
    const name = folderName(done.source);
    if (done.problem) {
      const settingsAction = { label: t("intake.showSettings"), run: showIntakeSettings };
      showNotice(t("intake.autoProblem", { name, problem: t(`intake.problem.${done.problem}`) }), [settingsAction], true);
      return;
    }
    if (done.copied === 0 && done.kept.length === 0 && done.known.length === 0) return;
    const parts = done.copied > 0 ? [t("intake.autoDone", { count: done.copied, n: formatNumber(done.copied, i18n.locale), name })] : [];
    parts.push(...keptTexts(done.kept));
    if (done.known.length > 0) parts.push(t("intake.known", { count: done.known.length, n: formatNumber(done.known.length, i18n.locale) }));
    const target = done.targets[0];
    const actions: NoticeAction[] = [];
    if (target) {
      actions.push({ label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", [target]) });
      actions.push({ label: t("intake.open"), run: () => openRecent(target) });
    }
    if (done.copied > 0 && done.originals.length > 0) {
      const originals = done.originals;
      actions.push({ label: t("intake.trashOriginals"), run: () => void trashOriginalsAndTell(originals) });
    }
    if (done.known.length > 0) {
      const { source, known } = done;
      actions.push({ label: t("intake.again"), run: () => void sortInAnywayAndTell(source, known) });
    }
    showNotice(parts.join(" "), actions, true);
  }

  /** "Sort In Anyway" from the notice (#88). */
  async function sortInAnywayAndTell(source: string, paths: string[]) {
    showNotice(t("intake.running"), [], true);
    const done = await intakeAgain(source, paths);
    if (!done) return;
    if (done.problem) {
      showNotice(t("intake.autoProblem", { name: folderName(source), problem: t(`intake.problem.${done.problem}`) }), [], true);
      return;
    }
    const parts = [t("intake.autoDone", { count: done.copied, n: formatNumber(done.copied, i18n.locale), name: folderName(source) })];
    parts.push(...keptTexts(done.kept));
    showNotice(parts.join(" "), [], true);
  }

  /** Why files stayed, one sentence per reason. */
  function keptTexts(kept: IntakeTrashed["kept"]): string[] {
    const counts = new Map<string, number>();
    for (const k of kept) counts.set(k.reason, (counts.get(k.reason) ?? 0) + 1);
    return [...counts].map(([reason, count]) => t(`intake.kept.${reason}`, { count, n: formatNumber(count, i18n.locale) }));
  }

  async function trashOriginalsAndTell(paths: string[]) {
    // Right away, so the click shows: a full Trash or a synced folder is slow.
    showNotice(t("intake.trashing"), [], true);
    const result = await trashOriginals(paths);
    const parts = result.trashed > 0 ? [t("intake.trashed", { count: result.trashed, n: formatNumber(result.trashed, i18n.locale) })] : [];
    parts.push(...keptTexts(result.kept));
    showNotice(parts.join(" "), [], true);
  }

  // --- Collage (#30) ----------------------------------------------------------

  /** The photos of the collage dialog, while it is open. */
  let collaging = $state<CollagePhoto[] | null>(null);

  function thumbOf(path: string, modified: number | null, edit?: string | null): string {
    if (!isTauri()) return "";
    return `${convertFileSrc(path, "lk-thumb")}?s=640&m=${modified ?? 0}${edit ? `&e=${edit}` : ""}`;
  }

  function startCollage(photos: CollagePhoto[]) {
    if (collaging) return;
    if (photos.length < COLLAGE_MIN || photos.length > COLLAGE_MAX) {
      showNotice(t("collage.tooMany"));
      return;
    }
    collaging = photos;
  }

  /** The photos (not videos) of these names in the open folder, as the collage wants them. */
  function collageOf(names: string[]): CollagePhoto[] {
    return names
      .map((n) => folder.entries.find((e) => e.name === n))
      .filter((e): e is Entry => e !== undefined && e.kind !== "video")
      .map((e) => ({ path: pathOf(e.name), src: thumbOf(pathOf(e.name), e.modified, e.edit) }));
  }

  function collageSaved(path: string) {
    collaging = null;
    void refreshFolder();
    const reveal = { label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", [path]) };
    showNotice(t("collage.saved", { name: baseName(path) }), [reveal]);
  }

  function collageFailed(error: string) {
    const known = ["notFound", "readOnly", "unreadable", "exists"].includes(error);
    showNotice(t(`collage.error.${known ? error : "other"}`));
  }

  async function saveCopyAndTell(name = copyTarget()) {
    if (name === null || !isTauri()) return;
    try {
      const copy = await invoke<string | null>("save_copy", {
        path: pathOf(name),
        suffix: t("edit.copySuffix"),
        title: t("edit.saveCopyTitle"),
      });
      if (copy === null) return;
      void refreshFolder();
      const reveal = { label: t("files.showInFinder"), run: () => void onPaths("reveal_paths", [copy]) };
      showNotice(t("edit.copySaved", { name: baseName(copy) }), [reveal]);
    } catch (error) {
      const known = ["notFound", "readOnly", "unreadable", "exists"].includes(error as string);
      showNotice(t(`edit.copyError.${known ? error : "other"}`));
    }
  }

  /** ⌘I: details beside the photo; remembered for the next single view. */
  function toggleInfo() {
    void setSetting("showInfo", !settings.showInfo);
  }

  // --- Context menus (#38) ---------------------------------------------

  function pathOf(name: string): string {
    return folder.path.endsWith("/") ? folder.path + name : `${folder.path}/${name}`;
  }

  /** Reveal, open or copy; a file gone in the meantime gets a calm notice. */
  async function onPaths(command: "reveal_paths" | "open_with_default_app" | "copy_paths", paths: string[]) {
    try {
      await invoke(command, { paths });
    } catch (error) {
      const gone = (error as { kind?: string; path?: string }).kind === "gone";
      const path = (error as { path?: string }).path ?? paths[0];
      if (gone) showNotice(t("menu.gone", { name: path.split("/").pop() ?? path }));
      else console.error(command, error);
    }
  }

  /** Stars ›, with the value all `names` share ticked. */
  function starsMenu(names: string[]): MenuEntry {
    const ratings = new Set(folder.entries.filter((e) => names.includes(e.name)).map((e) => e.rating));
    const shared = ratings.size === 1 ? [...ratings][0] : -1;
    const enabled = folder.writable && names.length > 0;
    return {
      text: t("menu.stars"),
      enabled,
      items: [0, 1, 2, 3, 4, 5].map((n) => ({
        // Stars as stars, filled and empty, so every row is as wide.
        text: n === 0 ? t("menu.noStars") : "★".repeat(n) + "☆".repeat(5 - n),
        checked: n === shared,
        enabled,
        accelerator: String(n),
        action: () => void rateAndTell(n, names),
      })),
    };
  }

  /** What every photo menu has: stars, Finder, default app, path, Trash. */
  function photoEntries(names: string[], at?: LogicalPosition, linkable = false): MenuEntry[] {
    const paths = names.map(pathOf);
    const one = names.length === 1;
    const photos = names.some((n) => folder.entries.some((e) => e.name === n && e.kind !== "video"));
    return [
      starsMenu(names),
      { text: t("menu.tags"), enabled: photos && folder.writable, action: focusTags },
      {
        text: t("edit.edit"),
        enabled: one && photos && folder.writable,
        accelerator: "CmdOrCtrl+E",
        action: () => void startEdit(names[0]),
      },
      {
        text: t("menu.rotate"),
        enabled: photos && folder.writable,
        items: [
          { text: t("edit.rotateRight"), accelerator: "CmdOrCtrl+R", action: () => void rotateAndTell("right") },
          { text: t("edit.rotateLeft"), accelerator: "CmdOrCtrl+Alt+R", action: () => void rotateAndTell("left") },
        ],
      },
      ...(one && editedEntry(names[0]) !== null
        ? [
            { text: t("edit.reset"), enabled: folder.writable, action: () => void revertAndTell(names[0]) },
            { text: t("edit.saveCopy"), accelerator: "CmdOrCtrl+Shift+S", action: () => void saveCopyAndTell(names[0]) },
          ]
        : []),
      SEPARATOR,
      { text: t("menu.copy"), accelerator: "CmdOrCtrl+C", action: () => void copyAndTell(names) },
      ...(sharing
        ? [
            {
              text: t("handover.shareMenu"),
              action: () => void shareAndTell(names, { x: at?.x ?? innerWidth / 2, y: at?.y ?? innerHeight / 2, width: 1, height: 1 }),
            },
            { text: t("handover.instagram"), enabled: forInstagram(names), action: () => void postOnInstagram(names[0]) },
          ]
        : []),
      ...(linkable ? [{ text: t("nextcloud.copyLink"), action: () => (linkRequest.path = paths[0]) }] : []),
      SEPARATOR,
      { text: t("tray.add"), action: () => void trayAndTell(names) },
      albumMenu(() => paths, photos),
      ...(folder.album ? [{ text: t("albums.removeFrom"), action: () => void removeFromAlbumAndTell(names) }] : []),
      ...(settings.faces
        ? [
            {
              text:
                paths.length > NAME_PEOPLE_MAX
                  ? t("people.markTooMany", { n: formatNumber(NAME_PEOPLE_MAX, i18n.locale) })
                  : t("people.markMenu"),
              enabled: photos && folder.writable && paths.length <= NAME_PEOPLE_MAX,
              action: () => (namingPeople = paths),
            },
          ]
        : []),
      ...(folder.collection?.kind === "person" ? [{ text: t("people.notThis"), action: () => void notThisPerson(names) }] : []),
      SEPARATOR,
      { text: t("export.menu"), enabled: photos, accelerator: "CmdOrCtrl+Shift+E", action: () => startExport(names.filter((n) => folder.entries.some((e) => e.name === n && e.kind !== "video")).map(pathOf)) },
      { text: t("print.menu"), enabled: photos, accelerator: "CmdOrCtrl+P", action: () => startPrint(printOf(names)) },
      ...(names.length >= COLLAGE_MIN && names.length <= COLLAGE_MAX
        ? [{ text: t("collage.menu"), enabled: collageOf(names).length >= COLLAGE_MIN, action: () => startCollage(collageOf(names)) }]
        : []),
      SEPARATOR,
      { text: t("files.rename"), enabled: one && folder.writable, action: startRename },
      { text: t("files.move"), enabled: folder.writable, action: () => void chooseAndMove() },
      ...(isVirtual() && one ? [{ text: t("menu.showInFolder"), action: () => showInFolder(paths[0]) }] : []),
      {
        text: t("menu.file"),
        items: [
          { text: t("sidebar.reveal"), action: () => void onPaths("reveal_paths", paths) },
          { text: t("menu.openDefault"), action: () => void onPaths("open_with_default_app", paths) },
          { text: one ? t("menu.copyPath") : t("menu.copyPaths"), action: () => void onPaths("copy_paths", paths) },
        ],
      },
      SEPARATOR,
      {
        text: t("menu.trash"),
        enabled: folder.writable,
        accelerator: "CmdOrCtrl+Backspace",
        action: () => void moveToTrash(),
      },
    ];
  }

  async function onGridMenu(menu: GridMenu) {
    if (folder.status === "idle") return;
    if (menu.on === "empty") {
      const saved = isSaved(folder.path);
      void popup(
        [
          { text: t("menu.selectAll"), enabled: folder.entries.length > 0, accelerator: "CmdOrCtrl+A", action: onSelectAll },
          ...(!sizeKey
            ? []
            : [
                SEPARATOR,
                { text: t("menu.larger"), accelerator: "CmdOrCtrl+=", action: () => onZoom("in") },
                { text: t("menu.smaller"), accelerator: "CmdOrCtrl+-", action: () => onZoom("out") },
                { text: t("menu.defaultSize"), accelerator: "CmdOrCtrl+0", action: () => onZoom("actual") },
              ]),
          ...(isVirtual()
            ? []
            : [
                SEPARATOR,
                { text: saved ? t("sidebar.unsave") : t("sidebar.save"), action: toggleSaved },
                {
                  text: t("photoFolders.addThis"),
                  enabled: !inPhotoFolders(folder.path),
                  action: () => void addPhotoFolder(folder.path),
                },
                { text: t("sidebar.reveal"), action: () => void onPaths("reveal_paths", [folder.path]) },
                SEPARATOR,
                { text: t("intake.here"), action: intakeHere },
              ]),
        ],
        menu.anchor,
      );
      return;
    }
    const names = chosenInOrder(selection(), folder.entries.map((e) => e.name));
    if (names.length === 0) return;
    const current = folder.selected;
    const linkable = names.length === 1 && (await covered(pathOf(names[0])));
    void popup(
      [
        { text: t("menu.open"), enabled: names.length === 1, action: () => current && openView(current) },
        { text: t("slideshow.menu"), accelerator: "CmdOrCtrl+Alt+P", action: startSlideshow },
        {
          text: settings.showInfo ? t("menu.hideInfo") : t("menu.showInfo"),
          accelerator: "CmdOrCtrl+I",
          action: toggleInfo,
        },
        SEPARATOR,
        ...photoEntries(names, menu.anchor, linkable),
      ],
      menu.anchor,
    );
  }

  /** The "…" button next to the zoom (#94): the main actions of the view, as in the menu bar. */
  function onMoreMenu(event: MouseEvent | KeyboardEvent) {
    const button = event.currentTarget as HTMLElement;
    const m = menuState;
    const real = !isVirtual();
    const saved = real && isSaved(folder.path);
    void popup(
      [
        { text: t("slideshow.menu"), enabled: m.slideshowEnabled, accelerator: "CmdOrCtrl+Alt+P", action: startSlideshow },
        ...(detectPlatform() === "macos" ? [{ text: t("cleanup.menu"), enabled: m.cleanupEnabled, action: startCleanup }] : []),
        { text: t("export.menu"), enabled: m.exportEnabled, accelerator: "CmdOrCtrl+Shift+E", action: () => startExport() },
        { text: t("print.menu"), enabled: m.printEnabled, accelerator: "CmdOrCtrl+P", action: () => startPrint() },
        SEPARATOR,
        { text: settings.showInfo ? t("menu.hideInfo") : t("menu.showInfo"), accelerator: "CmdOrCtrl+I", action: toggleInfo },
        ...(real
          ? [
              {
                text: t("grid.subfolders"),
                checked: folder.deep,
                enabled: folder.status === "done",
                action: () => void setDeep(!folder.deep),
              },
              SEPARATOR,
              { text: t("intake.here"), enabled: m.intakeHereEnabled, action: intakeHere },
              SEPARATOR,
              { text: saved ? t("sidebar.unsave") : t("sidebar.save"), action: toggleSaved },
              { text: t("photoFolders.addThis"), enabled: !inPhotoFolders(folder.path), action: () => void addPhotoFolder(folder.path) },
              { text: t("sidebar.reveal"), action: () => void onPaths("reveal_paths", [folder.path]) },
            ]
          : []),
      ],
      anchorOf(undefined, button),
    );
  }

  async function onViewMenu(menu: ViewMenu) {
    const name = folder.selected;
    if (!name) return;
    const view = singleView;
    const linkable = await covered(pathOf(name));
    void popup(
      [
        { text: t("menu.back"), action: () => void goBack() },
        {
          text: settings.showInfo ? t("menu.hideInfo") : t("menu.showInfo"),
          accelerator: "CmdOrCtrl+I",
          action: toggleInfo,
        },
        SEPARATOR,
        { text: t("view.zoomIn"), enabled: menu.zoomable, accelerator: "CmdOrCtrl+=", action: () => view?.zoomStep("in") },
        {
          text: t("view.zoomOut"),
          enabled: menu.zoomable && !menu.fitted,
          accelerator: "CmdOrCtrl+-",
          action: () => view?.zoomStep("out"),
        },
        { text: t("view.actualSize"), enabled: menu.zoomable, accelerator: "CmdOrCtrl+0", action: () => view?.zoomStep("actual") },
        {
          text: t("view.zoomToFit"),
          enabled: menu.zoomable && !menu.fitted,
          accelerator: "CmdOrCtrl+9",
          action: () => view?.zoomStep("fit"),
        },
        SEPARATOR,
        ...photoEntries([name], menu.anchor, linkable),
      ],
      menu.anchor,
    );
  }

  /** On pointing at the title: the folder's path, or what an overview shows. */
  function folderHint(): string {
    if (folder.album) return t("albums.note");
    switch (folder.collection?.kind) {
      case "timeline":
        return t("timeline.note");
      case "day":
        return dayText("note");
      case "person":
        return t("people.note");
      default:
        return folder.path;
    }
  }

  function summary(): string {
    const text = countsText();
    return overview === "day" ? `${dayLabel(dayShown, i18n.locale)} · ${text}` : text;
  }

  function countsText(): string {
    const parts: string[] = [];
    const count = (key: string, n: number) => t(key, { count: n, n: formatNumber(n, i18n.locale) });
    if (folder.images > 0 || folder.videos === 0) parts.push(count("folder.images", folder.images));
    if (folder.videos > 0) parts.push(count("folder.videos", folder.videos));
    const text = parts.join(", ");
    if (folder.query.trim() === "" || folder.status !== "done") return text;
    const n = (v: number) => formatNumber(v, i18n.locale);
    return `${t("search.shown", { n: n(visible().length), total: n(folder.entries.length) })} · ${text}`;
  }

  /** Shows one photo large; the grid keeps it selected for the way back. */
  function openView(name: string) {
    leave();
    setSelection(only(name));
    viewing = true;
  }

  function closeView() {
    viewing = false;
    // Back to the grid with the keyboard where it was.
    queueMicrotask(() => document.querySelector<HTMLElement>(".grid")?.focus({ preventScroll: true }));
  }

  // --- Back (#97) ---------------------------------------------------------

  /** What the folder state holds, also while the people cover it. */
  function placeBelow(): Place {
    if (folder.status === "idle") return { kind: "start" };
    if (folder.album) return { kind: "album", id: folder.album.id, name: folder.album.name };
    if (onMap) return { kind: "map" };
    if (folder.collection) return { kind: "collection", collection: folder.collection };
    return { kind: "folder", path: folder.path };
  }

  function here(): Spot {
    if (showing) return { place: { kind: showing }, view: "grid" };
    return { place: placeBelow(), view: cleaning ? "cleanup" : viewing ? "photo" : "grid" };
  }

  describeWith(() => {
    // "Tidy Up" is not come back to: what it was opened from is remembered.
    if (cleaning) return null;
    const spot = here();
    const { kind } = spot.place;
    const name =
      kind === "people" || (kind === "map" && spot.view === "grid")
        ? t(`${kind}.title`)
        : kind === "start"
          ? ""
          : spot.view === "photo"
            ? baseName(folder.selected ?? "")
            : folder.name;
    return {
      ...spot,
      name,
      selected: folder.selected,
      chosen: folder.chosen,
      query: folder.query,
      top: photoGrid?.scrolledTo() ?? 0,
      map: mapPosition(),
      within: folder.within,
    };
  });

  const placeExists = (place: Place) => place.kind !== "album" || albums.list.some((a) => a.id === place.id);

  /** Where "Back" leads, if anywhere. */
  const back = $derived(backTarget(here(), placeExists));
  const backProps = $derived(back ? { onback: () => void goBack(), backTo: back.name } : {});
  /** Not over an open edit, which has Cancel and Done, nor behind a dialog. */
  const backBlocked = $derived(
    !!(editing || slideshow || exporting || printing || printJob || collaging || intaking || namingPeople || connecting),
  );

  // "Move to Trash" in the menu only when there is something to move. The
  // "…" button (#94) reads the same, so both agree.
  /** The people cover the folder below (#105): nothing in it can be meant. */
  const photosReady = $derived(folder.status === "done" && !showing);
  const menuState = $derived({
      trashEnabled: photosReady && folder.writable && folder.selected !== null,
      renameEnabled:
        photosReady && folder.writable && folder.selected !== null && (viewing || folder.chosen.size <= 1),
      infoShown: settings.showInfo,
      folderOpen: folder.status !== "idle" && !showing,
      folderSaved: folder.status !== "idle" && !showing && !isVirtual() && isSaved(folder.path),
      albumOpen: folder.album !== null,
      sortKey: folder.sort.key,
      sortDesc: folder.sort.desc,
      editEnabled: !showing && editTarget() !== null && editing === null,
      rotateEnabled: photosReady && folder.writable && (editing !== null || rotateTargets().length > 0),
      revertEnabled: !showing && editing === null && editTarget() !== null && editedEntry(editTarget()) !== null,
      copyEnabled: !showing && editing === null && copyTarget() !== null,
      exportEnabled: !showing && editing === null && exportTargets().length > 0,
      printEnabled: !showing && editing === null && exportTargets().length > 0,
      trimEnabled: editing === null && viewing && videoTrimmable,
      slideshowEnabled: editing === null && photosReady && visible().length > 0,
      cleanupEnabled: !showing && editing === null && cleaning === null && cleanupTargets().length > 1,
      backEnabled: !backBlocked && (back !== null || viewing || cleaning !== null),
      intakeHereEnabled: !showing && editing === null && !viewing && canIntakeHere(),
  });
  $effect(() => {
    const state = menuState;
    if (isTauri()) void invoke("set_photo_menu", { state });
  });

  /** ⌘[, the "Back" button, Esc in the single view: the screen this one was opened from. */
  async function goBack() {
    if (backBlocked || document.querySelector("dialog[open]")) return;
    const taken = takeBack(here(), placeExists);
    if (!taken) {
      if (cleaning) cleaning = null;
      else if (viewing) closeView();
      return;
    }
    const { screen, step } = taken;
    try {
      await restore(screen, step);
    } finally {
      arrived(step);
    }
  }

  /** Waits for the photos, which can arrive after the call that asked for them; false if that failed or another step came first. */
  async function allRead(step: number): Promise<boolean> {
    while (folder.status === "loading" && isCurrent(step)) await new Promise((done) => setTimeout(done, 16));
    return isCurrent(step) && folder.status === "done";
  }

  async function restore(screen: Screen, step: number) {
    const { place } = screen;
    const leafed = viewing && !showing && screen.view === "grid";
    cleaning = null;
    if (place.kind === "people") {
      viewing = false;
      showing = place.kind;
      return;
    }
    if (place.kind === "map") {
      startMapAt(screen.map);
      mapVisit++;
    }
    const still = folder.status === "done" && samePlace(placeBelow(), place);
    showing = null;
    if (!still) {
      viewing = false;
      if (place.kind === "start") closeFolder();
      else if (place.kind === "folder") await openFolder(place.path);
      else if (place.kind === "album") await openAlbum(albums.list.find((a) => a.id === place.id) ?? place);
      else if (place.kind === "map") await openMap();
      else await openCollection(place.collection);
      if (!(await allRead(step))) return;
    }
    if (place.kind === "map") setWithin(screen.within);
    if (folder.query !== screen.query) setQuery(screen.query);
    // Back from a photo to its own grid: the one shown last stays selected.
    if (!(still && leafed)) {
      const names = new Set(visible().map((e) => e.name));
      const selected = screen.selected !== null && names.has(screen.selected) ? screen.selected : null;
      const chosen = new Set([...screen.chosen].filter((n) => names.has(n)));
      setSelection({ selected: selected ?? [...chosen][0] ?? null, chosen, anchor: selected });
      if (screen.view === "photo" && selected !== null) {
        viewing = true;
        return;
      }
    }
    viewing = false;
    const stayed = photoGrid;
    returnGridTo(gridPlace, screen.top);
    await tick();
    if (!isCurrent(step)) return;
    if (stayed && stayed === photoGrid) stayed.scrollBackTo(screen.top);
    document.querySelector<HTMLElement>(".grid")?.focus({ preventScroll: true });
  }

  // Another folder: back to the grid. (An emptied folder closes the view
  // from inside, see SingleView.)
  $effect(() => {
    void folder.path;
    untrack(() => {
      viewing = false;
      editing = null;
    });
  });

  /** ⌘+ ⌘− ⌘0 ⌘9: the photo in the single view, the thumbnails in the grid. */
  function onZoom(step: string) {
    if (viewing) {
      singleView?.zoomStep(step);
      return;
    }
    if (folder.status === "idle" || !sizeKey) return;
    const factor = step === "in" ? 1.25 : step === "out" ? 0.8 : 0;
    const size = factor === 0 ? DEFAULT_SETTINGS[sizeKey] : clampCell(Math.round(settings[sizeKey] * factor));
    if (size === settings[sizeKey]) return;
    settings[sizeKey] = size;
    void setSetting(sizeKey, size);
  }

  /** The slider: resizes while dragging, stores the size when let go. */
  function onSizeInput(event: Event) {
    if (sizeKey) settings[sizeKey] = clampCell(Number((event.currentTarget as HTMLInputElement).value));
  }

  function onSizeChange() {
    if (sizeKey) void setSetting(sizeKey, settings[sizeKey]);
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

  /** A menu command for the photos on screen: does nothing while the people cover them (#105). */
  const onPhotos =
    <A extends unknown[]>(command: (...args: A) => void) =>
    (...args: A) => {
      if (!showing) command(...args);
    };

  onMount(() => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .title()
      .then((title) => (appTitle = title));
    const foldersLoaded = loadPhotoFolders();
    const stops = [
      listen(PHOTO_FOLDERS_EVENT, () => {
        void loadPhotoFolders();
        // A folder more or less in the timeline (#31, #47).
        if (overview === "timeline" || overview === "map") void refreshFolder();
      }),
      listen("menu://open-settings", openSettings),
      listen("menu://open-about", openAbout),
      listen("folder://pending", () => void takePending()),
      listen("recent://changed", () => void loadSidebar()),
      listen("saved://changed", () => void loadSidebar()),
      // A disk may have come or gone while another app was in front (#109).
      listen("tauri://focus", () => void loadSidebar()),
      listen("menu://save-folder", onPhotos(toggleSaved)),
      listen<string[]>("fs://changed", (event) => onFsChanged(event.payload)),
      listen<IndexUpdate>("index://updated", (event) => onIndexUpdated(event.payload)),
      listen<{ done: number; total: number }>("labels://progress", (event) => (recognising = event.payload.total > 0)),
      listen("menu://trash", onPhotos(() => void moveToTrash())),
      listen("menu://undo", onUndo),
      listen("menu://select-all", onSelectAll),
      listen("menu://copy", onCopy),
      listen<string>("menu://zoom", onPhotos((event) => onZoom(event.payload))),
      listen("menu://info", toggleInfo),
      listen<string>("menu://sort", onPhotos((event) => onSortMenu(event.payload))),
      listen("menu://find", onPhotos(onFind)),
      listen("menu://back", () => void goBack()),
      listen("menu://timeline", () => openOverview("timeline")),
      listen("menu://on-this-day", () => openOverview("day")),
      listen("menu://map", () => openOverview("map")),
      listen("menu://people", () => openOverview("people")),
      listen("index://albums", () => {
        void loadAlbums();
        if (folder.album) void refreshFolder();
      }),
      listen("menu://rename", onPhotos(startRename)),
      listen("menu://redo", onRedo),
      listen("menu://edit-photo", onPhotos(() => void startEdit())),
      listen<string>("menu://rotate", onPhotos((event) => void rotateAndTell(event.payload))),
      listen("menu://revert", onPhotos(() => void revertAndTell())),
      listen("menu://save-copy", onPhotos(() => void saveCopyAndTell())),
      listen("menu://export", onPhotos(() => startExport())),
      listen("menu://print", onPhotos(() => startPrint())),
      listen("menu://trim", () => singleView?.startTrim()),
      listen("menu://slideshow", onPhotos(startSlideshow)),
      listen("menu://cleanup", onPhotos(startCleanup)),
      listen("menu://intake", () => void startIntake()),
      listen("menu://intake-to", () => void startIntake({ chooseTarget: true })),
      listen("menu://intake-here", onPhotos(() => void intakeHere())),
      listen<IntakeDone>(INTAKE_DONE_EVENT, (event) => intakeDoneAuto(event.payload)),
      listen("menu://move", onPhotos(() => void chooseAndMove())),
      getCurrentWebview().onDragDropEvent((event) => {
        const drag = event.payload;
        if (dragState.native) {
          // Our own photos, dragged out and back in (#72): never "open".
          if (drag.type === "over") nativeOver(drag.position);
          else if (drag.type === "drop") nativeDrop(drag.position);
          else if (drag.type === "leave") unmark();
        } else if (drag.type === "enter" || drag.type === "over") {
          dragState.external = true;
          // Over the tray or an album the files go in there (#75), not open.
          dropping = externalOver(drag.position) === null;
        } else if (drag.type === "leave") {
          dropping = dragState.external = false;
          unmark();
        } else {
          const target = externalOver(drag.position);
          unmark();
          dropping = dragState.external = false;
          if (target) void dropFromOutside(drag.paths, target);
          else void onDrop(drag.paths);
        }
      }),
      listen(UPDATE_FOUND, () => void updater.check(true)),
      listenNativeDrag(),
      listen(UPDATE_INSTALL, () => void installFromSettings()),
    ];
    void loadSidebar();
    void loadTray();
    void loadAlbums();
    // Nothing handed over: the timeline of the photo folders (#56).
    void takePending().then(async (opened) => {
      if (opened) return;
      await foldersLoaded;
      if (folder.status === "idle") openOverview("timeline");
    });
    // Once, quietly, and never in development builds.
    void loadSettings().then(() => {
      if (settings.checkForUpdates && !import.meta.env.DEV) void updater.check(true);
    });
    return () => stops.forEach((stop) => void stop.then((f) => f()));
  });

  // Switched on or off in the settings, maybe with an update under way.
  const automaticUpdates = $derived(settings.checkForUpdates && settings.installUpdates);
  $effect(() => {
    void automaticUpdates;
    if (settingsMeta.loaded) untrack(() => void updater.automaticChanged());
  });

  // Tell the updater about work a restart would lose:
  // updater.busy = () => (running ? "running" : unsaved ? "unsaved" : null);
  // updater.beforeRestart = async () => { await save(); };
</script>

<!-- The photos of the open folder or collection: the usual grid, the one
     beside the map, the strip below it. -->
{#snippet grid(entries: Entry[], strip = false, onpoint?: (name: string | null) => void)}
  <PhotoGrid
    bind:this={photoGrid}
    path={folder.path}
    place={gridPlace}
    {entries}
    selection={selection()}
    cell={strip || !sizeKey ? STRIP_CELL : settings[sizeKey]}
    padding={onMap ? 4 : undefined}
    {strip}
    {onpoint}
    label={t("folder.listLabel", { name: folder.name })}
    onselect={setSelection}
    onopen={openView}
    pending={folder.pending}
    writable={folder.writable}
    onrate={(stars, names) => void rateAndTell(stars, names)}
    onmenu={onGridMenu}
    headings={folder.deep}
    rootLabel={folder.name}
    groupOf={byMonth ? monthKey : byYear ? dayYear : undefined}
    groupLabel={byYear ? yearHeading : monthHeading}
    scrubber={byMonth}
    {renaming}
    onrenamed={(name, stem) => void onRenamed(name, stem)}
    ondropfolder={(names, target) => void moveAndTell(names, target)}
    oncopyfolder={(names, target) => void copyPathsAndTell(names.map(pathOf), target)}
    ontray={(names) => void trayAndTell(names)}
    ondropalbum={(names, id) => {
      const album = albums.list.find((a) => a.id === id);
      if (album) void albumAndTell(names.map(pathOf), album);
    }}
  />
{/snippet}

{#snippet dayRange()}
  <div class="segmented" role="radiogroup" aria-label={t("onThisDay.range")}>
    {#each DAY_RANGES as value (value)}
      <label title={t(`onThisDay.ranges.${value}`)}>
        <input
          type="radio"
          name="day-range"
          aria-label={t(`onThisDay.ranges.${value}`)}
          {value}
          checked={settings.dayRange === value}
          onchange={() => setDayRange(value)}
        /><span class="word">{t(`onThisDay.ranges.${value}`)}</span>
        <span class="short" aria-hidden="true">{value === "exact" ? "0" : `± ${DAYS_AROUND}`}</span>
      </label>
    {/each}
  </div>
{/snippet}

{#snippet toolset()}
  <div class={["toolset", { tight: onMap || overview === "day", "on-day": overview === "day" }]}>
    <input
      class="search"
      type="search"
      bind:this={searchField}
      value={folder.query}
      placeholder={t("search.placeholder")}
      aria-label={t("search.label")}
      title={t("search.label")}
      spellcheck="false"
      autocomplete="off"
      oninput={(event) => setQuery(event.currentTarget.value)}
      onkeydown={onSearchKey}
    />
    <span class="labelled">
      <span class="label" aria-hidden="true">{t("grid.sort")}</span>
      <button
        class="button sort"
        type="button"
        aria-haspopup="menu"
        aria-label={`${t("grid.sort")}: ${sortLabel(sortChoice)}`}
        title={`${t("grid.sort")}: ${sortLabel(sortChoice)}`}
        onclick={onSortButton}
      >
        {t(`grid.sortShort.${folder.sort.key}`)}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 6.5 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
    </span>
    {#if sizeKey}
      <span class="labelled zoom">
        <span class="label" aria-hidden="true">{t("grid.sizeShort")}</span>
        <input
          class="size"
          type="range"
          min={CELL_MIN}
          max={CELL_MAX}
          step="1"
          value={settings[sizeKey]}
          aria-label={t("grid.size")}
          title={t("grid.size")}
          oninput={onSizeInput}
          onchange={onSizeChange}
        />
      </span>
    {/if}
    {#if sharing}
      <button
        class="button share"
        type="button"
        aria-haspopup="menu"
        aria-label={t("handover.share")}
        title={t("handover.share")}
        disabled={folder.status !== "done" || folder.selected === null}
        onclick={onShareButton}
      >
        <ShareIcon />
      </button>
    {/if}
    <button
      class="button more"
      type="button"
      aria-haspopup="menu"
      aria-label={t("grid.more")}
      title={t("grid.more")}
      disabled={folder.status === "loading"}
      onclick={onMoreMenu}
    >…</button>
  </div>
{/snippet}

{#snippet nohits()}
  <p class="text-secondary">{t("search.none", { query: folder.query.trim() })}</p>
  <p class="text-secondary" hidden={!(recognising && settings.labels)}>{t("search.recognising")}</p>
  <div class="actions">
    <button class="button" type="button" onclick={() => setQuery("")}>{t("search.clear")}</button>
  </div>
{/snippet}

{#snippet info()}
  {#if settings.showInfo}
    <PhotoInfo
      path={folder.selected ? pathOf(folder.selected) : ""}
      entry={folder.entries.find((e) => e.name === folder.selected) ?? null}
      {tagging}
      {captioning}
      note={folder.chosen.size > 1 ? chosenText() : undefined}
      onshowplace={showPlace}
      onshowperson={openPerson}
    />
  {/if}
{/snippet}

<div class="layout">
  <nav class="sidebar" aria-label={t("sidebar.label")} data-drag-scroll="">
    <div class="titlebar" data-tauri-drag-region></div>
    <section class="sidebar-section" aria-labelledby="overview-title">
      <h2 id="overview-title">{t("overview.title")}</h2>
      <OverviewList current={overview} onopen={openOverview} />
      {#if !hasPhotoFolders()}
        <p class="sidebar-hint text-secondary">{t("overview.noFolders")}</p>
      {/if}
    </section>
    {#if tree.saved.length > 0}
      <section class="sidebar-section" aria-labelledby="saved-title">
        <h2 id="saved-title">{t("sidebar.saved")}</h2>
        <FolderTree roots={tree.saved} label={t("sidebar.saved")} kind="saved" oncurrent={showCurrent} />
      </section>
    {/if}
    <section class="sidebar-section" aria-labelledby="albums-title">
      <div class="section-head">
        <h2 id="albums-title">{t("albums.title")}</h2>
        <button type="button" class="add" aria-label={t("albums.new")} title={t("albums.new")} onclick={() => newAlbum()}>
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 2v8M2 6h8" /></svg>
        </button>
      </div>
      <AlbumList
        current={folder.album?.id ?? null}
        onopen={openAlbumView}
        oncreate={(name) => void onCreateAlbum(name)}
        onrename={(album, name) => void onRenameAlbum(album, name)}
        onmenu={onAlbumMenu}
        creating={creatingAlbum}
        oncancel={() => {
          creatingAlbum = false;
          renamingAlbum = null;
          forNewAlbum = [];
        }}
        renaming={renamingAlbum}
      />
    </section>
    {#if tree.recentShown.length > 0}
      <section class="sidebar-section" aria-labelledby="recent-side-title">
        <h2 id="recent-side-title">{t("recent.title")}</h2>
        <FolderTree roots={tree.recentShown} label={t("recent.title")} kind="recent" oncurrent={showCurrent} />
      </section>
    {/if}
    <div class="sidebar-end">
      <UpdateNotice />
    </div>
  </nav>

  <main class="content">
    {#if dropNotice}
      <p class="drop-notice" role="status">{dropNotice}</p>
    {/if}

    {#if showing === "people"}
      <PeopleView onopen={openPerson} onname={nameFaces} {...backProps} />
    {:else if folder.status === "idle"}
      <ViewHead {...backProps} />
      <div class="start">
        <h1>{t("home.title")}</h1>
        <p class="text-secondary">{t("home.empty")}</p>
        <div class="actions">
          <button class="button button--primary" type="button" onclick={chooseFolder}>{t("home.openFolder")}</button>
          <button class="button" type="button" onclick={openSettings}>{t("home.openSettings")}</button>
        </div>
      </div>
    {:else if folder.status === "failed" && folder.reason}
      <ViewHead title={folder.name} hint={folder.path} {...backProps} />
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
    {:else if cleaning && folder.status === "done"}
      <CleanupView
        title={folder.name}
        entries={cleaning}
        {pathOf}
        writable={folder.writable}
        ondone={() => void goBack()}
        ontrash={cleanupTrash}
      />
    {:else if editing && folder.entries.some((e) => e.name === editing?.name)}
      <EditView
        bind:this={editView}
        path={pathOf(editing.name)}
        entry={folder.entries.find((e) => e.name === editing?.name) as Entry}
        before={editing.before}
        ondone={(recipe) => void finishEdit(recipe)}
        oncancel={cancelEdit}
      />
    {:else if viewing && folder.selected !== null}
      <SingleView
        bind:this={singleView}
        path={folder.path}
        entries={visible()}
        name={folder.selected}
        showInfo={settings.showInfo}
        writable={folder.writable}
        onrate={(stars) => void rateAndTell(stars)}
        onshow={(name) => setSelection(only(name))}
        onclose={() => void goBack()}
        backTo={back?.name}
        onempty={closeView}
        onmenu={onViewMenu}
        {tagging}
        {captioning}
        oncaption={focusCaption}
        ontray={() => void trayAndTell()}
        ondrag={() => (folder.selected ? dragPaths([pathOf(folder.selected)], folder.writable) : null)}
        onedit={() => void startEdit()}
        onshare={sharing ? onShareButton : undefined}
        onshowplace={showPlace}
        onshowperson={openPerson}
        ontrim={trimAndTell}
        ontrimmable={(ok) => (videoTrimmable = ok)}
      />
    {:else if onMap}
      {#key mapVisit}
        <MapView
          photos={grid}
          {toolset}
          {nohits}
          {info}
          chosen={folder.chosen.size > 1 ? chosenText() : undefined}
          onmoved={() => photoGrid?.scrollBackTo(0)}
          {...backProps}
        />
      {/key}
    {:else}
      <ViewHead
        title={folder.name}
        hint={folderHint()}
        subtitle={folder.status === "loading"
          ? t("folder.loading", { name: folder.name })
          : folder.chosen.size > 1
            ? chosenText()
            : summary()}
        {...backProps}
      >
        {#snippet tools()}
          {#if overview === "day"}
            <DayPicker value={dayShown} today={monthDayOf(today)} onpick={chooseDay} />
            {@render dayRange()}
          {/if}
          {@render toolset()}
        {/snippet}
      </ViewHead>
      {#if !folder.writable}
        <p class="note">{t("folder.readOnly")}</p>
      {/if}

      {#if folder.status === "done" && folder.entries.length === 0 && overview === "timeline"}
        <NoPhotoFolders message={hasPhotoFolders() ? t("timeline.empty") : t("timeline.noFolders")} />
      {:else if folder.status === "done" && folder.entries.length === 0 && overview === "day"}
        <NoPhotoFolders message={hasPhotoFolders() ? dayText("empty") : t("timeline.noFolders")} />
      {:else if folder.status === "done" && folder.entries.length === 0}
        <div class="start">
          <p class="text-secondary">
            {folder.album
              ? t("albums.empty")
              : folder.folders > 0
                ? t("folder.emptyWithFolders", { count: folder.folders, n: formatNumber(folder.folders, i18n.locale) })
                : t("folder.empty")}
          </p>
          <div class="actions">
            <button class="button" type="button" onclick={chooseFolder}>{t("folder.openOther")}</button>
          </div>
        </div>
      {:else if folder.status === "done" && visible().length === 0}
        <div class="start">
          {@render nohits()}
        </div>
      {:else}
        <div class="grid-body">
          {@render grid(visible())}
          {@render info()}
        </div>
      {/if}
    {/if}
    {#if tray.items.length > 0 || dragging()}
      <Tray
        onshow={showFromTray}
        ondrag={(paths) => dragPaths(paths, true)}
        actions={[
          {
            label: t("slideshow.trayAction"),
            run: trayShow,
          },
          {
            label: t("export.trayAction"),
            run: () => startExport(tray.items.filter((i) => i.exists && !i.video).map((i) => i.path)),
          },
          {
            label: t("print.trayAction"),
            run: () =>
              startPrint(tray.items.filter((i) => i.exists && !i.video).map((i) => ({ path: i.path, modified: i.modified, edit: i.edit ?? null }))),
          },
          {
            label: t("collage.trayAction"),
            run: () =>
              startCollage(
                tray.items
                  .filter((i) => i.exists && !i.video)
                  .map((i) => ({ path: i.path, src: thumbOf(i.path, i.modified, i.edit) })),
              ),
          },
          {
            label: t("albums.trayAction"),
            run: (event) =>
              void popup(
                [albumMenu(() => tray.items.filter((i) => i.exists).map((i) => i.path))],
                anchorOf(event, event.currentTarget as Element),
              ),
          },
        ]}
      />
    {/if}
    {#if exporting}
      <ExportDialog
        count={exporting.length}
        initial={settings.exportChoice}
        onexport={(choice) => void runExport(choice)}
        oncancel={() => (exporting = null)}
      />
    {/if}
    {#if printing}
      <PrintDialog
        photos={printing}
        initial={{ layout: settings.printLayout, margins: settings.printMargins }}
        thumb={printThumb}
        onprint={runPrint}
        oncancel={() => (printing = null)}
      />
    {/if}
    {#if printJob}
      <PrintPages
        photos={printJob.photos}
        layout={printJob.choice.layout}
        orientation={printJob.choice.orientation}
        margins={printJob.choice.margins}
        src={printImage(printSize(printJob.choice.layout))}
        ondone={printDone}
      />
    {/if}
    {#if namingPeople}
      <NamePeopleDialog paths={namingPeople} onsave={savePeopleNames} onclose={() => (namingPeople = null)} />
    {/if}
    {#if connecting}
      <NextcloudDialog
        path={connecting.path}
        guess={connecting.guess}
        onconnected={() => {
          const path = connecting?.path;
          connecting = null;
          if (path) void linkAndTell(path);
        }}
        oncancel={() => (connecting = null)}
      />
    {/if}
    {#if intaking}
      <IntakeDialog
        source={intaking.source}
        to={intaking.to}
        preview={intaking.preview}
        onopen={(path) => {
          intaking = null;
          openRecent(path);
        }}
        onreveal={(path) => void onPaths("reveal_paths", [path])}
        onclose={() => (intaking = null)}
      />
    {/if}
    {#if collaging}
      <CollageDialog photos={collaging} onsaved={collageSaved} onerror={collageFailed} oncancel={() => (collaging = null)} />
    {/if}
  </main>

  {#if notice}
    <div class="toast" role="status">
      <p>{notice.text}</p>
      <div class="toast__actions">
        {#each notice.actions as action (action.label)}
          <button class="button" type="button" onclick={action.run}>{action.label}</button>
        {/each}
        {#if notice.stay}
          <button class="button" type="button" onclick={() => (notice = null)}>{t("notice.close")}</button>
        {/if}
      </div>
    </div>
  {/if}

  {#if slideshow}
    <Slideshow
      slides={slideshow.slides}
      start={slideshow.start}
      interval={settings.slideInterval}
      oninterval={(seconds) => void setSetting("slideInterval", seconds)}
      captions={settings.slideCaptions}
      oncaptions={(on) => void setSetting("slideCaptions", on)}
      onclose={() => (slideshow = null)}
    />
  {/if}

  <DragGhost />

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

  .toast__actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: var(--space-2);
  }

  /* Below the head, over what is there. */
  .drop-notice {
    position: absolute;
    z-index: 2;
    top: calc(var(--head-height) + var(--space-3));
    left: var(--space-6);
    right: var(--space-6);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    color: var(--status-info);
  }

  .sidebar-section {
    display: grid;
    gap: var(--space-1);
  }

  .sidebar-hint {
    margin: 0;
    padding: 0 var(--space-2);
    font-size: var(--font-size-sm);
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .section-head .add {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-right: var(--space-1);
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
  }

  .section-head .add:hover {
    background: var(--surface-sunken);
    color: var(--text);
  }

  .section-head .add:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .section-head .add svg {
    width: 12px;
    height: 12px;
    stroke: currentColor;
    stroke-width: 1.5;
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
    position: relative;
    min-width: 0;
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

  /* The grid and, with ⌘I, the details of the current photo beside it. */
  .grid-body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .note {
    margin: var(--space-3) var(--space-6) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-sunken);
    color: var(--status-info);
  }

  .search {
    width: 180px;
    min-height: var(--control-height);
    padding: 0 var(--space-3);
    font: inherit;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
  }

  .search:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .size {
    width: 110px;
    flex: none;
  }

  .labelled {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  .label {
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .sort {
    gap: var(--space-1);
    padding-right: var(--space-2);
  }

  .sort svg {
    width: 12px;
    height: 12px;
  }

  /* A narrow window (#99): the search field gets shorter, then the slider
     (⌘+ and ⌘− stay) and the label go, so the title keeps its room. */
  @container view-head (max-width: 860px) {
    .search {
      width: 140px;
    }
  }

  @container view-head (max-width: 620px) {
    .zoom,
    .label {
      display: none;
    }

    .search {
      width: 104px;
    }
  }

  .segmented .short {
    display: none;
  }

  /* As on the map: little room beside the other tools. */
  @container view-head (max-width: 960px) {
    .segmented .word {
      display: none;
    }

    .segmented .short {
      display: inline;
    }

    .segmented label {
      padding: 0 var(--space-2);
    }
  }

  .toolset {
    display: contents;
  }

  /* The switch on the map and in "On This Day" (#111) needs room, too. */
  @container view-head (max-width: 860px) {
    .tight .search {
      width: 104px;
    }

    .tight .size {
      width: 80px;
    }

    /* The calendar (#112) stands here as well. */
    .on-day .label {
      display: none;
    }
  }

  @container view-head (max-width: 620px) {
    .tight .search {
      width: 84px;
    }

    .on-day .search {
      width: 72px;
    }

    /* The menu sorts, too. */
    .on-day .labelled {
      display: none;
    }
  }

  /* The "…" button (#94): square, as high as the controls beside it. */
  .share {
    flex: none;
    padding-inline: var(--space-2);
  }

  /* The right-click menu shares, too. */
  @container view-head (max-width: 620px) {
    .share {
      display: none;
    }
  }

  .more {
    flex: none;
    min-width: var(--control-height);
    padding-inline: var(--space-2);
  }
</style>
