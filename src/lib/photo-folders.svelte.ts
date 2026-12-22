// Photo folders (#47): where your photos are; see src-tauri/src/photo_folders.rs.
// The timeline, the map and the people show everything in them and below.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { t } from "$lib/i18n/index.svelte";

export const PHOTO_FOLDERS_EVENT = "photo-folders://changed";

export interface PhotoFolder {
  path: string;
  label: string;
  available: boolean;
}

/** The list as last loaded; `null` until then. */
export const photoFolders = $state<{ list: PhotoFolder[] | null }>({ list: null });

export async function loadPhotoFolders(): Promise<void> {
  if (isTauri()) photoFolders.list = await invoke<PhotoFolder[]>("photo_folders");
}

/** Whether any photo folder is set, or not known yet. */
export function hasPhotoFolders(): boolean {
  return photoFolders.list === null || photoFolders.list.length > 0;
}

/** Asks for a folder and adds it. With `path`, adds that one. */
export async function addPhotoFolder(path?: string): Promise<void> {
  if (!isTauri()) return;
  const chosen = path ?? (await invoke<string | null>("choose_target_folder", { title: t("photoFolders.choose") }));
  if (chosen) await invoke("add_photo_folder", { path: chosen });
}

/** Whether `path` is one of the photo folders or lies inside one. */
export function inPhotoFolders(path: string): boolean {
  return (photoFolders.list ?? []).some((f) => path === f.path || path.startsWith(f.path.replace(/\/$/, "") + "/"));
}

/** Opens the settings at the photo folders. */
export function showPhotoFolders(): void {
  if (isTauri()) void invoke("open_settings", { title: t("settings.title"), section: "photos" });
}
