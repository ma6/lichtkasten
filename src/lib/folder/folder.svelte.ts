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
