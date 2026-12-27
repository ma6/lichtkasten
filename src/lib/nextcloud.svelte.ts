// "Copy Share Link" (#117): asked for from the grid, the single view and the
// folder tree; the page does it (+page.svelte watches this).

import { invoke, isTauri } from "@tauri-apps/api/core";

export const linkRequest = $state<{ path: string | null }>({ path: null });

/** The path is in a folder that a Nextcloud client keeps in sync. */
export async function covered(path: string): Promise<boolean> {
  if (!isTauri()) return false;
  try {
    return await invoke<boolean>("nextcloud_covers", { path });
  } catch {
    return false;
  }
}

/** The reasons there are texts for (nextcloud.error.*). */
export const LINK_ERRORS = [
  "notFound",
  "badAddress",
  "noNextcloud",
  "unreachable",
  "signedOut",
  "notSynced",
  "notAllowed",
  "passwordRequired",
] as const;

export function errorKey(error: unknown): string {
  return `nextcloud.error.${(LINK_ERRORS as readonly unknown[]).includes(error) ? error : "other"}`;
}
