// The tray (#18): photos collected from any folder. Only their paths are
// kept, in state.json (src-tauri/src/tray.rs); the photos stay where they are.

import { invoke, isTauri } from "@tauri-apps/api/core";

export interface TrayItem {
  path: string;
  exists: boolean;
  video: boolean;
  modified: number | null;
  /** The edit tag for the thumbnail URL (#20), null if unedited. */
  edit?: string | null;
}

export const tray = $state({
  items: [] as TrayItem[],
  /** The bar is folded down to its title. */
  folded: false,
});

/** `list` with `paths` added at the end, each once. */
export function withPaths(list: readonly string[], paths: readonly string[]): string[] {
  const seen = new Set(list);
  const next = [...list];
  for (const path of paths) {
    if (!seen.has(path)) {
      seen.add(path);
      next.push(path);
    }
  }
  return next;
}

export async function loadTray(): Promise<void> {
  if (!isTauri()) return;
  tray.items = await invoke<TrayItem[]>("tray_items");
}

async function store(paths: string[]) {
  // Shown at once; Rust then says which still exist.
  const known = new Map(tray.items.map((i) => [i.path, i]));
  tray.items = paths.map((path) => known.get(path) ?? { path, exists: true, video: false, modified: null });
  if (isTauri()) tray.items = await invoke<TrayItem[]>("set_tray", { paths });
}

/** Adds photos; returns how many were new. */
export async function addToTray(paths: string[]): Promise<number> {
  const before = tray.items.map((i) => i.path);
  const next = withPaths(before, paths);
  if (next.length === before.length) return 0;
  tray.folded = false;
  await store(next);
  return next.length - before.length;
}

export async function removeFromTray(path: string): Promise<void> {
  await store(tray.items.map((i) => i.path).filter((p) => p !== path));
}

export async function clearTray(): Promise<void> {
  await store([]);
}

/** After a rename or move in Lichtkasten: the tray follows the photo. */
export async function trayMoved(from: string, to: string): Promise<void> {
  if (!tray.items.some((i) => i.path === from)) return;
  await store(tray.items.map((i) => (i.path === from ? to : i.path)));
}
