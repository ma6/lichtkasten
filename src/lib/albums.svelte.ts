// Albums (#19): which album a photo is in lives in its sidecar; the list is
// built from the index of the folders Lichtkasten knows (src-tauri/src/albums.rs).

import { invoke, isTauri } from "@tauri-apps/api/core";

export interface Album {
  id: string;
  name: string;
}

export interface AlbumInfo extends Album {
  count: number;
}

export const albums = $state({ list: [] as AlbumInfo[] });

export async function loadAlbums(): Promise<void> {
  if (!isTauri()) return;
  albums.list = await invoke<AlbumInfo[]>("albums");
}

export async function createAlbum(name: string): Promise<Album | null> {
  const trimmed = name.trim();
  if (trimmed === "" || !isTauri()) return null;
  const album = await invoke<Album>("create_album", { name: trimmed });
  await loadAlbums();
  return album;
}

type Result = { name: string; error: string | null }[];

/** Puts photos (full paths) into `album`; returns how many failed. */
export async function addToAlbum(paths: string[], album: Album): Promise<number> {
  if (!isTauri() || paths.length === 0) return 0;
  const results = await invoke<Result>("change_album", { paths, change: { kind: "addAlbum", album } });
  await loadAlbums();
  return results.filter((r) => r.error !== null).length;
}

/** Takes photos (full paths) out of the album; returns how many failed. */
export async function removeFromAlbum(paths: string[], id: string): Promise<number> {
  if (!isTauri() || paths.length === 0) return 0;
  const results = await invoke<Result>("change_album", { paths, change: { kind: "removeAlbum", id } });
  await loadAlbums();
  return results.filter((r) => r.error !== null).length;
}

export async function renameAlbum(id: string, name: string): Promise<number> {
  const trimmed = name.trim();
  if (trimmed === "" || !isTauri()) return 0;
  const results = await invoke<Result>("rename_album", { id, name: trimmed });
  await loadAlbums();
  return results.filter((r) => r.error !== null).length;
}

export async function dissolveAlbum(id: string): Promise<number> {
  if (!isTauri()) return 0;
  const results = await invoke<Result>("dissolve_album", { id });
  await loadAlbums();
  return results.filter((r) => r.error !== null).length;
}
