// The folder shown in the main window. Rust reads it (folder.rs) and sends
// the photos in batches over a Channel; nothing is copied or imported.

import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { EMPTY, afterRemoval, chosenInOrder, type Selection } from "$lib/grid/selection";

export type Kind = "image" | "raw" | "video";

export interface Entry {
  name: string;
  kind: Kind;
  size: number;
  /** Milliseconds since 1970, or null. */
  modified: number | null;
  hasSidecar: boolean;
}

export type FailReason = "notFound" | "notAFolder" | "deniedByMacos" | "noPermission" | "other";

export type ScanEvent =
  | { event: "started"; data: { path: string; name: string; writable: boolean } }
  | { event: "batch"; data: { entries: Entry[] } }
  | { event: "finished"; data: { images: number; videos: number; folders: number } }
  | { event: "failed"; data: { reason: FailReason } };

/** How long a scan may take before the grid shows a first, partial list. */
const INTERIM_AFTER_MS = 300;

export type Status = "idle" | "loading" | "done" | "failed";

export interface RecentFolder {
  path: string;
  label: string;
  available: boolean;
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Names as Finder sorts them: "IMG_2" before "IMG_10", case ignored. */
export function compareNames(a: string, b: string): number {
  return collator.compare(a, b);
}

/** Sorts in place by name, see compareNames. */
export function sortByName<T extends { name: string }>(items: T[]): T[] {
  return items.sort((a, b) => compareNames(a.name, b.name));
}

/** The last part of a path, for the title while the folder loads. */
export function folderName(path: string): string {
  const parts = path.split("/").filter(Boolean);
  return parts.at(-1) ?? path;
}

export const folder = $state({
  status: "idle" as Status,
  path: "",
  name: "",
  writable: true,
  entries: [] as Entry[],
  images: 0,
  videos: 0,
  folders: 0,
  reason: null as FailReason | null,
  /** The current photo (keyboard focus, single view), see grid/selection.ts. */
  selected: null as string | null,
  /** All selected photos (#37); contains `selected`. Replaced, never mutated. */
  chosen: new Set<string>() as ReadonlySet<string>,
  /** Where a ⇧ range starts. */
  anchor: null as string | null,
});

export function selection(): Selection {
  return { selected: folder.selected, chosen: folder.chosen, anchor: folder.anchor };
}

export function setSelection(next: Selection): void {
  folder.selected = next.selected;
  folder.chosen = next.chosen;
  folder.anchor = next.anchor;
}

/** Counts calls, so events of a scan that was overtaken are dropped. */
let generation = 0;

export function openFolder(path: string): Promise<void> {
  const mine = ++generation;
  Object.assign(folder, {
    status: "loading",
    path,
    name: folderName(path),
    writable: true,
    entries: [],
    images: 0,
    videos: 0,
    folders: 0,
    reason: null,
    selected: null,
    chosen: new Set<string>(),
    anchor: null,
  });
  if (!isTauri()) return Promise.resolve();

  // Batches are collected outside the state and sorted once at the end, so
  // 100 batches do not cause 100 re-sorts of a growing list.
  let collected: Entry[] = [];
  const started = Date.now();
  const channel = new Channel<ScanEvent>();
  channel.onmessage = (message) => {
    if (mine !== generation) return;
    switch (message.event) {
      case "started":
        folder.path = message.data.path;
        folder.name = message.data.name;
        folder.writable = message.data.writable;
        break;
      case "batch":
        collected = collected.concat(message.data.entries);
        // A slow folder (network, old disk) shows what it has so far. A fast
        // one waits for the end: the order would change under the grid and
        // the first thumbnails would be made for the wrong photos.
        if (folder.entries.length === 0 && Date.now() - started > INTERIM_AFTER_MS)
          folder.entries = sortByName([...collected]);
        break;
      case "finished":
        folder.entries = sortByName(collected);
        folder.images = message.data.images;
        folder.videos = message.data.videos;
        folder.folders = message.data.folders;
        folder.status = "done";
        break;
      case "failed":
        folder.reason = message.data.reason;
        folder.status = "failed";
        break;
    }
  };
  return invoke("scan_folder", { path, onEvent: channel });
}

/**
 * The fresh list from a re-read, keeping the old objects of unchanged
 * photos, so the grid redraws only what changed. `same` when nothing did.
 */
export function mergeEntries(old: readonly Entry[], fresh: readonly Entry[]): { entries: Entry[]; same: boolean } {
  const byName = new Map(old.map((e) => [e.name, e]));
  let same = old.length === fresh.length;
  const entries = fresh.map((entry, i) => {
    const before = byName.get(entry.name);
    // Every field counts: size, mtime, sidecar and (#12) stars.
    const unchanged = before !== undefined && JSON.stringify(before) === JSON.stringify(entry);
    if (!unchanged || old[i] !== before) same = false;
    return unchanged ? before : entry;
  });
  return { entries, same };
}

let refreshing = false;
let refreshAgain = false;

/**
 * Reads the open folder again, quietly, after the Finder or another app
 * changed it (#11): new photos appear, removed ones go, changed ones get a
 * new thumbnail (their mtime is in its URL). The selection stays where it
 * can. At most one re-read runs; calls meanwhile make one more afterwards.
 */
export async function refreshFolder(): Promise<void> {
  if (folder.status !== "done" || !isTauri()) return;
  if (refreshing) {
    refreshAgain = true;
    return;
  }
  refreshing = true;
  try {
    do {
      refreshAgain = false;
      await rescan();
    } while (refreshAgain);
  } finally {
    refreshing = false;
  }
}

function rescan(): Promise<void> {
  const mine = generation;
  const path = folder.path;
  let collected: Entry[] = [];
  return new Promise((resolve) => {
    const channel = new Channel<ScanEvent>();
    channel.onmessage = (message) => {
      // Another folder opened meanwhile: this result is stale.
      if (mine !== generation || folder.path !== path) {
        if (message.event === "finished" || message.event === "failed") resolve();
        return;
      }
      if (message.event === "started") folder.writable = message.data.writable;
      else if (message.event === "batch") collected = collected.concat(message.data.entries);
      else if (message.event === "finished") {
        const before = folder.entries.map((e) => e.name);
        const merged = mergeEntries(folder.entries, sortByName(collected));
        if (!merged.same) {
          folder.entries = merged.entries;
          const after = merged.entries.map((e) => e.name);
          setSelection(folder.selected === null ? EMPTY : afterRemoval(selection(), before, after));
        }
        folder.images = message.data.images;
        folder.videos = message.data.videos;
        folder.folders = message.data.folders;
        resolve();
      } else if (message.event === "failed") {
        // The folder itself is gone or unreadable now: say so, as on opening.
        folder.reason = message.data.reason;
        folder.status = "failed";
        resolve();
      }
    };
    invoke("scan_folder", { path, onEvent: channel }).catch(() => resolve());
  });
}

/** Back to the start screen. */
export function closeFolder(): void {
  generation++;
  Object.assign(folder, { status: "idle", path: "", name: "", entries: [], reason: null });
}

/** Why a move to the Trash or its undo failed (src-tauri/src/trash.rs). */
export type TrashError =
  | "notFound"
  | "readOnly"
  | "noTrash"
  | "nothingToUndo"
  | "occupied"
  | "goneFromTrash"
  | "other";

const TRASH_ERRORS: readonly TrashError[] = [
  "notFound",
  "readOnly",
  "noTrash",
  "nothingToUndo",
  "occupied",
  "goneFromTrash",
  "other",
];

function trashError(error: unknown): TrashError {
  return TRASH_ERRORS.includes(error as TrashError) ? (error as TrashError) : "other";
}

/** The list with `entry` in its place by name (replacing one of the same name). */
export function insertEntry(entries: Entry[], entry: Entry): Entry[] {
  const rest = entries.filter((e) => e.name !== entry.name);
  const index = rest.findIndex((e) => compareNames(e.name, entry.name) > 0);
  return index < 0 ? [...rest, entry] : [...rest.slice(0, index), entry, ...rest.slice(index)];
}

function count(kind: Kind, delta: number) {
  if (kind === "video") folder.videos += delta;
  else folder.images += delta;
}

export type TrashResult = { ok: true; names: string[] } | { ok: false; error: TrashError };

/** Moves the selected photos to the Trash (#36, #37); then the next one is selected. */
export async function trashSelected(): Promise<TrashResult | null> {
  const path = folder.path;
  const before = folder.entries.map((e) => e.name);
  const names = chosenInOrder(selection(), before);
  if (names.length === 0 && folder.selected !== null) names.push(folder.selected);
  if (names.length === 0 || folder.status !== "done") return null;
  let moved: string[];
  try {
    moved = await invoke("trash_photos", { folder: path, names });
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  if (folder.path === path) {
    const gone = new Set(moved);
    for (const entry of folder.entries) if (gone.has(entry.name)) count(entry.kind, -1);
    folder.entries = folder.entries.filter((e) => !gone.has(e.name));
    setSelection(afterRemoval(selection(), before, folder.entries.map((e) => e.name)));
  }
  return { ok: true, names: moved };
}

/** Takes the newest move to the Trash back; selects the photos if their folder is open. */
export async function undoTrash(): Promise<TrashResult> {
  let restored: { folder: string; entries: Entry[] };
  try {
    restored = await invoke("undo_trash");
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  const names = restored.entries.map((e) => e.name);
  if (restored.folder === folder.path && folder.status === "done" && names.length > 0) {
    let entries = folder.entries;
    for (const entry of restored.entries) {
      if (!entries.some((e) => e.name === entry.name)) count(entry.kind, 1);
      entries = insertEntry(entries, entry);
    }
    folder.entries = entries;
    setSelection({ selected: names[0], chosen: new Set(names), anchor: names[0] });
  }
  return { ok: true, names };
}
