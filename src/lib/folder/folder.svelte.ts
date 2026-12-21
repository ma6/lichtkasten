// The folder shown in the main window. Rust reads it (folder.rs) and sends
// the photos in batches over a Channel; nothing is copied or imported.

import { Channel, invoke, isTauri } from "@tauri-apps/api/core";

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
  /** A photo to point at, when a single photo was opened from outside. */
  selected: null as string | null,
});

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

/** The list without `name`, and the photo to select next: the one after it, else the one before. */
export function removeEntry(entries: Entry[], name: string): { entries: Entry[]; next: string | null } {
  const index = entries.findIndex((e) => e.name === name);
  if (index < 0) return { entries, next: null };
  const rest = entries.slice(0, index).concat(entries.slice(index + 1));
  return { entries: rest, next: rest[Math.min(index, rest.length - 1)]?.name ?? null };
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

export type TrashResult = { ok: true; name: string } | { ok: false; error: TrashError };

/** Moves the selected photo to the Trash (#36); then the next one is selected. */
export async function trashSelected(): Promise<TrashResult | null> {
  const name = folder.selected;
  const path = folder.path;
  if (name === null || folder.status !== "done") return null;
  try {
    await invoke("trash_photo", { folder: path, name });
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  if (folder.path === path) {
    const gone = folder.entries.find((e) => e.name === name);
    const { entries, next } = removeEntry(folder.entries, name);
    folder.entries = entries;
    if (gone) count(gone.kind, -1);
    if (folder.selected === name) folder.selected = next;
  }
  return { ok: true, name };
}

/** Takes the newest move to the Trash back; selects the photo if its folder is open. */
export async function undoTrash(): Promise<TrashResult> {
  let restored: { folder: string; entry: Entry };
  try {
    restored = await invoke("undo_trash");
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  if (restored.folder === folder.path && folder.status === "done") {
    const known = folder.entries.some((e) => e.name === restored.entry.name);
    folder.entries = insertEntry(folder.entries, restored.entry);
    if (!known) count(restored.entry.kind, 1);
    folder.selected = restored.entry.name;
  }
  return { ok: true, name: restored.entry.name };
}
